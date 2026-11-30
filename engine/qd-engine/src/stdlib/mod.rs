//! Built-in functions. Each entry also carries the metadata the app uses to
//! build its toolbar buttons (category, signature, snippet), so the editor UI
//! never needs to know the language syntax by heart.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::eval::{Args, Ctx, Value};

mod document;
mod flow;
mod layout;
mod math;
mod refs;
mod text;

pub type BuiltinFn = fn(&mut Ctx, &Args) -> Result<Value, String>;

pub struct Builtin {
    pub name: &'static str,
    pub f: BuiltinFn,
    pub category: &'static str,
    /// Human-readable signature, e.g. `.box {title?} type:{tip} <body>`.
    pub signature: &'static str,
    pub summary: &'static str,
    /// Insertion template with CodeMirror-style `${n:placeholder}` fields.
    pub snippet: &'static str,
    /// Whether the function is meant to stand as its own block.
    pub block: bool,
}

#[derive(serde::Serialize)]
pub struct FunctionInfo {
    pub name: &'static str,
    pub category: &'static str,
    pub signature: &'static str,
    pub summary: &'static str,
    pub snippet: &'static str,
    pub block: bool,
}

/// Shorthand used by the submodules' tables.
pub(crate) const fn b(
    name: &'static str,
    f: BuiltinFn,
    category: &'static str,
    signature: &'static str,
    summary: &'static str,
    snippet: &'static str,
    block: bool,
) -> Builtin {
    Builtin {
        name,
        f,
        category,
        signature,
        summary,
        snippet,
        block,
    }
}

fn registry() -> &'static HashMap<&'static str, &'static Builtin> {
    static REG: OnceLock<HashMap<&'static str, &'static Builtin>> = OnceLock::new();
    REG.get_or_init(|| all().iter().map(|b| (b.name, b)).collect())
}

pub fn all() -> &'static [Builtin] {
    static ALL: OnceLock<Vec<Builtin>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut v = Vec::new();
        v.extend(document::functions());
        v.extend(layout::functions());
        v.extend(text::functions());
        v.extend(refs::functions());
        v.extend(flow::functions());
        v.extend(math::functions());
        v
    })
}

pub fn lookup(name: &str) -> Option<&'static Builtin> {
    registry().get(name).copied()
}

pub fn catalog() -> Vec<FunctionInfo> {
    all()
        .iter()
        .map(|b| FunctionInfo {
            name: b.name,
            category: b.category,
            signature: b.signature,
            summary: b.summary,
            snippet: b.snippet,
            block: b.block,
        })
        .collect()
}

// ---- helpers shared by the submodules ------------------------------------

/// Accepts only characters that cannot break out of a CSS declaration.
pub(crate) fn css_value(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() || t.len() > 80 || t.to_ascii_lowercase().contains("url") {
        return None;
    }
    t.chars()
        .all(|c| c.is_ascii_alphanumeric() || " #.%(),-+/".contains(c))
        .then(|| t.to_string())
}

/// A lowercase class-name token.
pub(crate) fn class_token(s: &str) -> Option<String> {
    let t = s.trim().to_ascii_lowercase();
    (!t.is_empty() && t.len() <= 40 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .then_some(t)
}

pub(crate) fn opt_text(ctx: &mut Ctx, v: Option<&Value>) -> Option<String> {
    v.map(|v| ctx.to_text(v)).filter(|s| !s.is_empty())
}

pub(crate) fn require<'a>(v: Option<&'a Value>, what: &str) -> Result<&'a Value, String> {
    v.ok_or_else(|| format!("missing {what}"))
}

#[derive(Default)]
pub(crate) struct Style(String);

impl Style {
    pub fn set(&mut self, prop: &str, value: Option<String>) {
        if let Some(v) = value.and_then(|v| css_value(&v)) {
            if !self.0.is_empty() {
                self.0.push(' ');
            }
            self.0.push_str(prop);
            self.0.push_str(": ");
            self.0.push_str(&v);
            self.0.push(';');
        }
    }
    pub fn into_string(self) -> String {
        self.0
    }
}
