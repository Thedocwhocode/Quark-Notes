//! The thesis as a Word document (phase 17, deliverable 3): the same parts,
//! in the same ABNT order as the PDF (see [`crate::abnt`]), written as the
//! XML files of a `.docx` and zipped by hand ([`qn_ooxml`]), with no
//! library and nothing to run.
//!
//! The PDF is typeset by the app; a `.docx` is typeset by Word or
//! LibreOffice when it is opened. So the file carries the rules as styles
//! (A4, margins, 12 pt, 1.5 spacing, indents, heading looks, captions on
//! top) and section breaks (cover and title page centred on the page,
//! dedication at the foot, page numbers from the textual part on), and
//! lets the program draw the pages. Numbers the program cannot work out
//! by itself are written here: heading numbers, "Figura 1", references to
//! a section or a table. The summary and the lists of illustrations and
//! tables are fields the program updates when the file opens (with the
//! page numbers); until then they show the entries without pages.
//!
//! Like sending a manuscript to a printer with a style sheet instead of
//! the plates: the printer sets the pages, the style sheet says how.
//!
//! This version writes equations as their LaTeX text, centred and
//! numbered, and counts them (`Notes::equations_as_text`), so the person
//! knows which to redo in the editor; images are left out and counted, as
//! in the PDF.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::ops::Range;

use qn_ooxml::escape;
use serde_json::Value;

use crate::abnt::{Details, Piece, Prepared, Role, Section, Shape, families, pieces, prepare};
use crate::markup;
use crate::tree::{
    self, Align, Labels, MAX_DEPTH, MAX_LEVEL, Notes, Styled, TableShape, Tag, caption, check_mark,
    keys_of,
};

/// The width of the text on an A4 page with the margins of the rules
/// (21 cm less 3 cm and 2 cm), in twentieths of a point.
const TEXT_WIDTH: u32 = 9071;
/// The most columns a Word table may have.
const WORD_COLUMNS: usize = 63;

/// The styles of the five heading levels, which the summary lists.
const HEADINGS: [&str; 5] = ["Heading1", "Heading2", "Heading3", "Heading4", "Heading5"];

/// The same five looks with no outline level, for the headings of the
/// pre-textual parts, which stay out of the summary.
const PLAIN_HEADINGS: [&str; 5] = ["Titulo1", "Titulo2", "Titulo3", "Titulo4", "Titulo5"];

/// The letters of each heading level, as the rules set them.
const HEADING_LOOKS: [&str; 5] = ["<w:b/><w:caps/>", "<w:caps/>", "<w:b/>", "", "<w:i/>"];

/// The bookmark at the very end of the text: the total of pages is the
/// page it falls on.
const END_MARK: &str = "_qnFim";
/// Half of it: where the nature block and the dedication start.
const HALF: u32 = 4536;
/// The marks around a reference's number until every number is known: a
/// reference can point to a figure further on. Both are in the private
/// use area and are taken out of every text before it is written, so no
/// text can fake one.
const OPEN: char = '\u{E000}';
const CLOSE: char = '\u{E001}';

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

/// The finished file and what writing it found.
#[derive(Debug)]
pub struct BuiltDocx {
    pub bytes: Vec<u8>,
    pub notes: Notes,
}

/// The look of a run of text, inherited from the nodes around it.
#[derive(Clone, Copy, Debug, Default)]
struct Look {
    bold: bool,
    italic: bool,
    small_caps: bool,
    strike: bool,
    underline: bool,
    highlight: bool,
    sup: bool,
    sub: bool,
    code: bool,
}

impl Look {
    /// The run properties, in the order the format asks for.
    fn rpr(self) -> String {
        let mut out = String::new();
        for (on, tag) in [
            (
                self.code,
                r#"<w:rFonts w:ascii="Courier New" w:hAnsi="Courier New" w:cs="Courier New"/>"#,
            ),
            (self.bold, "<w:b/>"),
            (self.italic, "<w:i/>"),
            (self.small_caps, "<w:smallCaps/>"),
            (self.strike, "<w:strike/>"),
            (self.highlight, r#"<w:highlight w:val="yellow"/>"#),
            (self.underline, r#"<w:u w:val="single"/>"#),
            (self.sup, r#"<w:vertAlign w:val="superscript"/>"#),
            (self.sub && !self.sup, r#"<w:vertAlign w:val="subscript"/>"#),
        ] {
            if on {
                out.push_str(tag);
            }
        }
        if out.is_empty() {
            out
        } else {
            format!("<w:rPr>{out}</w:rPr>")
        }
    }

    /// This look with a styled run's own on top (a citation mark's italic).
    fn with(mut self, run: &Styled) -> Look {
        self.bold |= run.bold;
        self.italic |= run.italic;
        self.small_caps |= run.small_caps;
        self.underline |= run.underline;
        self.sup |= run.sup;
        self.sub |= run.sub;
        self
    }

    /// This look changed by an element's tag.
    fn tagged(mut self, tag: Tag) -> Look {
        match tag {
            Tag::Sup => self.sup = true,
            Tag::Sub => self.sub = true,
            Tag::Mark => self.highlight = true,
            Tag::Underline => self.underline = true,
            Tag::Strike => self.strike = true,
            Tag::Bold => self.bold = true,
            Tag::Italic => self.italic = true,
            Tag::Plain => {}
        }
        self
    }
}

/// `text` as one run with `look`: tabs and line breaks kept as Word's own
/// marks, carriage returns and the reference marks taken out (see
/// [`OPEN`]).
fn run(text: &str, look: Look) -> String {
    let text: String = text
        .chars()
        .filter(|c| !matches!(*c, OPEN | CLOSE | '\r'))
        .collect();
    if text.is_empty() {
        return String::new();
    }
    let mut out = format!("<w:r>{}", look.rpr());
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push_str("<w:br/>");
        }
        for (j, piece) in line.split('\t').enumerate() {
            if j > 0 {
                out.push_str("<w:tab/>");
            }
            if !piece.is_empty() {
                let _ = write!(out, r#"<w:t xml:space="preserve">{}</w:t>"#, escape(piece));
            }
        }
    }
    out.push_str("</w:r>");
    out
}

/// A field (a page number, a numbered caption, the summary) as the runs
/// that hold its code and the result shown until the program updates it.
fn field(code: &str, shown: &str, look: Look) -> String {
    format!(
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>{}<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
        escape(code),
        run(shown, look)
    )
}

/// One paragraph, its properties written in the order the format asks.
#[derive(Clone, Debug, Default)]
struct Para {
    /// The paragraph style; empty for the normal text.
    style: &'static str,
    keep_next: bool,
    /// A list number: the level and the list.
    num: Option<(usize, usize)>,
    /// A line under the paragraph (a horizontal rule).
    rule: bool,
    /// Left indent, for an item's paragraphs after the first.
    indent: Option<u32>,
    /// Alignment, when not the style's.
    align: Option<&'static str>,
    /// The outline level (0 is a part title in the summary; 9 keeps a
    /// heading out of it).
    outline: Option<u8>,
    runs: String,
    /// The section's properties, in its last paragraph.
    sect: Option<String>,
    /// Starts on a new page (a page break met just before it). With no
    /// runs, the paragraph is the break itself: one that found no
    /// paragraph after it to start (see [`move_page_breaks`]).
    page_before: bool,
}

impl Para {
    /// A paragraph of `style` holding `runs`.
    fn new(style: &'static str, runs: String) -> Para {
        Para {
            style,
            runs,
            ..Para::default()
        }
    }

    /// The paragraph's XML.
    fn xml(&self) -> String {
        let mut ppr = String::new();
        if !self.style.is_empty() {
            let _ = write!(ppr, r#"<w:pStyle w:val="{}"/>"#, self.style);
        }
        if self.keep_next {
            ppr.push_str("<w:keepNext/>");
        }
        if self.page_before && !self.runs.is_empty() {
            ppr.push_str("<w:pageBreakBefore/>");
        }
        if let Some((level, list)) = self.num {
            let _ = write!(
                ppr,
                r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{list}"/></w:numPr>"#
            );
        }
        if self.rule {
            ppr.push_str(r#"<w:pBdr><w:bottom w:val="single" w:sz="4" w:space="1" w:color="000000"/></w:pBdr>"#);
        }
        if let Some(left) = self.indent {
            let _ = write!(ppr, r#"<w:ind w:left="{left}" w:firstLine="0"/>"#);
        }
        if let Some(align) = self.align {
            let _ = write!(ppr, r#"<w:jc w:val="{align}"/>"#);
        }
        if let Some(level) = self.outline {
            let _ = write!(ppr, r#"<w:outlineLvl w:val="{level}"/>"#);
        }
        if let Some(sect) = &self.sect {
            ppr.push_str(sect);
        }
        if self.page_before && self.runs.is_empty() {
            format!(r#"<w:p><w:pPr>{ppr}</w:pPr><w:r><w:br w:type="page"/></w:r></w:p>"#)
        } else if ppr.is_empty() {
            format!("<w:p>{}</w:p>", self.runs)
        } else {
            format!("<w:p><w:pPr>{ppr}</w:pPr>{}</w:p>", self.runs)
        }
    }
}

/// A block of the body: a paragraph, or a table already written.
#[derive(Clone, Debug)]
enum Block {
    P(Para),
    Table(String),
}

impl Block {
    /// The block's XML.
    fn xml(&self) -> String {
        match self {
            Block::P(p) => p.xml(),
            Block::Table(t) => t.clone(),
        }
    }
}

/// A line of the summary or of a list of illustrations: its level, the
/// text shown and the bookmark it links to.
#[derive(Clone, Debug)]
struct Entry {
    level: u64,
    text: String,
    mark: String,
}

/// Writes nodes as Word paragraphs and tables, keeping every number.
struct Writer<'a> {
    labels: &'a Labels,
    marks: &'a HashMap<Vec<String>, Vec<Styled>>,
    notes: Notes,
    /// The level the part's own title has, and whether headings are
    /// numbered (see `tree::Context`).
    base_level: u64,
    numbered: bool,
    /// How many containers the node is inside (see `tree::Writer`).
    contained: usize,
    /// The paragraph style the text takes here (a long quote's, the
    /// dedication's); empty for the normal one.
    style: &'static str,
    /// How deep in lists: the level of a list met now.
    list_level: usize,
    /// Whether the paragraph being gathered shows anything.
    ink: bool,
    /// Heading numbers by level, and the counters of captions and
    /// equations.
    headings: [u32; 5],
    figures: u32,
    tables: u32,
    codes: u32,
    equations: u32,
    /// A label's bookmark, and the text a reference to it shows.
    bookmarks: HashMap<String, String>,
    numbers: HashMap<String, String>,
    next_mark: u32,
    /// The labels of the references written, in order: the n-th is the
    /// one between `OPEN` n `CLOSE`.
    refs: Vec<String>,
    /// The web addresses linked to, in order: the n-th is `rL{n}`.
    links: Vec<String>,
    /// Ordered lists: the level and start of each, the n-th being list
    /// n + 2 (list 1 is the bullets).
    ordered: Vec<(usize, u64)>,
    /// The summary lines found in the section being written, and the
    /// lists of illustrations and tables.
    summary: Vec<Entry>,
    figure_list: Vec<Entry>,
    table_list: Vec<Entry>,
}

impl<'a> Writer<'a> {
    /// A writer for the whole thesis.
    fn new(labels: &'a Labels, marks: &'a HashMap<Vec<String>, Vec<Styled>>) -> Self {
        Writer {
            labels,
            marks,
            notes: Notes::default(),
            base_level: 0,
            numbered: false,
            contained: 0,
            style: "",
            list_level: 0,
            ink: false,
            headings: [0; 5],
            figures: 0,
            tables: 0,
            codes: 0,
            equations: 0,
            bookmarks: HashMap::new(),
            numbers: HashMap::new(),
            next_mark: 0,
            refs: Vec::new(),
            links: Vec::new(),
            ordered: Vec::new(),
            summary: Vec::new(),
            figure_list: Vec::new(),
            table_list: Vec::new(),
        }
    }

    /// The bookmark name of `label` (the same for every reference to it),
    /// or a new one when there is no label. Names start with `_`, which
    /// Word keeps out of its list of bookmarks.
    fn mark_name(&mut self, label: Option<&str>) -> String {
        if let Some(name) = label.and_then(|l| self.bookmarks.get(l)) {
            return name.clone();
        }
        self.next_mark += 1;
        let name = format!("_qn{}", self.next_mark);
        if let Some(label) = label {
            self.bookmarks.insert(label.to_owned(), name.clone());
        }
        name
    }

    /// `runs` wrapped in the bookmark `name`.
    fn bookmarked(&mut self, name: &str, runs: &str) -> String {
        self.next_mark += 1;
        let id = self.next_mark;
        format!(
            r#"<w:bookmarkStart w:id="{id}" w:name="{name}"/>{runs}<w:bookmarkEnd w:id="{id}"/>"#
        )
    }

    /// The label to place on an element with this id: only the first time
    /// the id is seen, and only if the label pass knew it (as in the PDF).
    fn place_label(&mut self, fields: &Value) -> Option<String> {
        let label = fields
            .get("id")
            .and_then(Value::as_str)
            .and_then(markup::label)?;
        (self.labels.given.contains(&label) && self.notes.placed.insert(label.clone()))
            .then_some(label)
    }

    /// Notes what a reference to `label` shows, when the label can be
    /// referred to by number.
    fn number(&mut self, label: Option<&str>, shown: String) {
        if let Some(label) = label.filter(|l| self.labels.numbered.contains(*l)) {
            self.numbers.insert(label.to_owned(), shown);
        }
    }

    /// A paragraph of the text holding `runs`, when they show anything.
    fn paragraph(&mut self, out: &mut Vec<Block>, runs: &mut String) {
        if self.ink {
            out.push(Block::P(Para::new(self.style, std::mem::take(runs))));
        }
        runs.clear();
        self.ink = false;
    }

    /// A list of block or inline nodes: runs of inline nodes form a
    /// paragraph, block nodes stand apart.
    fn blocks(&mut self, nodes: &Value, depth: usize) -> Vec<Block> {
        match nodes.as_array() {
            Some(items) => self.blocks_of(items, depth),
            None => Vec::new(),
        }
    }

    /// The same as [`Writer::blocks`] for a slice of nodes.
    fn blocks_of(&mut self, items: &[Value], depth: usize) -> Vec<Block> {
        if depth > MAX_DEPTH {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut runs = String::new();
        self.ink = false;
        for node in items {
            if tree::is_inline(node) {
                runs.push_str(&self.inline(node, Look::default(), depth + 1));
                continue;
            }
            self.paragraph(&mut out, &mut runs);
            out.extend(self.block(node, depth + 1));
            // A heading, caption or cell leaves its own text marked as
            // ink; the runs gathered after the block start empty.
            self.ink = false;
        }
        self.paragraph(&mut out, &mut runs);
        move_page_breaks(&mut out);
        separate_tables(&mut out);
        out
    }

    /// [`Writer::blocks`] for the body of a container.
    fn contained_blocks(&mut self, nodes: &Value, depth: usize) -> Vec<Block> {
        self.contained += 1;
        let body = self.blocks(nodes, depth);
        self.contained -= 1;
        body
    }

    /// Inline nodes as runs, with `look`.
    fn inlines(&mut self, nodes: Option<&Value>, look: Look, depth: usize) -> String {
        tree::inline_items(nodes, depth)
            .iter()
            .map(|n| self.inline(n, look, depth + 1))
            .collect()
    }

    /// A run of visible text (it makes the paragraph worth keeping).
    fn ink_run(&mut self, text: &str, look: Look) -> String {
        if !text.trim().is_empty() {
            self.ink = true;
        }
        run(text, look)
    }

    /// One block node.
    fn block(&mut self, node: &Value, depth: usize) -> Vec<Block> {
        let (kind, c) = tree::kind_and_content(node);
        match kind {
            "Heading" => self.heading(c, depth),
            "Para" => {
                self.ink = false;
                let mut runs = self.inlines(c.get("content"), Look::default(), depth);
                let mut out = Vec::new();
                self.paragraph(&mut out, &mut runs);
                out
            }
            "CodeBlock" => {
                let text = c.get("text").and_then(Value::as_str).unwrap_or("");
                let code = Look {
                    code: true,
                    ..Look::default()
                };
                self.figure(c, "Código", depth, |_| {
                    vec![Block::P(Para::new("Codigo", run(text, code)))]
                })
            }
            "MathBlock" => {
                let tex = c.get("tex").and_then(Value::as_str).unwrap_or("");
                self.equations += 1;
                self.notes.equations_as_text += 1;
                let n = self.equations;
                let label = self.place_label(c);
                self.number(label.as_deref(), format!("Equação ({n})"));
                let look = Look {
                    code: true,
                    ..Look::default()
                };
                let mut runs = format!(
                    "<w:r><w:tab/></w:r>{}<w:r><w:tab/></w:r>{}",
                    run(tex, look),
                    run(&format!("({n})"), Look::default())
                );
                if let Some(label) = label {
                    let name = self.mark_name(Some(&label));
                    runs = self.bookmarked(&name, &runs);
                }
                vec![Block::P(Para::new("Equacao", runs))]
            }
            "Figure" => self.figure(c, "Figura", depth, |w| {
                w.contained_blocks(c.get("content").unwrap_or(&tree::NULL), depth)
            }),
            "Table" => self.figure(c, "Tabela", depth, |w| w.table(c, depth)),
            "List" => self.list(c, depth),
            "Quote" => {
                let outer = std::mem::replace(&mut self.style, "CitacaoLonga");
                let body = self.contained_blocks(c.get("children").unwrap_or(&tree::NULL), depth);
                self.style = outer;
                body
            }
            "Rule" => vec![Block::P(Para {
                rule: true,
                ..Para::new(self.style, String::new())
            })],
            "PageBreak" if self.contained == 0 => vec![Block::P(Para {
                page_before: true,
                ..Para::default()
            })],
            "Element" => self.element(c, depth),
            "Fragment" => self.blocks(c, depth),
            _ => Vec::new(),
        }
    }

    /// A heading: the same level as in the PDF, its number written in front
    /// in the textual part, a bookmark for the summary and for references.
    fn heading(&mut self, c: &Value, depth: usize) -> Vec<Block> {
        let level = c.get("level").and_then(Value::as_u64).unwrap_or(1).max(1);
        let level = (self.base_level + level).min(MAX_LEVEL);
        let level = if self.numbered && self.contained == 0 {
            level
        } else {
            level.max(2)
        };
        let content = c.get("content").unwrap_or(&Value::Null);
        let label = self.place_label(c);
        let title = tree::plain(content);
        let body = self.inlines(Some(content), Look::default(), depth);
        self.titled(level, &title, body, label.as_deref())
    }

    /// A heading at `level` with `title` (its runs `body`): numbered in the
    /// textual part and listed in the summary, kept out of the summary
    /// elsewhere.
    fn titled(&mut self, level: u64, title: &str, body: String, label: Option<&str>) -> Vec<Block> {
        // `level` is 1 to 5, so the index is in range.
        let index = usize::try_from(level.clamp(1, MAX_LEVEL)).unwrap_or(1) - 1;
        if !self.numbered {
            // A look-alike style with no outline level: the summary field
            // gathers the Heading styles by name (`\o`), whatever level a
            // paragraph sets for itself.
            let style = PLAIN_HEADINGS[index];
            let runs = match label {
                Some(label) => {
                    let name = self.mark_name(Some(label));
                    self.bookmarked(&name, &body)
                }
                None => body,
            };
            return vec![Block::P(Para {
                outline: Some(9),
                ..Para::new(style, runs)
            })];
        }
        self.headings[index] += 1;
        self.headings[index + 1..].iter_mut().for_each(|n| *n = 0);
        let number: Vec<String> = self.headings[..=index].iter().map(u32::to_string).collect();
        let number = number.join(".");
        self.number(label, format!("Seção {number}"));
        let name = self.mark_name(label);
        let runs = format!("{}{body}", run(&format!("{number} "), Look::default()));
        let runs = self.bookmarked(&name, &runs);
        self.summary.push(Entry {
            level,
            text: format!("{number} {title}"),
            mark: name,
        });
        vec![Block::P(Para::new(HEADINGS[index], runs))]
    }

    /// The blocks `body` writes as a numbered figure of `word` ("Figura",
    /// "Tabela", "Código") when the node has a caption: the caption on top,
    /// in the look of the rules; as they are otherwise. The caption takes
    /// its number before `body` is written, so a captioned figure inside
    /// another comes after it, in the order Word counts them.
    fn figure(
        &mut self,
        c: &Value,
        word: &str,
        depth: usize,
        body: impl FnOnce(&mut Self) -> Vec<Block>,
    ) -> Vec<Block> {
        let Some(given) = caption(c) else {
            return body(self);
        };
        let n = match word {
            "Figura" => {
                self.notes.figures += 1;
                self.figures += 1;
                self.figures
            }
            "Tabela" => {
                self.notes.tables += 1;
                self.tables += 1;
                self.tables
            }
            _ => {
                self.codes += 1;
                self.codes
            }
        };
        let label = self.place_label(c);
        self.number(label.as_deref(), format!("{word} {n}"));
        let text = self.inlines(Some(given), Look::default(), depth);
        let runs = format!(
            "{}{}{}{text}",
            run(&format!("{word} "), Look::default()),
            field(
                &format!("SEQ {word} \\* ARABIC"),
                &n.to_string(),
                Look::default()
            ),
            run(" – ", Look::default()),
        );
        let name = self.mark_name(label.as_deref());
        let entry = Entry {
            level: 1,
            text: format!("{word} {n} – {}", tree::plain(given)),
            mark: name.clone(),
        };
        match word {
            "Figura" => self.figure_list.push(entry),
            "Tabela" => self.table_list.push(entry),
            _ => {}
        }
        let runs = self.bookmarked(&name, &runs);
        let mut out = vec![Block::P(Para {
            keep_next: true,
            ..Para::new("Legenda", runs)
        })];
        out.extend(body(self));
        out
    }

    /// A table: a line above, one under the header row and one at the end,
    /// and nothing else (the way ABNT tables are drawn); each column
    /// aligned as the note says.
    fn table(&mut self, c: &Value, depth: usize) -> Vec<Block> {
        let shape = TableShape::of(c);
        // Word takes at most 63 columns: a wider table goes as parts of
        // equal width, one under the other, each with the header's part,
        // so no cell is lost.
        let parts = shape.columns.div_ceil(WORD_COLUMNS);
        let per = shape.columns.div_ceil(parts);
        (0..shape.columns)
            .step_by(per)
            .map(|from| {
                let to = (from + per).min(shape.columns);
                Block::Table(self.table_part(&shape, from..to, depth))
            })
            .collect()
    }

    /// The columns `cols` of the table `shape` as one Word table.
    fn table_part(&mut self, shape: &TableShape, cols: Range<usize>, depth: usize) -> String {
        let columns = u32::try_from(cols.len()).unwrap_or(1).max(1);
        let width = TEXT_WIDTH / columns;
        let line = r#"w:val="single" w:sz="8" w:space="0" w:color="000000""#;
        let mut out = format!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:jc w:val="center"/><w:tblBorders><w:top {line}/><w:bottom {line}/></w:tblBorders><w:tblLayout w:type="fixed"/></w:tblPr><w:tblGrid>"#
        );
        for _ in cols.clone() {
            let _ = write!(out, r#"<w:gridCol w:w="{width}"/>"#);
        }
        out.push_str("</w:tblGrid>");
        let rows = (!shape.head.is_empty())
            .then_some((shape.head, true))
            .into_iter()
            .chain(shape.rows.iter().map(|r| (*r, false)));
        for (cells, header) in rows {
            out.push_str("<w:tr>");
            if header {
                out.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            for i in cols.clone() {
                let look = Look {
                    bold: header,
                    ..Look::default()
                };
                let text = cells
                    .get(i)
                    .map(|cell| self.inlines(Some(cell), look, depth))
                    .unwrap_or_default();
                let under = if header {
                    format!("<w:tcBorders><w:bottom {line}/></w:tcBorders>")
                } else {
                    String::new()
                };
                let align = shape.aligns.get(i).copied().unwrap_or(Align::Left);
                let para = Para {
                    align: Some(align.name()),
                    ..Para::new("TabelaTexto", text)
                };
                let _ = write!(
                    out,
                    r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/>{under}</w:tcPr>{}</w:tc>"#,
                    para.xml()
                );
            }
            out.push_str("</w:tr>");
        }
        out.push_str("</w:tbl>");
        out
    }

    /// A list: numbered from its start or bulleted; each item's first
    /// paragraph carries the number, the others are indented under it.
    fn list(&mut self, c: &Value, depth: usize) -> Vec<Block> {
        let ordered = c.get("ordered").and_then(Value::as_bool).unwrap_or(false);
        let level = self.list_level.min(8);
        let list = if ordered {
            let start = c.get("start").and_then(Value::as_u64).unwrap_or(1);
            self.ordered.push((level, start));
            self.ordered.len() + 1
        } else {
            1
        };
        let indent = 720 * (u32::try_from(level).unwrap_or(8) + 1);
        let mut out = Vec::new();
        let empty = Vec::new();
        for item in c.get("items").and_then(Value::as_array).unwrap_or(&empty) {
            self.list_level += 1;
            let mut body =
                self.contained_blocks(item.get("children").unwrap_or(&Value::Null), depth);
            self.list_level -= 1;
            let mark = run(check_mark(item), Look::default());
            match body.first_mut() {
                Some(Block::P(first)) if first.num.is_none() && first.style == self.style => {
                    first.num = Some((level, list));
                    first.runs.insert_str(0, &mark);
                }
                _ => {
                    let mut first = Para::new(self.style, mark);
                    first.num = Some((level, list));
                    body.insert(0, Block::P(first));
                }
            }
            for block in body.iter_mut().skip(1) {
                if let Block::P(p) = block
                    && p.num.is_none()
                    && p.indent.is_none()
                {
                    p.indent = Some(indent);
                }
            }
            out.extend(body);
        }
        out
    }

    /// A generic element of the engine in a block's place: the content of
    /// inline children in the tag's look, or its blocks. Error boxes are
    /// left out, as in the PDF.
    fn element(&mut self, c: &Value, depth: usize) -> Vec<Block> {
        if tree::left_out("Element", Some(c)) {
            return Vec::new();
        }
        let children = c.get("children").unwrap_or(&Value::Null);
        if children
            .as_array()
            .is_some_and(|a| a.iter().all(tree::is_inline))
        {
            self.ink = false;
            let look = Look::default().tagged(Tag::of(c));
            let mut runs = self.inlines(Some(children), look, depth);
            let mut out = Vec::new();
            self.paragraph(&mut out, &mut runs);
            out
        } else {
            self.contained_blocks(children, depth)
        }
    }

    /// One inline node, in `look`.
    fn inline(&mut self, node: &Value, look: Look, depth: usize) -> String {
        let kind = node.get("t").and_then(Value::as_str).unwrap_or("");
        let c = node.get("c");
        let text = || c.and_then(Value::as_str).unwrap_or("");
        match kind {
            "Text" => self.ink_run(text(), look),
            "Emph" => self.inlines(
                c,
                Look {
                    italic: true,
                    ..look
                },
                depth,
            ),
            "Strong" => self.inlines(c, Look { bold: true, ..look }, depth),
            "Strike" => self.inlines(
                c,
                Look {
                    strike: true,
                    ..look
                },
                depth,
            ),
            "Code" => self.ink_run(text(), Look { code: true, ..look }),
            "MathInline" => {
                self.notes.equations_as_text += 1;
                self.ink_run(text(), Look { code: true, ..look })
            }
            "Link" => {
                let content = self.inlines(c.and_then(|c| c.get("content")), look, depth);
                match tree::link_href(c) {
                    Some(href) => {
                        self.links.push(href.to_owned());
                        format!(
                            r#"<w:hyperlink r:id="rL{}" w:history="1">{content}</w:hyperlink>"#,
                            self.links.len()
                        )
                    }
                    None => content,
                }
            }
            "Image" => {
                self.notes.images_left_out += 1;
                let alt = tree::image_alt(c).trim();
                let shown = if alt.is_empty() {
                    "[Imagem não incluída nesta versão do DOCX]".to_owned()
                } else {
                    format!("[Imagem não incluída nesta versão do DOCX: {alt}]")
                };
                self.ink_run(&shown, look)
            }
            "LineBreak" => "<w:r><w:br/></w:r>".into(),
            "SoftBreak" => run(" ", look),
            "Ref" => {
                self.ink = true;
                let label = c.and_then(Value::as_str).and_then(markup::label);
                match label {
                    Some(label) if self.labels.numbered.contains(&label) => {
                        let name = self.mark_name(Some(&label));
                        self.refs.push(label);
                        // The number goes in at the end (see `OPEN`).
                        format!(
                            r#"<w:hyperlink w:anchor="{name}" w:history="1"><w:r>{}<w:t xml:space="preserve">{OPEN}{}{CLOSE}</w:t></w:r></w:hyperlink>"#,
                            look.rpr(),
                            self.refs.len() - 1
                        )
                    }
                    _ => run("??", look),
                }
            }
            "Cite" => {
                let keys = c.and_then(keys_of).unwrap_or_default();
                self.ink = true;
                match self.marks.get(&keys) {
                    Some(runs) => runs.iter().map(|r| run(&r.text, look.with(r))).collect(),
                    None => run(&format!("[{}]", keys.join("; ")), look),
                }
            }
            "CurrentPage" => {
                self.ink = true;
                field("PAGE", "1", look)
            }
            "TotalPages" => {
                self.ink = true;
                // The number shown on the last page, as the PDF gives it
                // (the count restarts at the title page); NUMPAGES would
                // count the cover and every unnumbered page too.
                field(&format!("PAGEREF {END_MARK}"), "1", look)
            }
            "Element" => {
                let c = c.unwrap_or(&Value::Null);
                if tree::left_out("Element", Some(c)) {
                    return String::new();
                }
                self.inlines(c.get("children"), look.tagged(Tag::of(c)), depth)
            }
            "Fragment" => self.inlines(c, look, depth),
            _ => String::new(),
        }
    }

    /// The text a reference shows, now that every number is known: the
    /// n-th reference mark in `xml` becomes its number, or "??".
    fn resolve(&self, xml: &str) -> String {
        let mut out = String::with_capacity(xml.len());
        let mut rest = xml;
        while let Some(at) = rest.find(OPEN) {
            out.push_str(&rest[..at]);
            let after = &rest[at + OPEN.len_utf8()..];
            let Some(end) = after.find(CLOSE) else {
                rest = after;
                continue;
            };
            let shown = after[..end]
                .parse::<usize>()
                .ok()
                .and_then(|n| self.refs.get(n))
                .and_then(|label| self.numbers.get(label))
                .map_or("??", String::as_str);
            out.push_str(&escape(shown));
            rest = &after[end + CLOSE.len_utf8()..];
        }
        out.push_str(rest);
        out
    }
}

/// A run of the pages of one section of the document, with the same look:
/// where the text sits on the page, and whether page numbers show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pages {
    /// Text from the top, no number (most pre-textual parts).
    Top,
    /// Text spread over the whole page (cover, title page, approval).
    Spread,
    /// Text at the foot of the page (card, dedication, epigraph).
    Foot,
    /// The textual part and what follows: numbers at the top right.
    Numbered,
}

/// The document being put together: each section's blocks and its look.
struct Book {
    sections: Vec<(Pages, bool, Vec<Block>)>,
}

impl Book {
    /// Starts a new section of `pages`; `restart` starts the page count
    /// at 1 there (the title page).
    fn open(&mut self, pages: Pages, restart: bool) {
        self.sections.push((pages, restart, Vec::new()));
    }

    /// Adds blocks to the section being written.
    fn add(&mut self, blocks: impl IntoIterator<Item = Block>) {
        if let Some((_, _, body)) = self.sections.last_mut() {
            body.extend(blocks);
        }
    }

    /// Puts `mark` (an empty bookmark) at the very end of the text: after
    /// the runs of the last paragraph with text, or inside the last
    /// paragraph of a table that ends the text (a table can run onto
    /// another page). A reference to it then gives the last page, with no
    /// line added that could spill onto a page of its own.
    fn mark_end(&mut self, mark: &str) {
        let Some((_, _, blocks)) = self.sections.last_mut() else {
            return;
        };
        for block in blocks.iter_mut().rev() {
            match block {
                Block::P(p) if !p.runs.is_empty() => {
                    p.runs.push_str(mark);
                    return;
                }
                Block::Table(xml) => {
                    if let Some(at) = xml.rfind("</w:p>") {
                        xml.insert_str(at, mark);
                        return;
                    }
                }
                Block::P(_) => {}
            }
        }
        blocks.push(Block::P(Para::new("", mark.to_owned())));
    }

    /// The body of `document.xml`: every section's blocks, its properties
    /// in its last paragraph (the last section's at the end of the body).
    fn body(self) -> String {
        let count = self.sections.len();
        let mut out = String::new();
        for (i, (pages, restart, mut blocks)) in self.sections.into_iter().enumerate() {
            let sect = sect_pr(pages, restart);
            if i + 1 == count {
                for block in &blocks {
                    out.push_str(&block.xml());
                }
                out.push_str(&sect);
                continue;
            }
            match blocks.last_mut() {
                Some(Block::P(p)) if p.sect.is_none() => p.sect = Some(sect),
                _ => blocks.push(Block::P(Para {
                    sect: Some(sect),
                    ..Para::default()
                })),
            }
            for block in &blocks {
                out.push_str(&block.xml());
            }
        }
        out
    }
}

/// The properties of a section: A4, the margins of the rules, where the
/// text sits, and the page number at the top right where it shows.
fn sect_pr(pages: Pages, restart: bool) -> String {
    let header = if pages == Pages::Numbered {
        r#"<w:headerReference w:type="default" r:id="rId4"/>"#
    } else {
        ""
    };
    let restart = if restart {
        r#"<w:pgNumType w:start="1"/>"#
    } else {
        ""
    };
    let valign = match pages {
        Pages::Spread => "both",
        Pages::Foot => "bottom",
        Pages::Top | Pages::Numbered => "top",
    };
    format!(
        r#"<w:sectPr>{header}<w:type w:val="nextPage"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1701" w:right="1134" w:bottom="1134" w:left="1701" w:header="1134" w:footer="709" w:gutter="0"/>{restart}<w:vAlign w:val="{valign}"/></w:sectPr>"#
    )
}

/// A title of a part, unnumbered and centred, in the summary when
/// `entry` gives its bookmark.
fn part_title(title: &str, mark: Option<(&mut Writer<'_>, &str)>) -> Block {
    let bold = Look::default();
    let runs = run(title, bold);
    match mark {
        Some((writer, name)) => {
            let runs = writer.bookmarked(name, &runs);
            Block::P(Para {
                outline: Some(0),
                ..Para::new("TituloParte", runs)
            })
        }
        None => Block::P(Para::new("TituloParte", runs)),
    }
}

/// A part title listed in the summary: a bookmark and an entry for it.
fn summary_title(writer: &mut Writer<'_>, title: &str, entries: &mut Vec<Entry>) -> Block {
    let name = writer.mark_name(None);
    entries.push(Entry {
        level: 1,
        text: title.to_owned(),
        mark: name.clone(),
    });
    part_title(title, Some((writer, &name)))
}

/// Moves each page break onto the paragraph after it, which then starts
/// the new page itself (as the PDF's weak break does), so no empty
/// paragraph is left at the top of the page. A break followed by a table
/// or by nothing stays a paragraph of its own.
fn move_page_breaks(blocks: &mut Vec<Block>) {
    let is_break = |b: &Block| matches!(b, Block::P(p) if p.page_before && p.runs.is_empty());
    if !blocks.iter().any(is_break) {
        return;
    }
    let mut out: Vec<Block> = Vec::with_capacity(blocks.len());
    for mut block in blocks.drain(..) {
        if let Block::P(next) = &mut block
            && !next.runs.is_empty()
            && out.last().is_some_and(is_break)
        {
            next.page_before = true;
            out.pop();
        }
        out.push(block);
    }
    *blocks = out;
}

/// Puts a small empty paragraph between two tables that would otherwise
/// touch: Word joins tables with nothing between them into one.
fn separate_tables(blocks: &mut Vec<Block>) {
    let touching = |pair: &[Block]| matches!(pair, [Block::Table(_), Block::Table(_)]);
    if !blocks.windows(2).any(touching) {
        return;
    }
    let mut out: Vec<Block> = Vec::with_capacity(blocks.len() + 1);
    for block in blocks.drain(..) {
        if matches!(block, Block::Table(_)) && matches!(out.last(), Some(Block::Table(_))) {
            out.push(Block::P(Para::new("TabelaTexto", String::new())));
        }
        out.push(block);
    }
    *blocks = out;
}

/// Upper case, as the rules write the cover's lines.
fn upper(s: &str) -> String {
    s.trim().to_uppercase()
}

/// A paragraph of the centred pages (cover, title page, approval).
fn centred(runs: String) -> Block {
    Block::P(Para::new("Centro", runs))
}

/// The title and subtitle, as the cover and title page show them: the
/// title in bold capitals, the subtitle after a colon.
fn title_runs(details: &Details) -> String {
    let bold = Look {
        bold: true,
        ..Look::default()
    };
    let mut runs = run(&upper(details.shown_title()), bold);
    if !details.subtitle.trim().is_empty() {
        runs.push_str(&run(
            &format!(": {}", details.subtitle.trim()),
            Look::default(),
        ));
    }
    runs
}

/// The nature of the work, on the right half of the page in 10 pt, with
/// the advisors under it.
fn nature_block(details: &Details, advisors: bool) -> Block {
    let mut text = details.shown_nature().trim().to_owned();
    if advisors && !details.advisor.trim().is_empty() {
        let _ = write!(text, "\n\nOrientador(a): {}", details.advisor.trim());
    }
    if advisors && !details.coadvisor.trim().is_empty() {
        let _ = write!(text, "\nCoorientador(a): {}", details.coadvisor.trim());
    }
    Block::P(Para::new("Natureza", run(&text, Look::default())))
}

/// City and year, one under the other.
fn place_and_year(details: &Details) -> Block {
    centred(run(
        &format!("{}\n{}", details.city.trim(), details.year.trim()),
        Look::default(),
    ))
}

/// A keywords line: the label in bold, the words separated by semicolons.
fn keywords(label: &str, words: &[String]) -> Option<Block> {
    let words: Vec<&str> = words
        .iter()
        .map(|w| w.trim())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return None;
    }
    let bold = Look {
        bold: true,
        ..Look::default()
    };
    let runs = format!(
        "{}{}",
        run(&format!("{label}:"), bold),
        run(&format!(" {}.", words.join("; ")), Look::default())
    );
    Some(Block::P(Para::new("PalavrasChave", runs)))
}

/// A table of contents field (the summary, a list of illustrations) with
/// `entries` shown until the program fills it with the page numbers.
fn contents(code: &str, entries: &[Entry]) -> Vec<Block> {
    let begin = format!(
        r#"<w:r><w:fldChar w:fldCharType="begin" w:dirty="true"/></w:r><w:r><w:instrText xml:space="preserve"> {} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        escape(code)
    );
    let end = r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#;
    if entries.is_empty() {
        let shown = run("Atualize este campo para ver a lista.", Look::default());
        return vec![Block::P(Para::new("TOC1", format!("{begin}{shown}{end}")))];
    }
    let count = entries.len();
    entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let level = e.level.clamp(1, MAX_LEVEL);
            let style =
                ["TOC1", "TOC2", "TOC3", "TOC4", "TOC5"][usize::try_from(level).unwrap_or(1) - 1];
            let link = format!(
                r#"<w:hyperlink w:anchor="{}" w:history="1">{}</w:hyperlink>"#,
                e.mark,
                run(&e.text, Look::default())
            );
            let first = if i == 0 { begin.as_str() } else { "" };
            let last = if i + 1 == count { end } else { "" };
            Block::P(Para::new(style, format!("{first}{link}{last}")))
        })
        .collect()
}

/// The signature line of a member of the examining board.
fn signature(name: &str) -> Block {
    Block::P(Para::new("Assinatura", run(name.trim(), Look::default())))
}

/// The body of one prepared section, as the PDF writes it.
fn section_body(writer: &mut Writer<'_>, section: &Prepared<'_>) -> Vec<Block> {
    writer.base_level = section.base_level;
    writer.numbered = section.numbered;
    writer.summary.clear();
    match &section.shape {
        Shape::Own(nodes) => writer.blocks(nodes, 0),
        Shape::Titled {
            level,
            title,
            nodes,
        } => {
            let body = run(title, Look::default());
            let mut out = writer.titled(*level, title, body, None);
            out.extend(writer.blocks(nodes, 0));
            out
        }
        Shape::Lettered { heading, rest } => {
            let mut entries = Vec::new();
            let mut out = vec![summary_title(writer, heading, &mut entries)];
            writer.summary.extend(entries);
            out.extend(writer.blocks_of(rest, 0));
            out
        }
        Shape::Foot(rest) => {
            let outer = std::mem::replace(&mut writer.style, "PeDireita");
            let out = writer.blocks_of(rest, 0);
            writer.style = outer;
            out
        }
        Shape::Rest(rest) => writer.blocks_of(rest, 0),
    }
}

/// The section of the document a role's pages go in.
fn pages_of(role: Role) -> Pages {
    match role {
        Role::Dedicatoria | Role::Epigrafe => Pages::Foot,
        Role::Texto | Role::Glossario | Role::Apendice | Role::Anexo => Pages::Numbered,
        _ => Pages::Top,
    }
}

/// Builds the thesis as a `.docx`: the same arguments as
/// [`crate::abnt::build`], the same parts in the same order.
pub fn build(
    details: &Details,
    sections: &[Section<'_>],
    marks: &HashMap<Vec<String>, Vec<Styled>>,
    references: &[Vec<Styled>],
) -> BuiltDocx {
    let (labels, prepared) = prepare(sections);
    let mut writer = Writer::new(&labels, marks);
    // Each section's blocks and summary lines, in order.
    let mut bodies: Vec<(Role, Vec<Block>, Vec<Entry>)> = Vec::with_capacity(prepared.len());
    for section in &prepared {
        let blocks = section_body(&mut writer, section);
        let entries = std::mem::take(&mut writer.summary);
        bodies.push((section.role, blocks, entries));
    }

    let mut book = Book {
        sections: Vec::new(),
    };
    let mut summary: Vec<Entry> = Vec::new();
    let mut summary_at: Option<usize> = None;
    let has = |role: Role| bodies.iter().any(|(r, _, _)| *r == role);
    let order = pieces(
        details,
        has,
        writer.notes.figures,
        writer.notes.tables,
        !references.is_empty(),
    );
    let mut parts = bodies.into_iter().peekable();
    let bold = Look {
        bold: true,
        ..Look::default()
    };
    for piece in order {
        match piece {
            Piece::Cover => {
                book.open(Pages::Spread, false);
                // Institution and unit, one line each, only those given.
                let institution = details.institution.trim();
                let mut top = run(&upper(institution), bold);
                if !details.unit.trim().is_empty() {
                    let lead = if institution.is_empty() { "" } else { "\n" };
                    top.push_str(&run(
                        &format!("{lead}{}", upper(&details.unit)),
                        Look::default(),
                    ));
                }
                book.add([
                    centred(top),
                    centred(run(&upper(&details.author), Look::default())),
                    centred(title_runs(details)),
                    place_and_year(details),
                ]);
            }
            Piece::TitlePage => {
                book.open(Pages::Spread, true);
                book.add([
                    centred(run(&upper(&details.author), Look::default())),
                    centred(title_runs(details)),
                    nature_block(details, true),
                    place_and_year(details),
                ]);
            }
            Piece::Card => {
                book.open(Pages::Foot, false);
                book.add([Block::Table(card(&details.ficha))]);
            }
            Piece::Part(role) => {
                let mut first = true;
                while let Some((_, blocks, entries)) = parts.next_if(|(r, _, _)| *r == role) {
                    if first {
                        let pages = pages_of(role);
                        // The textual part is one section from its start.
                        if pages != Pages::Numbered {
                            book.open(pages, false);
                        }
                        if let Some(title) = role.shared_title() {
                            let block = if role.in_summary() {
                                summary_title(&mut writer, title, &mut summary)
                            } else {
                                part_title(title, None)
                            };
                            book.add([block]);
                        }
                        first = false;
                    }
                    summary.extend(entries);
                    book.add(blocks);
                }
            }
            Piece::Approval => {
                book.open(Pages::Spread, false);
                book.add([
                    centred(run(&upper(&details.author), Look::default())),
                    centred(title_runs(details)),
                    nature_block(details, false),
                ]);
                if !details.approval_date.trim().is_empty() {
                    book.add([centred(run(
                        &format!("Aprovado(a) em: {}", details.approval_date.trim()),
                        Look::default(),
                    ))]);
                }
                book.add([centred(run("BANCA EXAMINADORA", bold))]);
                book.add(details.examiners().into_iter().map(signature));
            }
            Piece::Keywords(english) => {
                let (label, words) = if english {
                    ("Keywords", &details.keywords_en)
                } else {
                    ("Palavras-chave", &details.keywords)
                };
                book.add(keywords(label, words));
            }
            Piece::Figures => {
                book.open(Pages::Top, false);
                book.add([part_title("LISTA DE ILUSTRAÇÕES", None)]);
                book.add(contents("TOC \\h \\z \\c \"Figura\"", &writer.figure_list));
            }
            Piece::Tables => {
                book.open(Pages::Top, false);
                book.add([part_title("LISTA DE TABELAS", None)]);
                book.add(contents("TOC \\h \\z \\c \"Tabela\"", &writer.table_list));
            }
            Piece::Summary => {
                book.open(Pages::Top, false);
                book.add([part_title("SUMÁRIO", None)]);
                // Its lines are known once every part is placed.
                summary_at = Some(book.sections.len() - 1);
            }
            Piece::TextStart => book.open(Pages::Numbered, false),
            Piece::References => {
                book.add([summary_title(&mut writer, "REFERÊNCIAS", &mut summary)]);
                book.add(references.iter().map(|r| {
                    let runs: String = r
                        .iter()
                        .map(|s| run(&s.text, Look::default().with(s)))
                        .collect();
                    Block::P(Para::new("Referencia", runs))
                }));
            }
        }
    }
    if let Some(at) = summary_at
        && let Some((_, _, blocks)) = book.sections.get_mut(at)
    {
        blocks.extend(contents("TOC \\o \"1-5\" \\h \\z \\u", &summary));
    }

    let end = writer.bookmarked(END_MARK, "");
    book.mark_end(&end);
    let title = details.shown_title();
    let body = writer.resolve(&book.body());
    let document = format!(
        r#"{HEAD}<w:document xmlns:w="{W}" xmlns:r="{R}"><w:body>{body}</w:body></w:document>"#
    );
    let bytes = package(
        details,
        title,
        &document,
        &writer.links,
        writer.ordered.as_slice(),
    );
    BuiltDocx {
        bytes,
        notes: writer.notes,
    }
}

/// The catalogue card: a box of 12.5 × 7.5 cm (it grows rather than hide
/// a line that does not fit), its lines in 10 pt.
fn card(ficha: &str) -> String {
    let line = r#"w:val="single" w:sz="4" w:space="0" w:color="000000""#;
    let text: Vec<&str> = ficha.lines().map(str::trim).collect();
    let para = Para::new("Ficha", run(&text.join("\n"), Look::default()));
    format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="7087" w:type="dxa"/><w:jc w:val="center"/><w:tblBorders><w:top {line}/><w:left {line}/><w:bottom {line}/><w:right {line}/></w:tblBorders><w:tblLayout w:type="fixed"/><w:tblCellMar><w:top w:w="283" w:type="dxa"/><w:left w:w="283" w:type="dxa"/><w:bottom w:w="283" w:type="dxa"/><w:right w:w="283" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w="7087"/></w:tblGrid><w:tr><w:trPr><w:trHeight w:val="4252" w:hRule="atLeast"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="7087" w:type="dxa"/></w:tcPr>{}</w:tc></w:tr></w:tbl>"#,
        para.xml()
    )
}

/// The other parts of the package around `document`, zipped.
fn package(
    details: &Details,
    title: &str,
    document: &str,
    links: &[String],
    ordered: &[(usize, u64)],
) -> Vec<u8> {
    const WML: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let types = format!(
        r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{WML}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{WML}.styles+xml"/><Override PartName="/word/settings.xml" ContentType="{WML}.settings+xml"/><Override PartName="/word/numbering.xml" ContentType="{WML}.numbering+xml"/><Override PartName="/word/header1.xml" ContentType="{WML}.header+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#
    );
    let rels = format!(
        r#"{HEAD}<Relationships xmlns="{PKG}"><Relationship Id="rId1" Type="{R}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="{PKG}/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
    );
    let core = format!(
        r#"{HEAD}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:creator>{}</dc:creator><dc:language>pt-BR</dc:language></cp:coreProperties>"#,
        escape(title),
        escape(details.author.trim())
    );
    let mut doc_rels = format!(
        r#"{HEAD}<Relationships xmlns="{PKG}"><Relationship Id="rId1" Type="{R}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{R}/settings" Target="settings.xml"/><Relationship Id="rId3" Type="{R}/numbering" Target="numbering.xml"/><Relationship Id="rId4" Type="{R}/header" Target="header1.xml"/>"#
    );
    for (i, href) in links.iter().enumerate() {
        let _ = write!(
            doc_rels,
            r#"<Relationship Id="rL{}" Type="{R}/hyperlink" Target="{}" TargetMode="External"/>"#,
            i + 1,
            escape(href)
        );
    }
    doc_rels.push_str("</Relationships>");
    let settings = format!(
        r#"{HEAD}<w:settings xmlns:w="{W}"><w:defaultTabStop w:val="709"/><w:characterSpacingControl w:val="doNotCompress"/><w:updateFields w:val="true"/><w:compat><w:doNotExpandShiftReturn/><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#
    );
    let header = format!(
        r#"{HEAD}<w:hdr xmlns:w="{W}" xmlns:r="{R}"><w:p><w:pPr><w:pStyle w:val="Cabecalho"/></w:pPr>{}</w:p></w:hdr>"#,
        field("PAGE", "1", Look::default())
    );
    let styles = styles(families(details.sans)[0]);
    let numbering = numbering(ordered);
    qn_ooxml::zip_stored(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("docProps/core.xml", core.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/settings.xml", settings.as_bytes()),
        ("word/numbering.xml", numbering.as_bytes()),
        ("word/header1.xml", header.as_bytes()),
    ])
}

/// The lists: the bullets (list 1) and one numbered list per ordered list
/// of the text, each starting where the note says.
fn numbering(ordered: &[(usize, u64)]) -> String {
    let mut out = format!(r#"{HEAD}<w:numbering xmlns:w="{W}">"#);
    for (id, bullets) in [(0, true), (1, false)] {
        let _ = write!(
            out,
            r#"<w:abstractNum w:abstractNumId="{id}"><w:multiLevelType w:val="hybridMultilevel"/>"#
        );
        for level in 0..9u32 {
            let (format, text) = if bullets {
                (
                    "bullet",
                    if level % 2 == 0 {
                        "•".to_owned()
                    } else {
                        "–".to_owned()
                    },
                )
            } else {
                ("decimal", format!("%{}.", level + 1))
            };
            let _ = write!(
                out,
                r#"<w:lvl w:ilvl="{level}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="360"/></w:pPr></w:lvl>"#,
                720 * (level + 1)
            );
        }
        out.push_str("</w:abstractNum>");
    }
    out.push_str(r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#);
    for (i, (level, start)) in ordered.iter().enumerate() {
        let _ = write!(
            out,
            r#"<w:num w:numId="{}"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="{level}"><w:startOverride w:val="{start}"/></w:lvlOverride></w:num>"#,
            i + 2
        );
    }
    out.push_str("</w:numbering>");
    out
}

/// The styles that carry the rules: the page's text in `font`, 12 pt,
/// justified, 1.5 spacing, 1.25 cm indent; the five heading looks; the
/// captions, quotes, references and pre-textual pages.
fn styles(font: &str) -> String {
    let font = escape(font);
    // (id, name, paragraph properties, run properties)
    let mut defs: Vec<(&str, String, String, &str)> = Vec::new();
    for (level, (id, plain)) in (0u8..).zip(HEADINGS.iter().zip(PLAIN_HEADINGS)) {
        let look = HEADING_LOOKS[usize::from(level)];
        let first = level == 0;
        let shown = level + 1;
        defs.push((
            id,
            format!("heading {shown}"),
            heading_ppr(first, Some(level)),
            look,
        ));
        defs.push((
            plain,
            format!("Título {shown} fora do sumário"),
            heading_ppr(first, None),
            look,
        ));
    }
    let others: Vec<(&str, &str, String, &str)> = vec![
        (
            "TituloParte",
            "Título de parte",
            r#"<w:keepNext/><w:pageBreakBefore/><w:spacing w:after="480"/><w:ind w:firstLine="0"/><w:jc w:val="center"/>"#.into(),
            "<w:b/><w:caps/>",
        ),
        (
            "Legenda",
            "caption",
            r#"<w:keepNext/><w:spacing w:before="240" w:after="120" w:line="240" w:lineRule="auto"/><w:ind w:firstLine="0"/><w:jc w:val="center"/>"#.into(),
            r#"<w:sz w:val="20"/><w:szCs w:val="20"/>"#,
        ),
        (
            "Codigo",
            "Código",
            r#"<w:spacing w:before="120" w:after="120" w:line="240" w:lineRule="auto"/><w:ind w:firstLine="0"/><w:jc w:val="left"/>"#.into(),
            r#"<w:rFonts w:ascii="Courier New" w:hAnsi="Courier New" w:cs="Courier New"/><w:sz w:val="20"/><w:szCs w:val="20"/>"#,
        ),
        (
            "Equacao",
            "Equação",
            format!(r#"<w:tabs><w:tab w:val="center" w:pos="{HALF}"/><w:tab w:val="right" w:pos="{TEXT_WIDTH}"/></w:tabs><w:spacing w:before="120" w:after="120"/><w:ind w:firstLine="0"/><w:jc w:val="left"/>"#),
            "",
        ),
        (
            "CitacaoLonga",
            "Citação longa",
            r#"<w:spacing w:before="240" w:after="240" w:line="240" w:lineRule="auto"/><w:ind w:left="2268" w:firstLine="0"/>"#.into(),
            r#"<w:sz w:val="20"/><w:szCs w:val="20"/>"#,
        ),
        (
            "Natureza",
            "Natureza do trabalho",
            format!(r#"<w:spacing w:line="240" w:lineRule="auto"/><w:ind w:left="{HALF}" w:firstLine="0"/><w:jc w:val="both"/>"#),
            r#"<w:sz w:val="20"/><w:szCs w:val="20"/>"#,
        ),
        (
            "PeDireita",
            "Dedicatória e epígrafe",
            format!(r#"<w:ind w:left="{HALF}" w:firstLine="0"/>"#),
            "",
        ),
        (
            "Ficha",
            "Ficha catalográfica",
            r#"<w:spacing w:line="240" w:lineRule="auto"/><w:ind w:firstLine="0"/><w:jc w:val="left"/>"#.into(),
            r#"<w:sz w:val="20"/><w:szCs w:val="20"/>"#,
        ),
        (
            "Referencia",
            "Referência",
            r#"<w:spacing w:after="240" w:line="240" w:lineRule="auto"/><w:ind w:firstLine="0"/><w:jc w:val="left"/>"#.into(),
            "",
        ),
        (
            "TabelaTexto",
            "Texto de tabela",
            r#"<w:spacing w:line="240" w:lineRule="auto"/><w:ind w:firstLine="0"/>"#.into(),
            r#"<w:sz w:val="20"/><w:szCs w:val="20"/>"#,
        ),
        (
            "Centro",
            "Centralizado",
            r#"<w:ind w:firstLine="0"/><w:jc w:val="center"/>"#.into(),
            "",
        ),
        (
            "Assinatura",
            "Assinatura da banca",
            r#"<w:pBdr><w:top w:val="single" w:sz="4" w:space="1" w:color="000000"/></w:pBdr><w:spacing w:before="850"/><w:ind w:left="1814" w:right="1814" w:firstLine="0"/><w:jc w:val="center"/>"#.into(),
            "",
        ),
        (
            "PalavrasChave",
            "Palavras-chave",
            r#"<w:spacing w:before="240"/><w:ind w:firstLine="0"/>"#.into(),
            "",
        ),
        (
            "Cabecalho",
            "header",
            r#"<w:ind w:firstLine="0"/><w:jc w:val="right"/>"#.into(),
            r#"<w:sz w:val="20"/><w:szCs w:val="20"/>"#,
        ),
        ("TOC1", "toc 1", toc_ppr(), "<w:b/>"),
        ("TOC2", "toc 2", toc_ppr(), ""),
        ("TOC3", "toc 3", toc_ppr(), ""),
        ("TOC4", "toc 4", toc_ppr(), ""),
        ("TOC5", "toc 5", toc_ppr(), ""),
    ];
    defs.extend(
        others
            .into_iter()
            .map(|(id, name, ppr, rpr)| (id, name.to_owned(), ppr, rpr)),
    );
    let mut out = format!(
        r#"{HEAD}<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{font}" w:eastAsia="{font}"/><w:sz w:val="24"/><w:szCs w:val="24"/><w:lang w:val="pt-BR"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="360" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/><w:pPr><w:ind w:firstLine="709"/><w:jc w:val="both"/></w:pPr></w:style>"#
    );
    for (id, name, ppr, rpr) in &defs {
        let _ = write!(
            out,
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr>{ppr}</w:pPr>"#,
            escape(name)
        );
        if !rpr.is_empty() {
            let _ = write!(out, "<w:rPr>{rpr}</w:rPr>");
        }
        out.push_str("</w:style>");
    }
    out.push_str("</w:styles>");
    out
}

/// A heading's paragraph properties: kept with what follows, left
/// aligned, no indent, outline `level` for the summary (none for a
/// heading kept out of it); the first level starts a new page.
fn heading_ppr(new_page: bool, level: Option<u8>) -> String {
    let page = if new_page { "<w:pageBreakBefore/>" } else { "" };
    let outline = level.map_or(String::new(), |l| format!(r#"<w:outlineLvl w:val="{l}"/>"#));
    format!(
        r#"<w:keepNext/>{page}<w:spacing w:before="360" w:after="360"/><w:ind w:firstLine="0"/><w:jc w:val="left"/>{outline}"#
    )
}

/// A summary line's paragraph properties: aligned on the left margin at
/// every level (the number shows the level, as the rules ask), the page
/// number at the right margin after dots.
fn toc_ppr() -> String {
    format!(
        r#"<w:tabs><w:tab w:val="right" w:leader="dot" w:pos="{TEXT_WIDTH}"/></w:tabs><w:spacing w:after="60"/><w:ind w:firstLine="0"/><w:jc w:val="left"/>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{self, chapter_section, para, section, silva_marks, table_quote_list};
    use serde_json::json;

    /// The shared details, with characters XML must escape.
    fn details() -> Details {
        fixture::details(
            "Um título <de> teste & cia",
            "subtítulo \"entre aspas\"",
            "Tal, Fulana de\n  Um título de teste. -- 2026.",
        )
    }

    /// The files of a built document, by name, as text.
    fn parts(built: &BuiltDocx) -> HashMap<String, String> {
        qn_ooxml::read_stored(&built.bytes)
            .expect("a readable zip")
            .into_iter()
            .map(|(name, data)| (name, String::from_utf8(data).expect("UTF-8")))
            .collect()
    }

    /// The `document.xml` of a thesis whose one chapter is `body`,
    /// checked to be well formed.
    fn chapter_doc(details: &Details, body: &Value) -> String {
        let sections = [chapter_section(body)];
        let built = build(details, &sections, &HashMap::new(), &[]);
        let doc = parts(&built)
            .remove("word/document.xml")
            .expect("a document");
        well_formed(&doc);
        doc
    }

    /// Panics unless `xml` is well formed enough for Word: every tag
    /// closed in order, every `&` an entity, nothing forbidden in text.
    fn well_formed(xml: &str) {
        let mut open: Vec<&str> = Vec::new();
        let mut rest = xml;
        while let Some(at) = rest.find('<') {
            check_text(&rest[..at]);
            let end = rest[at..].find('>').expect("a closed tag") + at;
            let tag = &rest[at + 1..end];
            rest = &rest[end + 1..];
            if tag.starts_with('?') {
                continue;
            }
            check_text(tag);
            let name = tag
                .trim_start_matches('/')
                .split([' ', '/'])
                .next()
                .unwrap_or("");
            if tag.starts_with('/') {
                assert_eq!(open.pop(), Some(name), "closing {name}");
            } else if !tag.ends_with('/') {
                open.push(name);
            }
        }
        check_text(rest);
        assert!(open.is_empty(), "left open: {open:?}");
    }

    /// Panics on a bare `&` or a character XML forbids.
    fn check_text(text: &str) {
        for (i, _) in text.match_indices('&') {
            let entity = &text[i..];
            assert!(
                ["&amp;", "&lt;", "&gt;", "&quot;", "&#39;"]
                    .iter()
                    .any(|e| entity.starts_with(e)),
                "bare & in {text}"
            );
        }
        assert!(
            !text
                .chars()
                .any(|c| (c < ' ' && !matches!(c, '\t' | '\n' | '\r')) || c == OPEN || c == CLOSE),
            "forbidden character in {text:?}"
        );
    }

    /// Where `needle` is in `hay`, or a panic that says it is missing.
    fn at(hay: &str, needle: &str) -> usize {
        hay.find(needle)
            .unwrap_or_else(|| panic!("{needle} missing"))
    }

    #[test]
    fn a_whole_thesis_has_every_part_in_its_place() {
        let chapter = json!([
            {"t": "Para", "c": {"content": [
                {"t": "Text", "c": "Como diz "}, {"t": "Cite", "c": ["silva"]},
                {"t": "Text", "c": ", ver "}, {"t": "Ref", "c": "tab"}, {"t": "Text", "c": ", "},
                {"t": "Ref", "c": "eq"}, {"t": "Text", "c": " e "}, {"t": "Ref", "c": "sub"},
                {"t": "Text", "c": "; e "}, {"t": "Ref", "c": "nada"}, {"t": "Text", "c": "."}
            ]}},
            {"t": "MathBlock", "c": {"tex": "\\frac{a}{b} < c", "id": "eq"}},
            {"t": "Heading", "c": {"level": 1, "content": [{"t": "Text", "c": "Subseção"}], "id": "sub"}}
        ]);
        let mut chapter = chapter.as_array().cloned().unwrap_or_default();
        chapter.extend(table_quote_list(3, "três"));
        chapter.push(json!({"t": "Para", "c": {"content": [
                {"t": "Link", "c": {"href": "https://exemplo.org/?a=1&b=2", "content": [{"t": "Text", "c": "site"}]}},
                {"t": "Text", "c": " "},
                {"t": "Link", "c": {"href": "javascript:alert(1)", "content": [{"t": "Text", "c": "perigo"}]}},
                {"t": "Image", "c": {"src": "x.png", "alt": "um gráfico"}}
            ]}}));
        let chapter = Value::Array(chapter);
        let apendice = json!([
            {"t": "Heading", "c": {"level": 1, "content": [{"t": "Text", "c": "Questionário"}]}},
            {"t": "Para", "c": {"content": [{"t": "Text", "c": "Material extra."}]}}
        ]);
        let short = fixture::Parts::new();
        let sections = short.sections(&apendice, &chapter);
        let marks = silva_marks();
        let references = vec![vec![Styled {
            text: "SILVA, A. Um livro. 2020.".into(),
            ..Styled::default()
        }]];
        let built = build(&details(), &sections, &marks, &references);
        let files = parts(&built);
        for name in [
            "[Content_Types].xml",
            "_rels/.rels",
            "docProps/core.xml",
            "word/document.xml",
            "word/_rels/document.xml.rels",
            "word/styles.xml",
            "word/settings.xml",
            "word/numbering.xml",
            "word/header1.xml",
        ] {
            well_formed(files.get(name).unwrap_or_else(|| panic!("{name} missing")));
        }
        let doc = &files["word/document.xml"];
        // The parts come in the order of the rules, not of the manuscript.
        assert!(at(doc, "UNIVERSIDADE IMAGINÁRIA") < at(doc, "Aos meus."));
        assert!(at(doc, "Aos meus.") < at(doc, ">RESUMO<"));
        assert!(at(doc, ">RESUMO<") < at(doc, ">ABSTRACT<"));
        assert!(at(doc, ">ABSTRACT<") < at(doc, ">SUMÁRIO<"));
        assert!(at(doc, ">SUMÁRIO<") < at(doc, "Como diz"));
        // (The summary names these two first, so look past the text.)
        let text = &doc[at(doc, "Como diz")..];
        assert!(at(text, ">REFERÊNCIAS<") < at(text, "APÊNDICE A"));
        // The title is escaped, the card and the board are there.
        assert!(doc.contains("UM TÍTULO &lt;DE&gt; TESTE &amp; CIA"));
        assert!(doc.contains("Tal, Fulana de"));
        assert!(doc.contains("BANCA EXAMINADORA"));
        assert!(doc.contains("Palavras-chave:"));
        // References show their numbers; one to nothing shows "??".
        assert!(doc.contains("Silva (2020)"));
        assert!(doc.contains(">Tabela 1<"), "{doc}");
        assert!(doc.contains(">Equação (1)<"));
        assert!(doc.contains(">Seção 1.1<"));
        assert!(doc.contains("??"));
        // The summary lists the chapter, the subsection, the references and
        // the appendix, each linked to its bookmark.
        let summary = &doc[at(doc, ">SUMÁRIO<")..at(doc, "Como diz")];
        for line in ["1 Introdução", "1.1 Subseção", "REFERÊNCIAS", "APÊNDICE A"] {
            assert!(summary.contains(line), "{line} not in the summary");
        }
        assert!(summary.contains(r#"TOC \o &quot;1-5&quot;"#));
        // Captions on top, numbered by a field; the list of tables shows.
        assert!(at(doc, "SEQ Tabela") < at(doc, ">Item<"));
        assert!(doc.contains(">LISTA DE TABELAS<"));
        // The ordered list starts at 3; the safe link is kept, the other not.
        assert!(files["word/numbering.xml"].contains(r#"<w:startOverride w:val="3"/>"#));
        let rels = &files["word/_rels/document.xml.rels"];
        assert!(rels.contains("https://exemplo.org/?a=1&amp;b=2"));
        assert!(!rels.contains("javascript"));
        assert!(doc.contains("perigo"));
        // Page numbers only from the textual part on.
        assert_eq!(doc.matches("headerReference").count(), 1);
        assert!(at(doc, ">SUMÁRIO<") < at(doc, "headerReference"));
        assert_eq!(built.notes.tables, 1);
        assert_eq!(built.notes.images_left_out, 1);
        assert_eq!(built.notes.equations_as_text, 1);
    }

    #[test]
    fn the_same_manuscript_gives_the_same_bytes() {
        let body = para("Texto.");
        let sections = [chapter_section(&body)];
        let marks = HashMap::new();
        let one = build(&details(), &sections, &marks, &[]);
        let two = build(&details(), &sections, &marks, &[]);
        assert_eq!(one.bytes, two.bytes);
    }

    #[test]
    fn text_cannot_fake_a_reference_or_break_the_xml() {
        let body = para("a\u{E000}0\u{E001}b\u{1}c\u{FFFF}d <w:p> & \"e\"\tf\r\ng");
        let doc = chapter_doc(&details(), &body);
        assert!(!doc.contains('\r'));
        assert!(doc.contains("a0bcd &lt;w:p&gt; &amp; &quot;e&quot;"));
        assert!(doc.contains("<w:tab/>"));
        assert!(doc.contains("<w:br/>"));
    }

    /// The paragraph of `doc` that holds the last `text` (after the
    /// summary and lists, which repeat titles and captions).
    fn paragraph_with<'d>(doc: &'d str, text: &str) -> &'d str {
        let end = doc.rfind(text).unwrap_or_else(|| panic!("{text} missing"));
        let start = doc[..end].rfind("<w:p>").expect("a paragraph");
        let close = doc[end..].find("</w:p>").expect("a closed paragraph") + end;
        &doc[start..close]
    }

    #[test]
    fn blocks_leave_no_empty_paragraph_and_breaks_start_the_next_one() {
        let mut body = vec![
            json!({"t": "Heading", "c": {"level": 1, "content": [{"t": "Text", "c": "Título"}]}}),
            json!({"t": "Para", "c": {"content": [{"t": "Text", "c": "Texto um."}]}}),
        ];
        body.extend(table_quote_list(1, "um"));
        body.push(json!({"t": "PageBreak"}));
        body.push(
            json!({"t": "Para", "c": {"content": [{"t": "Text", "c": "Depois da quebra."}]}}),
        );
        body.push(
            json!({"t": "List", "c": {"ordered": true, "items": [{"children": [
                {"t": "Table", "c": {"aligns": ["Left"],
                  "head": [[{"t": "Text", "c": "Cabeça"}]],
                  "rows": [[[{"t": "Text", "c": "x"}]]],
                  "caption": [{"t": "Text", "c": "Na lista"}]}}
            ]}]}}),
        );
        let doc = &chapter_doc(&details(), &Value::Array(body));
        // No blank paragraph after the heading, the table or anywhere else.
        assert!(!doc.contains("<w:p></w:p>"), "empty paragraph in {doc}");
        // The break is the next paragraph's, not a paragraph of its own.
        assert!(!doc.contains(r#"<w:br w:type="page"/>"#));
        assert!(paragraph_with(doc, "Depois da quebra.").contains("<w:pageBreakBefore/>"));
        // A caption opening a list item is not numbered; a marker is.
        assert!(!paragraph_with(doc, "Na lista").contains("<w:numPr>"));
    }

    #[test]
    fn a_figure_inside_another_is_numbered_after_it() {
        let inner = json!({"t": "Figure", "c": {"caption": [{"t": "Text", "c": "Dentro"}],
            "content": [{"t": "Para", "c": {"content": [{"t": "Text", "c": "x"}]}}]}});
        let body = json!([{"t": "Figure", "c": {"caption": [{"t": "Text", "c": "Fora"}],
            "content": [inner]}}]);
        let doc = chapter_doc(&details(), &body);
        // The list of illustrations and the captions both count in
        // document order, as Word does when it updates the fields.
        assert!(at(&doc, "Figura 1 – Fora") < at(&doc, "Figura 2 – Dentro"));
        assert!(!doc.contains("Figura 1 – Dentro"));
    }

    /// The value of `attr` in the first `<tag .../>` of `xml`.
    fn attr_of<'x>(xml: &'x str, tag: &str) -> Option<&'x str> {
        let at = xml.find(&format!("<{tag} w:val=\""))? + tag.len() + 9;
        xml[at..].split('"').next()
    }

    /// The text of the paragraphs Word gathers when it refreshes the
    /// summary field `TOC \o "1-5" \u`: those in a Heading 1–5 style,
    /// and those whose outline level (their own, or else their style's)
    /// is 0 to 8.
    fn summary_picks(doc: &str, styles: &str) -> Vec<String> {
        let style_outline = |id: &str| {
            let start = styles.find(&format!(r#"w:styleId="{id}""#))?;
            let def = styles[start..].split("</w:style>").next()?;
            attr_of(def, "w:outlineLvl")
        };
        doc.split("<w:p>")
            .skip(1)
            .filter_map(|p| p.split("</w:p>").next())
            .filter(|p| {
                let style = attr_of(p, "w:pStyle").unwrap_or("");
                let by_name = HEADINGS.contains(&style);
                let level = attr_of(p, "w:outlineLvl").or_else(|| style_outline(style));
                by_name || level.is_some_and(|l| l != "9")
            })
            .map(|p| {
                p.split("</w:t>")
                    .filter_map(|t| t.rfind("<w:t").and_then(|at| t[at..].split_once('>')))
                    .map(|(_, text)| text)
                    .collect()
            })
            .collect()
    }

    #[test]
    fn the_summary_field_leaves_out_the_pre_textual_headings() {
        let t = |text: &str| json!({"t": "Text", "c": text});
        let resumo = json!([
            {"t": "Para", "c": {"content": [t("Um resumo.")]}},
            {"t": "Heading", "c": {"level": 1, "content": [t("Contexto")]}},
            {"t": "Para", "c": {"content": [t("Mais resumo.")]}},
        ]);
        // A chapter with a second-level heading: textual headings of every
        // level stay in the summary.
        let chapter = json!([
            {"t": "Heading", "c": {"level": 1, "content": [t("Método")]}},
            {"t": "Heading", "c": {"level": 2, "content": [t("Amostra")]}},
        ]);
        let sections = [
            section(Role::Resumo, "Resumo", 0, &resumo),
            chapter_section(&chapter),
        ];
        let reference = vec![Styled {
            text: "SILVA, A. Obra. 2020.".into(),
            ..Styled::default()
        }];
        let built = build(&details(), &sections, &HashMap::new(), &[reference]);
        let mut files = parts(&built);
        let doc = files.remove("word/document.xml").expect("a document");
        let styles = files.remove("word/styles.xml").expect("styles");
        assert!(doc.contains(r#" TOC \o &quot;1-5&quot; \h \z \u "#));
        assert!(doc.contains(">Contexto<"));
        let picked = summary_picks(&doc, &styles);
        assert!(picked.iter().any(|p| p.ends_with("Método")), "{picked:?}");
        assert!(picked.iter().any(|p| p.ends_with("Amostra")), "{picked:?}");
        assert!(paragraph_with(&doc, ">Amostra<").contains(r#"<w:pStyle w:val="Heading2"/>"#));
        assert!(picked.iter().any(|p| p == "REFERÊNCIAS"), "{picked:?}");
        assert!(
            !picked
                .iter()
                .any(|p| p.contains("Contexto") || p == "RESUMO"),
            "{picked:?}"
        );
    }

    #[test]
    fn the_total_of_pages_is_the_number_of_the_last_page() {
        let t = |text: &str| json!({"t": "Text", "c": text});
        let body = json!([
            {"t": "Para", "c": {"content": [t("página "), {"t": "CurrentPage"}, t(" de "), {"t": "TotalPages"}]}},
            {"t": "Para", "c": {"content": [t("Fim do texto.")]}},
        ]);
        let doc = chapter_doc(&details(), &body);
        // NUMPAGES would count the cover and the unnumbered pages.
        assert!(!doc.contains("NUMPAGES"));
        assert!(doc.contains(" PAGEREF _qnFim "));
        assert_eq!(doc.matches(r#"w:name="_qnFim""#).count(), 1);
        // The mark sits in the last paragraph with text, adding none.
        let mark = doc.find(r#"w:name="_qnFim""#).unwrap_or(0);
        let last_text = doc.rfind("</w:t>").unwrap_or(0);
        assert_eq!(doc[..mark].rfind("<w:p>"), doc[..last_text].rfind("<w:p>"));
        assert!(mark > last_text);
    }

    #[test]
    fn a_text_that_ends_in_a_table_is_counted_to_its_end() {
        let cell = |t: &str| json!([{"t": "Text", "c": t}]);
        let body = json!([
            {"t": "Para", "c": {"content": [{"t": "Text", "c": "Antes."}]}},
            {"t": "Table", "c": {"aligns": [], "head": [cell("Item")], "rows": [[cell("último")]]}},
        ]);
        let doc = chapter_doc(&details(), &body);
        let mark = doc.find(r#"w:name="_qnFim""#).expect("the end mark");
        // Inside the table, after its last cell's text: a table running
        // onto another page still counts that page.
        let table = doc.rfind("<w:tbl>").unwrap_or(usize::MAX);
        assert!(table < mark && mark < doc.rfind("</w:tbl>").unwrap_or(0));
        assert!(doc.find(">último<").is_some_and(|text| text < mark));
    }

    #[test]
    fn tables_never_touch_and_a_wide_one_keeps_every_cell() {
        let cell = |t: String| json!([{"t": "Text", "c": t}]);
        let table = |n: usize, tag: &str| {
            json!({"t": "Table", "c": {"aligns": [],
                "head": (0..n).map(|i| cell(format!("h{i}"))).collect::<Vec<_>>(),
                "rows": [(0..n).map(|i| cell(format!("{tag}{i}"))).collect::<Vec<_>>()]}})
        };
        let body = json!([table(2, "a"), table(2, "b"), table(130, "w")]);
        let doc = chapter_doc(&details(), &body);
        // Word joins tables with nothing between them.
        assert!(!doc.contains("</w:tbl><w:tbl>"));
        // 130 columns go as three tables of 44, 44 and 42 (Word takes 63
        // at most), with every cell kept.
        // Body tables span the text width; the pre-textual frame does not.
        assert_eq!(
            doc.matches(r#"<w:tblW w:w="5000" w:type="pct"/>"#).count(),
            5
        );
        let widest = doc
            .split("<w:tblGrid>")
            .skip(1)
            .map(|t| {
                t.split("</w:tblGrid>")
                    .next()
                    .unwrap_or("")
                    .matches("<w:gridCol")
                    .count()
            })
            .max();
        assert_eq!(widest, Some(44));
        for i in 0..130 {
            assert!(doc.contains(&format!(">w{i}<")), "w{i} lost");
        }
    }

    #[test]
    fn a_cover_with_no_institution_starts_on_the_unit() {
        let mut no_institution = details();
        no_institution.institution = " ".into();
        let doc = chapter_doc(&no_institution, &para("Texto."));
        let cover = paragraph_with(&doc, "PROGRAMA DE PÓS-GRADUAÇÃO EM EXEMPLOS");
        assert!(
            !cover.contains("<w:br/>"),
            "blank line above the unit: {cover}"
        );
    }

    #[test]
    fn a_tree_too_deep_stops_without_overflowing() {
        let mut node = json!({"t": "Text", "c": "fundo"});
        for _ in 0..(MAX_DEPTH * 3) {
            node = json!({"t": "Emph", "c": [node]});
        }
        let body = json!([{"t": "Para", "c": {"content": [node]}}]);
        chapter_doc(&details(), &body);
    }
}
