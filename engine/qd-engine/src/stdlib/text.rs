//! Text transformations and styled text.

use super::{b, css_value, opt_text, require, Builtin, Style};
use crate::eval::{Args, Ctx, Value};
use crate::node::Node;

pub(super) fn functions() -> Vec<Builtin> {
    vec![
        b(
            "text",
            text,
            "text",
            ".text {content} size:{} weight:{} style:{} decoration:{} case:{} variant:{} color:{}",
            "Styles a piece of text.",
            ".text {${1:text}} size:{${2:large}}",
            false,
        ),
        b(
            "uppercase",
            uppercase,
            "text",
            ".uppercase {text}",
            "Converts text to UPPERCASE.",
            ".uppercase {${1:text}}",
            false,
        ),
        b(
            "lowercase",
            lowercase,
            "text",
            ".lowercase {text}",
            "Converts text to lowercase.",
            ".lowercase {${1:TEXT}}",
            false,
        ),
        b(
            "capitalize",
            capitalize,
            "text",
            ".capitalize {text}",
            "Capitalizes the first letter.",
            ".capitalize {${1:text}}",
            false,
        ),
        b(
            "concatenate",
            concatenate,
            "text",
            ".concatenate {a} {b} separator:{}",
            "Joins pieces of text.",
            ".concatenate {${1:a}} {${2:b}}",
            false,
        ),
        b(
            "highlight",
            highlight,
            "text",
            ".highlight {text} color:{}",
            "Highlights text like a marker pen.",
            ".highlight {${1:text}}",
            false,
        ),
        b(
            "sup",
            sup,
            "text",
            ".sup {text}",
            "Superscript.",
            ".sup {${1:2}}",
            false,
        ),
        b(
            "sub",
            sub,
            "text",
            ".sub {text}",
            "Subscript.",
            ".sub {${1:2}}",
            false,
        ),
        b(
            "kbd",
            kbd,
            "text",
            ".kbd {keys}",
            "Keyboard key.",
            ".kbd {${1:Ctrl+S}}",
            false,
        ),
        b(
            "code",
            code,
            "text",
            ".code {language} <body>",
            "Code block taken verbatim from the body.",
            ".code {${1:rust}}\n    ${2:fn main() {}}",
            true,
        ),
        b(
            "mermaid",
            mermaid,
            "text",
            ".mermaid <body>",
            "Mermaid diagram.",
            ".mermaid\n    ${1:graph TD\n    A --> B}",
            true,
        ),
        b(
            "loremipsum",
            loremipsum,
            "text",
            ".loremipsum",
            "Placeholder paragraph.",
            ".loremipsum",
            true,
        ),
    ]
}

fn map_text(nodes: &mut [Node], f: &dyn Fn(&str) -> String) {
    for n in nodes {
        match n {
            Node::Text(t) => *t = f(t),
            Node::Emph(c) | Node::Strong(c) | Node::Strike(c) | Node::Fragment(c) => map_text(c, f),
            Node::Link { content, .. }
            | Node::Para { content, .. }
            | Node::Heading { content, .. } => map_text(content, f),
            Node::Element { children, .. } | Node::Quote { children, .. } => map_text(children, f),
            Node::List { items, .. } => {
                for it in items {
                    map_text(&mut it.children, f);
                }
            }
            _ => {}
        }
    }
}

fn transform(ctx: &mut Ctx, args: &Args, f: &dyn Fn(&str) -> String) -> Result<Value, String> {
    let v = require(args.body_or(0), "text")?;
    match v {
        Value::Str(s) => Ok(Value::Str(f(s))),
        other => {
            let mut nodes = ctx.to_inline(other);
            map_text(&mut nodes, f);
            Ok(Value::Nodes(nodes))
        }
    }
}

fn uppercase(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    transform(ctx, a, &|s| s.to_uppercase())
}

fn lowercase(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    transform(ctx, a, &|s| s.to_lowercase())
}

fn capitalize(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let v = require(a.body_or(0), "text")?.clone();
    let s = ctx.to_text(&v);
    let mut c = s.chars();
    Ok(Value::Str(match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }))
}

fn concatenate(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let sep = opt_text(ctx, a.named("separator")).unwrap_or_default();
    let pos = a.pos.clone();
    let parts: Vec<String> = pos.iter().map(|v| ctx.to_text(v)).collect();
    Ok(Value::Str(parts.join(&sep)))
}

fn size(s: &str) -> Option<String> {
    Some(
        match s {
            "tiny" => "0.6em",
            "small" => "0.8em",
            "normal" => "1em",
            "medium" => "1.2em",
            "larger" => "1.5em",
            "large" => "2em",
            "huge" => "3em",
            other => return css_value(other),
        }
        .to_string(),
    )
}

fn span(tag: &'static str, class: &str, style: String, children: Vec<Node>) -> Value {
    Value::Nodes(vec![Node::Element {
        tag,
        class: class.to_string(),
        style,
        attrs: Vec::new(),
        children,
        src: None,
    }])
}

fn text(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let content = require(a.body_or(0), "text")?.clone();
    let children = ctx.to_inline(&content);
    let mut st = Style::default();
    if let Some(s) = opt_text(ctx, a.named("size")) {
        st.set("font-size", size(&s));
    }
    if let Some(w) = opt_text(ctx, a.named("weight")) {
        st.set("font-weight", Some(w));
    }
    if let Some(s) = opt_text(ctx, a.named("style")) {
        st.set("font-style", Some(s));
    }
    if let Some(d) = opt_text(ctx, a.named("decoration")) {
        let d = match d.as_str() {
            "strikethrough" => "line-through".to_string(),
            "all" => "underline overline line-through".to_string(),
            other => other.to_string(),
        };
        st.set("text-decoration", Some(d));
    }
    if let Some(c) = opt_text(ctx, a.named("case")) {
        st.set("text-transform", Some(c));
    }
    if let Some(v) = opt_text(ctx, a.named("variant")) {
        let v = if v == "smallcaps" {
            "small-caps".to_string()
        } else {
            v
        };
        st.set("font-variant", Some(v));
    }
    if let Some(c) = opt_text(ctx, a.named("color")) {
        st.set("color", Some(c));
    }
    Ok(span("span", "qd-text", st.into_string(), children))
}

fn highlight(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let content = require(a.body_or(0), "text")?.clone();
    let children = ctx.to_inline(&content);
    let mut st = Style::default();
    st.set("background-color", opt_text(ctx, a.named("color")));
    Ok(span("mark", "qd-highlight", st.into_string(), children))
}

fn sup(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let c = require(a.get(0), "text")?.clone();
    let ch = ctx.to_inline(&c);
    Ok(span("sup", "", String::new(), ch))
}

fn sub(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let c = require(a.get(0), "text")?.clone();
    let ch = ctx.to_inline(&c);
    Ok(span("sub", "", String::new(), ch))
}

fn kbd(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let c = require(a.get(0), "keys")?.clone();
    let t = ctx.raw_text(&c);
    Ok(span(
        "kbd",
        "",
        String::new(),
        vec![Node::Text(t.trim().to_string())],
    ))
}

fn code(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (lang, body) = match (&a.body, a.pos.len()) {
        (Some(body), _) => (a.get(0).cloned(), body.clone()),
        (None, 2..) => (a.get(0).cloned(), a.pos[1].clone()),
        (None, _) => (None, require(a.get(0), "code")?.clone()),
    };
    let lang = lang
        .map(|l| ctx.raw_text(&l).trim().to_string())
        .filter(|l| !l.is_empty());
    let text = ctx.raw_text(&body);
    Ok(Value::Nodes(vec![Node::CodeBlock {
        lang,
        text,
        caption: None,
        id: None,
        number: None,
        src: None,
    }]))
}

fn mermaid(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let body = require(a.body_or(0), "diagram")?.clone();
    let text = ctx.raw_text(&body);
    Ok(Value::Nodes(vec![Node::Element {
        tag: "pre",
        class: "qd-mermaid".into(),
        style: String::new(),
        attrs: Vec::new(),
        children: vec![Node::Text(text)],
        src: None,
    }]))
}

const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.";

fn loremipsum(_: &mut Ctx, _: &Args) -> Result<Value, String> {
    Ok(Value::Nodes(vec![Node::Para {
        content: vec![Node::text(LOREM)],
        src: None,
    }]))
}
