//! Resolution pass: numbers headings, figures, tables, code and equations,
//! gives every heading an id, and collects the data the renderer needs for
//! the table of contents and cross references.

use std::collections::{HashMap, HashSet};

use crate::ast::Span;
use crate::meta::Meta;
use crate::node::{plain_text, Node};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Counter {
    Arabic,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Counter(Counter),
    Lit(String),
}

fn parse_format(s: &str) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    for c in s.chars() {
        let counter = match c {
            '1' => Some(Counter::Arabic),
            'a' => Some(Counter::LowerAlpha),
            'A' => Some(Counter::UpperAlpha),
            'i' => Some(Counter::LowerRoman),
            'I' => Some(Counter::UpperRoman),
            _ => None,
        };
        match counter {
            Some(k) => out.push(Tok::Counter(k)),
            None => match out.last_mut() {
                Some(Tok::Lit(l)) => l.push(c),
                _ => out.push(Tok::Lit(c.to_string())),
            },
        }
    }
    out
}

fn counters(fmt: &[Tok]) -> usize {
    fmt.iter().filter(|t| matches!(t, Tok::Counter(_))).count()
}

fn alpha(mut n: u32, upper: bool) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        let c = (b'a' + (n % 26) as u8) as char;
        s.push(if upper { c.to_ascii_uppercase() } else { c });
        n /= 26;
    }
    s.iter().rev().collect()
}

fn roman(mut n: u32, upper: bool) -> String {
    if n == 0 || n >= 4000 {
        return n.to_string();
    }
    const T: &[(u32, &str)] = &[
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut s = String::new();
    for (v, r) in T {
        while n >= *v {
            s.push_str(r);
            n -= v;
        }
    }
    if upper {
        s.to_uppercase()
    } else {
        s
    }
}

fn fmt_counter(k: Counter, n: u32) -> String {
    match k {
        Counter::Arabic => n.to_string(),
        Counter::LowerAlpha => alpha(n, false),
        Counter::UpperAlpha => alpha(n, true),
        Counter::LowerRoman => roman(n, false),
        Counter::UpperRoman => roman(n, true),
    }
}

/// Formats the first `values.len()` counters of a heading format.
fn format_heading(fmt: &[Tok], values: &[u32]) -> String {
    let mut out = String::new();
    let mut used = 0;
    let mut pending = String::new();
    for t in fmt {
        match t {
            Tok::Lit(l) => pending.push_str(l),
            Tok::Counter(k) => {
                if used == values.len() {
                    break;
                }
                out.push_str(&pending);
                pending.clear();
                out.push_str(&fmt_counter(*k, values[used]));
                used += 1;
            }
        }
    }
    if used == counters(fmt) {
        out.push_str(&pending);
    }
    out
}

/// Formats an element number: the leading counters take heading values, the last one the element index.
fn format_element(fmt: &[Tok], prefix: &[u32], n: u32) -> String {
    let total = counters(fmt);
    let mut out = String::new();
    let mut i = 0;
    for t in fmt {
        match t {
            Tok::Lit(l) => out.push_str(l),
            Tok::Counter(k) => {
                let v = if i + 1 == total {
                    n
                } else {
                    prefix.get(i).copied().unwrap_or(0)
                };
                out.push_str(&fmt_counter(*k, v));
                i += 1;
            }
        }
    }
    out
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    let t = out.trim_end_matches('-').to_string();
    if t.is_empty() {
        "section".into()
    } else {
        t
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TocEntry {
    pub level: u8,
    pub number: Option<String>,
    pub text: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct OutlineEntry {
    pub level: u8,
    pub number: Option<String>,
    pub text: String,
    pub id: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LabelKind {
    Heading,
    Figure,
    Table,
    Code,
    Equation,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub kind: LabelKind,
    pub number: Option<String>,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Resolution {
    pub toc: Vec<TocEntry>,
    pub outline: Vec<OutlineEntry>,
    pub labels: HashMap<String, Label>,
    pub missing_refs: Vec<String>,
}

struct Resolver {
    heading_fmt: Option<Vec<Tok>>,
    fmts: HashMap<&'static str, Option<Vec<Tok>>>,
    heads: [u32; 6],
    elements: HashMap<&'static str, (Vec<u32>, u32)>,
    used_ids: HashSet<String>,
    res: Resolution,
    refs: Vec<String>,
}

impl Resolver {
    fn unique_id(&mut self, base: String) -> String {
        if self.used_ids.insert(base.clone()) {
            return base;
        }
        let mut i = 2;
        loop {
            let candidate = format!("{base}-{i}");
            if self.used_ids.insert(candidate.clone()) {
                return candidate;
            }
            i += 1;
        }
    }

    fn element_number(&mut self, kind: &'static str) -> Option<String> {
        let fmt = self.fmts.get(kind)?.clone()?;
        let c = counters(&fmt);
        if c == 0 {
            return None;
        }
        let prefix: Vec<u32> = self.heads[..(c - 1).min(6)].to_vec();
        let entry = self.elements.entry(kind).or_insert((prefix.clone(), 0));
        if entry.0 != prefix {
            *entry = (prefix.clone(), 0);
        }
        entry.1 += 1;
        Some(format_element(&fmt, &prefix, entry.1))
    }

    fn label(
        &mut self,
        id: &Option<String>,
        kind: LabelKind,
        number: &Option<String>,
        text: String,
    ) {
        if let Some(id) = id {
            self.used_ids.insert(id.clone());
            self.res.labels.insert(
                id.clone(),
                Label {
                    kind,
                    number: number.clone(),
                    text,
                },
            );
        }
    }

    fn walk(&mut self, nodes: &mut [Node]) {
        for n in nodes {
            self.visit(n);
        }
    }

    fn visit(&mut self, node: &mut Node) {
        match node {
            Node::Heading {
                level,
                content,
                id,
                numbered,
                number,
                src,
            } => {
                let text = plain_text(content).trim().to_string();
                let l = (*level as usize).clamp(1, 6);
                if *numbered {
                    self.heads[l - 1] += 1;
                    for h in &mut self.heads[l..] {
                        *h = 0;
                    }
                    if let Some(fmt) = &self.heading_fmt {
                        if l <= counters(fmt) {
                            *number = Some(format_heading(fmt, &self.heads[..l]));
                        }
                    }
                }
                let final_id = match id {
                    Some(explicit) => explicit.clone(),
                    None => {
                        let generated = self.unique_id(slugify(&text));
                        *id = Some(generated.clone());
                        generated
                    }
                };
                self.label(
                    &Some(final_id.clone()),
                    LabelKind::Heading,
                    number,
                    text.clone(),
                );
                if *numbered {
                    self.res.toc.push(TocEntry {
                        level: *level,
                        number: number.clone(),
                        text: text.clone(),
                        id: final_id.clone(),
                    });
                }
                if let Some(Span { start, end }) = src {
                    self.res.outline.push(OutlineEntry {
                        level: *level,
                        number: number.clone(),
                        text,
                        id: final_id,
                        start: *start,
                        end: *end,
                    });
                }
                self.walk(content);
            }
            Node::Figure {
                content,
                caption,
                id,
                number,
                ..
            } => {
                self.walk(content);
                if let Some(c) = caption {
                    *number = self.element_number("figures");
                    let text = plain_text(c);
                    self.label(id, LabelKind::Figure, number, text);
                }
            }
            Node::Table {
                caption,
                id,
                number,
                head,
                rows,
                ..
            } => {
                for c in head.iter_mut() {
                    self.walk(c);
                }
                for r in rows.iter_mut() {
                    for c in r.iter_mut() {
                        self.walk(c);
                    }
                }
                if let Some(c) = caption {
                    *number = self.element_number("tables");
                    let text = plain_text(c);
                    self.label(id, LabelKind::Table, number, text);
                }
            }
            Node::CodeBlock {
                caption: Some(c),
                id,
                number,
                ..
            } => {
                *number = self.element_number("code");
                let text = plain_text(c);
                self.label(id, LabelKind::Code, number, text);
            }
            Node::MathBlock {
                id, number, tex, ..
            } => {
                *number = self.element_number("equations");
                let t = tex.clone();
                self.label(id, LabelKind::Equation, number, t);
            }
            Node::Ref(id) => self.refs.push(id.clone()),
            Node::Para { content, .. }
            | Node::Emph(content)
            | Node::Strong(content)
            | Node::Strike(content)
            | Node::Fragment(content)
            | Node::Link { content, .. }
            | Node::PageMargin { content, .. } => self.walk(content),
            Node::Quote { children, .. } | Node::Element { children, .. } => self.walk(children),
            Node::List { items, .. } => {
                for it in items {
                    self.walk(&mut it.children);
                }
            }
            _ => {}
        }
    }
}

pub fn resolve(nodes: &mut [Node], meta: &Meta) -> Resolution {
    let fmt = |k: &str| meta.numbering_for(k).map(|f| parse_format(&f));
    let mut fmts = HashMap::new();
    for k in ["figures", "tables", "code", "equations"] {
        fmts.insert(k, fmt(k));
    }
    let mut r = Resolver {
        heading_fmt: fmt("headings"),
        fmts,
        heads: [0; 6],
        elements: HashMap::new(),
        used_ids: HashSet::new(),
        res: Resolution::default(),
        refs: Vec::new(),
    };
    // Explicit ids are reserved first so generated slugs never collide with them.
    collect_ids(nodes, &mut r.used_ids);
    r.walk(nodes);
    let refs = std::mem::take(&mut r.refs);
    for id in refs {
        if !r.res.labels.contains_key(&id) && !r.res.missing_refs.contains(&id) {
            r.res.missing_refs.push(id);
        }
    }
    r.res
}

fn collect_ids(nodes: &[Node], ids: &mut HashSet<String>) {
    for n in nodes {
        match n {
            Node::Heading { id: Some(id), .. }
            | Node::Figure { id: Some(id), .. }
            | Node::Table { id: Some(id), .. }
            | Node::MathBlock { id: Some(id), .. } => {
                ids.insert(id.clone());
            }
            Node::Element { children, .. }
            | Node::Quote { children, .. }
            | Node::Fragment(children) => collect_ids(children, ids),
            Node::List { items, .. } => {
                for it in items {
                    collect_ids(&it.children, ids);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_formats() {
        let f = parse_format("1.A.a");
        assert_eq!(format_heading(&f, &[2]), "2");
        assert_eq!(format_heading(&f, &[2, 3]), "2.C");
        assert_eq!(format_heading(&f, &[2, 3, 4]), "2.C.d");
        let r = parse_format("I.i");
        assert_eq!(format_heading(&r, &[4, 9]), "IV.ix");
    }

    #[test]
    fn element_formats() {
        assert_eq!(format_element(&parse_format("1.1"), &[3], 2), "3.2");
        assert_eq!(format_element(&parse_format("(1)"), &[], 7), "(7)");
    }

    #[test]
    fn slugs() {
        assert_eq!(slugify("Olá, Mundo! 2026"), "olá-mundo-2026");
        assert_eq!(slugify("***"), "section");
    }
}
