//! Evaluator: turns the AST into the output tree, running function calls.
//!
//! Arguments stay as raw markup ([`Value::Markup`]) until a function decides
//! how to read them, which keeps control flow (`.if`, `.foreach`) lazy and
//! mirrors Quarkdown's dynamic typing.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use crate::ast::{Block, Call, Inline, Span};
use crate::block::parse_blocks;
use crate::call::parse_call;
use crate::meta::Meta;
use crate::node::{into_blocks, into_inline, plain_text, Item, Node};
use crate::stdlib;

pub const MAX_DEPTH: usize = 64;
pub const MAX_STEPS: usize = 200_000;
pub const MAX_ITERATIONS: usize = 10_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    None,
    Bool(bool),
    Num(f64),
    Str(String),
    /// Raw source, evaluated when read.
    Markup {
        src: String,
        base: usize,
    },
    Nodes(Vec<Node>),
    List(Vec<Value>),
    Dict(Vec<(String, Value)>),
}

impl Value {
    pub fn markup(src: impl Into<String>, base: usize) -> Value {
        Value::Markup {
            src: src.into(),
            base,
        }
    }
}

pub fn format_num(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.fract() == 0.0 && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    let s = format!("{n:.10}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub optional: bool,
}

#[derive(Debug)]
pub struct UserFn {
    pub params: Vec<Param>,
    pub body: String,
    pub base: usize,
}

#[derive(Debug, Clone)]
pub enum Binding {
    Var(Value),
    Func(Rc<UserFn>),
}

/// Arguments of one invocation, already split into positional, named and body.
#[derive(Debug, Clone)]
pub struct Args {
    pub pos: Vec<Value>,
    pub named: Vec<(String, Value)>,
    pub body: Option<Value>,
    pub span: Span,
    /// Whether the call stands as a block (its own paragraph).
    pub block: bool,
}

impl Args {
    pub fn get(&self, i: usize) -> Option<&Value> {
        self.pos.get(i)
    }
    pub fn named(&self, name: &str) -> Option<&Value> {
        self.named.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }
    /// Named argument `name`, else positional `i`.
    pub fn arg(&self, i: usize, name: &str) -> Option<&Value> {
        self.named(name).or_else(|| self.get(i))
    }
    /// Body argument, else positional `i` (Quarkdown passes the body as the last argument).
    pub fn body_or(&self, i: usize) -> Option<&Value> {
        self.body.as_ref().or_else(|| self.get(i))
    }
}

/// Splits a function/loop body into its parameter line (`a b?:`) and the rest.
pub fn split_params(body: &str) -> (Vec<Param>, String, usize) {
    let mut offset = 0;
    for line in body.split_inclusive('\n') {
        let t = line.trim();
        if t.is_empty() {
            offset += line.len();
            continue;
        }
        if let Some(list) = t.strip_suffix(':') {
            let names: Vec<&str> = list.split_whitespace().collect();
            let valid = names.iter().all(|n| {
                let n = n.trim_end_matches('?');
                !n.is_empty()
                    && n.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                    && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
            if valid {
                let params = names
                    .iter()
                    .map(|n| Param {
                        name: n.trim_end_matches('?').to_string(),
                        optional: n.ends_with('?'),
                    })
                    .collect();
                let rest = &body[offset + line.len()..];
                return (params, rest.to_string(), offset + line.len());
            }
        }
        break;
    }
    (Vec::new(), body.to_string(), 0)
}

pub struct Ctx<'f> {
    pub files: &'f BTreeMap<String, String>,
    pub diags: Vec<Diagnostic>,
    scopes: Vec<HashMap<String, Binding>>,
    pub meta: Meta,
    depth: usize,
    steps: usize,
    pub bib: Option<crate::bib::Bib>,
}

impl<'f> Ctx<'f> {
    pub fn new(files: &'f BTreeMap<String, String>, meta: Meta) -> Self {
        Ctx {
            files,
            diags: Vec::new(),
            scopes: vec![HashMap::new()],
            meta,
            depth: 0,
            steps: 0,
            bib: None,
        }
    }

    // ---- diagnostics -------------------------------------------------------

    pub fn error(&mut self, span: Span, message: impl Into<String>) {
        self.diags.push(Diagnostic {
            severity: Severity::Error,
            message: message.into(),
            start: span.start,
            end: span.end,
        });
    }

    pub fn warn(&mut self, span: Span, message: impl Into<String>) {
        self.diags.push(Diagnostic {
            severity: Severity::Warning,
            message: message.into(),
            start: span.start,
            end: span.end,
        });
    }

    // ---- scopes ------------------------------------------------------------

    pub fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    pub fn define(&mut self, name: &str, binding: Binding) {
        self.scopes
            .last_mut()
            .expect("at least one scope")
            .insert(name.to_string(), binding);
    }

    fn lookup(&self, name: &str) -> Option<&Binding> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    // ---- blocks and inlines ------------------------------------------------

    pub fn eval_blocks(&mut self, blocks: &[Block]) -> Vec<Node> {
        let mut out = Vec::new();
        for b in blocks {
            self.eval_block(b, &mut out);
        }
        out
    }

    fn eval_block(&mut self, block: &Block, out: &mut Vec<Node>) {
        match block {
            Block::Heading {
                level,
                content,
                id,
                numbered,
                span,
            } => {
                if let Some(depth) = self.meta.auto_pagebreak {
                    if *level <= depth && !out.is_empty() && self.meta.doctype == "paged" {
                        out.push(Node::PageBreak);
                    }
                }
                out.push(Node::Heading {
                    level: *level,
                    content: self.eval_inlines(content),
                    id: id.clone(),
                    numbered: *numbered,
                    number: None,
                    src: Some(*span),
                })
            }
            Block::Paragraph { content, id, span } => {
                // An image with a title is a figure with a caption.
                if let [Inline::Image {
                    src,
                    alt,
                    title: Some(title),
                }] = content.as_slice()
                {
                    let caption =
                        self.eval_inlines(&crate::inline::parse_inlines(title, span.start));
                    out.push(Node::Figure {
                        content: vec![Node::Image {
                            src: src.clone(),
                            alt: alt.clone(),
                            title: None,
                            width: None,
                            height: None,
                        }],
                        caption: Some(caption),
                        id: id.clone(),
                        number: None,
                        src: Some(*span),
                    });
                    return;
                }
                let nodes = self.eval_inlines(content);
                // A paragraph made only of a block-producing call is not wrapped in <p>.
                if nodes.iter().any(|n| !n.is_inline()) {
                    out.extend(into_blocks(nodes));
                } else if !nodes.is_empty() {
                    out.push(Node::Para {
                        content: nodes,
                        src: Some(*span),
                    });
                }
            }
            Block::CodeBlock {
                lang,
                text,
                caption,
                span,
            } => out.push(Node::CodeBlock {
                lang: lang.clone(),
                text: text.clone(),
                caption: caption
                    .as_ref()
                    .map(|c| self.eval_inlines(&crate::inline::parse_inlines(c, span.start))),
                id: None,
                number: None,
                src: Some(*span),
            }),
            Block::Math { tex, id, span } => out.push(Node::MathBlock {
                tex: tex.clone(),
                id: id.clone(),
                number: None,
                src: Some(*span),
            }),
            Block::Quote { children, span } => {
                let children = self.eval_blocks(children);
                out.push(Node::Quote {
                    children,
                    src: Some(*span),
                })
            }
            Block::List {
                ordered,
                start,
                tight,
                items,
                span,
            } => {
                let items = items
                    .iter()
                    .map(|it| Item {
                        checked: it.checked,
                        children: self.eval_blocks(&it.children),
                    })
                    .collect();
                out.push(Node::List {
                    ordered: *ordered,
                    start: *start,
                    tight: *tight,
                    items,
                    src: Some(*span),
                })
            }
            Block::Table {
                aligns,
                head,
                rows,
                caption,
                id,
                span,
            } => {
                let head = head.iter().map(|c| self.eval_inlines(c)).collect();
                let rows = rows
                    .iter()
                    .map(|r| r.iter().map(|c| self.eval_inlines(c)).collect())
                    .collect();
                let caption = caption.as_ref().map(|c| self.eval_inlines(c));
                out.push(Node::Table {
                    aligns: aligns.clone(),
                    head,
                    rows,
                    caption,
                    id: id.clone(),
                    number: None,
                    src: Some(*span),
                })
            }
            Block::Rule { .. } => out.push(Node::Rule),
            Block::Call(call) => {
                let v = self.eval_call(call, true);
                let mut nodes = self.value_to_blocks(v);
                tag_src(&mut nodes, call.span);
                out.extend(nodes);
            }
        }
    }

    pub fn eval_inlines(&mut self, inlines: &[Inline]) -> Vec<Node> {
        let mut out = Vec::with_capacity(inlines.len());
        for i in inlines {
            match i {
                Inline::Text(t) => out.push(Node::Text(t.clone())),
                Inline::Emph(c) => out.push(Node::Emph(self.eval_inlines(c))),
                Inline::Strong(c) => out.push(Node::Strong(self.eval_inlines(c))),
                Inline::Strike(c) => out.push(Node::Strike(self.eval_inlines(c))),
                Inline::Code(c) => out.push(Node::Code(c.clone())),
                Inline::Math(m) => out.push(Node::MathInline(m.clone())),
                Inline::Link {
                    href,
                    title,
                    content,
                } => out.push(Node::Link {
                    href: href.clone(),
                    title: title.clone(),
                    content: self.eval_inlines(content),
                }),
                Inline::Image { src, alt, title } => out.push(Node::Image {
                    src: src.clone(),
                    alt: alt.clone(),
                    title: title.clone(),
                    width: None,
                    height: None,
                }),
                Inline::LineBreak => out.push(Node::LineBreak),
                Inline::SoftBreak => out.push(Node::SoftBreak),
                Inline::Call(call) => {
                    let v = self.eval_call(call, false);
                    out.extend(self.value_to_inline(v));
                }
            }
        }
        out
    }

    // ---- calls -------------------------------------------------------------

    /// Evaluates an argument: a lone call is run right away (so `{.sum {1} {2}}`
    /// yields a number), anything else stays as lazy markup.
    pub fn eval_arg(&mut self, raw: &str, base: usize) -> Value {
        let t = raw.trim();
        if t.starts_with('.') {
            if let Some((call, end)) = parse_call(t, 0, base) {
                if end == t.len() {
                    return self.eval_call(&call, false);
                }
            }
        }
        Value::markup(raw, base)
    }

    fn build_args(&mut self, call: &Call, block: bool) -> Args {
        let base = call.span.start;
        let mut pos = Vec::new();
        let mut named = Vec::new();
        for a in &call.args {
            let v = self.eval_arg(&a.value, base);
            match &a.name {
                Some(n) => named.push((n.clone(), v)),
                None => pos.push(v),
            }
        }
        Args {
            pos,
            named,
            body: call.body.as_ref().map(|b| Value::markup(b.clone(), base)),
            span: call.span,
            block,
        }
    }

    pub fn eval_call(&mut self, call: &Call, block: bool) -> Value {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            if self.steps == MAX_STEPS + 1 {
                self.error(call.span, "evaluation stopped: too many function calls");
            }
            return Value::None;
        }
        if self.depth >= MAX_DEPTH {
            self.error(
                call.span,
                format!(".{}: nesting is too deep (max {MAX_DEPTH})", call.name),
            );
            return Value::None;
        }
        self.depth += 1;
        let args = self.build_args(call, block && call.chain.is_empty());
        let mut v = self.invoke(&call.name, args);
        for (i, c) in call.chain.iter().enumerate() {
            let mut a = self.build_args(c, block && i + 1 == call.chain.len());
            a.pos.insert(0, v);
            v = self.invoke(&c.name, a);
        }
        self.depth -= 1;
        v
    }

    pub fn invoke(&mut self, name: &str, args: Args) -> Value {
        if let Some(b) = self.lookup(name).cloned() {
            return match b {
                Binding::Var(v) => v,
                Binding::Func(f) => self.call_user(name, &f, args),
            };
        }
        if let Some(builtin) = stdlib::lookup(name) {
            return match (builtin.f)(self, &args) {
                Ok(v) => v,
                Err(e) => {
                    let msg = format!(".{name}: {e}");
                    self.error(args.span, msg.clone());
                    Value::Nodes(vec![Node::element(
                        "span",
                        "qd-error",
                        vec![Node::text(msg)],
                    )])
                }
            };
        }
        if args.pos.is_empty() && args.named.is_empty() && args.body.is_none() && !args.block {
            // Probably prose such as a file name: keep it as text.
            self.warn(
                args.span,
                format!("unknown function .{name}, shown as text"),
            );
            return Value::Str(format!(".{name}"));
        }
        self.error(args.span, format!("unknown function .{name}"));
        Value::Nodes(vec![Node::element(
            "code",
            "qd-unknown",
            vec![Node::text(format!(".{name}"))],
        )])
    }

    fn call_user(&mut self, name: &str, f: &UserFn, mut args: Args) -> Value {
        self.push_scope();
        let mut pos = std::mem::take(&mut args.pos).into_iter();
        let mut body = args.body.take();
        let n = f.params.len();
        for (i, p) in f.params.iter().enumerate() {
            let v = if let Some(v) = args.named(&p.name).cloned() {
                Some(v)
            } else if let Some(v) = pos.next() {
                Some(v)
            } else if i + 1 == n {
                body.take()
            } else {
                None
            };
            match v {
                Some(v) => self.define(&p.name, Binding::Var(v)),
                None if p.optional => self.define(&p.name, Binding::Var(Value::None)),
                None => {
                    self.pop_scope();
                    let msg = format!(".{name}: missing argument '{}'", p.name);
                    self.error(args.span, msg.clone());
                    return Value::Nodes(vec![Node::element(
                        "span",
                        "qd-error",
                        vec![Node::text(msg)],
                    )]);
                }
            }
        }
        let result = self.eval_body(&f.body, f.base, args.block);
        self.pop_scope();
        result
    }

    /// Evaluates a function or loop body. A body that is a single call
    /// expression returns that call's value (so functions can return numbers).
    pub fn eval_body(&mut self, body: &str, base: usize, block: bool) -> Value {
        let t = body.trim();
        if t.starts_with('.') && !t.contains('\n') {
            if let Some((call, end)) = parse_call(t, 0, base) {
                if end == t.len() {
                    return self.eval_call(&call, block);
                }
            }
        }
        let blocks = parse_blocks(body, base);
        let mut nodes = self.eval_blocks(&blocks);
        crate::node::strip_src(&mut nodes);
        Value::Nodes(if block { nodes } else { into_inline(nodes) })
    }

    // ---- conversions -------------------------------------------------------

    pub fn to_blocks(&mut self, v: &Value) -> Vec<Node> {
        self.value_to_blocks(v.clone())
    }

    pub fn value_to_blocks(&mut self, v: Value) -> Vec<Node> {
        match v {
            Value::None => Vec::new(),
            Value::Markup { src, base } => {
                let blocks = parse_blocks(&src, base);
                let mut nodes = self.eval_blocks(&blocks);
                // Offsets inside arguments and de-indented bodies are not exact,
                // so only the enclosing call keeps a source span.
                crate::node::strip_src(&mut nodes);
                nodes
            }
            Value::Nodes(n) => into_blocks(n),
            Value::List(items) => {
                let items = items
                    .into_iter()
                    .map(|it| Item {
                        checked: None,
                        children: self.value_to_blocks(it),
                    })
                    .collect();
                vec![Node::List {
                    ordered: false,
                    start: 1,
                    tight: true,
                    items,
                    src: None,
                }]
            }
            Value::Dict(entries) => {
                let rows = entries
                    .into_iter()
                    .map(|(k, v)| vec![vec![Node::Text(k)], self.value_to_inline(v)])
                    .collect();
                vec![Node::Table {
                    aligns: vec![crate::ast::Align::None; 2],
                    head: vec![vec![], vec![]],
                    rows,
                    caption: None,
                    id: None,
                    number: None,
                    src: None,
                }]
            }
            other => {
                let t = self.to_text(&other);
                vec![Node::Para {
                    content: vec![Node::Text(t)],
                    src: None,
                }]
            }
        }
    }

    pub fn to_inline(&mut self, v: &Value) -> Vec<Node> {
        self.value_to_inline(v.clone())
    }

    pub fn value_to_inline(&mut self, v: Value) -> Vec<Node> {
        match v {
            Value::None => Vec::new(),
            Value::Markup { .. } => {
                let blocks = self.value_to_blocks(v);
                into_inline(blocks)
            }
            Value::Nodes(n) => into_inline(n),
            Value::List(items) => {
                let mut out = Vec::new();
                for (i, it) in items.into_iter().enumerate() {
                    if i > 0 {
                        out.push(Node::text(", "));
                    }
                    out.extend(self.value_to_inline(it));
                }
                out
            }
            Value::Dict(_) => into_inline(self.value_to_blocks(v)),
            other => {
                let t = self.to_text(&other);
                vec![Node::Text(t)]
            }
        }
    }

    pub fn to_text(&mut self, v: &Value) -> String {
        match v {
            Value::None => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Num(n) => format_num(*n),
            Value::Str(s) => s.clone(),
            Value::Markup { src, base } => {
                // Plain text fast path: no calls, no markup characters.
                if !src.contains([
                    '.', '*', '_', '`', '$', '[', '<', '~', '\\', '#', '>', '|', '-',
                ]) {
                    return src.trim().to_string();
                }
                let inlines = crate::inline::parse_inlines(src.trim(), *base);
                let nodes = self.eval_inlines(&inlines);
                plain_text(&nodes).trim().to_string()
            }
            Value::Nodes(n) => plain_text(n),
            Value::List(items) => items
                .iter()
                .map(|i| self.to_text(i))
                .collect::<Vec<_>>()
                .join(", "),
            Value::Dict(entries) => entries
                .iter()
                .map(|(k, v)| {
                    let vt = self.to_text(v);
                    format!("{k}: {vt}")
                })
                .collect::<Vec<_>>()
                .join(", "),
        }
    }

    /// Reads markup verbatim (no evaluation), e.g. for code bodies and file names.
    pub fn raw_text(&mut self, v: &Value) -> String {
        match v {
            Value::Markup { src, .. } => src.clone(),
            other => self.to_text(other),
        }
    }

    pub fn to_num(&mut self, v: &Value) -> Result<f64, String> {
        match v {
            Value::Num(n) => Ok(*n),
            Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
            other => {
                let t = self.to_text(other);
                t.trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .map_err(|_| format!("'{t}' is not a number"))
            }
        }
    }

    pub fn to_bool(&mut self, v: &Value) -> Result<bool, String> {
        match v {
            Value::Bool(b) => Ok(*b),
            Value::Num(n) => Ok(*n != 0.0),
            Value::None => Ok(false),
            other => {
                let t = self.to_text(other).to_lowercase();
                match t.as_str() {
                    "true" | "yes" | "1" => Ok(true),
                    "false" | "no" | "0" | "" => Ok(false),
                    _ => Err(format!("'{t}' is not a boolean")),
                }
            }
        }
    }

    /// Reads an iterable: a list value, or markup that is a Markdown list.
    pub fn to_list(&mut self, v: &Value) -> Result<Vec<Value>, String> {
        match v {
            Value::List(l) => Ok(l.clone()),
            Value::None => Ok(Vec::new()),
            Value::Markup { src, base } => {
                let blocks = parse_blocks(src, *base);
                if let [Block::List { items, .. }] = blocks.as_slice() {
                    let items = items.clone();
                    let mut out = Vec::new();
                    for it in &items {
                        let nodes = self.eval_blocks(&it.children);
                        out.push(Value::Nodes(nodes));
                    }
                    return Ok(out);
                }
                let t = self.to_text(v);
                Ok(t.split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(|s| Value::Str(s.to_string()))
                    .collect())
            }
            Value::Nodes(nodes) => match nodes.as_slice() {
                [Node::List { items, .. }] => Ok(items
                    .iter()
                    .map(|i| Value::Nodes(i.children.clone()))
                    .collect()),
                _ => Ok(vec![v.clone()]),
            },
            Value::Dict(d) => Ok(d.iter().map(|(_, v)| v.clone()).collect()),
            other => Ok(vec![other.clone()]),
        }
    }

    /// Reads a dictionary written as a Markdown list of `key: value` items.
    pub fn to_dict(&mut self, v: &Value) -> Result<Vec<(String, String)>, String> {
        let src = match v {
            Value::Dict(d) => {
                let d = d.clone();
                return Ok(d.into_iter().map(|(k, v)| (k, self.to_text(&v))).collect());
            }
            Value::Markup { src, .. } => src.clone(),
            other => self.to_text(other),
        };
        let mut out = Vec::new();
        for line in src.lines() {
            let t = line.trim().trim_start_matches(['-', '*', '+']).trim();
            if t.is_empty() {
                continue;
            }
            let (k, v) = t
                .split_once(':')
                .ok_or_else(|| format!("expected 'key: value', found '{t}'"))?;
            out.push((k.trim().to_string(), v.trim().to_string()));
        }
        Ok(out)
    }
}

/// Gives block nodes produced by a call the call's span, so the editor can map
/// preview clicks back to source.
fn tag_src(nodes: &mut [Node], span: Span) {
    if nodes.len() != 1 {
        return;
    }
    match &mut nodes[0] {
        Node::Element { src, .. }
        | Node::Para { src, .. }
        | Node::Figure { src, .. }
        | Node::Table { src, .. }
        | Node::CodeBlock { src, .. }
        | Node::List { src, .. }
        | Node::Quote { src, .. }
            if src.is_none() =>
        {
            *src = Some(span);
        }
        _ => {}
    }
}
