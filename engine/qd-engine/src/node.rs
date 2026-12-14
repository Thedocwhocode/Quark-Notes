//! Output tree produced by the evaluator and consumed by the resolver and the
//! HTML renderer. Unlike the AST, it contains no function calls.

use crate::ast::{Align, Span};

/// Serialized for the `tree` operation as `{"t": "Variant", "c": ...}`;
/// source spans are left out (the caller has no use for byte offsets).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "t", content = "c")]
pub enum Node {
    Heading {
        level: u8,
        content: Vec<Node>,
        id: Option<String>,
        numbered: bool,
        number: Option<String>,
        #[serde(skip)]
        src: Option<Span>,
    },
    Para {
        content: Vec<Node>,
        #[serde(skip)]
        src: Option<Span>,
    },
    Text(String),
    Emph(Vec<Node>),
    Strong(Vec<Node>),
    Strike(Vec<Node>),
    Code(String),
    CodeBlock {
        lang: Option<String>,
        text: String,
        caption: Option<Vec<Node>>,
        id: Option<String>,
        number: Option<String>,
        #[serde(skip)]
        src: Option<Span>,
    },
    MathInline(String),
    MathBlock {
        tex: String,
        id: Option<String>,
        number: Option<String>,
        #[serde(skip)]
        src: Option<Span>,
    },
    Link {
        href: String,
        title: Option<String>,
        content: Vec<Node>,
    },
    Image {
        src: String,
        alt: String,
        title: Option<String>,
        width: Option<String>,
        height: Option<String>,
    },
    Figure {
        content: Vec<Node>,
        caption: Option<Vec<Node>>,
        id: Option<String>,
        number: Option<String>,
        #[serde(skip)]
        src: Option<Span>,
    },
    Table {
        aligns: Vec<Align>,
        head: Vec<Vec<Node>>,
        rows: Vec<Vec<Vec<Node>>>,
        caption: Option<Vec<Node>>,
        id: Option<String>,
        number: Option<String>,
        #[serde(skip)]
        src: Option<Span>,
    },
    List {
        ordered: bool,
        start: u64,
        tight: bool,
        items: Vec<Item>,
        #[serde(skip)]
        src: Option<Span>,
    },
    Quote {
        children: Vec<Node>,
        #[serde(skip)]
        src: Option<Span>,
    },
    Rule,
    LineBreak,
    SoftBreak,
    /// Generic element. `tag` comes from a fixed whitelist; `class` and `style`
    /// are built from sanitized values only.
    Element {
        tag: &'static str,
        class: String,
        style: String,
        attrs: Vec<(&'static str, String)>,
        children: Vec<Node>,
        #[serde(skip)]
        src: Option<Span>,
    },
    Ref(String),
    Toc {
        title: Option<Vec<Node>>,
        depth: u8,
    },
    Bibliography {
        title: Option<Vec<Node>>,
    },
    Cite(Vec<String>),
    PageBreak,
    PageMargin {
        position: String,
        content: Vec<Node>,
    },
    CurrentPage,
    TotalPages,
    /// Transparent group of nodes.
    Fragment(Vec<Node>),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Item {
    pub checked: Option<bool>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn text(s: impl Into<String>) -> Node {
        Node::Text(s.into())
    }

    pub fn element(tag: &'static str, class: impl Into<String>, children: Vec<Node>) -> Node {
        Node::Element {
            tag,
            class: class.into(),
            style: String::new(),
            attrs: Vec::new(),
            children,
            src: None,
        }
    }

    /// Whether the node is phrasing (inline) content.
    pub fn is_inline(&self) -> bool {
        match self {
            Node::Text(_)
            | Node::Emph(_)
            | Node::Strong(_)
            | Node::Strike(_)
            | Node::Code(_)
            | Node::MathInline(_)
            | Node::Link { .. }
            | Node::Image { .. }
            | Node::LineBreak
            | Node::SoftBreak
            | Node::Ref(_)
            | Node::Cite(_)
            | Node::CurrentPage
            | Node::TotalPages => true,
            Node::Element { tag, .. } => matches!(
                *tag,
                "span" | "a" | "sup" | "sub" | "mark" | "kbd" | "small"
            ),
            Node::Fragment(c) => c.iter().all(Node::is_inline),
            _ => false,
        }
    }
}

/// Plain text of a node list (for slugs, TOC entries and string conversions).
pub fn plain_text(nodes: &[Node]) -> String {
    let mut out = String::new();
    push_plain(nodes, &mut out);
    out
}

fn push_plain(nodes: &[Node], out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) | Node::Code(t) | Node::MathInline(t) => out.push_str(t),
            Node::Emph(c) | Node::Strong(c) | Node::Strike(c) | Node::Fragment(c) => {
                push_plain(c, out)
            }
            Node::Link { content, .. }
            | Node::Para { content, .. }
            | Node::Heading { content, .. } => push_plain(content, out),
            Node::Element { children, .. } | Node::Quote { children, .. } => {
                push_plain(children, out)
            }
            Node::Image { alt, .. } => out.push_str(alt),
            Node::CodeBlock { text, .. } => out.push_str(text),
            Node::MathBlock { tex, .. } => out.push_str(tex),
            Node::LineBreak | Node::SoftBreak => out.push(' '),
            Node::List { items, .. } => {
                for (i, it) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    push_plain(&it.children, out);
                }
            }
            _ => {}
        }
    }
}

/// Wraps runs of inline nodes into paragraphs so the result is valid block content.
pub fn into_blocks(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::new();
    let mut run = Vec::new();
    for n in nodes {
        if n.is_inline() {
            run.push(n);
        } else {
            if !run.is_empty() {
                out.push(Node::Para {
                    content: std::mem::take(&mut run),
                    src: None,
                });
            }
            out.push(n);
        }
    }
    if !run.is_empty()
        && !(run.len() == 1 && matches!(&run[0], Node::Text(t) if t.trim().is_empty()))
    {
        out.push(Node::Para {
            content: run,
            src: None,
        });
    }
    out
}

/// Unwraps a single paragraph so block results can be used inline.
pub fn into_inline(mut nodes: Vec<Node>) -> Vec<Node> {
    if nodes.len() == 1 {
        if let Node::Para { .. } = &nodes[0] {
            if let Node::Para { content, .. } = nodes.remove(0) {
                return content;
            }
        }
    }
    nodes
}

/// Removes source spans (used for content included from other files, whose
/// offsets do not point into the current document).
pub fn strip_src(nodes: &mut [Node]) {
    for n in nodes {
        match n {
            Node::Heading { src, content, .. } => {
                *src = None;
                strip_src(content);
            }
            Node::Para { src, .. }
            | Node::CodeBlock { src, .. }
            | Node::MathBlock { src, .. }
            | Node::Figure { src, .. }
            | Node::Table { src, .. } => *src = None,
            Node::List { src, items, .. } => {
                *src = None;
                for it in items {
                    strip_src(&mut it.children);
                }
            }
            Node::Quote { src, children } => {
                *src = None;
                strip_src(children);
            }
            Node::Element { src, children, .. } => {
                *src = None;
                strip_src(children);
            }
            Node::Fragment(c) => strip_src(c),
            _ => {}
        }
    }
}
