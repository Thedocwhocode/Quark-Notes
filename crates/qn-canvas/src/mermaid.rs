//! Mermaid flowcharts turned into canvas elements.
//!
//! Mermaid is how a model (or a person) writes a diagram in plain text. This
//! module reads the flowchart part of it, checks every line against a few
//! firm limits, and lays the result out as ordinary shapes, text and arrows.
//! What comes out is no different from what a person draws: each piece can
//! be moved, restyled or deleted. Think of a sewing pattern: the text says
//! which pieces there are and which seams join them; here they are cut and
//! laid on the table, and from then on they are fabric like any other.
//!
//! Only flowcharts (`flowchart` / `graph`) are read. Anything the parser does
//! not know is refused with the line it stopped at, never guessed at, so a
//! model's answer either becomes the diagram it describes or is sent back.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::geom::{Pt, Rect, pt};
use crate::model::{Arrowhead, Element, Kind, StrokeStyle, Style, TextAlign};
use crate::render::text_size;

/// Longest text read, in bytes.
pub const MAX_INPUT: usize = 20_000;
/// Most boxes in one diagram; past this it stops being readable.
pub const MAX_NODES: usize = 60;
/// Most arrows in one diagram.
pub const MAX_EDGES: usize = 120;
/// Longest label on a box or an arrow, in characters.
pub const MAX_LABEL: usize = 120;

/// Which way the diagram flows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Down,
    Up,
    Right,
    Left,
}

/// The outline of a box. Mermaid has more; each maps to the nearest of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Box,
    Ellipse,
    Diamond,
}

/// How an arrow is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Solid,
    Dotted,
    Thick,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub shape: Shape,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    /// Index into [`Diagram::nodes`].
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
    pub line: Line,
    pub start: Option<Arrowhead>,
    pub end: Option<Arrowhead>,
}

/// A flowchart that passed every check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagram {
    pub direction: Direction,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// Why a text was not turned into a diagram.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No box at all.
    Empty,
    /// More than [`MAX_INPUT`] bytes.
    TooLong,
    /// Another kind of Mermaid diagram (the word that names it).
    NotFlowchart(String),
    /// A line the parser does not understand, and its number from 1.
    Syntax {
        line: usize,
        text: String,
    },
    TooManyNodes,
    TooManyEdges,
    /// A label longer than [`MAX_LABEL`] characters.
    LabelTooLong {
        line: usize,
    },
    /// The board is in the middle of something (a drag, a text being
    /// typed), so nothing was added. The text is fine; try again.
    Busy,
    /// A `subgraph` that is never closed with `end`, and the line that
    /// opened it: a reply cut off midway, most likely.
    Unclosed {
        line: usize,
    },
}

impl Problem {
    /// A stable name the window turns into a sentence in its own language.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::Empty => "diagram_empty",
            Problem::TooLong => "diagram_too_long",
            Problem::NotFlowchart(_) => "diagram_not_flowchart",
            Problem::Syntax { .. } => "diagram_syntax",
            Problem::TooManyNodes => "diagram_too_many_nodes",
            Problem::TooManyEdges => "diagram_too_many_edges",
            Problem::LabelTooLong { .. } => "diagram_label_too_long",
            Problem::Busy => "diagram_busy",
            Problem::Unclosed { .. } => "diagram_unclosed",
        }
    }

    /// The line it is about, counted from 1, when there is one.
    pub fn line(&self) -> Option<usize> {
        match self {
            Problem::Syntax { line, .. }
            | Problem::LabelTooLong { line }
            | Problem::Unclosed { line } => Some(*line),
            _ => None,
        }
    }
}

/// In English, for the model: it is told what to fix when it tries again.
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Empty => write!(f, "it has no nodes"),
            Problem::TooLong => write!(f, "it is longer than {MAX_INPUT} bytes"),
            Problem::NotFlowchart(w) => {
                write!(
                    f,
                    "it is a {w}, but only `flowchart TD` diagrams are accepted"
                )
            }
            Problem::Syntax { line, text } => write!(f, "line {line} cannot be read: {text}"),
            Problem::TooManyNodes => write!(f, "it has more than {MAX_NODES} nodes"),
            Problem::TooManyEdges => write!(f, "it has more than {MAX_EDGES} links"),
            Problem::LabelTooLong { line } => {
                write!(
                    f,
                    "a label on line {line} is longer than {MAX_LABEL} characters"
                )
            }
            Problem::Busy => write!(f, "the board is busy"),
            Problem::Unclosed { line } => {
                write!(f, "the subgraph opened on line {line} has no `end`")
            }
        }
    }
}

impl std::error::Error for Problem {}

/// Words that open the other kinds of Mermaid diagram.
const OTHER_DIAGRAMS: &[&str] = &[
    "sequenceDiagram",
    "classDiagram",
    "classDiagram-v2",
    "stateDiagram",
    "stateDiagram-v2",
    "erDiagram",
    "gantt",
    "pie",
    "journey",
    "gitGraph",
    "mindmap",
    "timeline",
    "quadrantChart",
    "requirementDiagram",
    "C4Context",
    "C4Container",
    "C4Component",
    "C4Dynamic",
    "C4Deployment",
    "zenuml",
    "kanban",
];

/// Lines that only style or annotate; the diagram is the same without them.
const IGNORED: &[&str] = &[
    "direction",
    "classDef",
    "class",
    "style",
    "linkStyle",
    "click",
    "accTitle",
    "accDescr",
];

/// Reads a Mermaid flowchart. Subgraphs are read for their boxes and arrows;
/// the frame around them is left out. Styling lines are skipped.
pub fn parse(src: &str) -> Result<Diagram, Problem> {
    if src.len() > MAX_INPUT {
        return Err(Problem::TooLong);
    }
    let mut p = Parser::default();
    let mut direction = Direction::Down;
    let mut header_seen = false;
    // Each open `subgraph`, by the line that opened it; and the names of
    // all of them, which no arrow may point at (see below).
    let mut open: Vec<usize> = Vec::new();
    let mut groups: Vec<(String, usize)> = Vec::new();
    // Text copied from a page often comes in a ```mermaid fence, or with a
    // `---` block of settings on top. Both are passed over, and lines keep
    // their numbers.
    let mut before_first = true;
    let mut fence: Option<(char, usize)> = None;
    let mut settings = false;
    for (n, raw) in src.lines().enumerate() {
        let line = n + 1;
        let trimmed = raw.trim();
        if settings {
            settings = trimmed != "---";
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with("%%") {
            continue;
        }
        if before_first
            && fence.is_none()
            && let Some(f) = fence_open(trimmed)
        {
            fence = Some(f);
            continue;
        }
        // Only the fence that matches the opening one ends the text: same
        // mark, at least as long, nothing after it. A ``` line inside a
        // ```` fence is still text, as in Markdown.
        if fence.is_some_and(|f| fence_closes(trimmed, f)) {
            break;
        }
        if before_first && trimmed == "---" {
            settings = true;
            continue;
        }
        before_first = false;
        for stmt in split_statements(trimmed) {
            let stmt = stmt.trim();
            if stmt.is_empty() {
                continue;
            }
            let first = stmt.split_whitespace().next().unwrap_or("");
            if !header_seen {
                header_seen = true;
                if let Some(d) = header(stmt, line)? {
                    direction = d;
                    continue;
                }
            }
            let word = first.trim_end_matches(':');
            if word == "subgraph" {
                open.push(line);
                if let Some(id) = subgraph_id(&stmt[first.len()..]) {
                    groups.push((id.to_owned(), line));
                }
                continue;
            }
            if word == "end" {
                // One `end` too many closes nothing: a mistake, not a box.
                if open.pop().is_none() {
                    return Err(syntax(line, stmt));
                }
                continue;
            }
            if IGNORED.contains(&word) {
                continue;
            }
            p.statement(stmt, line)?;
        }
    }
    // A subgraph still open at the end is a reply cut short, or a text
    // copied in part: what is there is not the whole drawing.
    if let Some(&line) = open.first() {
        return Err(Problem::Unclosed { line });
    }
    // In Mermaid `S --> C` with `subgraph S` links the whole group. The
    // board has no group to point at, and a lone box named S beside it
    // would say something else, so the text is sent back instead.
    for (id, _) in &groups {
        if let Some(&k) = p.index.get(id) {
            let line = p.seen[k].0;
            return Err(Problem::Syntax {
                line,
                text: format!("{id} is a subgraph; link to the boxes inside it instead"),
            });
        }
    }
    // A box with no label of its own shows its id, and that text is held
    // to the same limit as any label. Checked at the end, since a later
    // definition may still give the box a short label.
    for (node, &(_, label_line)) in p.nodes.iter().zip(&p.seen) {
        if node.label.chars().count() > MAX_LABEL {
            return Err(Problem::LabelTooLong { line: label_line });
        }
    }
    if p.nodes.is_empty() {
        return Err(Problem::Empty);
    }
    Ok(Diagram {
        direction,
        nodes: p.nodes,
        edges: p.edges,
    })
}

/// The first line: `flowchart LR` and the like. `None` when the text starts
/// straight away with boxes, which a model sometimes does.
fn header(stmt: &str, line: usize) -> Result<Option<Direction>, Problem> {
    let mut words = stmt.split_whitespace();
    let first = words.next().unwrap_or("");
    if OTHER_DIAGRAMS.contains(&first) || first.ends_with("-beta") {
        return Err(Problem::NotFlowchart(first.to_owned()));
    }
    if !matches!(first, "flowchart" | "graph" | "flowchart-elk") {
        return Ok(None);
    }
    let dir = match words.next() {
        None | Some("TD" | "TB") => Direction::Down,
        Some("BT") => Direction::Up,
        Some("LR") => Direction::Right,
        Some("RL") => Direction::Left,
        Some(_) => return Err(syntax(line, stmt)),
    };
    if words.next().is_some() {
        return Err(syntax(line, stmt));
    }
    Ok(Some(dir))
}

/// A syntax problem at `line`, quoting up to 60 characters of the statement.
fn syntax(line: usize, stmt: &str) -> Problem {
    let text: String = stmt.chars().take(60).collect();
    Problem::Syntax { line, text }
}

/// A line that opens a Markdown code fence: three or more ` or ~, then
/// perhaps a word such as `mermaid`. The mark and how many of it.
fn fence_open(line: &str) -> Option<(char, usize)> {
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = line.chars().take_while(|&c| c == mark).count();
    (n >= 3).then_some((mark, n))
}

/// Whether `line` closes a fence opened with `fence`: the same mark, at
/// least as many of it, and nothing else.
fn fence_closes(line: &str, (mark, n): (char, usize)) -> bool {
    let t = line.trim();
    t.chars().count() >= n && t.chars().all(|c| c == mark)
}

/// The name a `subgraph` line gives its group, when it gives one that an
/// arrow could use: `subgraph S` or `subgraph S [Title]`. A title alone
/// (`subgraph "Fase 1"`, `subgraph Fase um`) names no box anyone would
/// write.
fn subgraph_id(rest: &str) -> Option<&str> {
    let rest = rest.trim_start();
    let end = rest
        .char_indices()
        .find(|&(_, c)| !is_id_char(c))
        .map_or(rest.len(), |(i, _)| i);
    let (id, after) = rest.split_at(end);
    let after = after.trim_start();
    (!id.is_empty() && (after.is_empty() || after.starts_with('['))).then_some(id)
}

/// Splits a line at `;` outside labels and quotes.
fn split_statements(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quoted = false;
    let mut piped = false;
    let mut start = 0;
    let mut prev = ' ';
    for (i, c) in line.char_indices() {
        let after = std::mem::replace(&mut prev, c);
        match c {
            '"' => quoted = !quoted,
            '[' | '(' | '{' if !quoted => depth += 1,
            // `A>flag; text]` opens with `>` right after the id. The `>`
            // of an arrow (`-->`, `==>`) follows a dash or `=` instead.
            '>' if !quoted && !piped && is_id_char(after) => depth += 1,
            // Never below zero: `A>flag]` closes a bracket it never opened.
            ']' | ')' | '}' if !quoted => depth = (depth - 1).max(0),
            // `-->|a; b|`: a label between bars keeps its semicolon.
            '|' if !quoted && depth <= 0 => piped = !piped,
            ';' if !quoted && !piped && depth <= 0 => {
                out.push(&line[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&line[start..]);
    out
}

#[derive(Default)]
struct Parser {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    index: HashMap<String, usize>,
    /// For each box: the line it first appeared on, and the line its
    /// label (or its id, standing in) came from.
    seen: Vec<(usize, usize)>,
}

struct Link {
    label: Option<String>,
    line: Line,
    start: Option<Arrowhead>,
    end: Option<Arrowhead>,
}

/// A cursor over one statement.
struct Scan<'a> {
    c: Vec<char>,
    i: usize,
    stmt: &'a str,
    line: usize,
}

impl Scan<'_> {
    /// The character under the cursor.
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }

    /// The character `k` places after the cursor.
    fn at(&self, k: usize) -> Option<char> {
        self.c.get(self.i + k).copied()
    }

    /// Whether the text at the cursor starts with `s`.
    fn starts(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(k, ch)| self.at(k) == Some(ch))
    }

    /// Moves the cursor past spaces.
    fn ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    /// Whether the cursor is at the end of the statement.
    fn done(&self) -> bool {
        self.i >= self.c.len()
    }

    /// A syntax problem about this statement.
    fn fail(&self) -> Problem {
        syntax(self.line, self.stmt)
    }

    /// Moves past a run of `ch` and says how many there were.
    fn count(&mut self, ch: char) -> usize {
        let from = self.i;
        while self.peek() == Some(ch) {
            self.i += 1;
        }
        self.i - from
    }

    /// Reads up to (not including) `end`, leaving the cursor after it.
    fn until(&mut self, end: &str) -> Option<String> {
        let from = self.i;
        while !self.done() {
            if self.starts(end) {
                let s: String = self.c[from..self.i].iter().collect();
                self.i += end.chars().count();
                return Some(s);
            }
            self.i += 1;
        }
        self.i = from;
        None
    }
}

/// Whether `c` can be part of a node id (letters, digits, `_`).
fn is_id_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Parser {
    /// Reads one statement: a group of nodes, then any number of links each
    /// followed by another group, adding an edge from every node on the left
    /// to every node on the right.
    fn statement(&mut self, stmt: &str, line: usize) -> Result<(), Problem> {
        let mut s = Scan {
            c: stmt.chars().collect(),
            i: 0,
            stmt,
            line,
        };
        s.ws();
        let mut left = self.group(&mut s)?;
        loop {
            s.ws();
            if s.done() {
                return Ok(());
            }
            let link = Self::link(&mut s)?.ok_or_else(|| s.fail())?;
            s.ws();
            let right = self.group(&mut s)?;
            for &a in &left {
                for &b in &right {
                    if self.edges.len() == MAX_EDGES {
                        return Err(Problem::TooManyEdges);
                    }
                    self.edges.push(Edge {
                        from: a,
                        to: b,
                        label: link.label.clone(),
                        line: link.line,
                        start: link.start,
                        end: link.end,
                    });
                }
            }
            left = right;
        }
    }

    /// `A`, `A[text]` or `A & B[text] & C`.
    fn group(&mut self, s: &mut Scan<'_>) -> Result<Vec<usize>, Problem> {
        let mut out = vec![self.node(s)?];
        loop {
            let back = s.i;
            s.ws();
            if s.peek() == Some('&') {
                s.i += 1;
                s.ws();
                out.push(self.node(s)?);
            } else {
                s.i = back;
                return Ok(out);
            }
        }
    }

    /// Reads one node id with its optional shape and text (and skips a
    /// `:::class`), adding the node the first time it appears; returns its index.
    fn node(&mut self, s: &mut Scan<'_>) -> Result<usize, Problem> {
        let from = s.i;
        while s.peek().is_some_and(is_id_char) {
            s.i += 1;
        }
        if s.i == from {
            return Err(s.fail());
        }
        let id: String = s.c[from..s.i].iter().collect();
        let shape = Self::shape(s)?;
        // `A:::name` gives the box a style class; the class is left out.
        if s.starts(":::") {
            s.i += 3;
            while s.peek().is_some_and(|c| is_id_char(c) || c == '-') {
                s.i += 1;
            }
        }
        let at = match self.index.get(&id) {
            Some(&k) => k,
            None => {
                if self.nodes.len() == MAX_NODES {
                    return Err(Problem::TooManyNodes);
                }
                self.nodes.push(Node {
                    id: id.clone(),
                    label: id.clone(),
                    shape: Shape::Box,
                });
                self.seen.push((s.line, s.line));
                self.index.insert(id, self.nodes.len() - 1);
                self.nodes.len() - 1
            }
        };
        // As in Mermaid, the last definition of a box wins. An empty label
        // would leave a box with nothing in it: the id stands in.
        if let Some((label, shape)) = shape {
            self.nodes[at].label = if label.is_empty() {
                self.nodes[at].id.clone()
            } else {
                label
            };
            self.nodes[at].shape = shape;
            self.seen[at].1 = s.line;
        }
        Ok(at)
    }

    /// The outline and label right after an id, if there is one.
    fn shape(s: &mut Scan<'_>) -> Result<Option<(String, Shape)>, Problem> {
        // Longest opener first, so `((` is not read as `(`.
        const SHAPES: &[(&str, &[&str], Shape)] = &[
            ("(((", &[")))"], Shape::Ellipse),
            ("((", &["))"], Shape::Ellipse),
            ("([", &["])"], Shape::Box),
            ("[[", &["]]"], Shape::Box),
            ("[(", &[")]"], Shape::Box),
            ("[/", &["/]", "\\]"], Shape::Box),
            ("[\\", &["\\]", "/]"], Shape::Box),
            ("{{", &["}}"], Shape::Diamond),
            ("{", &["}"], Shape::Diamond),
            ("[", &["]"], Shape::Box),
            ("(", &[")"], Shape::Box),
            (">", &["]"], Shape::Box),
        ];
        let Some(&(open, closes, shape)) = SHAPES.iter().find(|(o, _, _)| s.starts(o)) else {
            return Ok(None);
        };
        s.i += open.chars().count();
        let text = if s.peek() == Some('"') {
            s.i += 1;
            let t = s.until("\"").ok_or_else(|| s.fail())?;
            closes
                .iter()
                .find(|c| s.starts(c))
                .map(|c| s.i += c.chars().count())
                .ok_or_else(|| s.fail())?;
            t
        } else {
            // The nearest of the closers that may end this outline.
            let rest: String = s.c[s.i..].iter().collect();
            let (at, close) = closes
                .iter()
                .filter_map(|c| rest.find(c).map(|k| (k, *c)))
                .min_by_key(|(k, _)| *k)
                .ok_or_else(|| s.fail())?;
            let t = rest[..at].to_owned();
            s.i += t.chars().count() + close.chars().count();
            t
        };
        let label = clean_label(&text);
        if label.chars().count() > MAX_LABEL {
            return Err(Problem::LabelTooLong { line: s.line });
        }
        Ok(Some((label, shape)))
    }

    /// A link such as `-->`, `-.->`, `==>`, `---`, `-- text -->` or
    /// `-->|text|`. `None` when the cursor is not at one.
    fn link(s: &mut Scan<'_>) -> Result<Option<Link>, Problem> {
        let back = s.i;
        let mut start = None;
        if s.peek() == Some('<') {
            start = Some(Arrowhead::Arrow);
            s.i += 1;
        } else if matches!(s.peek(), Some('o' | 'x'))
            && (s.starts_at(1, "--") || s.starts_at(1, "=="))
        {
            start = Some(head_of(s.peek().unwrap_or('o')));
            s.i += 1;
        }
        let (line, mut label) = match s.peek() {
            Some('-') => {
                let n = s.count('-');
                if n == 1 && s.peek() == Some('.') {
                    s.count('.');
                    if s.peek().is_some_and(char::is_whitespace) {
                        // `-. text .->`
                        let t = s.until(".-").ok_or_else(|| s.fail())?;
                        s.count('-');
                        (Line::Dotted, Some(t))
                    } else if s.peek() == Some('-') {
                        s.i += 1;
                        (Line::Dotted, None)
                    } else {
                        return Err(s.fail());
                    }
                } else if n == 2 && s.peek().is_some_and(char::is_whitespace) {
                    // `-- text -->`, or a link with nothing after `--`.
                    let t = s.until("--").ok_or_else(|| s.fail())?;
                    s.count('-');
                    (Line::Solid, Some(t))
                } else if let Some(t) = (n == 2).then(|| label_run(s, "--")).flatten() {
                    // `--text-->`: the same, written without spaces.
                    s.count('-');
                    (Line::Solid, Some(t))
                } else if n >= 3 || (n == 2 && matches!(s.peek(), Some('>' | 'o' | 'x'))) {
                    (Line::Solid, None)
                } else {
                    s.i = back;
                    return Ok(None);
                }
            }
            Some('=') => {
                let n = s.count('=');
                if n == 2 && s.peek().is_some_and(char::is_whitespace) {
                    let t = s.until("==").ok_or_else(|| s.fail())?;
                    s.count('=');
                    (Line::Thick, Some(t))
                } else if let Some(t) = (n == 2).then(|| label_run(s, "==")).flatten() {
                    s.count('=');
                    (Line::Thick, Some(t))
                } else if n >= 3 || (n == 2 && matches!(s.peek(), Some('>' | 'o' | 'x'))) {
                    (Line::Thick, None)
                } else {
                    s.i = back;
                    return Ok(None);
                }
            }
            _ => {
                s.i = back;
                return Ok(None);
            }
        };
        let end = match s.peek() {
            Some('>') => {
                s.i += 1;
                Some(Arrowhead::Arrow)
            }
            // `--o B` ends in a dot, but `--oB` would run into the id.
            Some(c @ ('o' | 'x')) if !s.at(1).is_some_and(is_id_char) => {
                s.i += 1;
                Some(head_of(c))
            }
            _ => None,
        };
        s.ws();
        if s.peek() == Some('|') {
            s.i += 1;
            label = Some(s.until("|").ok_or_else(|| s.fail())?);
        }
        let label = label.map(|t| clean_label(&t)).filter(|t| !t.is_empty());
        if label
            .as_ref()
            .is_some_and(|t| t.chars().count() > MAX_LABEL)
        {
            return Err(Problem::LabelTooLong { line: s.line });
        }
        Ok(Some(Link {
            label,
            line,
            start,
            end,
        }))
    }
}

impl Scan<'_> {
    /// Whether the text `k` places after the cursor starts with `pat`.
    fn starts_at(&self, k: usize, pat: &str) -> bool {
        pat.chars()
            .enumerate()
            .all(|(j, ch)| self.at(k + j) == Some(ch))
    }
}

/// After `--` (or `==`) with no space: a label running up to the next
/// `--`, as in `--text-->`. Not when what follows is an end mark (`-->`,
/// `--o B`, `--x B`), and not when no second `--` comes.
fn label_run(s: &mut Scan<'_>, close: &str) -> Option<String> {
    let c = s.peek()?;
    let end_mark = c == '>' || (matches!(c, 'o' | 'x') && !s.at(1).is_some_and(is_id_char));
    if end_mark || c.is_whitespace() || c == '|' {
        return None;
    }
    s.until(close)
}

/// The arrowhead an end mark stands for: `x` a bar, `o` a dot.
fn head_of(c: char) -> Arrowhead {
    if c == 'x' {
        Arrowhead::Bar
    } else {
        Arrowhead::Dot
    }
}

/// Quotes, `<br>` and Mermaid's `#quot;` entities turned into plain text.
fn clean_label(t: &str) -> String {
    let mut s = t.trim().to_owned();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s = s[1..s.len() - 1].to_owned();
    }
    if s.len() >= 2 && s.starts_with('`') && s.ends_with('`') {
        s = s[1..s.len() - 1].to_owned();
    }
    for br in ["<br/>", "<br />", "<br>", "<BR>", "\\n"] {
        s = s.replace(br, "\n");
    }
    for (from, to) in [
        ("#quot;", "\""),
        ("#amp;", "&"),
        ("#lt;", "<"),
        ("#gt;", ">"),
        ("#35;", "#"),
    ] {
        s = s.replace(from, to);
    }
    s.lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

// ---- layout ----

/// Space between rows (or columns, left to right) of boxes.
const RANK_GAP: f64 = 90.0;
/// Space between boxes in the same row.
const NODE_GAP: f64 = 60.0;
const PAD_X: f64 = 24.0;
const PAD_Y: f64 = 16.0;
const MIN_W: f64 = 120.0;
const MIN_H: f64 = 60.0;

/// Fresh ids and seeds, one pair per element or group.
pub type Ids<'a> = dyn FnMut() -> (String, u64) + 'a;

/// Lays `d` out as canvas elements centred on the origin, in the look of
/// `style`. Each box and its label share a group, and so do an arrow and
/// its label, so they move together. Arrows come first, so they are drawn
/// under the boxes.
pub fn layout(
    d: &Diagram,
    style: &Style,
    measure: &dyn Fn(&str, &str) -> f64,
    ids: &mut Ids<'_>,
) -> Vec<Element> {
    let n = d.nodes.len();
    // Labels first: their size sets the size of each box.
    let mut labels: Vec<Element> = d
        .nodes
        .iter()
        .map(|node| text_element(&node.label, style, style.font_size, measure, ids))
        .collect();
    let sizes: Vec<Pt> = d
        .nodes
        .iter()
        .zip(&labels)
        .map(|(node, t)| box_size(node.shape, t.width, t.height))
        .collect();
    let rank = ranks(n, &d.edges);
    let layers = order(n, &d.edges, &rank);
    let (centers, frame) = place(d.direction, &layers, &sizes);

    let mut arrows = Vec::new();
    let mut edge_labels = Vec::new();
    let mut router = Router {
        d,
        rank: &rank,
        centers: &centers,
        sizes: &sizes,
        frame: &frame,
        straight: HashSet::new(),
        lanes: Vec::new(),
        runs: Vec::new(),
        loops: HashMap::new(),
    };
    for e in &d.edges {
        let (gid, _) = ids();
        let label = e
            .label
            .as_ref()
            .map(|l| text_element(l, style, style.font_size * 0.8, measure, ids));
        let points = router.route(e, label.as_ref().map(|t| pt(t.width, t.height)));
        let mut arrow = arrow_element(&points, e, style, ids);
        if let Some(mut t) = label {
            if e.from == e.to {
                // Just outside the far side of its own ring.
                let far = (points[1] + points[2]) * 0.5;
                let at = pt(far.x + t.width / 2.0 + 4.0, far.y);
                t.x = at.x - t.width / 2.0;
                t.y = at.y - t.height / 2.0;
            }
            arrow.group_ids = vec![gid.clone()];
            t.group_ids = vec![gid];
            edge_labels.push((arrows.len(), e.from == e.to, t));
        }
        arrows.push(arrow);
    }
    // Labels go on once every arrow is in place, so each can be put where
    // no line runs through it, not only its own.
    let boxes: Vec<Rect> = centers
        .iter()
        .zip(&sizes)
        .map(|(c, s)| Rect::from_points(*c - *s * 0.5, *c + *s * 0.5))
        .collect();
    let mut placed: Vec<Rect> = edge_labels
        .iter()
        .filter(|(_, ring, _)| *ring)
        .map(|(_, _, t)| t.world_bounds())
        .collect();
    let edge_labels: Vec<Element> = edge_labels
        .into_iter()
        .map(|(k, ring, mut t)| {
            if !ring {
                let place = |w: f64, h: f64| {
                    place_label(&arrows[k], w, h, &frame, &arrows, &boxes, &placed)
                };
                let mut at = place(t.width, t.height);
                // A label too long for any clear spot is folded onto two or
                // three lines, which fits between lines a single one cannot.
                if at.is_err() {
                    let text = t.text.clone().unwrap_or_default();
                    let size = t.font_size.unwrap_or(style.font_size);
                    let font = t.font();
                    for lines in 2..=3 {
                        let Some(folded) = fold(&text, lines, &|l| measure(&font, l)) else {
                            break;
                        };
                        let (w, h) = text_size(&folded, size, &|l| measure(&font, l));
                        if let Ok(c) = place(w, h) {
                            (t.text, t.width, t.height) = (Some(folded), w, h);
                            at = Ok(c);
                            break;
                        }
                    }
                }
                let at = at.unwrap_or_else(|first| first);
                t.x = at.x - t.width / 2.0;
                t.y = at.y - t.height / 2.0;
                placed.push(t.world_bounds());
            }
            t
        })
        .collect();
    let mut shapes = Vec::with_capacity(n);
    for (k, node) in d.nodes.iter().enumerate() {
        let (gid, _) = ids();
        let (id, seed) = ids();
        let kind = match node.shape {
            Shape::Box => Kind::Rectangle,
            Shape::Ellipse => Kind::Ellipse,
            Shape::Diamond => Kind::Diamond,
        };
        let size = sizes[k];
        let c = centers[k];
        let mut shape = Element::new(id, kind, c - size * 0.5, style, seed);
        shape.width = size.x;
        shape.height = size.y;
        shape.group_ids = vec![gid.clone()];
        let label = &mut labels[k];
        label.x = c.x - label.width / 2.0;
        label.y = c.y - label.height / 2.0;
        label.group_ids = vec![gid];
        shapes.push(shape);
    }
    let mut out: Vec<Element> = arrows
        .into_iter()
        .chain(edge_labels)
        .chain(shapes)
        .chain(labels)
        .collect();
    // Centred on the origin, so the caller only adds where it goes.
    if let Some(b) = out.iter().map(Element::world_bounds).reduce(Rect::union) {
        let c = b.center();
        for e in &mut out {
            e.x -= c.x;
            e.y -= c.y;
        }
    }
    out
}

/// A centered text element of `size`, measured to fit its text.
pub(crate) fn text_element(
    text: &str,
    style: &Style,
    size: f64,
    measure: &dyn Fn(&str, &str) -> f64,
    ids: &mut Ids<'_>,
) -> Element {
    let (id, seed) = ids();
    let mut t = Element::new(id, Kind::Text, pt(0.0, 0.0), style, seed);
    t.font_size = Some(size);
    t.text_align = Some(TextAlign::Center);
    let font = t.font();
    let (w, h) = text_size(text, size, &|l| measure(&font, l));
    t.text = Some(text.to_owned());
    t.width = w;
    t.height = h;
    t
}

/// The outline around a label of `w` by `h`.
pub(crate) fn box_size(shape: Shape, w: f64, h: f64) -> Pt {
    let (w, h) = (w + 2.0 * PAD_X, h + 2.0 * PAD_Y);
    match shape {
        Shape::Box => pt(w.max(MIN_W), h.max(MIN_H)),
        // An ellipse holds a box about 1/√2 of its size.
        Shape::Ellipse => pt((w * 1.42).max(MIN_W), (h * 1.42).max(MIN_H + 10.0)),
        // A diamond holds a box about half its width and height.
        Shape::Diamond => pt((w * 1.9).max(MIN_W + 20.0), (h * 1.9).max(MIN_H + 20.0)),
    }
}

/// Rank of each node: the longest path to it from a node with nothing
/// before it. Links that close a loop are left out of the count, or there
/// would be no first node.
fn ranks(n: usize, edges: &[Edge]) -> Vec<usize> {
    let mut out_edges: Vec<Vec<usize>> = vec![Vec::new(); n];
    for e in edges {
        if e.from != e.to {
            out_edges[e.from].push(e.to);
        }
    }
    // Depth-first search marks the links that point back up the path.
    let mut state = vec![0u8; n]; // 0 new, 1 on the path, 2 done
    let mut forward: Vec<Vec<usize>> = vec![Vec::new(); n];
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        state[root] = 1;
        while let Some(top) = stack.last_mut() {
            let v = top.0;
            let next = out_edges[v].get(top.1).copied();
            top.1 += 1;
            if let Some(w) = next {
                match state[w] {
                    0 => {
                        forward[v].push(w);
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    2 => forward[v].push(w),
                    _ => {} // back up the path: a loop
                }
            } else {
                state[v] = 2;
                stack.pop();
            }
        }
    }
    // Longest path over what is left, in topological order.
    let mut indeg = vec![0usize; n];
    for out in &forward {
        for &w in out {
            indeg[w] += 1;
        }
    }
    let mut rank = vec![0usize; n];
    let mut queue: Vec<usize> = (0..n).filter(|&v| indeg[v] == 0).collect();
    let mut head = 0;
    while head < queue.len() {
        let v = queue[head];
        head += 1;
        for &w in &forward[v] {
            rank[w] = rank[w].max(rank[v] + 1);
            indeg[w] -= 1;
            if indeg[w] == 0 {
                queue.push(w);
            }
        }
    }
    rank
}

/// Nodes in rows by rank, each row ordered so that links cross less: a few
/// passes that move every node toward the average place of its neighbours
/// in the row before (then after).
fn order(n: usize, edges: &[Edge], rank: &[usize]) -> Vec<Vec<usize>> {
    let rows = rank.iter().copied().max().map_or(0, |m| m + 1);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); rows];
    for v in 0..n {
        layers[rank[v]].push(v);
    }
    let mut pos = vec![0.0f64; n];
    let set_pos = |layers: &[Vec<usize>], pos: &mut [f64]| {
        for row in layers {
            for (i, &v) in row.iter().enumerate() {
                pos[v] = i as f64;
            }
        }
    };
    set_pos(&layers, &mut pos);
    for pass in 0..4 {
        let down = pass % 2 == 0;
        let range: Vec<usize> = if down {
            (1..rows).collect()
        } else {
            (0..rows.saturating_sub(1)).rev().collect()
        };
        for r in range {
            let neighbour_rank = if down { r - 1 } else { r + 1 };
            let mut keyed: Vec<(f64, usize)> = layers[r]
                .iter()
                .map(|&v| {
                    let near: Vec<f64> = edges
                        .iter()
                        .filter_map(|e| {
                            let other = if e.to == v {
                                e.from
                            } else if e.from == v {
                                e.to
                            } else {
                                return None;
                            };
                            (rank[other] == neighbour_rank).then_some(pos[other])
                        })
                        .collect();
                    let key = if near.is_empty() {
                        pos[v]
                    } else {
                        near.iter().sum::<f64>() / near.len() as f64
                    };
                    (key, v)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            layers[r] = keyed.into_iter().map(|(_, v)| v).collect();
            set_pos(&layers, &mut pos);
        }
    }
    layers
}

/// One row of boxes, measured along the flow: where it starts, how deep it
/// is, and how far its widest box reaches to either side of the middle.
#[derive(Clone, Copy, Debug)]
struct Row {
    start: f64,
    depth: f64,
    half: f64,
}

/// The diagram's own axes: `a` runs the way it flows (always growing
/// toward later rows), `b` across a row. Routes are worked out in these
/// and turned into page coordinates only at the end.
struct Frame {
    dir: Direction,
    rows: Vec<Row>,
}

impl Frame {
    /// Whether the diagram flows sideways (left to right or right to left).
    fn across(&self) -> bool {
        matches!(self.dir, Direction::Right | Direction::Left)
    }

    /// Whether the diagram flows against the page (upwards or leftwards).
    fn flipped(&self) -> bool {
        matches!(self.dir, Direction::Up | Direction::Left)
    }

    /// The page point at `a` along the flow and `b` across it.
    fn page_at(&self, a: f64, b: f64) -> Pt {
        let a = if self.flipped() { -a } else { a };
        if self.across() { pt(a, b) } else { pt(b, a) }
    }

    /// A page point as `(along the flow, across it)`; the inverse of `page_at`.
    fn flow_of(&self, p: Pt) -> (f64, f64) {
        let (a, b) = if self.across() {
            (p.x, p.y)
        } else {
            (p.y, p.x)
        };
        (if self.flipped() { -a } else { a }, b)
    }

    /// The part of a size that runs along the flow.
    fn along(&self, s: Pt) -> f64 {
        if self.across() { s.x } else { s.y }
    }

    /// The part of a size that runs across the flow.
    fn cross(&self, s: Pt) -> f64 {
        if self.across() { s.y } else { s.x }
    }

    /// The page direction of the side the lanes run on, across the flow.
    fn lane_side(&self) -> Pt {
        if self.across() {
            pt(0.0, 1.0)
        } else {
            pt(1.0, 0.0)
        }
    }

    /// Whether `p` lies past every box, out where the lanes run.
    fn in_lanes(&self, p: Pt) -> bool {
        let widest = self.rows.iter().map(|r| r.half).fold(0.0, f64::max);
        self.flow_of(p).1 > widest + 1.0
    }

    /// Middle of the empty band just before row `r`.
    fn gap_before(&self, r: usize) -> f64 {
        self.rows[r].start - RANK_GAP / 2.0
    }

    /// Middle of the empty band just after row `r`.
    fn gap_after(&self, r: usize) -> f64 {
        self.rows[r].start + self.rows[r].depth + RANK_GAP / 2.0
    }

    /// Past the widest box of rows `lo..=hi`, where a line can run along
    /// the flow without crossing any of them: the first lane. Each further
    /// lane goes out from there (see `Router::route`).
    fn lane(&self, lo: usize, hi: usize) -> f64 {
        let half = self.rows[lo..=hi]
            .iter()
            .map(|r| r.half)
            .fold(0.0, f64::max);
        half + 30.0
    }
}

/// The centre of each box, and the rows they sit in.
fn place(dir: Direction, layers: &[Vec<usize>], sizes: &[Pt]) -> (Vec<Pt>, Frame) {
    let mut frame = Frame {
        dir,
        rows: Vec::with_capacity(layers.len()),
    };
    let across = frame.across();
    // Along: the way the diagram flows. Side: across a row.
    let side = |s: Pt| if across { s.y } else { s.x };
    let gap = if across { NODE_GAP * 0.6 } else { NODE_GAP };
    let mut centers = vec![pt(0.0, 0.0); sizes.len()];
    let mut cursor = 0.0;
    for row in layers {
        let depth = row
            .iter()
            .map(|&v| frame.along(sizes[v]))
            .fold(0.0, f64::max);
        let total: f64 = row.iter().map(|&v| side(sizes[v])).sum::<f64>()
            + gap * row.len().saturating_sub(1) as f64;
        let mut s = -total / 2.0;
        let a = cursor + depth / 2.0;
        for &v in row {
            let w = side(sizes[v]);
            centers[v] = frame.page_at(a, s + w / 2.0);
            s += w + gap;
        }
        frame.rows.push(Row {
            start: cursor,
            depth,
            half: total / 2.0,
        });
        cursor += depth + RANK_GAP;
    }
    (centers, frame)
}

/// Where the line from the centre toward `toward` leaves the outline.
pub(crate) fn boundary(shape: Shape, c: Pt, size: Pt, toward: Pt) -> Pt {
    boundary_gap(shape, c, size, toward, 6.0)
}

/// [`boundary`] with `gap` units of air instead of the usual six. A shape
/// with no width or no height (a flat ellipse or diamond) is met as the
/// line it is, where the curved outlines would divide by zero.
pub(crate) fn boundary_gap(shape: Shape, c: Pt, size: Pt, toward: Pt, gap: f64) -> Pt {
    let d = toward - c;
    if d.len() < 1e-9 {
        return c;
    }
    let (hw, hh) = (size.x.abs() / 2.0, size.y.abs() / 2.0);
    let shape = if hw < 1e-9 || hh < 1e-9 {
        Shape::Box
    } else {
        shape
    };
    let t = match shape {
        Shape::Box => {
            let tx = if d.x.abs() > 1e-9 {
                hw / d.x.abs()
            } else {
                f64::INFINITY
            };
            let ty = if d.y.abs() > 1e-9 {
                hh / d.y.abs()
            } else {
                f64::INFINITY
            };
            tx.min(ty)
        }
        Shape::Ellipse => 1.0 / ((d.x / hw).powi(2) + (d.y / hh).powi(2)).sqrt(),
        Shape::Diamond => 1.0 / (d.x.abs() / hw + d.y.abs() / hh),
    };
    // A little air between the arrow and the outline.
    c + d * (t + gap / d.len())
}

/// Works out where each arrow runs.
struct Router<'a> {
    d: &'a Diagram,
    rank: &'a [usize],
    centers: &'a [Pt],
    sizes: &'a [Pt],
    frame: &'a Frame,
    /// Pairs of boxes already joined by a straight line.
    straight: HashSet<(usize, usize)>,
    /// For each lane beside the rows, the spans of rows it already carries.
    lanes: Vec<Vec<(usize, usize)>>,
    /// Every arrow already run along a lane: its rows, how far out the
    /// lane is, and how much room its label takes past the lane.
    runs: Vec<(usize, usize, f64, f64)>,
    /// For each box with loops: how many it has, and how far past its
    /// side the last one reaches, label included.
    loops: HashMap<usize, (usize, f64)>,
}

impl Router<'_> {
    /// The points an arrow passes through. A link to the next row is one
    /// straight line between the outlines. Any other link (one that goes
    /// back up, skips rows, or joins a pair already joined) leaves through
    /// the empty band beside its box, runs along a lane past every box in
    /// between and comes in through the band beside its target. Like a
    /// corridor around the desks of an office: it never crosses a box and
    /// never lies on top of another arrow. A box pointing at itself gets a
    /// small loop.
    fn route(&mut self, e: &Edge, label: Option<Pt>) -> Vec<Pt> {
        let label_w = label.map_or(0.0, |l| l.x);
        let (u, v) = (e.from, e.to);
        let (cu, cv) = (self.centers[u], self.centers[v]);
        let (su, sv) = (self.sizes[u], self.sizes[v]);
        if u == v {
            // A second loop on the same box goes around the first and its
            // label, wider and taller, like rings on a tree: none hides
            // another, and no ring runs through a label.
            let (k, reach) = self.loops.entry(u).or_insert((0, 0.0));
            let (out, dy) = (
                if *k == 0 { 40.0 } else { *reach + 20.0 },
                (su.y / 4.0 + 5.0 * *k as f64).min(su.y / 2.0 - 1.0),
            );
            *k += 1;
            *reach = out + if label_w > 0.0 { label_w + 8.0 } else { 0.0 };
            let x = cu.x + su.x / 2.0;
            return vec![
                pt(x + 4.0, cu.y - dy),
                pt(x + out, cu.y - dy),
                pt(x + out, cu.y + dy),
                pt(x + 4.0, cu.y + dy),
            ];
        }
        let (ru, rv) = (self.rank[u], self.rank[v]);
        if rv == ru + 1 && self.straight.insert((u.min(v), u.max(v))) {
            return vec![
                boundary(self.d.nodes[u].shape, cu, su, cv),
                boundary(self.d.nodes[v].shape, cv, sv, cu),
            ];
        }
        let f = self.frame;
        let (lo, hi) = (ru.min(rv), ru.max(rv));
        // The nearest lane whose arrows do not share a row with this one.
        let k = self
            .lanes
            .iter()
            .position(|spans| spans.iter().all(|&(a, b)| b < lo || hi < a))
            .unwrap_or(self.lanes.len());
        if k == self.lanes.len() {
            self.lanes.push(Vec::new());
        }
        self.lanes[k].push((lo, hi));
        // Arrows in the same band are kept a little apart.
        let nudge = ((k % 3) as f64 - 1.0) * 10.0;
        // Out past every lane that carries one of these rows, and past the
        // label that lane's arrow has on its outer side, so no later arrow
        // runs through an earlier label.
        let room = label.map_or(0.0, |l| f.cross(l) + 4.0);
        let mut lane_at = || {
            let out = self
                .runs
                .iter()
                .filter(|&&(a, b, _, _)| !(b < lo || hi < a))
                .map(|&(_, _, at, r)| at + 24.0 + r)
                .fold(f.lane(lo, hi), f64::max);
            self.runs.push((lo, hi, out, room));
            out
        };
        let (au, bu) = f.flow_of(cu);
        let (av, bv) = f.flow_of(cv);
        let (hu, hv) = (f.along(su) / 2.0 + 6.0, f.along(sv) / 2.0 + 6.0);
        // A second link between neighbouring rows (most often a step back,
        // like "adjust" returning to the draft) once squeezed into the one
        // band between them as a thin U that hid its own label. When both
        // boxes are the outermost of their rows it runs under them instead,
        // along the lane, where its label has room.
        let neighbours = ru.abs_diff(rv) == 1;
        let outermost = |w: usize| {
            let bw = f.flow_of(self.centers[w]).1;
            (0..self.centers.len())
                .filter(|&o| o != w && self.rank[o] == self.rank[w])
                .all(|o| f.flow_of(self.centers[o]).1 < bw)
        };
        if neighbours && outermost(u) && outermost(v) {
            let lane = lane_at();
            let (du, dv) = (f.cross(su) / 2.0 + 6.0, f.cross(sv) / 2.0 + 6.0);
            let path = [
                (au + nudge, bu + du),
                (au + nudge, lane),
                (av + nudge, lane),
                (av + nudge, bv + dv),
            ];
            return path.into_iter().map(|(a, b)| f.page_at(a, b)).collect();
        }
        let path: Vec<(f64, f64)> = if ru == rv {
            let g = f.gap_after(ru) + nudge;
            vec![(au + hu, bu), (g, bu), (g, bv), (av + hv, bv)]
        } else {
            let lane = lane_at();
            let (from, g1, g2, to) = if rv > ru {
                (au + hu, f.gap_after(ru), f.gap_before(rv), av - hv)
            } else {
                (au - hu, f.gap_before(ru), f.gap_after(rv), av + hv)
            };
            let (mut g1, mut g2) = (g1 + nudge, g2 + nudge);
            // Next-row boxes already joined by a line: this second link
            // leaves and comes back through the same band. Two crossings
            // a little apart keep it from going out and back along one
            // line, which would read as no arrow at all.
            if (g1 - g2).abs() < 1e-6 {
                let toward = if rv > ru { 1.0 } else { -1.0 };
                g1 -= 8.0 * toward;
                g2 += 8.0 * toward;
            }
            vec![
                (from, bu),
                (g1, bu),
                (g1, lane),
                (g2, lane),
                (g2, bv),
                (to, bv),
            ]
        };
        let mut pts: Vec<Pt> = Vec::with_capacity(path.len());
        for (a, b) in path {
            let p = f.page_at(a, b);
            if pts.last().is_none_or(|q| (*q - p).len() > 1e-6) {
                pts.push(p);
            }
        }
        pts
    }
}

/// An arrow through `points`, with the edge's arrowheads and line style
/// (dotted, or twice as thick).
pub(crate) fn arrow_element(points: &[Pt], e: &Edge, style: &Style, ids: &mut Ids<'_>) -> Element {
    let (id, seed) = ids();
    let origin = points[0];
    let mut arrow = Element::new(id, Kind::Arrow, origin, style, seed);
    arrow.points = points
        .iter()
        .map(|p| {
            let q = *p - origin;
            [q.x, q.y]
        })
        .collect();
    if let Some(b) = Rect::bounding(points.iter().map(|p| *p - origin)) {
        arrow.width = b.width();
        arrow.height = b.height();
    }
    arrow.start_arrowhead = e.start;
    arrow.end_arrowhead = e.end;
    match e.line {
        Line::Solid => {}
        Line::Dotted => arrow.stroke_style = StrokeStyle::Dotted,
        Line::Thick => arrow.stroke_width = style.stroke_width * 2.0,
    }
    arrow
}

/// Where a diagram arrow's label goes (`Ok`), or, when no spot is clear,
/// the plain one beside its longest stretch (`Err`) (see [`beside`]). Out on a lane it sits on the far side, away from the
/// boxes; anywhere else on the side opposite the lanes, so it cannot meet
/// one. When another arrow's line, a box or a label already placed is in
/// the way there, it tries further along that stretch, then the other
/// side, then the arrow's other stretches, longest first, and takes the
/// first spot that is clear, like finding a free seat in a row.
fn place_label(
    a: &Element,
    w: f64,
    h: f64,
    frame: &Frame,
    arrows: &[Element],
    boxes: &[Rect],
    placed: &[Rect],
) -> Result<Pt, Pt> {
    let side = frame.lane_side();
    let toward = if frame.in_lanes(arrow_mid(a)) {
        side
    } else {
        side * -1.0
    };
    let first = beside(a, w, h, toward);
    let clear = |c: Pt| -> bool {
        let r = Rect::from_points(
            c - pt(w / 2.0 + 2.0, h / 2.0 + 2.0),
            c + pt(w / 2.0 + 2.0, h / 2.0 + 2.0),
        );
        boxes.iter().all(|b| !b.intersects(r))
            && placed.iter().all(|p| !p.intersects(r))
            && arrows.iter().all(|x| {
                x.world_points()
                    .windows(2)
                    .all(|s| !segment_hits(s[0], s[1], r))
            })
    };
    if clear(first) {
        return Ok(first);
    }
    let pts = a.world_points();
    let mut segs: Vec<(Pt, Pt)> = pts.windows(2).map(|s| (s[0], s[1])).collect();
    segs.sort_by(|x, y| (y.1 - y.0).len().total_cmp(&(x.1 - x.0).len()));
    for (p, q) in segs {
        let d = q - p;
        let len = d.len();
        if len < 1e-6 {
            continue;
        }
        for dir in [toward, toward * -1.0] {
            let mut n = pt(-d.y / len, d.x / len);
            if n.x * dir.x + n.y * dir.y < 0.0 {
                n = n * -1.0;
            }
            let off = (n.x.abs() * w + n.y.abs() * h) / 2.0 + 4.0;
            // From the middle outward, a few units at a time.
            let steps = (len / 4.0).floor() as i64 + 1;
            for i in 0..=steps {
                let shift = (i + 1) / 2 * if i % 2 == 0 { 1 } else { -1 };
                let t = 0.5 + shift as f64 * 4.0 / len;
                if !(0.0..=1.0).contains(&t) {
                    continue;
                }
                let c = p + d * t + n * off;
                if clear(c) {
                    return Ok(c);
                }
            }
        }
    }
    Err(first)
}

/// `text` broken at spaces into `lines` lines of about the same width, or
/// `None` when it has too few words for that many lines.
fn fold(text: &str, lines: usize, measure: &dyn Fn(&str) -> f64) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < lines {
        return None;
    }
    let target = measure(text) / lines as f64;
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for (i, w) in words.iter().enumerate() {
        let left = words.len() - i;
        let open = lines - out.len();
        let next = if line.is_empty() {
            (*w).to_string()
        } else {
            format!("{line} {w}")
        };
        // Close the line when adding the word would pass the target, or
        // when every line still to come needs one of the words left.
        let past =
            measure(&next) > target && (measure(&next) - target) >= (target - measure(&line));
        if !line.is_empty() && open > 1 && (past || left < open) {
            out.push(std::mem::replace(&mut line, (*w).to_string()));
        } else {
            line = next;
        }
    }
    out.push(line);
    Some(out.join("\n"))
}

/// Whether the segment from `p` to `q` passes through the rectangle.
fn segment_hits(p: Pt, q: Pt, r: Rect) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let d = q - p;
    for (den, num) in [
        (-d.x, p.x - r.min.x),
        (d.x, r.max.x - p.x),
        (-d.y, p.y - r.min.y),
        (d.y, r.max.y - p.y),
    ] {
        if den.abs() < 1e-12 {
            if num < 0.0 {
                return false;
            }
        } else {
            let t = num / den;
            if den < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    t0 < t1
}

/// The centre for a `w` by `h` label next to the middle of the arrow's
/// longest stretch, on the side `toward` points to, never on the line
/// itself, which would cross out the words.
pub(crate) fn beside(a: &Element, w: f64, h: f64, toward: Pt) -> Pt {
    let pts = a.world_points();
    let Some(seg) = pts
        .windows(2)
        .max_by(|x, y| (x[1] - x[0]).len().total_cmp(&(y[1] - y[0]).len()))
    else {
        return a.origin();
    };
    let mid = (seg[0] + seg[1]) * 0.5;
    let d = seg[1] - seg[0];
    let len = d.len();
    if len < 1e-6 {
        return mid;
    }
    let mut n = pt(-d.y / len, d.x / len);
    if n.x * toward.x + n.y * toward.y < 0.0 {
        n = n * -1.0;
    }
    // Far enough that the label's box clears the line, plus a little air.
    let clear = (n.x.abs() * w + n.y.abs() * h) / 2.0 + 4.0;
    mid + n * clear
}

/// Where an arrow's label goes: halfway along its longest stretch, which
/// for a routed arrow is the lane beside the boxes, never inside one.
pub(crate) fn arrow_mid(a: &Element) -> Pt {
    let pts = a.world_points();
    pts.windows(2)
        .max_by(|x, y| (x[1] - x[0]).len().total_cmp(&(y[1] - y[0]).len()))
        .map_or_else(|| a.origin(), |w| (w[0] + w[1]) * 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(src: &str) -> Diagram {
        parse(src).unwrap_or_else(|e| panic!("{src:?}: {e}"))
    }

    fn labels(d: &Diagram) -> Vec<&str> {
        d.nodes.iter().map(|n| n.label.as_str()).collect()
    }

    fn approx(font: &str, line: &str) -> f64 {
        let size: f64 = font
            .split("px")
            .next()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(20.0);
        line.chars().count() as f64 * size * 0.55
    }

    fn lay(d: &Diagram) -> Vec<Element> {
        let mut k = 0u64;
        let mut ids = || {
            k += 1;
            (format!("e{k}"), k)
        };
        layout(d, &Style::default(), &approx, &mut ids)
    }

    #[test]
    fn a_simple_flowchart_gives_boxes_shapes_and_links() {
        let d = ok(
            "flowchart LR\n  A[Início] --> B{Tem febre?}\n  B -->|sim| C((Exame))\n  B -- não --> D(Casa)",
        );
        assert_eq!(d.direction, Direction::Right);
        assert_eq!(labels(&d), ["Início", "Tem febre?", "Exame", "Casa"]);
        let shapes: Vec<Shape> = d.nodes.iter().map(|n| n.shape).collect();
        assert_eq!(
            shapes,
            [Shape::Box, Shape::Diamond, Shape::Ellipse, Shape::Box]
        );
        assert_eq!(d.edges.len(), 3);
        assert_eq!(d.edges[1].label.as_deref(), Some("sim"));
        assert_eq!(d.edges[2].label.as_deref(), Some("não"));
        assert!(d.edges.iter().all(|e| e.end == Some(Arrowhead::Arrow)));
    }

    #[test]
    fn link_kinds_are_read_with_their_heads_and_lines() {
        let d = ok(
            "graph TD\nA --- B\nB -.-> C\nC ==> D\nD <--> E\nE --o F\nF --x G\nG -. talvez .-> H\nH == forte ==> I",
        );
        let e = &d.edges;
        assert_eq!((e[0].line, e[0].end), (Line::Solid, None));
        assert_eq!(
            (e[1].line, e[1].end),
            (Line::Dotted, Some(Arrowhead::Arrow))
        );
        assert_eq!((e[2].line, e[2].end), (Line::Thick, Some(Arrowhead::Arrow)));
        assert_eq!(
            (e[3].start, e[3].end),
            (Some(Arrowhead::Arrow), Some(Arrowhead::Arrow))
        );
        assert_eq!(e[4].end, Some(Arrowhead::Dot));
        assert_eq!(e[5].end, Some(Arrowhead::Bar));
        assert_eq!(
            (e[6].line, e[6].label.as_deref()),
            (Line::Dotted, Some("talvez"))
        );
        assert_eq!(
            (e[7].line, e[7].label.as_deref()),
            (Line::Thick, Some("forte"))
        );
    }

    #[test]
    fn chains_and_ampersands_make_every_link() {
        let d = ok("flowchart TD\nA & B --> C --> D & E");
        let pairs: Vec<(usize, usize)> = d.edges.iter().map(|e| (e.from, e.to)).collect();
        assert_eq!(pairs, [(0, 2), (1, 2), (2, 3), (2, 4)]);
    }

    #[test]
    fn quotes_br_and_entities_become_plain_text() {
        let d = ok(
            "flowchart TD\nA[\"Dose (mg/kg)\"] --> B[Linha 1<br>Linha 2]\nB --> C[\"Diz #quot;oi#quot;\"]",
        );
        assert_eq!(
            labels(&d),
            ["Dose (mg/kg)", "Linha 1\nLinha 2", "Diz \"oi\""]
        );
    }

    #[test]
    fn the_last_definition_of_a_box_wins_and_a_bare_id_is_its_own_label() {
        let d = ok("flowchart TD\nA --> B\nA[Primeiro]");
        assert_eq!(labels(&d), ["Primeiro", "B"]);
    }

    #[test]
    fn styles_comments_subgraphs_and_semicolons_are_handled() {
        let d = ok(
            "%% um comentário\nflowchart TD;\nsubgraph S [Grupo]\n  A --> B;  B --> C\nend\nclassDef x fill:#f00\nclass A x\nstyle B fill:#0f0\nC:::x --> D\nlinkStyle 0 stroke:#f00",
        );
        assert_eq!(labels(&d), ["A", "B", "C", "D"]);
        assert_eq!(d.edges.len(), 3);
    }

    #[test]
    fn a_text_without_a_header_is_read_top_to_bottom() {
        let d = ok("A --> B");
        assert_eq!(d.direction, Direction::Down);
        assert_eq!(d.edges.len(), 1);
    }

    #[test]
    fn other_diagrams_and_bad_lines_are_refused_with_the_line() {
        assert_eq!(
            parse("sequenceDiagram\nA->>B: oi"),
            Err(Problem::NotFlowchart("sequenceDiagram".into()))
        );
        assert_eq!(
            parse("flowchart TD\nA --> B\nA -> B").unwrap_err().line(),
            Some(3)
        );
        assert_eq!(
            parse("flowchart TD\nA[sem fim --> B").unwrap_err().line(),
            Some(2)
        );
        assert_eq!(parse("flowchart XY\nA --> B").unwrap_err().line(), Some(1));
        assert_eq!(parse("flowchart TD\n%% nada"), Err(Problem::Empty));
        assert_eq!(parse("").unwrap_err(), Problem::Empty);
    }

    #[test]
    fn limits_are_enforced() {
        let many: String = (0..=MAX_NODES).map(|i| format!("N{i}\n")).collect();
        assert_eq!(parse(&many), Err(Problem::TooManyNodes));
        let links: String = (0..=MAX_EDGES).map(|_| "A --> B\n").collect();
        assert_eq!(parse(&links), Err(Problem::TooManyEdges));
        let long = format!("A[{}]", "x".repeat(MAX_LABEL + 1));
        assert_eq!(parse(&long), Err(Problem::LabelTooLong { line: 1 }));
        assert_eq!(parse(&"A\n".repeat(MAX_INPUT)), Err(Problem::TooLong));
    }

    #[test]
    fn a_loop_still_gets_ranks_and_every_box_its_own_place() {
        let d = ok("flowchart TD\nA --> B --> C --> A\nC --> D\nB --> B");
        let els = lay(&d);
        let shapes: Vec<&Element> = els.iter().filter(|e| e.kind.has_fill()).collect();
        assert_eq!(shapes.len(), 4);
        // No two boxes overlap.
        for (i, a) in shapes.iter().enumerate() {
            for b in &shapes[i + 1..] {
                let (ra, rb) = (a.world_bounds(), b.world_bounds());
                let apart = ra.max.x <= rb.min.x
                    || rb.max.x <= ra.min.x
                    || ra.max.y <= rb.min.y
                    || rb.max.y <= ra.min.y;
                assert!(apart, "{} and {} overlap", a.id, b.id);
            }
        }
        // A above B above C above D: the loop back to A does not count.
        let y = |label: &str| {
            let t = els
                .iter()
                .find(|e| e.text.as_deref() == Some(label))
                .unwrap();
            t.center().y
        };
        assert!(y("A") < y("B") && y("B") < y("C") && y("C") < y("D"));
    }

    #[test]
    fn left_to_right_flows_along_x_and_labels_sit_inside_their_box() {
        let d = ok("flowchart LR\nA[Um rótulo comprido] --> B{?}");
        let els = lay(&d);
        let find = |label: &str| {
            els.iter()
                .find(|e| e.text.as_deref() == Some(label))
                .unwrap()
        };
        let (a, b) = (find("Um rótulo comprido"), find("?"));
        assert!(a.center().x < b.center().x);
        for t in [a, b] {
            let shape = els
                .iter()
                .find(|e| e.kind.has_fill() && e.group_ids == t.group_ids)
                .unwrap();
            assert!(
                shape.world_bounds().contains_rect(t.world_bounds()),
                "{:?}",
                t.text
            );
        }
    }

    #[test]
    fn arrows_start_and_end_at_the_outlines_and_carry_their_label() {
        let d = ok("flowchart TD\nA --> |sim| B");
        let els = lay(&d);
        let arrow = els.iter().find(|e| e.kind == Kind::Arrow).unwrap();
        let label = els
            .iter()
            .find(|e| e.text.as_deref() == Some("sim"))
            .unwrap();
        assert_eq!(arrow.group_ids, label.group_ids);
        assert!(!arrow.group_ids.is_empty());
        let shapes: Vec<&Element> = els.iter().filter(|e| e.kind.has_fill()).collect();
        let pts = arrow.world_points();
        assert!(!shapes[0].world_bounds().inflate(-2.0).contains(pts[0]));
        assert!(!shapes[1].world_bounds().inflate(-2.0).contains(pts[1]));
        assert!(pts[0].y < pts[1].y);
        // Arrows are drawn first, under the boxes.
        assert_eq!(els[0].kind, Kind::Arrow);
    }

    #[test]
    fn the_layout_is_centred_on_the_origin() {
        let els = lay(&ok("flowchart TD\nA --> B --> C\nA --> D"));
        let b = els
            .iter()
            .map(Element::world_bounds)
            .reduce(Rect::union)
            .unwrap();
        assert!(b.center().len() < 1e-6, "{:?}", b.center());
    }

    /// Whether the segment `p`–`q` passes through the inside of `r`.
    fn crosses(p: Pt, q: Pt, r: Rect) -> bool {
        let r = r.inflate(-2.0);
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        let d = q - p;
        for (den, num) in [
            (-d.x, p.x - r.min.x),
            (d.x, r.max.x - p.x),
            (-d.y, p.y - r.min.y),
            (d.y, r.max.y - p.y),
        ] {
            if den.abs() < 1e-12 {
                if num < 0.0 {
                    return false;
                }
            } else {
                let t = num / den;
                if den < 0.0 {
                    t0 = t0.max(t);
                } else {
                    t1 = t1.min(t);
                }
            }
        }
        t0 < t1
    }

    /// Every arrow keeps out of every box but its own two ends, no two
    /// arrows lie on the same points, and every label sits outside the boxes.
    fn readable(src: &str) {
        let d = ok(src);
        let els = lay(&d);
        let arrows: Vec<&Element> = els.iter().filter(|e| e.kind == Kind::Arrow).collect();
        let boxes: Vec<&Element> = els.iter().filter(|e| e.kind.has_fill()).collect();
        assert_eq!(arrows.len(), d.edges.len());
        for (e, a) in d.edges.iter().zip(&arrows) {
            let pts = a.world_points();
            for (k, b) in boxes.iter().enumerate() {
                if k == e.from || k == e.to {
                    continue;
                }
                for w in pts.windows(2) {
                    assert!(
                        !crosses(w[0], w[1], b.world_bounds()),
                        "{src:?}: arrow {}->{} crosses box {k}",
                        e.from,
                        e.to
                    );
                }
            }
        }
        // No arrow goes back over its own track: a point it passes twice
        // means a stretch walked out and back, which reads as no arrow.
        for a in &arrows {
            let pts = a.world_points();
            for (i, p) in pts.iter().enumerate() {
                assert!(
                    pts[i + 1..].iter().all(|q| (*q - *p).len() > 1e-6),
                    "{src:?}: an arrow passes {p:?} twice: {pts:?}"
                );
            }
        }
        for (i, a) in arrows.iter().enumerate() {
            for b in &arrows[i + 1..] {
                assert_ne!(
                    a.world_points(),
                    b.world_points(),
                    "{src:?}: arrows on top of each other"
                );
            }
        }
        for e in &els {
            if e.kind != Kind::Text
                || !e
                    .group_ids
                    .iter()
                    .any(|g| arrows.iter().any(|a| a.group_ids.contains(g)))
            {
                continue;
            }
            let c = e.center();
            for b in &boxes {
                assert!(
                    !b.world_bounds().contains(c),
                    "{src:?}: label {:?} inside a box",
                    e.text
                );
            }
            // No line runs through a label's words, its own included.
            for a in &arrows {
                for w in a.world_points().windows(2) {
                    assert!(
                        !crosses(w[0], w[1], e.world_bounds()),
                        "{src:?}: a line crosses the label {:?}",
                        e.text
                    );
                }
            }
        }
    }

    #[test]
    fn loops_back_edges_and_skipped_rows_go_around_the_boxes() {
        // The example the model is given: B goes back to A.
        readable(
            "flowchart TD\n  A[Coleta de dados] --> B{Dados completos?}\n  B -->|sim| C[Análise]\n  B -->|não| A\n  C --> D[Relatório]",
        );
        readable("flowchart TD\nA --> B --> C --> A");
        readable("flowchart TD\nA --> B --> C --> D\nA --> D\nA --> C");
        readable("flowchart LR\nA --> B --> C\nC --> A\nB --> A");
        readable("flowchart BT\nA --> B --> C\nC -->|volta| A");
        readable("flowchart RL\nA --> B\nA --> B\nB --> A");
        // The same link twice between next-row boxes, in each direction.
        readable("flowchart TD\nA --> B\nA --> B");
        readable("flowchart LR\nA --> B\nA --> B\nA --> B");
        readable("flowchart BT\nA --> B\nA --> B");
        // A step back to the box just before, both ways round: it runs
        // under the boxes with its label beside it, not squeezed between.
        readable(
            "flowchart LR\n  A[Ideia] --> B[Rascunho]\n  B --> C{Revisar}\n  C -->|ok| D[Publicar]\n  C -->|ajustar| B",
        );
        readable("flowchart TD\nA --> B -->|sim| C\nC -->|refazer| B");
        // Two loops on one box, and their labels apart.
        readable("flowchart TD\nA -->|um| A\nA -->|dois| A\nA --> B");
        // A labelled step back, then another along the same rows: the
        // second lane goes out past the first one's label, in every
        // direction, with a short label and a long one.
        for dir in ["TD", "LR", "BT", "RL"] {
            readable(&format!(
                "flowchart {dir}\nA --> B\nB -->|first| A\nB --> A"
            ));
            readable(&format!(
                "flowchart {dir}\nA --> B --> C\nC -->|um rótulo bem comprido| A\nB -->|de volta| A\nC --> A"
            ));
        }
    }

    #[test]
    fn a_long_label_folds_into_lines_of_about_the_same_width() {
        let m = |l: &str| l.chars().count() as f64;
        assert_eq!(
            fold("um rótulo bem comprido", 2, &m).as_deref(),
            Some("um rótulo\nbem comprido")
        );
        assert_eq!(fold("a b c", 3, &m).as_deref(), Some("a\nb\nc"));
        assert_eq!(fold("palavra", 2, &m), None);
        assert_eq!(
            fold("uma duas três quatro cinco seis", 3, &m).as_deref(),
            Some("uma duas\ntrês quatro\ncinco seis")
        );
    }

    #[test]
    fn a_pair_joined_both_ways_gets_two_separate_arrows() {
        let els = lay(&ok("flowchart TD\nA --> B\nB --> A"));
        let arrows: Vec<Vec<Pt>> = els
            .iter()
            .filter(|e| e.kind == Kind::Arrow)
            .map(Element::world_points)
            .collect();
        assert_eq!(arrows[0].len(), 2);
        assert!(arrows[1].len() > 2, "{:?}", arrows[1]);
    }

    #[test]
    fn a_label_written_without_spaces_is_still_a_label() {
        for src in [
            "flowchart TD\nA --opcional--> B",
            "flowchart TD\nA--sim-->B",
            "flowchart TD\nA ==xis==> B",
            "flowchart TD\nA --ok--- B",
        ] {
            let d = ok(src);
            assert_eq!(d.nodes.len(), 2, "{src:?}");
            assert_eq!(d.edges.len(), 1, "{src:?}");
            assert!(d.edges[0].label.is_some(), "{src:?}");
        }
        assert_eq!(
            ok("flowchart TD\nA --opcional--> B").edges[0]
                .label
                .as_deref(),
            Some("opcional")
        );
        // An end mark straight after `--` is still an end mark.
        assert_eq!(
            ok("flowchart TD\nA --o B").edges[0].end,
            Some(Arrowhead::Dot)
        );
        assert_eq!(ok("flowchart TD\nA-->B").edges[0].label, None);
    }

    #[test]
    fn fences_and_settings_around_the_text_are_passed_over() {
        let d = ok("```mermaid\nflowchart LR\nA --> B\n```");
        assert_eq!(d.direction, Direction::Right);
        assert_eq!(d.edges.len(), 1);
        let d = ok("---\ntitle: X\nconfig:\n  theme: base\n---\nflowchart TD\nA --> B");
        assert_eq!(labels(&d), ["A", "B"]);
        // Lines keep their numbers past a fence.
        assert_eq!(
            parse("```mermaid\nflowchart TD\nA -> B\n```")
                .unwrap_err()
                .line(),
            Some(3)
        );
    }

    #[test]
    fn an_empty_label_falls_back_to_the_id() {
        let d = ok("flowchart TD\nA[\"\"] --> B[ ]");
        assert_eq!(labels(&d), ["A", "B"]);
        let els = lay(&d);
        assert!(
            els.iter()
                .filter(|e| e.kind == Kind::Text)
                .all(|t| t.text.as_deref().is_some_and(|x| !x.is_empty()))
        );
    }

    #[test]
    fn a_stray_end_is_a_mistake_and_a_flag_shape_keeps_later_semicolons() {
        assert_eq!(
            parse("graph TD\nsubgraph s\nD\nend\nend")
                .unwrap_err()
                .line(),
            Some(5)
        );
        let d = ok("flowchart TD\nA>flag] --> B[a;b]");
        assert_eq!(labels(&d), ["flag", "a;b"]);
    }

    #[test]
    fn a_fence_ends_only_at_its_own_closing_line() {
        let d = ok("````mermaid\nflowchart LR\nA --> B\n````");
        assert_eq!(d.edges.len(), 1);
        let d = ok("~~~mermaid\nflowchart TD\nA --> B\n~~~");
        assert_eq!(labels(&d), ["A", "B"]);
        // A ``` line inside a ```` fence is not its end: the drawing is not
        // quietly cut to the boxes before it.
        assert_eq!(
            parse("````mermaid\nflowchart TD\nA --> B\n```\nC --> D\n````")
                .unwrap_err()
                .line(),
            Some(4)
        );
    }

    #[test]
    fn a_subgraph_never_closed_is_refused_at_the_line_that_opened_it() {
        assert_eq!(
            parse("flowchart TD\nsubgraph S\nA --> B"),
            Err(Problem::Unclosed { line: 2 })
        );
        assert_eq!(
            parse("```mermaid\nflowchart TD\nA --> C\nsubgraph S\nA --> B\n```"),
            Err(Problem::Unclosed { line: 4 })
        );
        assert_eq!(Problem::Unclosed { line: 2 }.code(), "diagram_unclosed");
        assert_eq!(Problem::Unclosed { line: 2 }.line(), Some(2));
        let d = ok("flowchart TD\nsubgraph S\nA --> B\nend\nB --> C");
        assert_eq!(labels(&d), ["A", "B", "C"]);
    }

    #[test]
    fn a_link_to_a_subgraph_is_refused_rather_than_drawn_to_a_lone_box() {
        let e = parse("flowchart TD\nsubgraph S\nA --> B\nend\nS --> C").unwrap_err();
        assert_eq!(e.line(), Some(5));
        assert!(e.to_string().contains("subgraph"), "{e}");
        // Named before the group is opened.
        assert_eq!(
            parse("flowchart TD\nC --> S\nsubgraph S [Etapa]\nA\nend")
                .unwrap_err()
                .line(),
            Some(2)
        );
        // A title is not a name a box would use, and links inside a group
        // are still read.
        let d = ok("flowchart TD\nsubgraph Fase um\nFase --> B\nend");
        assert_eq!(labels(&d), ["Fase", "B"]);
        let d = ok("flowchart TD\nsubgraph \"Fase 1\"\nA --> B\nend");
        assert_eq!(d.edges.len(), 1);
    }

    #[test]
    fn a_flag_label_keeps_its_semicolon() {
        let d = ok("flowchart TD\nA>sim; não] --> B");
        assert_eq!(labels(&d), ["sim; não", "B"]);
        // Arrows are not flags, and a semicolon after the flag still splits.
        let d = ok("flowchart TD\nA-->B;B-->C");
        assert_eq!(d.edges.len(), 2);
        let d = ok("flowchart TD\nA>x] --> B; B ==> C");
        assert_eq!(d.edges.len(), 2);
    }

    #[test]
    fn a_label_taken_from_the_id_is_held_to_the_label_limit() {
        let long = "a".repeat(MAX_LABEL + 1);
        assert_eq!(
            parse(&format!("flowchart TD\nX --> B\n{long} --> B")),
            Err(Problem::LabelTooLong { line: 3 })
        );
        // An empty label leaves the id, and the line that gave it is named.
        assert_eq!(
            parse(&format!("flowchart TD\n{long}[curto] --> B\n{long}[\"\"]")),
            Err(Problem::LabelTooLong { line: 3 })
        );
        // A long id with a short label of its own is fine, whenever the
        // label comes.
        let d = ok(&format!("flowchart TD\n{long} --> B\n{long}[curto]"));
        assert_eq!(labels(&d), ["curto", "B"]);
    }
}
