//! Search inside the PDFs kept on notes.
//!
//! A PDF is indexed like a note, in three steps that never hold the vault
//! while the slow part runs: [`Workspace::pdf_semantic_pending`] and
//! [`Workspace::attachment_for_index`] take the next file out (milliseconds,
//! under the lock), [`pdf_passages`] reads its text and the model makes the
//! vectors with no lock held, and [`Workspace::pdf_semantic_save`] stores
//! them. A PDF never changes, so it is read once for each model.
//!
//! Each passage keeps the page it is printed on, so what is found can say
//! where it is in the article, the way a good index at the back of a book
//! gives the page and not just the chapter. Words and meaning are both
//! searched, and the two rankings are fused, as for the notes.

use std::collections::{HashMap, HashSet};

use qn_semantic::{chunk, fusion, knn};
use serde::Serialize;
use zeroize::Zeroizing;

use crate::semantic::{QueryVector, excerpt_of};
use crate::{CoreError, Guarded, PDF_MIME, Result, Workspace};

/// The most pages of one PDF that are read for the index. A long article
/// with its supplements has far fewer; a book is cut short here.
pub const PDF_INDEX_PAGES: u32 = 500;
/// The most characters read from one PDF: a little more than the words
/// its [`chunk::MAX_PDF_CHUNKS`] passages can hold, so the cut falls on
/// the passages and not in the middle of the text read.
pub const PDF_INDEX_CHARS: usize = 250_000;
/// Word matches looked at before keeping the best one for each note.
const WORD_ROWS: u32 = 400;

/// A passage of a note's PDF that matched a search.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PdfHit {
    pub note_id: String,
    pub attachment_id: String,
    /// The page the passage is printed on; the first page is 1.
    pub page: u32,
    /// The passage, with the typed words between [ and ] when it matched
    /// by words, or its start when it matched by meaning only.
    pub snippet: String,
    /// Found by meaning only: none of the typed words is in the passage.
    pub meaning: bool,
}

/// The passages of a PDF, each with the page it is printed on, read in the
/// isolated reader. A file that will not parse, or holds only pictures of
/// text, gives none; `None` means the reader itself failed, so the caller
/// keeps the passages it had instead of saving none in their place.
pub fn pdf_passages(bytes: &[u8]) -> Option<Vec<(u32, String)>> {
    qn_leitor::try_first_pages_texts(bytes, PDF_INDEX_PAGES, PDF_INDEX_CHARS)
        .map(|pages| chunk::page_chunks(&pages))
}

impl Workspace {
    /// Up to `limit` PDFs whose passages for `model` are still to be made.
    pub fn pdf_semantic_pending(&self, model: &str, limit: u32) -> Result<Vec<String>> {
        Ok(self.store.file_semantic_pending(PDF_MIME, model, limit)?)
    }

    /// A PDF (or, since phase 20, an image) to index, opened. `None` when
    /// it can no longer be found or will not open (a damaged file): it is
    /// then saved with nothing to search, so the indexer goes on to the
    /// next one instead of trying this one for ever. The opened file is
    /// wiped from memory when the indexer lets it go.
    pub fn attachment_for_index(&self, id: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match self.attachment_file(id) {
            Ok((_, bytes)) => Ok(Some(Zeroizing::new(bytes))),
            Err(
                CoreError::Attachment(crate::AttachmentError::Damaged)
                | CoreError::Crypto(_)
                | CoreError::Json(_)
                | CoreError::Store(qn_store::StoreError::NotFound(_)),
            ) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Stores the vectors made for a PDF's passages, one each. Returns
    /// false when the file was erased meanwhile.
    pub fn pdf_semantic_save(
        &mut self,
        model: &str,
        attachment_id: &str,
        passages: &[(u32, String)],
        vectors: Vec<Vec<f32>>,
    ) -> Result<bool> {
        if vectors.len() != passages.len() {
            return Err(CoreError::Invalid("one vector per passage".into()));
        }
        let rows: Vec<(u32, String, Vec<u8>)> = passages
            .iter()
            .zip(&vectors)
            .map(|((page, text), v)| (*page, text.clone(), knn::to_bytes(v)))
            .collect();
        let saved = self.store.save_pdf_chunks(attachment_id, model, &rows)?;
        if saved && let Some(cache) = self.vectors.as_mut().filter(|c| c.model == model) {
            let entry: Vec<(u32, Vec<f32>)> = vectors
                .into_iter()
                .enumerate()
                .map(|(i, v)| (i as u32, v))
                .collect();
            cache.pdfs.insert(attachment_id.to_owned(), entry);
        }
        Ok(saved)
    }

    /// How many of the PDFs `ids` (those set aside since the start) still
    /// wait for `model`: one erased, read or in the trash is left out.
    pub fn pdf_semantic_pending_among(&self, model: &str, ids: &[&str]) -> Result<u64> {
        Ok(self
            .store
            .file_semantic_pending_among(PDF_MIME, model, ids)?)
    }

    /// (PDFs indexed for `model`, PDFs to index), trash excluded.
    pub fn pdf_semantic_progress(&self, model: &str) -> Result<(u64, u64)> {
        Ok(self.store.file_semantic_progress(PDF_MIME, model)?)
    }

    /// The best passage of each note's PDFs for `query`, best note first:
    /// by words, and by meaning too when `meaning` gives the query's
    /// vector. At most `limit` notes come by meaning; every note whose
    /// PDFs hold the words comes (up to the rows looked at). A guarded
    /// note's PDFs are searched only when `guarded` searches the guarded
    /// notes, and left out before either limit otherwise (phase 20, 8b2):
    /// a PDF has no title to be found by.
    pub fn search_pdfs(
        &mut self,
        query: &str,
        meaning: Option<QueryVector<'_>>,
        limit: usize,
        guarded: Guarded,
    ) -> Result<Vec<PdfHit>> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        // Best word match for each note.
        let mut word_hits: Vec<PdfHit> = Vec::new();
        let mut seen = HashSet::new();
        let inside = match guarded {
            Guarded::Searched => Guarded::Searched,
            Guarded::ByTitle | Guarded::Left => Guarded::Left,
        };
        for (attachment_id, note_id, page, snippet) in
            self.store.pdf_word_hits(query, WORD_ROWS, inside)?
        {
            if seen.insert(note_id.clone()) {
                word_hits.push(PdfHit {
                    note_id,
                    attachment_id,
                    page,
                    snippet,
                    meaning: false,
                });
            }
        }
        let meaning_hits = match meaning {
            Some(qv) => self.pdf_meaning_hits(qv, limit, inside)?,
            None => Vec::new(),
        };
        let word_ids: Vec<String> = word_hits.iter().map(|h| h.note_id.clone()).collect();
        let meaning_ids: Vec<String> = meaning_hits.iter().map(|h| h.note_id.clone()).collect();
        let mut by_note: HashMap<String, PdfHit> = HashMap::new();
        for h in meaning_hits {
            by_note.insert(h.note_id.clone(), h);
        }
        // A passage that holds the words is shown over one that only means
        // the same, since it is what the person typed.
        for h in word_hits {
            by_note.insert(h.note_id.clone(), h);
        }
        Ok(fusion::rrf(&[&word_ids, &meaning_ids])
            .into_iter()
            .filter_map(|(id, _)| by_note.remove(&id))
            .collect())
    }

    /// The notes whose PDFs mean what the query means, best first, each
    /// with its best passage. Like the notes' own meaning search, only the
    /// notes within the model's window of the best one count.
    fn pdf_meaning_hits(
        &mut self,
        qv: QueryVector<'_>,
        limit: usize,
        guarded: Guarded,
    ) -> Result<Vec<PdfHit>> {
        let pdfs = self.store.files_of(PDF_MIME)?;
        let passed_over = self.passed_over(guarded)?;
        self.load_vectors(qv.model)?;
        let cache = self.vectors.as_mut().expect("loaded above");
        // A file erased since the vectors were read (here or by another
        // device) leaves its vectors behind; they go now.
        let kept: HashSet<&str> = pdfs.iter().map(|p| p.0.as_str()).collect();
        cache.pdfs.retain(|id, _| kept.contains(id.as_str()));
        let note_of: HashMap<&str, &str> = pdfs
            .iter()
            .filter(|p| !p.2 && !passed_over.contains(&p.1))
            .map(|p| (p.0.as_str(), p.1.as_str()))
            .collect();

        let mut per_note: HashMap<&str, (&str, u32, f32)> = HashMap::new();
        for (attachment_id, passages) in &cache.pdfs {
            let Some(note_id) = note_of.get(attachment_id.as_str()) else {
                continue;
            };
            let Some((seq, score)) = passages
                .iter()
                .map(|(seq, v)| (*seq, knn::dot(qv.vector, v)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
            else {
                continue;
            };
            let best = per_note
                .entry(note_id)
                .or_insert((attachment_id, seq, score));
            if score > best.2 || (score == best.2 && attachment_id.as_str() < best.0) {
                *best = (attachment_id, seq, score);
            }
        }
        let mut ranked: Vec<(&str, &str, u32, f32)> = per_note
            .into_iter()
            .map(|(note, (att, seq, score))| (note, att, seq, score))
            .collect();
        ranked.sort_by(|a, b| b.3.total_cmp(&a.3).then_with(|| a.0.cmp(b.0)));
        let top = ranked.first().map_or(0.0, |b| b.3);
        let best: Vec<(String, String, u32)> = ranked
            .into_iter()
            .take_while(|b| b.3 > 0.0 && b.3 >= top - qv.window)
            .take(limit)
            .map(|(note, att, seq, _)| (note.to_owned(), att.to_owned(), seq))
            .collect();

        let mut out = Vec::new();
        for (note_id, attachment_id, seq) in best {
            let Some((page, text)) = self.store.pdf_chunk(&attachment_id, qv.model, seq)? else {
                continue;
            };
            out.push(PdfHit {
                note_id,
                attachment_id,
                page,
                snippet: excerpt_of(&text),
                meaning: true,
            });
        }
        Ok(out)
    }
}
