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

use std::collections::HashMap;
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
        }
    }

    /// The line it is about, counted from 1, when there is one.
    pub fn line(&self) -> Option<usize> {
        match self {
            Problem::Syntax { line, .. } | Problem::LabelTooLong { line } => Some(*line),
            _ => None,
        }
    }
}

/// In English, for the model: it is told what to fix when it tries again.
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Empty => write!(f, "it has no nodes"),
            Problem::TooLong => write!(f, "it is longer than {MAX_INPUT} characters"),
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
    let mut subgraphs = 0usize;
    for (n, raw) in src.lines().enumerate() {
        let line = n + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with("%%") {
            continue;
        }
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
                subgraphs += 1;
                continue;
            }
            if word == "end" && subgraphs > 0 {
                subgraphs -= 1;
                continue;
            }
            if IGNORED.contains(&word) {
                continue;
            }
            p.statement(stmt, line)?;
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

fn syntax(line: usize, stmt: &str) -> Problem {
    let text: String = stmt.chars().take(60).collect();
    Problem::Syntax { line, text }
}

/// Splits a line at `;` outside labels and quotes.
fn split_statements(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quoted = false;
    let mut piped = false;
    let mut start = 0;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '[' | '(' | '{' if !quoted => depth += 1,
            ']' | ')' | '}' if !quoted => depth -= 1,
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
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }

    fn at(&self, k: usize) -> Option<char> {
        self.c.get(self.i + k).copied()
    }

    fn starts(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(k, ch)| self.at(k) == Some(ch))
    }

    fn ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    fn done(&self) -> bool {
        self.i >= self.c.len()
    }

    fn fail(&self) -> Problem {
        syntax(self.line, self.stmt)
    }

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

fn is_id_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Parser {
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
            let link = self.link(&mut s)?.ok_or_else(|| s.fail())?;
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

    fn node(&mut self, s: &mut Scan<'_>) -> Result<usize, Problem> {
        let from = s.i;
        while s.peek().is_some_and(is_id_char) {
            s.i += 1;
        }
        if s.i == from {
            return Err(s.fail());
        }
        let id: String = s.c[from..s.i].iter().collect();
        let shape = self.shape(s)?;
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
                self.index.insert(id, self.nodes.len() - 1);
                self.nodes.len() - 1
            }
        };
        // As in Mermaid, the last definition of a box wins.
        if let Some((label, shape)) = shape {
            self.nodes[at].label = label;
            self.nodes[at].shape = shape;
        }
        Ok(at)
    }

    /// The outline and label right after an id, if there is one.
    fn shape(&mut self, s: &mut Scan<'_>) -> Result<Option<(String, Shape)>, Problem> {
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
    fn link(&mut self, s: &mut Scan<'_>) -> Result<Option<Link>, Problem> {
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
    fn starts_at(&self, k: usize, pat: &str) -> bool {
        pat.chars()
            .enumerate()
            .all(|(j, ch)| self.at(k + j) == Some(ch))
    }
}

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
    let centers = place(d.direction, &layers, &sizes);

    let mut arrows = Vec::new();
    let mut edge_labels = Vec::new();
    for e in &d.edges {
        let (gid, _) = ids();
        let mut arrow = arrow_element(d, e, &centers, &sizes, style, ids);
        if let Some(label) = &e.label {
            let mut t = text_element(label, style, style.font_size * 0.8, measure, ids);
            let mid = arrow_mid(&arrow);
            t.x = mid.x - t.width / 2.0;
            t.y = mid.y - t.height / 2.0;
            arrow.group_ids = vec![gid.clone()];
            t.group_ids = vec![gid];
            edge_labels.push(t);
        }
        arrows.push(arrow);
    }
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

fn text_element(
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
fn box_size(shape: Shape, w: f64, h: f64) -> Pt {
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

/// The centre of each box.
fn place(dir: Direction, layers: &[Vec<usize>], sizes: &[Pt]) -> Vec<Pt> {
    let across = matches!(dir, Direction::Right | Direction::Left);
    // Along: the way the diagram flows. Side: across a row.
    let along = |s: Pt| if across { s.x } else { s.y };
    let side = |s: Pt| if across { s.y } else { s.x };
    let gap = if across { NODE_GAP * 0.6 } else { NODE_GAP };
    let mut centers = vec![pt(0.0, 0.0); sizes.len()];
    let mut cursor = 0.0;
    for row in layers {
        let depth = row.iter().map(|&v| along(sizes[v])).fold(0.0, f64::max);
        let total: f64 = row.iter().map(|&v| side(sizes[v])).sum::<f64>()
            + gap * row.len().saturating_sub(1) as f64;
        let mut s = -total / 2.0;
        let a = cursor + depth / 2.0;
        for &v in row {
            let w = side(sizes[v]);
            let b = s + w / 2.0;
            let a = if matches!(dir, Direction::Up | Direction::Left) {
                -a
            } else {
                a
            };
            centers[v] = if across { pt(a, b) } else { pt(b, a) };
            s += w + gap;
        }
        cursor += depth + RANK_GAP;
    }
    centers
}

/// Where the line from the centre toward `toward` leaves the outline.
fn boundary(shape: Shape, c: Pt, size: Pt, toward: Pt) -> Pt {
    let d = toward - c;
    if d.len() < 1e-9 {
        return c;
    }
    let (hw, hh) = (size.x / 2.0, size.y / 2.0);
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
    let gap = 6.0 / d.len();
    c + d * (t + gap)
}

fn arrow_element(
    d: &Diagram,
    e: &Edge,
    centers: &[Pt],
    sizes: &[Pt],
    style: &Style,
    ids: &mut Ids<'_>,
) -> Element {
    let (id, seed) = ids();
    let points: Vec<Pt> = if e.from == e.to {
        // A box pointing at itself: a loop out of its right side.
        let c = centers[e.from];
        let s = sizes[e.from];
        let x = c.x + s.x / 2.0;
        vec![
            pt(x + 4.0, c.y - s.y / 4.0),
            pt(x + 40.0, c.y - s.y / 4.0),
            pt(x + 40.0, c.y + s.y / 4.0),
            pt(x + 4.0, c.y + s.y / 4.0),
        ]
    } else {
        let (a, b) = (centers[e.from], centers[e.to]);
        vec![
            boundary(d.nodes[e.from].shape, a, sizes[e.from], b),
            boundary(d.nodes[e.to].shape, b, sizes[e.to], a),
        ]
    };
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

/// Halfway along an arrow, where its label goes.
fn arrow_mid(a: &Element) -> Pt {
    let pts = a.world_points();
    if pts.len() == 2 {
        (pts[0] + pts[1]) * 0.5
    } else {
        pts.iter()
            .copied()
            .reduce(|p, q| p + q)
            .map_or(a.origin(), |s| s * (1.0 / pts.len() as f64))
    }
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
}
