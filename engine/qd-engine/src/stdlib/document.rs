//! Document settings and paged-media helpers.

use super::{b, class_token, css_value, opt_text, require, Builtin};
use crate::eval::{Args, Ctx, Value};
use crate::meta::normalize_doctype;
use crate::node::Node;

pub(super) fn functions() -> Vec<Builtin> {
    vec![
        b("docname", docname, "document", ".docname {name}", "Sets (or reads) the document title.", ".docname {${1:My document}}", true),
        b("docauthor", docauthor, "document", ".docauthor {name}", "Sets (or reads) the author.", ".docauthor {${1:Name}}", true),
        b("docauthors", docauthors, "document", ".docauthors <list>", "Sets several authors.", ".docauthors\n    - ${1:Name}\n    - ${2:Name}", true),
        b("doclang", doclang, "document", ".doclang {code}", "Sets the document language (en, pt, ...).", ".doclang {${1:pt}}", true),
        b("doctype", doctype, "document", ".doctype {plain|paged|slides|docs}", "Chooses the kind of document.", ".doctype {${1:paged}}", true),
        b("theme", theme, "document", ".theme {color} layout:{layout}", "Chooses the visual theme.", ".theme {${1:paperwhite}} layout:{${2:latex}}", true),
        b("pageformat", pageformat, "document", ".pageformat {A4|A5|letter|...} orientation:{portrait|landscape} margin:{} width:{} height:{}", "Page size and margins (paged documents).", ".pageformat {${1:A4}} margin:{${2:2cm}}", true),
        b("pagemargin", pagemargin, "document", ".pagemargin {topcenter|bottomcenter|...} <body>", "Content repeated in a page margin.", ".pagemargin {${1:bottomcenter}}\n    .currentpage", true),
        b("footer", footer, "document", ".footer <body>", "Content repeated at the bottom of every page.", ".footer\n    ${1:.currentpage}", true),
        b("currentpage", currentpage, "document", ".currentpage", "Number of the current page.", ".currentpage", false),
        b("totalpages", totalpages, "document", ".totalpages", "Total number of pages.", ".totalpages", false),
        b("pagebreak", pagebreak, "document", ".pagebreak", "Starts a new page.", ".pagebreak", true),
        b("autopagebreak", autopagebreak, "document", ".autopagebreak {depth}", "New page before headings up to a depth.", ".autopagebreak {${1:1}}", true),
        b("noautopagebreak", noautopagebreak, "document", ".noautopagebreak", "Turns automatic page breaks off.", ".noautopagebreak", true),
        b("numbering", numbering, "document", ".numbering <- headings: 1.1 - figures: 1.1 - tables: 1.1 - equations: (1) - code: 1>", "Chooses how headings, figures, tables and equations are numbered.", ".numbering\n    - headings: ${1:1.1.1}\n    - figures: ${2:1.1}\n    - equations: ${3:(1)}", true),
        b("nonumbering", nonumbering, "document", ".nonumbering", "Turns all numbering off.", ".nonumbering", true),
    ]
}

fn getter_or_set(
    ctx: &mut Ctx,
    a: &Args,
    get: fn(&Ctx) -> Option<String>,
    set: fn(&mut Ctx, String),
) -> Result<Value, String> {
    match a.body_or(0) {
        None => Ok(Value::Str(get(ctx).unwrap_or_default())),
        Some(v) => {
            let v = v.clone();
            let t = ctx.to_text(&v);
            set(ctx, t);
            Ok(Value::None)
        }
    }
}

fn docname(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    getter_or_set(
        ctx,
        a,
        |c| c.meta.title.clone(),
        |c, t| c.meta.title = Some(t),
    )
}

fn docauthor(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    getter_or_set(
        ctx,
        a,
        |c| c.meta.authors.first().cloned(),
        |c, t| c.meta.authors = vec![t],
    )
}

fn docauthors(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    match a.body_or(0) {
        None => Ok(Value::Str(ctx.meta.authors.join(", "))),
        Some(v) => {
            let v = v.clone();
            let items = ctx.to_list(&v)?;
            ctx.meta.authors = items.iter().map(|i| ctx.to_text(i)).collect();
            Ok(Value::None)
        }
    }
}

fn doclang(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    match a.get(0) {
        None => Ok(Value::Str(ctx.meta.lang_code().to_string())),
        Some(v) => {
            let v = v.clone();
            let t = ctx.to_text(&v);
            let ok = !t.is_empty()
                && t.len() <= 16
                && t.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if !ok {
                return Err(format!("'{t}' is not a language code"));
            }
            ctx.meta.lang = Some(t);
            Ok(Value::None)
        }
    }
}

fn doctype(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    match a.get(0) {
        None => Ok(Value::Str(ctx.meta.doctype.clone())),
        Some(v) => {
            let v = v.clone();
            let t = ctx.to_text(&v);
            ctx.meta.doctype = normalize_doctype(&t).to_string();
            Ok(Value::None)
        }
    }
}

fn theme(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    if let Some(v) = a.get(0) {
        let v = v.clone();
        let t = ctx.to_text(&v);
        ctx.meta.theme = Some(class_token(&t).ok_or_else(|| format!("'{t}' is not a theme name"))?);
    }
    if let Some(l) = opt_text(ctx, a.named("layout")) {
        ctx.meta.layout =
            Some(class_token(&l).ok_or_else(|| format!("'{l}' is not a layout name"))?);
    }
    Ok(Value::None)
}

fn pageformat(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    if let Some(v) = a.arg(0, "format") {
        let v = v.clone();
        let f = ctx.to_text(&v);
        if !f.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(format!("'{f}' is not a page format"));
        }
        ctx.meta.page.format = Some(f);
    }
    if let Some(o) = opt_text(ctx, a.named("orientation")) {
        if o != "portrait" && o != "landscape" {
            return Err("orientation must be portrait or landscape".into());
        }
        ctx.meta.page.orientation = Some(o);
    }
    for (key, slot) in [("margin", 0), ("width", 1), ("height", 2)] {
        if let Some(v) = opt_text(ctx, a.named(key)) {
            let v = css_value(&v).ok_or_else(|| format!("invalid {key}"))?;
            match slot {
                0 => ctx.meta.page.margin = Some(v),
                1 => ctx.meta.page.width = Some(v),
                _ => ctx.meta.page.height = Some(v),
            }
        }
    }
    Ok(Value::None)
}

pub const MARGIN_POSITIONS: &[&str] = &[
    "topleftcorner",
    "topleft",
    "topcenter",
    "topright",
    "toprightcorner",
    "righttop",
    "rightmiddle",
    "rightbottom",
    "bottomrightcorner",
    "bottomright",
    "bottomcenter",
    "bottomleft",
    "bottomleftcorner",
    "leftbottom",
    "leftmiddle",
    "lefttop",
];

fn margin_node(ctx: &mut Ctx, position: String, body: &Value) -> Result<Value, String> {
    if !MARGIN_POSITIONS.contains(&position.as_str()) {
        return Err(format!("unknown margin position '{position}'"));
    }
    let content = ctx.to_inline(body);
    Ok(Value::Nodes(vec![Node::PageMargin { position, content }]))
}

fn pagemargin(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let pos = ctx
        .to_text(require(a.get(0), "position")?)
        .to_ascii_lowercase();
    let body = require(a.body_or(1), "content")?.clone();
    margin_node(ctx, pos, &body)
}

fn footer(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let body = require(a.body_or(0), "content")?.clone();
    margin_node(ctx, "bottomcenter".into(), &body)
}

fn currentpage(_: &mut Ctx, _: &Args) -> Result<Value, String> {
    Ok(Value::Nodes(vec![Node::CurrentPage]))
}

fn totalpages(_: &mut Ctx, _: &Args) -> Result<Value, String> {
    Ok(Value::Nodes(vec![Node::TotalPages]))
}

fn pagebreak(_: &mut Ctx, _: &Args) -> Result<Value, String> {
    Ok(Value::Nodes(vec![Node::PageBreak]))
}

fn autopagebreak(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let d = match a.get(0) {
        Some(v) => ctx.to_num(v)?.clamp(1.0, 6.0) as u8,
        None => 1,
    };
    ctx.meta.auto_pagebreak = Some(d);
    Ok(Value::None)
}

fn noautopagebreak(ctx: &mut Ctx, _: &Args) -> Result<Value, String> {
    ctx.meta.auto_pagebreak = None;
    Ok(Value::None)
}

const NUMBERING_KINDS: &[&str] = &["headings", "figures", "tables", "equations", "code"];

fn numbering(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let v = require(a.body_or(0), "numbering list")?.clone();
    for (k, val) in ctx.to_dict(&v)? {
        if !NUMBERING_KINDS.contains(&k.as_str()) {
            return Err(format!(
                "unknown numbering kind '{k}' (use {})",
                NUMBERING_KINDS.join(", ")
            ));
        }
        let val = if val == "none" || val.is_empty() {
            None
        } else {
            Some(val)
        };
        ctx.meta.numbering.insert(k, val);
    }
    Ok(Value::None)
}

fn nonumbering(ctx: &mut Ctx, _: &Args) -> Result<Value, String> {
    for k in NUMBERING_KINDS {
        ctx.meta.numbering.insert(k.to_string(), None);
    }
    Ok(Value::None)
}
