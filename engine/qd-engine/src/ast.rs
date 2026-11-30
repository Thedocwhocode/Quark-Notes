//! Syntax tree produced by the parser.
//!
//! Function calls keep their arguments as raw source text. The evaluator decides
//! how to read each argument (as inline Markdown, as blocks, as a number...),
//! which mirrors Quarkdown's dynamic typing.

/// Byte range in the source document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arg {
    pub name: Option<String>,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub name: String,
    pub args: Vec<Arg>,
    /// Indented body argument, already de-indented.
    pub body: Option<String>,
    /// Calls chained with `::`, each receiving the previous result as its first argument.
    pub chain: Vec<Call>,
    pub span: Span,
}

impl Call {
    pub fn positional(&self) -> impl Iterator<Item = &Arg> {
        self.args.iter().filter(|a| a.name.is_none())
    }
    pub fn named(&self, name: &str) -> Option<&str> {
        self.args
            .iter()
            .find(|a| a.name.as_deref() == Some(name))
            .map(|a| a.value.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading {
        level: u8,
        content: Vec<Inline>,
        id: Option<String>,
        /// `false` for decorative headings written as `#! Title`.
        numbered: bool,
        span: Span,
    },
    Paragraph {
        content: Vec<Inline>,
        id: Option<String>,
        span: Span,
    },
    CodeBlock {
        lang: Option<String>,
        text: String,
        /// Written as a `"Caption"` after the language on the opening fence.
        caption: Option<String>,
        span: Span,
    },
    Math {
        tex: String,
        id: Option<String>,
        span: Span,
    },
    Quote {
        children: Vec<Block>,
        span: Span,
    },
    List {
        ordered: bool,
        start: u64,
        tight: bool,
        items: Vec<ListItem>,
        span: Span,
    },
    Table {
        aligns: Vec<Align>,
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        /// Written as a `"Caption"` line right after the table.
        caption: Option<Vec<Inline>>,
        id: Option<String>,
        span: Span,
    },
    Rule {
        span: Span,
    },
    Call(Call),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    pub checked: Option<bool>,
    pub children: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    Emph(Vec<Inline>),
    Strong(Vec<Inline>),
    Strike(Vec<Inline>),
    Code(String),
    Math(String),
    Link {
        href: String,
        title: Option<String>,
        content: Vec<Inline>,
    },
    Image {
        src: String,
        alt: String,
        title: Option<String>,
    },
    LineBreak,
    SoftBreak,
    Call(Call),
}
