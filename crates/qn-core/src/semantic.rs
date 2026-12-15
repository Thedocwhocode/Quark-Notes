//! Semantic search over the vault.
//!
//! The work is split so the vault is never held while a model runs:
//! [`Workspace::semantic_jobs`] reads what needs indexing (milliseconds,
//! under the lock), the caller turns the passages into vectors with no lock
//! held, and [`Workspace::semantic_save`] stores them (milliseconds again).
//! If the note was edited in between, the save is refused and the note
//! simply comes back in the next batch. Like a librarian who files cards
//! between visitors instead of closing the library to file them.

use std::collections::HashMap;

use qn_semantic::{chunk, fusion, knn};

use crate::{CoreError, Result, SearchHit, Workspace};

/// One note to index: its passages, and the fingerprint of the text they
/// come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemanticJob {
    pub note_id: String,
    pub text_hash: String,
    pub chunks: Vec<String>,
}

/// The passage vectors of one model, by note.
#[derive(Debug, Default)]
pub(crate) struct VectorCache {
    pub(crate) model: String,
    pub(crate) by_note: HashMap<String, Vec<(u32, Vec<f32>)>>,
    /// The passage vectors of each PDF, by file.
    pub(crate) pdfs: HashMap<String, Vec<(u32, Vec<f32>)>>,
}

/// A query turned into a vector, for [`Workspace::search_hybrid`].
#[derive(Clone, Copy, Debug)]
pub struct QueryVector<'a> {
    pub model: &'a str,
    pub vector: &'a [f32],
    /// A note found by meaning is kept only if its score is within this
    /// much of the best one, so a query that matches one note well does not
    /// drag in ten that match it barely (the embedder's `score_window`).
    pub window: f32,
}

/// Notes taken from the meaning ranking before fusion.
const MEANING_HITS: usize = 10;
/// Notes taken from the ranking of their PDFs before fusion.
const PDF_HITS: usize = 10;
/// Characters of a passage shown when only its meaning matched.
const EXCERPT: usize = 140;

impl Workspace {
    /// Vaults from before semantic search have no text fingerprints; this
    /// fills them once, on open, from the full-text index.
    pub(crate) fn backfill_text_hashes(&mut self) -> Result<()> {
        for (id, title, body) in self.store.texts_without_hash()? {
            self.store
                .set_text_hash(&id, &chunk::text_hash(&title, &body))?;
        }
        Ok(())
    }

    /// Up to `limit` notes whose vectors for `model` are missing or stale,
    /// most recently edited first, already cut into passages.
    pub fn semantic_jobs(&self, model: &str, limit: u32) -> Result<Vec<SemanticJob>> {
        let pending = self.store.semantic_pending(model, limit)?;
        let ids: Vec<String> = pending.iter().map(|p| p.0.clone()).collect();
        let texts: HashMap<String, (String, String)> = self
            .store
            .indexed_texts(&ids)?
            .into_iter()
            .map(|(id, t, b)| (id, (t, b)))
            .collect();
        Ok(pending
            .into_iter()
            .map(|(note_id, text_hash)| SemanticJob {
                chunks: texts
                    .get(&note_id)
                    .map(|(t, b)| chunk::chunks(t, b))
                    .unwrap_or_default(),
                note_id,
                text_hash,
            })
            .collect())
    }

    /// Stores the vectors made for `job`, one per passage. Returns false
    /// when the note changed meanwhile and the vectors were thrown away.
    pub fn semantic_save(
        &mut self,
        model: &str,
        job: &SemanticJob,
        vectors: Vec<Vec<f32>>,
    ) -> Result<bool> {
        if vectors.len() != job.chunks.len() {
            return Err(CoreError::Invalid("one vector per passage".into()));
        }
        let rows: Vec<(String, Vec<u8>)> = job
            .chunks
            .iter()
            .cloned()
            .zip(vectors.iter().map(|v| knn::to_bytes(v)))
            .collect();
        let saved = self
            .store
            .save_chunks(&job.note_id, model, &job.text_hash, &rows)?;
        if !saved {
            return Ok(false);
        }
        match self.vectors.as_mut() {
            Some(cache) if cache.model == model => {
                if vectors.is_empty() {
                    cache.by_note.remove(&job.note_id);
                } else {
                    let entry = vectors.into_iter().enumerate().map(|(i, v)| (i as u32, v));
                    cache.by_note.insert(job.note_id.clone(), entry.collect());
                }
            }
            // The memory holds another model's vectors, and this save took
            // out that model's passages of the note if they were made from
            // an older text: like a card catalogue whose drawer was emptied
            // behind the librarian's back, it is read again from the vault
            // at the next search, so no deleted passage keeps scoring.
            Some(_) => self.vectors = None,
            None => {}
        }
        Ok(true)
    }

    /// (notes indexed for `model`, notes to index), trash excluded.
    pub fn semantic_progress(&self, model: &str) -> Result<(u64, u64)> {
        Ok(self.store.semantic_progress(model)?)
    }

    /// Loads every stored vector of `model` (notes and PDFs) into memory,
    /// unless they are already loaded for that model.
    pub(crate) fn load_vectors(&mut self, model: &str) -> Result<()> {
        if self.vectors.as_ref().is_some_and(|c| c.model == model) {
            return Ok(());
        }
        let mut by_note: HashMap<String, Vec<(u32, Vec<f32>)>> = HashMap::new();
        for (id, seq, bytes) in self.store.chunk_vectors(model)? {
            by_note
                .entry(id)
                .or_default()
                .push((seq, knn::from_bytes(&bytes)));
        }
        let mut pdfs: HashMap<String, Vec<(u32, Vec<f32>)>> = HashMap::new();
        for (id, _note, seq, bytes) in self.store.pdf_chunk_vectors(model)? {
            pdfs.entry(id)
                .or_default()
                .push((seq, knn::from_bytes(&bytes)));
        }
        self.vectors = Some(VectorCache {
            model: model.to_owned(),
            by_note,
            pdfs,
        });
        Ok(())
    }

    /// Drops a note's vectors from the in-memory cache (after a purge).
    pub(crate) fn forget_vectors(&mut self, note_id: &str) {
        if let Some(cache) = self.vectors.as_mut() {
            cache.by_note.remove(note_id);
        }
    }

    /// Search by words and, when `meaning` gives a model and the query's
    /// vector, by meaning too; the rankings are fused, with a third one for
    /// the passages of the notes' PDFs (by words and by meaning). Without
    /// it this is the plain word search.
    pub fn search_hybrid(
        &mut self,
        query: &str,
        meaning: Option<QueryVector<'_>>,
    ) -> Result<Vec<SearchHit>> {
        let Some(QueryVector {
            model,
            vector: qv,
            window,
        }) = meaning
        else {
            return self.search(query);
        };
        let words = self.store.search(query, 50)?;
        let pdf_hits = self.search_pdfs(
            query,
            Some(QueryVector {
                model,
                vector: qv,
                window,
            }),
            PDF_HITS,
        )?;
        self.load_vectors(model)?;
        let cache = self.vectors.as_ref().expect("loaded above");

        // Best passage per note, trash left out before ranking, so a
        // trashed note or a long note never pushes another note out.
        let trashed: std::collections::HashSet<String> =
            self.store.trashed()?.into_iter().map(|r| r.id).collect();
        let mut per_note: Vec<(&str, u32, f32)> = cache
            .by_note
            .iter()
            .filter(|(id, _)| !trashed.contains(id.as_str()))
            .filter_map(|(id, passages)| {
                passages
                    .iter()
                    .map(|(seq, v)| (*seq, knn::dot(qv, v)))
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(seq, score)| (id.as_str(), seq, score))
            })
            .collect();
        per_note.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(b.0)));
        let top = per_note.first().map_or(0.0, |b| b.2);
        let best: Vec<(String, u32, f32)> = per_note
            .into_iter()
            .take_while(|b| b.2 > 0.0 && b.2 >= top - window)
            .take(MEANING_HITS)
            .map(|(id, seq, score)| (id.to_owned(), seq, score))
            .collect();

        let word_ids: Vec<String> = words.iter().map(|w| w.0.clone()).collect();
        let meaning_ids: Vec<String> = best.iter().map(|b| b.0.clone()).collect();
        let snippets: HashMap<&str, &str> = words
            .iter()
            .map(|(id, s)| (id.as_str(), s.as_str()))
            .collect();
        let pdf_ids: Vec<String> = pdf_hits.iter().map(|h| h.note_id.clone()).collect();
        let mut out = Vec::new();
        for (id, _) in fusion::rrf(&[&word_ids, &meaning_ids, &pdf_ids]) {
            let Ok(row) = self.store.note(&id) else {
                continue;
            };
            if row.trashed_at.is_some() {
                continue;
            }
            // What to show, in order: the note's own words, then its PDF's
            // words, then whichever matched by meaning (the note's own text
            // first, since it is what the person wrote).
            let pdf = pdf_hits.iter().find(|h| h.note_id == id);
            let in_note = best.iter().find(|b| b.0 == id);
            let (snippet, meaning, page) = match (snippets.get(id.as_str()), pdf, in_note) {
                (Some(s), _, _) => ((*s).to_owned(), false, None),
                (None, Some(h), _) if !h.meaning => (h.snippet.clone(), false, Some(h.page)),
                (None, _, Some(b)) => {
                    let text = self.store.chunk_text(&id, model, b.1)?.unwrap_or_default();
                    (excerpt(&text), true, None)
                }
                (None, Some(h), None) => (h.snippet.clone(), true, Some(h.page)),
                (None, None, None) => continue,
            };
            out.push(SearchHit {
                note: row.into(),
                snippet,
                meaning,
                page,
            });
        }
        Ok(out)
    }
}

/// The start of a passage without its title line, with no brackets (the
/// list draws [ and ] as highlight marks).
pub(crate) fn excerpt(passage: &str) -> String {
    excerpt_of(passage.split_once('\n').map_or(passage, |(_, b)| b))
}

/// The start of a text, with no brackets (see [`excerpt`]).
pub(crate) fn excerpt_of(body: &str) -> String {
    let clean: String = body
        .chars()
        .map(|c| match c {
            '[' => '(',
            ']' => ')',
            c => c,
        })
        .collect();
    let mut out: String = clean.chars().take(EXCERPT).collect();
    if clean.chars().count() > EXCERPT {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::{KdfParams, NoteKind, TextEdit, Workspace};
    use qn_semantic::{Embedder, HashEmbedder};

    /// A vault in a new folder with one note of `text`, indexed with the
    /// hashing stand-in under the name `model`: (the folder, which must
    /// outlive the vault, the vault, the note's id).
    fn vault_with_an_indexed_note(
        text: &str,
        model: &str,
    ) -> (tempfile::TempDir, Workspace, String) {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, _) = Workspace::create(
            dir.path(),
            "senha de teste longa",
            KdfParams::insecure_fast(),
        )
        .unwrap();
        let n = ws.create_note(None, NoteKind::Doc).unwrap();
        ws.set_note_text(&n.id, text).unwrap();
        index(&mut ws, model);
        (dir, ws, n.id)
    }

    /// Indexes every pending note with the hashing stand-in under `model`.
    fn index(ws: &mut Workspace, model: &str) {
        let e = HashEmbedder::default();
        for job in ws.semantic_jobs(model, 8).unwrap() {
            let v = e.embed_passages(&job.chunks).unwrap();
            ws.semantic_save(model, &job, v).unwrap();
        }
    }

    /// Searches `query` by meaning with the hashing stand-in under `model`,
    /// which loads that model's vectors into memory.
    fn search_by_meaning(ws: &mut Workspace, model: &str, query: &str) {
        let e = HashEmbedder::default();
        let q = e.embed_query(query).unwrap();
        let qv = super::QueryVector {
            model,
            vector: &q,
            window: e.score_window(),
        };
        ws.search_hybrid(query, Some(qv)).unwrap();
    }

    #[test]
    fn purging_a_note_drops_its_cached_vectors() {
        let model = HashEmbedder::ID;
        let (_dir, mut ws, id) = vault_with_an_indexed_note("Viagem\nPassagens para Lisboa", model);
        search_by_meaning(&mut ws, model, "lisboa");
        assert!(ws.vectors.as_ref().unwrap().by_note.contains_key(&id));

        ws.trash_note(&id).unwrap();
        ws.purge_note(&id).unwrap();
        assert!(!ws.vectors.as_ref().unwrap().by_note.contains_key(&id));
    }

    /// Finding of PR 147: a note edited and then indexed by another model
    /// loses the old model's passages in the vault; the old model's
    /// vectors in memory must go too, or a deleted passage keeps scoring.
    #[test]
    fn a_save_by_another_model_lets_go_of_the_vectors_it_deleted() {
        let (_dir, mut ws, id) = vault_with_an_indexed_note("Viagem\nPassagens para Lisboa", "a");
        search_by_meaning(&mut ws, "a", "lisboa");
        assert!(ws.vectors.as_ref().unwrap().by_note.contains_key(&id));

        ws.edit_note(
            &id,
            &[TextEdit {
                from: 0,
                to: 0,
                insert: "Bolo\n".into(),
            }],
        )
        .unwrap();
        index(&mut ws, "b");
        assert!(ws.vectors.is_none(), "read again at the next search");
        search_by_meaning(&mut ws, "a", "lisboa");
        assert!(
            !ws.vectors.as_ref().unwrap().by_note.contains_key(&id),
            "model a's passages of the old text are gone from the vault"
        );
    }
}
