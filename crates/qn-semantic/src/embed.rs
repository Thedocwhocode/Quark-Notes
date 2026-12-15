//! Turning text into vectors.

use crate::knn::normalize;
use crate::{Result, SemanticError};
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

    /// The id image vectors are stored under, when this model also reads
    /// images (phase 20, deliverable 3c); `None` for a model of text only.
    /// It differs from [`Embedder::model_id`] so the images are indexed
    /// again when only the image encoder changes.
    fn image_model_id(&self) -> Option<&str> {
        None
    }

    /// One vector for each image (a PNG the app wrote), in the same order
    /// and in the same space as [`Embedder::embed_query`], so a question
    /// in words finds a picture. A model of text only refuses.
    fn embed_images(&self, _images: &[Vec<u8>]) -> Result<Vec<Vec<f32>>> {
        Err(SemanticError::Model("este modelo não lê imagens".into()))
    }
}

/// A deterministic stand-in for tests: it hashes words and their
/// three-letter pieces into a vector. It knows no synonyms, but it does
/// match "cardiologia" with "cardiologista", which the word index does not,
/// and it needs no model files.
///
/// With [`HashEmbedder::with_images`] it also reads images, as the name of
/// their average colour ("vermelho", "azul"…): a red picture is found by
/// the word "vermelho", which is all a test of the search needs.
#[derive(Clone, Debug)]
pub struct HashEmbedder {
    dim: usize,
    images: bool,
}

/// The colours the stand-in names an image by, with their RGB values.
const COLOURS: [(&str, [i32; 3]); 6] = [
    ("vermelho", [255, 0, 0]),
    ("verde", [0, 255, 0]),
    ("azul", [0, 0, 255]),
    ("amarelo", [255, 255, 0]),
    ("preto", [0, 0, 0]),
    ("branco", [255, 255, 255]),
];

impl HashEmbedder {
    pub const ID: &'static str = "teste-hash-v1";
    /// The id its image vectors are stored under.
    pub const IMAGE_ID: &'static str = "teste-hash-v1+cor";

    /// A hashing embedder whose vectors have `dim` numbers (at least 8).
    pub fn new(dim: usize) -> Self {
        Self {
            dim: dim.max(8),
            images: false,
        }
    }

    /// The same embedder, reading images by their colour too.
    pub fn with_images(mut self) -> Self {
        self.images = true;
        self
    }

    /// The name of the colour nearest the image's average, or why the
    /// image could not be read.
    fn colour_of(png: &[u8]) -> Result<&'static str> {
        let image = qn_imagem::decode(png).map_err(|e| SemanticError::Model(e.to_string()))?;
        let channels = if image.has_alpha() { 4 } else { 3 };
        let mut sum = [0u64; 3];
        let mut n = 0u64;
        for px in image.pixels().chunks_exact(channels) {
            for (s, &c) in sum.iter_mut().zip(px) {
                *s += u64::from(c);
            }
            n += 1;
        }
        let avg = sum.map(|s| (s / n.max(1)) as i32);
        let distance =
            |c: &[i32; 3]| -> i32 { c.iter().zip(avg).map(|(a, b)| (a - b).pow(2)).sum() };
        Ok(COLOURS
            .iter()
            .min_by_key(|(_, c)| distance(c))
            .map_or("preto", |(name, _)| name))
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

    fn image_model_id(&self) -> Option<&str> {
        self.images.then_some(Self::IMAGE_ID)
    }

    /// Each image as the vector of its colour's name.
    fn embed_images(&self, images: &[Vec<u8>]) -> Result<Vec<Vec<f32>>> {
        if !self.images {
            return Err(SemanticError::Model("este modelo não lê imagens".into()));
        }
        images
            .iter()
            .map(|png| Self::colour_of(png).map(|name| self.vector(name)))
            .collect()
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

    /// A 4×4 PNG of one colour, as the app writes it.
    fn png(rgb: [u8; 3]) -> Vec<u8> {
        qn_imagem::encode(&qn_imagem::Image::filled(4, 4, rgb).unwrap()).unwrap()
    }

    #[test]
    fn images_are_read_by_their_colour_only_when_asked() {
        let plain = HashEmbedder::default();
        assert_eq!(plain.image_model_id(), None);
        assert!(plain.embed_images(&[png([250, 10, 10])]).is_err());

        let e = HashEmbedder::default().with_images();
        assert_eq!(e.image_model_id(), Some(HashEmbedder::IMAGE_ID));
        let v = e
            .embed_images(&[png([250, 10, 10]), png([0, 0, 200])])
            .unwrap();
        let red = e.embed_query("vermelho").unwrap();
        assert!(dot(&red, &v[0]) > 0.99, "a red picture is the word red");
        assert!(dot(&red, &v[0]) > dot(&red, &v[1]));
        assert!(e.embed_images(&[b"nada".to_vec()]).is_err());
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
