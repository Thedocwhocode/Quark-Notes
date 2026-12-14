//! Thesis mode (phase 17, deliverables 2 and 3): a manuscript laid out by
//! the ABNT rules, as a Typst source that `qn_leitor::typeset` turns into a
//! PDF, or as a Word document.
//!
//! - `markup`: plain text made safe inside Typst markup;
//! - `math`: the LaTeX subset of the notes' equations, in Typst's notation;
//! - `tree`: the Quarkdown engine's document tree, written as Typst markup.
//! - `abnt`: the whole thesis (template, details, parts) as one source;
//! - `docx`: the same thesis, parts and order as a `.docx`.

pub mod abnt;
pub mod docx;
#[cfg(test)]
mod fixture;
pub mod markup;
pub mod math;
pub mod tree;
