//! `qd-engine`: a Rust implementation of the Quarkdown typesetting language.
//!
//! Pipeline: **parse** (block + inline) → **evaluate** (run function calls) →
//! **resolve** (numbering, ids, references) → **render** (HTML + `@page` CSS).
//!
//! The engine never touches the file system: every file a document refers to
//! (`.include`, `.bibliography`, ...) is passed in memory by the caller. This
//! keeps it usable by an end-to-end encrypted app, where plaintext only lives
//! in memory.

#![forbid(unsafe_code)]

pub mod ast;
pub mod bib;
pub mod block;
pub mod call;
pub mod eval;
pub mod inline;
pub mod meta;
pub mod node;
pub mod render;
pub mod resolve;
pub mod stdlib;

use std::collections::BTreeMap;

pub use eval::{Diagnostic, Severity};
pub use meta::Meta;
pub use resolve::OutlineEntry;

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_SOURCE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct RenderRequest {
    pub source: String,
    #[serde(default)]
    pub doctype: Option<String>,
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RenderOutput {
    pub html: String,
    pub css: String,
    pub meta: Meta,
    pub outline: Vec<OutlineEntry>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn render(req: &RenderRequest) -> RenderOutput {
    let meta = Meta::new(req.doctype.as_deref().unwrap_or("plain"));
    if req.source.len() > MAX_SOURCE_BYTES {
        return RenderOutput {
            html: "<article class=\"qd-doc\"></article>".into(),
            css: String::new(),
            meta,
            outline: Vec::new(),
            diagnostics: vec![Diagnostic {
                severity: Severity::Error,
                message: format!(
                    "document is larger than {} MB",
                    MAX_SOURCE_BYTES / 1024 / 1024
                ),
                start: 0,
                end: 0,
            }],
        };
    }
    let blocks = block::parse_document(&req.source);
    let mut ctx = eval::Ctx::new(&req.files, meta);
    let mut nodes = ctx.eval_blocks(&blocks);
    if ctx.meta.doctype == "slides" {
        nodes = render::into_slides(nodes);
    }
    let resolution = resolve::resolve(&mut nodes, &ctx.meta);
    let report = render::render(&nodes, &ctx.meta, &resolution, ctx.bib.as_ref());
    let mut diagnostics = ctx.diags;
    for id in &resolution.missing_refs {
        diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            message: format!("reference to unknown id '{id}'"),
            start: 0,
            end: 0,
        });
    }
    for key in &report.missing_cites {
        diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            message: format!("citation of unknown key '{key}'"),
            start: 0,
            end: 0,
        });
    }
    RenderOutput {
        html: report.rendered.html,
        css: report.rendered.css,
        meta: ctx.meta,
        outline: resolution.outline,
        diagnostics,
    }
}

/// Convenience wrapper used by tests and tools.
pub fn render_str(source: &str) -> RenderOutput {
    render(&RenderRequest {
        source: source.to_string(),
        ..Default::default()
    })
}
