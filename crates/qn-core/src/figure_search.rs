//! The figures of the notes' PDFs in the search by meaning (phase 20,
//! deliverable 3d).
//!
//! The text of a PDF is already searched; a chart, a photo or a diagram
//! printed in it was not, and an article is often remembered by its
//! figure ("aquele do gráfico de sobrevida"). So each PDF is leafed
//! through once more, in the isolated reader: the pages that carry a
//! figure are drawn as pictures and read by the model that reads the
//! notes' images, and a question finds a note by the figure of its PDF
//! as it finds it by a photo. Think of a librarian who, after indexing an
//! article's words, goes back to look at its illustrations, so a reader
//! who only remembers the curve can still be handed the right journal,
//! open on the right page.
//!
//! The steps are those of the PDF text and of the images, and never hold
//! the vault while the slow part runs: [`Workspace::pdf_semantic_pending`]
//! (under the image model's id) and [`Workspace::attachment_for_index`]
//! take the next PDF out, [`pdf_figure_pictures`] draws its figure pages
//! and the model makes their vectors with no lock held, and
//! [`Workspace::figure_semantic_save`] stores them. The marks of the two
//! readings of a PDF stay apart because the text and the image model have
//! different ids.

use std::collections::{HashMap, HashSet};

use qn_semantic::knn;
use zeroize::Zeroizing;

use crate::image_search::keep_best;
use crate::{PDF_MIME, Result, Workspace};

/// The first pages of a PDF that are looked at for figures: an article
/// and its supplements; a book is cut short here.
pub const FIGURE_SCAN_PAGES: u32 = 60;
/// The most figure pages of one PDF that are drawn and read: more would
/// spend the model's time on one file while the others wait.
pub const MAX_FIGURE_PAGES: u32 = 24;
/// The longest side, in pixels, a figure page is drawn at: enough for the
/// model to see a chart's curves and labels, small enough to draw fast.
pub const FIGURE_SIDE: u32 = 1024;

/// The best figure of each note: note id to ((PDF id, page), score).
pub(crate) type FigureHits = HashMap<String, ((String, u32), f32)>;

/// The vectors of the figure pages of one model, by PDF.
#[derive(Debug, Default)]
pub(crate) struct FigureCache {
    pub(crate) model: String,
    pub(crate) by_pdf: HashMap<String, Vec<(u32, Vec<f32>)>>,
}

/// The pages of a PDF that carry a figure, each drawn as a PNG, read in
/// the isolated reader: (page number, picture). A file with no figure, or
/// one that will not parse, gives none, and a page that cannot be drawn
/// is left out; `None` means the reader itself failed (it crashed, ran
/// out of time or memory), so the caller sets the file aside for now
/// instead of marking it read with no figures.
pub fn pdf_figure_pictures(bytes: &[u8]) -> Option<Vec<(u32, Zeroizing<Vec<u8>>)>> {
    let pages = qn_leitor::try_figure_pages(bytes, FIGURE_SCAN_PAGES, MAX_FIGURE_PAGES)?;
    let mut pictures = Vec::with_capacity(pages.len());
    for page in pages {
        let Some(mut drawn) = qn_leitor::try_draw_page(bytes, page, FIGURE_SIDE)? else {
            continue;
        };
        // The pixels go through the same checked writer as a picture the
        // person attaches, and the image wipes them when it is dropped; they
        // move into it, not copied.
        let pixels = std::mem::take(&mut *drawn.rgb);
        let png = qn_imagem::Image::new(drawn.width, drawn.height, false, pixels)
            .and_then(|image| qn_imagem::encode(&image).ok());
        if let Some(png) = png {
            pictures.push((page, Zeroizing::new(png)));
        }
    }
    Some(pictures)
}

impl Workspace {
    /// Stores the vectors the image model `model` made of the figure pages
    /// of PDF `attachment_id`, as (page, vector), in place of any it made
    /// before, and marks its figures read, also with none (a PDF with no
    /// figure, or whose pictures the model refused), so it is not tried
    /// again. Returns false when the file was erased meanwhile.
    pub fn figure_semantic_save(
        &mut self,
        model: &str,
        attachment_id: &str,
        pages: Vec<(u32, Vec<f32>)>,
    ) -> Result<bool> {
        let rows: Vec<(u32, Vec<u8>)> = pages
            .iter()
            .map(|(page, v)| (*page, knn::to_bytes(v)))
            .collect();
        let saved = self
            .store
            .save_figure_vectors(attachment_id, model, &rows)?;
        if saved && let Some(cache) = self.figure_vectors.as_mut().filter(|c| c.model == model) {
            cache.by_pdf.insert(attachment_id.to_owned(), pages);
        }
        Ok(saved)
    }

    /// Loads every stored figure vector of `model` into memory, unless
    /// they are already loaded for that model.
    fn load_figure_vectors(&mut self, model: &str) -> Result<()> {
        if self
            .figure_vectors
            .as_ref()
            .is_some_and(|c| c.model == model)
        {
            return Ok(());
        }
        let mut by_pdf: HashMap<String, Vec<(u32, Vec<f32>)>> = HashMap::new();
        for (pdf, page, bytes) in self.store.figure_vectors(model)? {
            by_pdf
                .entry(pdf)
                .or_default()
                .push((page, knn::from_bytes(&bytes)));
        }
        self.figure_vectors = Some(FigureCache {
            model: model.to_owned(),
            by_pdf,
        });
        Ok(())
    }

    /// The best figure of each note outside the trash for the query's
    /// `vector`, by note: ((PDF id, page), score). The window is applied by
    /// the caller, on the ranking shared with the passages and pictures.
    pub(crate) fn figure_meaning(&mut self, model: &str, vector: &[f32]) -> Result<FigureHits> {
        let pdfs = self.store.files_of(PDF_MIME)?;
        self.load_figure_vectors(model)?;
        let cache = self.figure_vectors.as_mut().expect("loaded above");
        // A PDF erased since the vectors were read leaves them behind;
        // they go now.
        let kept: HashSet<&str> = pdfs.iter().map(|p| p.0.as_str()).collect();
        cache.by_pdf.retain(|id, _| kept.contains(id.as_str()));
        let mut best = HashMap::new();
        for (pdf, note, trashed) in &pdfs {
            let Some(pages) = cache.by_pdf.get(pdf).filter(|_| !*trashed) else {
                continue;
            };
            for (page, v) in pages {
                keep_best(&mut best, note, (pdf.clone(), *page), knn::dot(vector, v));
            }
        }
        Ok(best)
    }
}
