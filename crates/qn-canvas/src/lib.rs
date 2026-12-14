//! Quark Notes canvas: an infinite, hand-drawn whiteboard written in Rust.
//!
//! The engine is plain Rust and fully testable natively; the `web` module is
//! a thin WebAssembly layer that replays the display list on a `<canvas>`.

pub mod actions;
pub mod bind;
pub mod card;
pub mod editor;
pub mod geom;
pub mod mermaid;
pub mod model;
pub mod render;
pub mod zindex;

#[cfg(target_arch = "wasm32")]
mod web;

pub use editor::{Change, Editor, ShapeInfo, Tool};
pub use model::{Element, Kind, Style};
