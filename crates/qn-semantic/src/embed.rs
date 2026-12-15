//! Turning text into vectors.

use crate::Result;
use crate::knn::normalize;
use unicode_normalization::UnicodeNormalization;

/// Something that maps text to vectors of a fixed length, normalized to
/// length 1. Passages (what is stored) and queries (what is asked) may be
/// encoded differently, as multilingual-e5 does with its prefixes.
pub trait Embedder: Send + Sync {
    /// Names the model and its version. Vectors from different models
    /// cannot be compared, so the store keeps this beside every vector and
    /// re-indexes when it changes.
    fn model_id(&self) -> &str;
    /// The length of the vectors it makes.
    fn dim(&self) -> usize;
    /// One vector for each text to be stored, in the same order.
    fn embed_passages(&self, texts: &[String]) -> Result<Vec<Vec<f32>>>;
    /// The vector for what is asked.
    fn embed_query(&self, query: &str) -> Result<Vec<f32>>;

    /// How far below the best match a note may score and still count as
    /// found by meaning. Models spread their scores differently: e5 puts
    /// nearly everything between 0.7 and 0.9, so its window is narrow.
    fn score_window(&self) -> f32 {
        0.06
    }

    /// The least two passages must score to count as about the same
    /// thing, for the link suggestions (phase 18): below it, two notes
    /// are never suggested, however they rank. Passages compared with
    /// passages score higher than a query with a passage, so this sits
    /// near the top of the model's spread.
    fn related_floor(&self) -> f32 {
        0.8
    }

    /// Lets go of whatever holds text between uses, such as a server
    /// process with the last passages in its memory; the next call starts
    /// it again. Called when the vault locks. A model that lives inside
    /// the app has nothing of its own to let go of.
    fn release(&self) {}

    /// Whether a query's vector comes now, with nothing to load first. A
    /// model whose server still has to start says no, and the search goes
    /// by words until it is up, so the person never waits on the load.
    fn is_ready(&self) -> bool {
        true
    }

    /// Gets the model ready for queries (starts its server, if it has
    /// one). Returns at once when it is ready, or when another call is
    /// already getting it ready.
    fn warm_up(&self) -> Result<()> {
        Ok(())
    }
}

/// A deterministic stand-in for tests: it hashes words and their
/// three-letter pieces into a vector. It knows no synonyms, but it does
/// match "cardiologia" with "cardiologista", which the word index does not,
/// and it needs no model files.
#[derive(Clone, Debug)]
pub struct HashEmbedder {
    dim: usize,
}

impl HashEmbedder {
    pub const ID: &'static str = "teste-hash-v1";

    /// A hashing embedder whose vectors have `dim` numbers (at least 8).
    pub fn new(dim: usize) -> Self {
        Self { dim: dim.max(8) }
    }

    /// The text's vector: each word and each three-letter piece of it (accents off,
    /// lower case) hashed into it, then normalized to length 1.
    fn vector(&self, text: &str) -> Vec<f32> {
        let mut v = vec![0.0f32; self.dim];
        let folded: String = text
            .nfd()
            .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
            .flat_map(char::to_lowercase)
            .collect();
        for word in folded
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
        {
            self.add(&mut v, word.as_bytes(), 1.0);
            let padded: Vec<char> = format!("^{word}$").chars().collect();
            for g in padded.windows(3) {
                let g: String = g.iter().collect();
                self.add(&mut v, g.as_bytes(), 0.5);
            }
        }
        normalize(&mut v);
        v
    }

    /// Adds `weight` to the place the piece hashes to, with a sign the hash also picks.
    fn add(&self, v: &mut [f32], piece: &[u8], weight: f32) {
        // FNV-1a: stable across runs and platforms, unlike std's hasher.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in piece {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        let i = (h % self.dim as u64) as usize;
        v[i] += if h & (1 << 63) == 0 { weight } else { -weight };
    }
}

impl Default for HashEmbedder {
    fn default() -> Self {
        Self::new(256)
    }
}

impl Embedder for HashEmbedder {
    fn model_id(&self) -> &str {
        Self::ID
    }

    fn dim(&self) -> usize {
        self.dim
    }

    fn embed_passages(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        Ok(texts.iter().map(|t| self.vector(t)).collect())
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>> {
        Ok(self.vector(query))
    }

    /// Hashed pieces spread scores widely; keep every positive match.
    fn score_window(&self) -> f32 {
        1.0
    }

    /// Unrelated texts share few hashed pieces and score near zero.
    fn related_floor(&self) -> f32 {
        0.25
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knn::dot;

    #[test]
    fn same_text_same_vector_and_unit_length() {
        let e = HashEmbedder::default();
        let a = e.embed_query("Pressão arterial").unwrap();
        assert_eq!(a, e.embed_query("pressao ARTERIAL").unwrap());
        assert!((dot(&a, &a) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn shared_pieces_score_higher_than_unrelated_text() {
        let e = HashEmbedder::default();
        let q = e.embed_query("cardiologia").unwrap();
        let p = e
            .embed_passages(&[
                "consulta com o cardiologista".into(),
                "receita de bolo".into(),
            ])
            .unwrap();
        assert!(dot(&q, &p[0]) > dot(&q, &p[1]));
    }
}
