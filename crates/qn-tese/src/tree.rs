//! The Quarkdown engine's document tree (its `tree` operation, as JSON)
//! turned into Typst markup.
//!
//! The engine has already done the reading: functions ran, ids were given,
//! references and citations were found. What is left is translation, node
//! by node, like a typesetter rekeying a manuscript: a heading stays a
//! heading, a table a table, an equation an equation; citations become the
//! ABNT marks the app formatted from the reference library, and references
//! to an id point to the right place with its number and page.
//!
//! The JSON comes from the engine process; nothing in it is trusted to be
//! well formed. A node of an unknown kind or shape is skipped, never a
//! reason to fail.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde_json::Value;

use crate::markup;
use crate::math;

/// The deepest heading level written: ABNT numbers sections down to the
/// fifth level.
pub const MAX_LEVEL: u64 = 5;
/// How deep nodes may nest before the rest is left out: a guard against a
/// tree built to exhaust the stack.
pub(crate) const MAX_DEPTH: usize = 64;

/// A stretch of formatted text with one look, as the reference library
/// formats a citation mark or a reference.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Styled {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub small_caps: bool,
    pub underline: bool,
    pub sup: bool,
    pub sub: bool,
}

/// `runs` as Typst markup, each run's look applied to its text.
pub fn styled(runs: &[Styled]) -> String {
    let mut out = String::new();
    for run in runs {
        let mut piece = markup::text(&run.text);
        for (on, function) in [
            (run.bold, "strong"),
            (run.italic, "emph"),
            (run.small_caps, "smallcaps"),
            (run.underline, "underline"),
            (run.sup, "super"),
            (run.sub, "sub"),
        ] {
            if on {
                piece = format!("#{function}[{piece}]");
            }
        }
        out.push_str(&piece);
    }
    out
}

/// The ids every part of the thesis gives to headings, figures, tables and
/// equations, found before any part is written, so a reference in chapter
/// 1 can point to a figure in chapter 4. An id given twice belongs to its
/// first place; later ones get no label.
#[derive(Clone, Debug, Default)]
pub struct Labels {
    /// Labels a reference can show a number for (numbered things).
    pub(crate) numbered: HashSet<String>,
    /// Every label given so far, numbered or not.
    pub(crate) given: HashSet<String>,
}

impl Labels {
    /// Records the ids in `nodes`; `numbered` says whether this part numbers
    /// its headings (the textual part does, the others do not).
    pub fn collect(&mut self, nodes: &Value, numbered: bool) {
        self.walk(nodes, numbered, 0);
    }

    /// One step of the search: notes the ids in `value` and goes into its
    /// children, up to the nesting guard.
    fn walk(&mut self, value: &Value, numbered: bool, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        match value {
            Value::Array(items) => items.iter().for_each(|v| self.walk(v, numbered, depth + 1)),
            // A node is `{"t": kind, "c": fields}`; any other object is a
            // node's fields (or a list item), whose values may hold nodes.
            Value::Object(object) if !object.contains_key("t") => {
                object
                    .values()
                    .for_each(|v| self.walk(v, numbered, depth + 1));
            }
            Value::Object(object) => {
                let fields = object.get("c");
                let kind = object.get("t").and_then(Value::as_str).unwrap_or("");
                // What the writer leaves out gives no label either: a
                // reference to it would name a label Typst never sees.
                if left_out(kind, fields) {
                    return;
                }
                let id = fields
                    .and_then(|c| c.get("id"))
                    .and_then(Value::as_str)
                    .and_then(markup::label);
                if let Some(label) = id {
                    // Headings count only where the part numbers them; the
                    // rest is numbered everywhere (but figures and tables
                    // only with a caption, which makes them figures).
                    let has_number = match kind {
                        "Heading" => numbered,
                        "MathBlock" => true,
                        "Figure" | "Table" | "CodeBlock" => fields
                            .and_then(|c| c.get("caption"))
                            .is_some_and(|c| !c.is_null()),
                        _ => false,
                    };
                    if self.given.insert(label.clone()) && has_number {
                        self.numbered.insert(label);
                    }
                }
                if let Some(fields) = fields {
                    self.walk(fields, numbered, depth + 1);
                }
            }
            _ => {}
        }
    }
}

/// Every group of citation keys in `nodes` (one `.cite` call is one
/// group), in order, so the app can format each mark once.
pub fn cite_groups(nodes: &Value, out: &mut Vec<Vec<String>>) {
    walk_cites(nodes, out, 0);
}

/// One step of [`cite_groups`]: a `Cite` node adds its keys once; any
/// other node is searched, up to the nesting guard.
fn walk_cites(value: &Value, out: &mut Vec<Vec<String>>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    match value {
        Value::Array(items) => items.iter().for_each(|v| walk_cites(v, out, depth + 1)),
        Value::Object(object) => {
            if object.get("t").and_then(Value::as_str) == Some("Cite") {
                if let Some(keys) = object.get("c").and_then(keys_of)
                    && !out.contains(&keys)
                {
                    out.push(keys);
                }
            } else {
                // A node's fields, or an object of fields: look in every value.
                object.values().for_each(|v| walk_cites(v, out, depth + 1));
            }
        }
        _ => {}
    }
}

/// The keys of a `Cite` node's fields: a list of strings.
pub(crate) fn keys_of(value: &Value) -> Option<Vec<String>> {
    let keys: Vec<String> = value
        .as_array()?
        .iter()
        .filter_map(|k| k.as_str().map(str::to_owned))
        .collect();
    (!keys.is_empty()).then_some(keys)
}

/// What a part needs to know to be written.
pub struct Context<'a> {
    pub labels: &'a Labels,
    /// Formatted marks by citation group; a group missing here is written
    /// as its keys in brackets, so the gap shows.
    pub marks: &'a HashMap<Vec<String>, Vec<Styled>>,
    /// The level the part's own title has: headings inside its text go
    /// below it.
    pub base_level: u64,
    /// Whether headings are numbered here (the textual part).
    pub numbered: bool,
}

/// What writing parts found that the person may want to know.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    /// Images left out (this version does not carry images into the PDF).
    pub images_left_out: usize,
    /// Figures and tables with a caption, which go into the lists of
    /// illustrations and tables.
    pub figures: usize,
    pub tables: usize,
    /// Equations written as their LaTeX text (the DOCX does not draw them
    /// yet; the PDF always does, so it never counts any).
    pub equations_as_text: usize,
    /// Labels already placed, so a repeated id is placed once.
    pub(crate) placed: HashSet<String>,
}

/// Writes nodes as Typst markup.
pub struct Writer<'a, 'n> {
    context: &'a Context<'a>,
    notes: &'n mut Notes,
    /// How many containers (a quote, a list item, a figure, a block) the
    /// node being written is inside. Typst refuses a page break there, so
    /// a page break is dropped and a heading is kept off level 1, whose
    /// look starts a new page.
    contained: usize,
}

impl<'a, 'n> Writer<'a, 'n> {
    /// A writer for one part of the thesis, outside any container.
    pub fn new(context: &'a Context<'a>, notes: &'n mut Notes) -> Self {
        Writer {
            context,
            notes,
            contained: 0,
        }
    }

    /// A list of block or inline nodes as markup: runs of inline nodes form
    /// a paragraph, block nodes stand apart with a blank line around them.
    pub fn blocks(&mut self, nodes: &Value, depth: usize) -> String {
        match nodes.as_array() {
            Some(items) => self.blocks_of(items, depth),
            None => String::new(),
        }
    }

    /// The same as [`Writer::blocks`] for a slice of nodes, so a part can
    /// be written without its leading title.
    pub fn blocks_of(&mut self, items: &[Value], depth: usize) -> String {
        if depth > MAX_DEPTH {
            return String::new();
        }
        let mut out = String::new();
        let mut paragraph = String::new();
        for node in items {
            if is_inline(node) {
                paragraph.push_str(&self.inline(node, depth + 1));
                continue;
            }
            flush(&mut out, &mut paragraph);
            let block = self.block(node, depth + 1);
            if !block.trim().is_empty() {
                out.push_str(&block);
                out.push_str("\n\n");
            }
        }
        flush(&mut out, &mut paragraph);
        out
    }

    /// [`Writer::blocks`] for the body of a container (see `contained`).
    fn contained_blocks(&mut self, nodes: &Value, depth: usize) -> String {
        self.contained += 1;
        let body = self.blocks(nodes, depth);
        self.contained -= 1;
        body
    }

    /// Inline nodes as one stretch of markup.
    fn inlines(&mut self, nodes: Option<&Value>, depth: usize) -> String {
        inline_items(nodes, depth)
            .iter()
            .map(|n| self.inline(n, depth + 1))
            .collect()
    }

    /// The label to place after an element with this id: only the first
    /// time the id is seen, and only if the label pass knew it.
    fn place_label(&mut self, fields: &Value) -> String {
        let Some(label) = fields
            .get("id")
            .and_then(Value::as_str)
            .and_then(markup::label)
        else {
            return String::new();
        };
        if !self.context.labels.given.contains(&label) || !self.notes.placed.insert(label.clone()) {
            return String::new();
        }
        format!(" <{label}>")
    }

    /// One block node.
    fn block(&mut self, node: &Value, depth: usize) -> String {
        let (kind, c) = kind_and_content(node);
        match kind {
            "Heading" => {
                let level = c.get("level").and_then(Value::as_u64).unwrap_or(1).max(1);
                let level = (self.context.base_level + level).min(MAX_LEVEL);
                // Outside the textual part a level-1 heading would look like
                // a new part (new page, centred), so headings there start one
                // level down; inside a container too, where Typst refuses
                // the new page.
                let level = if self.context.numbered && self.contained == 0 {
                    level
                } else {
                    level.max(2)
                };
                let body = self.inlines(c.get("content"), depth);
                let label = self.place_label(c);
                let numbering = if self.context.numbered {
                    ""
                } else {
                    ", numbering: none, outlined: false"
                };
                format!("#heading(level: {level}{numbering})[{body}]{label}")
            }
            "Para" => self.inlines(c.get("content"), depth),
            "CodeBlock" => {
                let text = c.get("text").and_then(Value::as_str).unwrap_or("");
                let lang = code_lang(c)
                    .map(|l| format!(", lang: {}", math::string(&l)))
                    .unwrap_or_default();
                let raw = format!("#raw({}, block: true{lang})", math::string(text));
                self.figure(c, raw.trim_start_matches('#'), "raw", "Código", depth)
            }
            "MathBlock" => {
                let tex = c.get("tex").and_then(Value::as_str).unwrap_or("");
                let label = self.place_label(c);
                format!("$ {} ${label}", math::to_typst(tex))
            }
            "Figure" => {
                let body = self.contained_blocks(c.get("content").unwrap_or(&NULL), depth);
                let body = format!("[{body}]");
                self.figure(c, &body, "image", "Figura", depth)
            }
            "Table" => {
                let table = self.table(c, depth);
                self.figure(c, &table, "table", "Tabela", depth)
            }
            "List" => self.list(c, depth),
            "Quote" => {
                let body = self.contained_blocks(c.get("children").unwrap_or(&NULL), depth);
                format!("#citacao-longa[{body}]")
            }
            "Rule" => "#line(length: 100%, stroke: 0.5pt)".into(),
            "PageBreak" if self.contained == 0 => "#pagebreak(weak: true)".into(),
            "Element" => self.element(c, depth, false),
            "Fragment" => self.blocks(c, depth),
            // The table of contents and the reference list are the
            // template's; page margins are its too.
            _ => String::new(),
        }
    }

    /// `body` (code that makes the content, without `#`) as a numbered
    /// figure of `kind` when the node has a caption; as it is otherwise.
    fn figure(
        &mut self,
        c: &Value,
        body: &str,
        kind: &str,
        supplement: &str,
        depth: usize,
    ) -> String {
        let Some(caption) = caption(c) else {
            return format!("#{body}");
        };
        let caption = self.inlines(Some(caption), depth);
        match kind {
            "image" => self.notes.figures += 1,
            "table" => self.notes.tables += 1,
            _ => {}
        }
        let label = self.place_label(c);
        let kind = if kind == "raw" {
            "raw".to_owned()
        } else {
            kind.to_owned()
        };
        format!(
            "#figure({body}, kind: {kind}, supplement: [{supplement}], caption: [{caption}]){label}"
        )
    }

    /// A table: its header row, its rows, each column aligned as the note
    /// says, with only horizontal rules (the way ABNT tables are drawn).
    fn table(&mut self, c: &Value, depth: usize) -> String {
        let TableShape {
            head,
            rows,
            columns,
            aligns,
        } = TableShape::of(c);
        let aligns: Vec<&str> = aligns.iter().map(|a| a.name()).collect();
        let mut out = format!(
            "table(columns: {columns}, align: ({},), stroke: none, table.hline(),",
            aligns.join(", ")
        );
        let mut row = |cells: &[Value], out: &mut String| {
            for i in 0..columns {
                let cell = cells
                    .get(i)
                    .map(|cell| self.inlines(Some(cell), depth))
                    .unwrap_or_default();
                let _ = write!(out, "[{cell}],");
            }
        };
        if !head.is_empty() {
            out.push_str("table.header(");
            row(head, &mut out);
            out.push_str("), table.hline(),");
        }
        for cells in rows {
            row(cells, &mut out);
        }
        out.push_str("table.hline())");
        out
    }

    /// A list: numbered from its start or bulleted, items as blocks.
    fn list(&mut self, c: &Value, depth: usize) -> String {
        let ordered = c.get("ordered").and_then(Value::as_bool).unwrap_or(false);
        let start = c.get("start").and_then(Value::as_u64).unwrap_or(1);
        let empty = Vec::new();
        let items: Vec<String> = c
            .get("items")
            .and_then(Value::as_array)
            .unwrap_or(&empty)
            .iter()
            .map(|item| {
                let body =
                    self.contained_blocks(item.get("children").unwrap_or(&Value::Null), depth);
                format!("[{}{}]", check_mark(item), body.trim())
            })
            .collect();
        if ordered {
            format!("#enum(start: {start}, {})", items.join(", "))
        } else {
            format!("#list({})", items.join(", "))
        }
    }

    /// A generic element of the engine: a few tags have a Typst look; the
    /// rest show their children. Error boxes are left out (the editor
    /// shows the error where it is).
    fn element(&mut self, c: &Value, depth: usize, inline: bool) -> String {
        if left_out("Element", Some(c)) {
            return String::new();
        }
        let children = c.get("children").unwrap_or(&Value::Null);
        let body = if inline || children.as_array().is_some_and(|a| a.iter().all(is_inline)) {
            self.inlines(Some(children), depth)
        } else {
            self.contained_blocks(children, depth)
        };
        match Tag::of(c) {
            Tag::Sup => format!("#super[{body}]"),
            Tag::Sub => format!("#sub[{body}]"),
            Tag::Mark => format!("#highlight[{body}]"),
            Tag::Underline => format!("#underline[{body}]"),
            Tag::Strike => format!("#strike[{body}]"),
            Tag::Bold => format!("#strong[{body}]"),
            Tag::Italic => format!("#emph[{body}]"),
            Tag::Plain if inline => body,
            Tag::Plain => format!("#block[{body}]"),
        }
    }

    /// One inline node.
    fn inline(&mut self, node: &Value, depth: usize) -> String {
        let kind = node.get("t").and_then(Value::as_str).unwrap_or("");
        let c = node.get("c");
        match kind {
            "Text" => c
                .and_then(Value::as_str)
                .map(markup::text)
                .unwrap_or_default(),
            "Emph" => format!("#emph[{}]", self.inlines(c, depth)),
            "Strong" => format!("#strong[{}]", self.inlines(c, depth)),
            "Strike" => format!("#strike[{}]", self.inlines(c, depth)),
            "Code" => format!(
                "#raw({})",
                math::string(c.and_then(Value::as_str).unwrap_or(""))
            ),
            "MathInline" => format!(
                "${}$",
                math::to_typst(c.and_then(Value::as_str).unwrap_or(""))
            ),
            "Link" => {
                let content = self.inlines(c.and_then(|c| c.get("content")), depth);
                match link_href(c) {
                    Some(href) => format!("#link({})[{content}]", math::string(href)),
                    None => content,
                }
            }
            "Image" => {
                self.notes.images_left_out += 1;
                format!("#imagem-ausente({})", math::string(image_alt(c)))
            }
            "LineBreak" => "#linebreak()".into(),
            "SoftBreak" => " ".into(),
            "Ref" => {
                let label = c.and_then(Value::as_str).and_then(markup::label);
                match label {
                    Some(label) if self.context.labels.numbered.contains(&label) => {
                        format!("#ref(<{label}>)")
                    }
                    _ => "??".into(),
                }
            }
            "Cite" => {
                let keys = c.and_then(keys_of).unwrap_or_default();
                match self.context.marks.get(&keys) {
                    Some(runs) => styled(runs),
                    None => format!("\\[{}\\]", markup::text(&keys.join("; "))),
                }
            }
            "CurrentPage" => "#context counter(page).display()".into(),
            // The number of the last page, as the counter ends.
            "TotalPages" => "#context counter(page).final().first()".into(),
            "Element" => self.element(c.unwrap_or(&Value::Null), depth, true),
            "Fragment" => self.inlines(c, depth),
            _ => String::new(),
        }
    }
}

/// The text a reader sees in inline nodes, without any styling: for a
/// title that goes into a fixed heading ("APÊNDICE A – ...").
pub fn plain(nodes: &Value) -> String {
    /// Adds the text of `node` and its children to `out`.
    fn walk(node: &Value, depth: usize, out: &mut String) {
        if depth > MAX_DEPTH {
            return;
        }
        match node {
            Value::Array(items) => items.iter().for_each(|n| walk(n, depth + 1, out)),
            Value::Object(map) => {
                let c = map.get("c").unwrap_or(&Value::Null);
                match map.get("t").and_then(Value::as_str).unwrap_or("") {
                    "Text" | "Code" | "MathInline" => out.push_str(c.as_str().unwrap_or("")),
                    "LineBreak" | "SoftBreak" => out.push(' '),
                    "Link" => walk(c.get("content").unwrap_or(&Value::Null), depth + 1, out),
                    "Element" => walk(c.get("children").unwrap_or(&Value::Null), depth + 1, out),
                    "Emph" | "Strong" | "Strike" | "Fragment" => walk(c, depth + 1, out),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    let mut out = String::new();
    walk(nodes, 0, &mut out);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A section's text split into its leading level-1 heading (the "# Title"
/// the app writes at the top of a section note), as the heading's fields,
/// and the nodes after it. No heading when the text does not start with one.
pub fn split_title(nodes: &Value) -> (Option<&Value>, &[Value]) {
    let items = nodes.as_array().map(Vec::as_slice).unwrap_or(&[]);
    match items.split_first() {
        Some((first, rest))
            if first.get("t").and_then(Value::as_str) == Some("Heading")
                && first
                    .get("c")
                    .and_then(|c| c.get("level"))
                    .and_then(Value::as_u64)
                    == Some(1) =>
        {
            (first.get("c"), rest)
        }
        _ => (None, items),
    }
}

/// A code block's language, kept to the characters a language name has
/// (letters, digits, `+` and `-`, at most 24); `None` when there is none.
pub(crate) fn code_lang(c: &Value) -> Option<String> {
    c.get("lang")
        .and_then(Value::as_str)
        .map(|l| {
            l.chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '+' || *c == '-')
                .take(24)
                .collect::<String>()
        })
        .filter(|l| !l.is_empty())
}

/// A figure's, table's or code block's caption, when it has one (a node
/// with a caption is numbered and listed).
pub(crate) fn caption(c: &Value) -> Option<&Value> {
    c.get("caption").filter(|v| !v.is_null())
}

/// The box in front of a list item's text: ticked, empty, or none for an
/// item that is not a task.
pub(crate) fn check_mark(item: &Value) -> &'static str {
    match item.get("checked").and_then(Value::as_bool) {
        Some(true) => "☑ ",
        Some(false) => "☐ ",
        None => "",
    }
}

/// How a column of a table is aligned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
}

impl Align {
    /// The name Typst and Word both use for it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
        }
    }
}

/// A table node read once: its header cells, its rows, how many columns
/// (the widest row, at least 1, with no upper cap so no cell is lost; the
/// engine already gives every row the header's width, so this pads no
/// more than the note holds) and how each is aligned.
pub(crate) struct TableShape<'a> {
    pub head: &'a [Value],
    pub rows: Vec<&'a [Value]>,
    pub columns: usize,
    pub aligns: Vec<Align>,
}

impl<'a> TableShape<'a> {
    /// The shape of the table node with fields `c`.
    pub(crate) fn of(c: &'a Value) -> Self {
        let head = c
            .get("head")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let rows: Vec<&[Value]> = c
            .get("rows")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(Value::as_array)
            .map(Vec::as_slice)
            .collect();
        let columns = rows
            .iter()
            .map(|r| r.len())
            .chain([head.len()])
            .max()
            .unwrap_or(0)
            .max(1);
        let aligns = (0..columns)
            .map(|i| {
                match c
                    .get("aligns")
                    .and_then(|a| a.get(i))
                    .and_then(Value::as_str)
                {
                    Some("Center") => Align::Center,
                    Some("Right") => Align::Right,
                    _ => Align::Left,
                }
            })
            .collect();
        TableShape {
            head,
            rows,
            columns,
            aligns,
        }
    }
}

/// The look an engine element's tag gives its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tag {
    Sup,
    Sub,
    Mark,
    Underline,
    Strike,
    Bold,
    Italic,
    /// Any other tag: the content as it is.
    Plain,
}

impl Tag {
    /// The look of the element with fields `c`.
    pub(crate) fn of(c: &Value) -> Tag {
        match c.get("tag").and_then(Value::as_str).unwrap_or("") {
            "sup" => Tag::Sup,
            "sub" => Tag::Sub,
            "mark" => Tag::Mark,
            "u" | "ins" => Tag::Underline,
            "s" | "del" => Tag::Strike,
            "b" | "strong" => Tag::Bold,
            "i" | "em" => Tag::Italic,
            _ => Tag::Plain,
        }
    }
}

/// Ends the paragraph being gathered, if any.
fn flush(out: &mut String, paragraph: &mut String) {
    if !paragraph.trim().is_empty() {
        out.push_str(paragraph.trim());
        out.push_str("\n\n");
    }
    paragraph.clear();
}

/// Whether the writer leaves a node out with all it holds: the table of
/// contents, the reference list and page margins (the template's own), and
/// an engine error. The label pass skips the same nodes.
pub(crate) fn left_out(kind: &str, fields: Option<&Value>) -> bool {
    match kind {
        "Toc" | "Bibliography" | "PageMargin" => true,
        "Element" => fields
            .and_then(|c| c.get("class"))
            .and_then(Value::as_str)
            .is_some_and(|class| class.split_whitespace().any(|k| k == "qd-error")),
        _ => false,
    }
}

/// The value an absent field stands for, so a missing `c` or `content`
/// reads as nothing instead of needing a check at every step.
pub(crate) static NULL: Value = Value::Null;

/// A node's kind (`t`) and its content (`c`); either may be missing.
pub(crate) fn kind_and_content(node: &Value) -> (&str, &Value) {
    let kind = node.get("t").and_then(Value::as_str).unwrap_or("");
    (kind, node.get("c").unwrap_or(&NULL))
}

/// The inline nodes under `nodes`, or none when `nodes` is not a list or
/// the nesting guard is reached.
pub(crate) fn inline_items(nodes: Option<&Value>, depth: usize) -> &[Value] {
    match nodes.and_then(Value::as_array) {
        Some(items) if depth <= MAX_DEPTH => items,
        _ => &[],
    }
}

/// A link's address, only when it is safe to keep (see
/// [`markup::safe_href`]).
pub(crate) fn link_href(c: Option<&Value>) -> Option<&str> {
    c.and_then(|c| c.get("href"))
        .and_then(Value::as_str)
        .and_then(markup::safe_href)
}

/// An image's alternative text, or "" when it has none.
pub(crate) fn image_alt(c: Option<&Value>) -> &str {
    c.and_then(|c| c.get("alt"))
        .and_then(Value::as_str)
        .unwrap_or("")
}

/// Whether a node is inline (phrasing) content, as the engine defines it.
pub(crate) fn is_inline(node: &Value) -> bool {
    matches!(
        node.get("t").and_then(Value::as_str),
        Some(
            "Text"
                | "Emph"
                | "Strong"
                | "Strike"
                | "Code"
                | "MathInline"
                | "Link"
                | "Image"
                | "LineBreak"
                | "SoftBreak"
                | "Ref"
                | "Cite"
                | "CurrentPage"
                | "TotalPages"
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn write(nodes: &Value, numbered: bool) -> (String, Notes) {
        let mut labels = Labels::default();
        labels.collect(nodes, numbered);
        let marks = HashMap::from([(
            vec!["silva2020".to_owned()],
            vec![Styled {
                text: "(SILVA, 2020)".into(),
                ..Styled::default()
            }],
        )]);
        let context = Context {
            labels: &labels,
            marks: &marks,
            base_level: 1,
            numbered,
        };
        let mut notes = Notes::default();
        let out = Writer::new(&context, &mut notes).blocks(nodes, 0);
        (out, notes)
    }

    #[test]
    fn headings_go_below_the_part_and_carry_their_label() {
        let nodes = json!([
            {"t": "Heading", "c": {"level": 1, "content": [{"t": "Text", "c": "Método"}], "id": "metodo"}},
            {"t": "Para", "c": {"content": [{"t": "Text", "c": "Ver "}, {"t": "Ref", "c": "metodo"}, {"t": "Text", "c": "."}]}}
        ]);
        let (out, _) = write(&nodes, true);
        assert!(
            out.contains("#heading(level: 2)[Método] <qn-metodo>"),
            "{out}"
        );
        assert!(out.contains("Ver #ref(<qn-metodo>)\\."), "{out}");
        // Unnumbered parts cannot be referred to by number.
        let (out, _) = write(&nodes, false);
        assert!(out.contains("numbering: none"), "{out}");
        assert!(out.contains("Ver ??"), "{out}");
    }

    #[test]
    fn a_table_of_any_width_keeps_every_column() {
        let cells = |tag: &str| {
            (0..70)
                .map(|i| json!([{"t": "Text", "c": format!("{tag}{i}")}]))
                .collect::<Vec<_>>()
        };
        let nodes =
            json!([{"t": "Table", "c": {"aligns": [], "head": cells("h"), "rows": [cells("w")]}}]);
        let (out, _) = write(&nodes, true);
        assert!(out.contains("table(columns: 70,"), "{out}");
        assert!(out.contains("[h69],") && out.contains("[w69],"), "{out}");
    }

    #[test]
    fn a_heading_the_writer_leaves_out_gives_no_label_to_refer_to() {
        let nodes = json!([
            {"t": "PageMargin", "c": {"position": "top", "content": [
                {"t": "Heading", "c": {"level": 1, "content": [{"t": "Text", "c": "Topo"}], "id": "topo"}}
            ]}},
            {"t": "Para", "c": {"content": [{"t": "Text", "c": "Ver "}, {"t": "Ref", "c": "topo"}]}}
        ]);
        let (out, _) = write(&nodes, true);
        assert!(!out.contains("<qn-topo>"), "{out}");
        assert!(out.contains("Ver ??"), "{out}");
    }

    #[test]
    fn citations_use_the_formatted_mark_or_show_the_gap() {
        let nodes = json!([{"t": "Para", "c": {"content": [
            {"t": "Cite", "c": ["silva2020"]}, {"t": "Text", "c": " e "}, {"t": "Cite", "c": ["outro"]}
        ]}}]);
        let (out, _) = write(&nodes, true);
        assert!(out.contains("(SILVA, 2020) e \\[outro\\]"), "{out}");
        let mut groups = Vec::new();
        cite_groups(&nodes, &mut groups);
        assert_eq!(
            groups,
            vec![vec!["silva2020".to_owned()], vec!["outro".to_owned()]]
        );
    }

    #[test]
    fn the_leading_title_splits_off_and_reads_as_plain_text() {
        let nodes = json!([
            {"t": "Heading", "c": {"level": 1, "content": [
                {"t": "Text", "c": "Anexo "}, {"t": "Strong", "c": [{"t": "Text", "c": "um"}]},
                {"t": "SoftBreak"}, {"t": "Code", "c": "x"}
            ]}},
            {"t": "Para", "c": {"content": [{"t": "Text", "c": "corpo"}]}}
        ]);
        let (title, rest) = split_title(&nodes);
        assert_eq!(
            plain(title.and_then(|t| t.get("content")).unwrap_or(&Value::Null)),
            "Anexo um x"
        );
        assert_eq!(rest.len(), 1);
        // A text that does not start with a level-1 heading keeps all of it.
        let deeper = json!([{"t": "Heading", "c": {"level": 2, "content": []}}]);
        let (title, rest) = split_title(&deeper);
        assert!(title.is_none());
        assert_eq!(rest.len(), 1);
        assert!(split_title(&json!("nada")).1.is_empty());
    }

    #[test]
    fn a_repeated_id_is_placed_once_and_unknown_nodes_are_skipped() {
        let nodes = json!([
            {"t": "MathBlock", "c": {"tex": "a", "id": "eq"}},
            {"t": "MathBlock", "c": {"tex": "b", "id": "eq"}},
            {"t": "Mystery", "c": {"x": 1}},
            "not a node",
            {"t": "Table", "c": {"aligns": ["Right"], "head": [[{"t": "Text", "c": "n"}]],
              "rows": [[[{"t": "Text", "c": "1"}]]], "caption": [{"t": "Text", "c": "Dados"}], "id": "t"}}
        ]);
        let (out, notes) = write(&nodes, true);
        assert_eq!(out.matches("<qn-eq>").count(), 1, "{out}");
        assert!(out.contains("supplement: [Tabela]"), "{out}");
        assert_eq!(notes.tables, 1);
    }
}
