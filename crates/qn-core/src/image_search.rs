//! The notes' images in the search by meaning (phase 20, deliverable 3c).
//!
//! An image is indexed like a PDF, in three steps that never hold the
//! vault while the model works: [`Workspace::image_semantic_pending`] and
//! [`Workspace::attachment_for_index`] take the next picture out, the
//! model makes its vector with no lock held, and
//! [`Workspace::image_semantic_save`] stores it. An image never changes,
//! so it is read once for each model.
//!
//! EmbeddingGemma 2 puts a picture and a sentence in the same space, so
//! the question typed in the search bar is compared with the pictures as
//! it is with the passages: a photo of a chest X-ray is found by "raio-x
//! de tórax" with no caption at all. Think of an album whose photos the
//! librarian has looked at once and can now point to when asked, instead
//! of only finding the ones someone labelled.

use std::collections::{HashMap, HashSet};

use qn_semantic::knn;

use crate::{PNG_MIME, Result, Workspace};

/// The image vectors of one model, by image.
#[derive(Debug, Default)]
pub(crate) struct ImageCache {
    pub(crate) model: String,
    pub(crate) by_image: HashMap<String, Vec<f32>>,
}

impl Workspace {
    /// Up to `limit` images whose vector for `model` is still to be made.
    pub fn image_semantic_pending(&self, model: &str, limit: u32) -> Result<Vec<String>> {
        Ok(self.store.file_semantic_pending(PNG_MIME, model, limit)?)
    }

    /// Stores the vector made for image `attachment_id`, or none for a
    /// picture that would not open or that the model refused, so it is not
    /// tried again. Returns false when the image was erased meanwhile.
    pub fn image_semantic_save(
        &mut self,
        model: &str,
        attachment_id: &str,
        vector: Option<Vec<f32>>,
    ) -> Result<bool> {
        let bytes = vector.as_deref().map(knn::to_bytes);
        let saved = self
            .store
            .save_image_vector(attachment_id, model, bytes.as_deref())?;
        if saved && let Some(cache) = self.image_vectors.as_mut().filter(|c| c.model == model) {
            match vector {
                Some(v) => cache.by_image.insert(attachment_id.to_owned(), v),
                None => cache.by_image.remove(attachment_id),
            };
        }
        Ok(saved)
    }

    /// How many of the images `ids` (those set aside since the start)
    /// still wait for `model`: one erased, read or in the trash is left out.
    pub fn image_semantic_pending_among(&self, model: &str, ids: &[&str]) -> Result<u64> {
        Ok(self
            .store
            .file_semantic_pending_among(PNG_MIME, model, ids)?)
    }

    /// (images indexed for `model`, images to index), trash excluded.
    pub fn image_semantic_progress(&self, model: &str) -> Result<(u64, u64)> {
        Ok(self.store.file_semantic_progress(PNG_MIME, model)?)
    }

    /// Loads every stored image vector of `model` into memory, unless
    /// they are already loaded for that model.
    fn load_image_vectors(&mut self, model: &str) -> Result<()> {
        if self
            .image_vectors
            .as_ref()
            .is_some_and(|c| c.model == model)
        {
            return Ok(());
        }
        let by_image = self
            .store
            .image_vectors(model)?
            .into_iter()
            .map(|(id, bytes)| (id, knn::from_bytes(&bytes)))
            .collect();
        self.image_vectors = Some(ImageCache {
            model: model.to_owned(),
            by_image,
        });
        Ok(())
    }

    /// The best image of each note outside the trash for the query's
    /// `vector`, by note: (image id, score). The window is applied by the
    /// caller, on the ranking shared with the passages.
    pub(crate) fn image_meaning(
        &mut self,
        model: &str,
        vector: &[f32],
    ) -> Result<HashMap<String, (String, f32)>> {
        let images = self.store.files_of(PNG_MIME)?;
        self.load_image_vectors(model)?;
        let cache = self.image_vectors.as_mut().expect("loaded above");
        // An image erased since the vectors were read (here or by another
        // device) leaves its vector behind; it goes now.
        let kept: HashSet<&str> = images.iter().map(|i| i.0.as_str()).collect();
        cache.by_image.retain(|id, _| kept.contains(id.as_str()));
        let mut best = HashMap::new();
        for (image, note, trashed) in &images {
            let Some(v) = cache.by_image.get(image).filter(|_| !*trashed) else {
                continue;
            };
            keep_best(&mut best, note, image.clone(), knn::dot(vector, v));
        }
        Ok(best)
    }
}

/// Keeps in `best`, for `note`, whichever of what it holds and `source`
/// scores higher, the smaller source on a tie, so the same vault always
/// shows the same picture or figure for a note.
pub(crate) fn keep_best<K: Ord>(
    best: &mut HashMap<String, (K, f32)>,
    note: &str,
    source: K,
    score: f32,
) {
    match best.get_mut(note) {
        Some(entry) if score > entry.1 || (score == entry.1 && source < entry.0) => {
            *entry = (source, score);
        }
        Some(_) => {}
        None => {
            best.insert(note.to_owned(), (source, score));
        }
    }
}
