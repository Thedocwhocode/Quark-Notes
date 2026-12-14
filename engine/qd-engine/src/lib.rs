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

/// The document after evaluation and resolution: what [`render`] draws and
/// what [`tree`] hands out as it is.
struct Evaluated<'f> {
    nodes: Vec<node::Node>,
    ctx: eval::Ctx<'f>,
    resolution: resolve::Resolution,
}

/// Parses, evaluates and resolves the request's source, or gives the one
/// error that keeps it from being read (a source over the size limit).
fn evaluate(req: &RenderRequest) -> Result<Evaluated<'_>, Diagnostic> {
    if req.source.len() > MAX_SOURCE_BYTES {
        return Err(Diagnostic {
            severity: Severity::Error,
            message: format!(
                "document is larger than {} MB",
                MAX_SOURCE_BYTES / 1024 / 1024
            ),
            start: 0,
            end: 0,
        });
    }
    let meta = Meta::new(req.doctype.as_deref().unwrap_or("plain"));
    let blocks = block::parse_document(&req.source);
    let mut ctx = eval::Ctx::new(&req.files, meta);
    let mut nodes = ctx.eval_blocks(&blocks);
    if ctx.meta.doctype == "slides" {
        nodes = render::into_slides(nodes);
    }
    let resolution = resolve::resolve(&mut nodes, &ctx.meta);
    Ok(Evaluated {
        nodes,
        ctx,
        resolution,
    })
}

/// The evaluator's diagnostics plus a warning for each reference to an id
/// the document does not have.
fn diagnostics_with_refs(
    diags: Vec<Diagnostic>,
    resolution: &resolve::Resolution,
) -> Vec<Diagnostic> {
    let mut diagnostics = diags;
    for id in &resolution.missing_refs {
        diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            message: format!("reference to unknown id '{id}'"),
            start: 0,
            end: 0,
        });
    }
    diagnostics
}

pub fn render(req: &RenderRequest) -> RenderOutput {
    let evaluated = match evaluate(req) {
        Ok(evaluated) => evaluated,
        Err(too_large) => {
            return RenderOutput {
                html: "<article class=\"qd-doc\"></article>".into(),
                css: String::new(),
                meta: Meta::new(req.doctype.as_deref().unwrap_or("plain")),
                outline: Vec::new(),
                diagnostics: vec![too_large],
            };
        }
    };
    let Evaluated {
        nodes,
        ctx,
        resolution,
    } = evaluated;
    let report = render::render(&nodes, &ctx.meta, &resolution, ctx.bib.as_ref());
    let mut diagnostics = diagnostics_with_refs(ctx.diags, &resolution);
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

/// The document as a tree of nodes, after functions ran and numbers, ids
/// and references were resolved: what [`render`] would turn into HTML,
/// for a caller that lays it out another way (Quark Notes turns it into a
/// Typst source for its ABNT thesis PDF). Citations stay as keys: the
/// caller formats them with its own reference library.
#[derive(Debug, Clone, serde::Serialize)]
pub struct TreeOutput {
    pub nodes: Vec<node::Node>,
    pub meta: Meta,
    pub diagnostics: Vec<Diagnostic>,
}

/// See [`TreeOutput`].
pub fn tree(req: &RenderRequest) -> TreeOutput {
    match evaluate(req) {
        Ok(Evaluated {
            nodes,
            ctx,
            resolution,
        }) => TreeOutput {
            nodes,
            diagnostics: diagnostics_with_refs(ctx.diags, &resolution),
            meta: ctx.meta,
        },
        Err(too_large) => TreeOutput {
            nodes: Vec::new(),
            meta: Meta::new(req.doctype.as_deref().unwrap_or("plain")),
            diagnostics: vec![too_large],
        },
    }
}

/// Convenience wrapper used by tests and tools.
pub fn render_str(source: &str) -> RenderOutput {
    render(&RenderRequest {
        source: source.to_string(),
        ..Default::default()
    })
}
