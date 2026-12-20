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

use qn_semantic::{Embedder, chunk, fusion, knn};

use crate::{CoreError, Guarded, Result, SearchHit, Workspace};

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
    /// The id the notes' images were indexed under, when the model reads
    /// images (phase 20, deliverable 3c): the same vector then finds a
    /// note by its pictures too.
    pub images: Option<&'a str>,
}

impl<'a> QueryVector<'a> {
    /// The query's `vector`, made by `e`, with that model's window and its
    /// image id when it reads images.
    pub fn of(e: &'a dyn Embedder, vector: &'a [f32]) -> Self {
        Self {
            model: e.model_id(),
            vector,
            window: e.score_window(),
            images: e.image_model_id(),
        }
    }
}

/// What made a note score by meaning: one of its passages, one of its
/// images (by id), or a figure printed on a page of one of its PDFs.
#[derive(Clone, Debug, PartialEq)]
enum Source {
    Passage(u32),
    Image(String),
    Figure(String, u32),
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
        let mut pending = self.store.semantic_pending(model, limit)?;
        // A matrix held out of the search is read again once remade.
        pending.retain(|(id, _)| !self.search_withheld.contains(id));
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
    /// when the note changed meanwhile and the vectors were thrown away,
    /// as they are for a matrix held out of the search since the job was
    /// taken (its text may hold a guarded article's cells).
    pub fn semantic_save(
        &mut self,
        model: &str,
        job: &SemanticJob,
        vectors: Vec<Vec<f32>>,
    ) -> Result<bool> {
        if vectors.len() != job.chunks.len() {
            return Err(CoreError::Invalid("one vector per passage".into()));
        }
        if self.search_withheld.contains(&job.note_id) {
            return Ok(false);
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
            // A matrix held out of the search keeps its old vectors in the
            // store when taking them out failed: they stay unread.
            if self.search_withheld.contains(&id) {
                continue;
            }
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
    /// it this is the plain word search. A note's images count as its
    /// passages do (phase 20, deliverable 3c): the path test put the right
    /// picture among the first three for 15 of 16 questions on one list
    /// with the notes, so a picture and a passage share the ranking. The
    /// figures of the notes' PDFs join it the same way (deliverable 3d).
    /// The guarded notes are treated as `guarded` says before any ranking
    /// is cut (phase 20, 8b2): found by their title, they are found by the
    /// words alone, since their text, PDFs and pictures are what is in them.
    pub fn search_hybrid(
        &mut self,
        query: &str,
        meaning: Option<QueryVector<'_>>,
        guarded: Guarded,
    ) -> Result<Vec<SearchHit>> {
        let Some(qv) = meaning else {
            return self.search_scoped(query, guarded);
        };
        let words = self.words_found(query, guarded)?;
        let inside = match guarded {
            Guarded::Searched => Guarded::Searched,
            Guarded::ByTitle | Guarded::Left => Guarded::Left,
        };
        let pdf_hits = self.search_pdfs(query, Some(qv), PDF_HITS, inside)?;
        let (mut pictures, mut figures) = match qv.images {
            Some(images) => (
                self.image_meaning(images, qv.vector)?,
                self.figure_meaning(images, qv.vector)?,
            ),
            None => (HashMap::new(), HashMap::new()),
        };
        let passed_over = self.passed_over(guarded)?;
        pictures.retain(|note, _| !passed_over.contains(note));
        figures.retain(|note, _| !passed_over.contains(note));
        self.load_vectors(qv.model)?;
        let cache = self.vectors.as_ref().expect("loaded above");

        // Best passage or picture per note, trash left out before ranking,
        // so a trashed note or a long note never pushes another note out.
        let trashed: std::collections::HashSet<String> =
            self.store.trashed()?.into_iter().map(|r| r.id).collect();
        // Passages of a text the note no longer has (edited, or a matrix
        // whose guarded article's cells left its text, phase 20, 8b2b3)
        // are not read as if they were current, as a question leaves them
        // out too.
        let stale: std::collections::HashSet<String> =
            self.store.semantic_stale(qv.model)?.into_iter().collect();
        let mut per_note: HashMap<&str, (Source, f32)> = cache
            .by_note
            .iter()
            .filter(|(id, _)| {
                !trashed.contains(id.as_str())
                    && !passed_over.contains(id.as_str())
                    && !stale.contains(id.as_str())
            })
            .filter_map(|(id, passages)| {
                passages
                    .iter()
                    .map(|(seq, v)| (*seq, knn::dot(qv.vector, v)))
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(seq, score)| (id.as_str(), (Source::Passage(seq), score)))
            })
            .collect();
        // A picture or a figure wins its note when it is closer than every
        // passage (and the picture before it).
        let seen = pictures
            .iter()
            .map(|(note, (image, score))| (note, Source::Image(image.clone()), *score));
        let printed = figures
            .iter()
            .map(|(note, ((pdf, page), score))| (note, Source::Figure(pdf.clone(), *page), *score));
        for (note, source, score) in seen.chain(printed) {
            if per_note
                .get(note.as_str())
                .is_none_or(|best| score > best.1)
            {
                per_note.insert(note.as_str(), (source, score));
            }
        }
        let mut ranked: Vec<(&str, Source, f32)> = per_note
            .into_iter()
            .map(|(id, (source, score))| (id, source, score))
            .collect();
        ranked.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(b.0)));
        let top = ranked.first().map_or(0.0, |b| b.2);
        let best: Vec<(String, Source)> = ranked
            .into_iter()
            .take_while(|b| b.2 > 0.0 && b.2 >= top - qv.window)
            .take(MEANING_HITS)
            .map(|(id, source, _)| (id.to_owned(), source))
            .collect();

        // A guarded note found by its title comes after every ordinary
        // hit, in title order as the words give it (phase 20, 8b2): fused
        // with the rest, its one rank could put it above a note found by
        // meaning, like a late guest seated before those already waiting.
        let (guarded_words, word_ids): (Vec<String>, Vec<String>) = words
            .iter()
            .map(|w| w.0.clone())
            .partition(|id| passed_over.contains(id));
        let meaning_ids: Vec<String> = best.iter().map(|b| b.0.clone()).collect();
        let snippets: HashMap<&str, &str> = words
            .iter()
            .map(|(id, s)| (id.as_str(), s.as_str()))
            .collect();
        let pdf_ids: Vec<String> = pdf_hits.iter().map(|h| h.note_id.clone()).collect();
        let mut out = Vec::new();
        let fused = fusion::rrf(&[&word_ids, &meaning_ids, &pdf_ids])
            .into_iter()
            .map(|(id, _)| id);
        for id in fused.chain(guarded_words) {
            let Ok(row) = self.store.note(&id) else {
                continue;
            };
            if row.trashed_at.is_some() {
                continue;
            }
            // What to show, in order: the note's own words, then its PDF's
            // words, then whichever matched by meaning (the note's own text
            // or picture first, since it is what the person put there).
            let pdf = pdf_hits.iter().find(|h| h.note_id == id);
            let in_note = best.iter().find(|b| b.0 == id).map(|b| &b.1);
            let mut figure = false;
            let (snippet, meaning, page, image) = match (snippets.get(id.as_str()), pdf, in_note) {
                (Some(s), _, _) => ((*s).to_owned(), false, None, None),
                (None, Some(h), _) if !h.meaning => (h.snippet.clone(), false, Some(h.page), None),
                (None, _, Some(Source::Passage(seq))) => {
                    let text = self
                        .store
                        .chunk_text(&id, qv.model, *seq)?
                        .unwrap_or_default();
                    (excerpt(&text), true, None, None)
                }
                (None, _, Some(Source::Image(image))) => {
                    // The picture's own name stands for it in the list,
                    // beside its thumbnail.
                    (self.file_name(image), true, None, Some(image.clone()))
                }
                (None, _, Some(Source::Figure(pdf, page))) => {
                    // The PDF's name and the page stand for the figure.
                    figure = true;
                    (self.file_name(pdf), true, Some(*page), None)
                }
                (None, Some(h), None) => (h.snippet.clone(), true, Some(h.page), None),
                (None, None, None) => continue,
            };
            out.push(SearchHit {
                note: row.into(),
                snippet,
                meaning,
                page,
                image,
                figure,
            });
        }
        Ok(out)
    }
}

impl Workspace {
    /// The name of attached file `id`, as the results list shows it (empty
    /// for a file erased meanwhile).
    fn file_name(&self, id: &str) -> String {
        excerpt_of(
            &self
                .store
                .attachment(id)
                .map(|a| a.name)
                .unwrap_or_default(),
        )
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
            images: None,
        };
        ws.search_hybrid(query, Some(qv), crate::Guarded::Searched)
            .unwrap();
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
