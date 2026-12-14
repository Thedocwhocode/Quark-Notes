//! Thesis mode (phase 17, deliverable 2): a manuscript laid out by the ABNT
//! rules, as a Typst source that `qn_leitor::typeset` turns into a PDF.
//!
//! - `markup`: plain text made safe inside Typst markup;
//! - `math`: the LaTeX subset of the notes' equations, in Typst's notation;
//! - `tree`: the Quarkdown engine's document tree, written as Typst markup.
//! - `abnt`: the whole thesis (template, details, parts) as one source.

pub mod abnt;
pub mod markup;
pub mod math;
pub mod tree;
