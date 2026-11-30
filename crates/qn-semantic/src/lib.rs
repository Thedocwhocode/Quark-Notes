//! Semantic search for Quark Notes.
//!
//! The full-text index finds the words you typed; this crate finds notes
//! that mean what you typed. A note's text is cut into overlapping
//! [chunks](chunk), each chunk becomes a vector (an [`Embedder`]), and a
//! query is compared with every vector ([`knn`]). The two rankings are then
//! merged with reciprocal rank fusion ([`fusion`]).
//!
//! Nothing here touches the disk except the model files: the vectors are
//! stored by `qn-store` inside the SQLCipher vault, so they are encrypted
//! like the notes they come from.

pub mod chunk;
pub mod embed;
pub mod fusion;
pub mod knn;
pub mod model;

#[cfg(feature = "modelo")]
mod e5;

#[cfg(feature = "modelo")]
pub use e5::E5Embedder;
pub use embed::{Embedder, HashEmbedder};

#[derive(Debug, thiserror::Error)]
pub enum SemanticError {
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("model: {0}")]
    Model(String),
    #[error("download: {0}")]
    Download(String),
    #[error("{file} does not match its pinned checksum (got {got})")]
    Checksum { file: String, got: String },
    #[error("the model is not installed")]
    NotInstalled,
}

pub type Result<T> = std::result::Result<T, SemanticError>;
