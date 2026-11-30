//! Cross references, table of contents, citations and bibliography.

use super::{b, opt_text, require, Builtin};
use crate::eval::{Args, Ctx, Value};
use crate::node::Node;

pub(super) fn functions() -> Vec<Builtin> {
    vec![
        b(
            "ref",
            ref_,
            "references",
            ".ref {id}",
            "Number (or title) of a labeled heading, figure, table or equation.",
            ".ref {${1:id}}",
            false,
        ),
        b(
            "tableofcontents",
            toc,
            "references",
            ".tableofcontents title:{} maxdepth:{3}",
            "Table of contents.",
            ".tableofcontents",
            true,
        ),
        b(
            "bibliography",
            bibliography,
            "references",
            ".bibliography {file.bib} style:{numeric|authoryear} title:{}",
            "Bibliography from a BibTeX/BibLaTeX file.",
            ".bibliography {${1:references.bib}}",
            true,
        ),
        b(
            "cite",
            cite,
            "references",
            ".cite {key}",
            "Citation of a bibliography entry.",
            ".cite {${1:key}}",
            false,
        ),
    ]
}

fn ref_(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let id = ctx
        .raw_text(require(a.get(0), "id")?)
        .trim()
        .trim_start_matches('#')
        .to_string();
    Ok(Value::Nodes(vec![Node::Ref(id)]))
}

fn toc(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let title = match a.arg(0, "title") {
        Some(t) => {
            let t = t.clone();
            Some(ctx.to_inline(&t))
        }
        None => None,
    };
    let depth = match a.named("maxdepth") {
        Some(v) => ctx.to_num(v)?.clamp(1.0, 6.0) as u8,
        None => 3,
    };
    Ok(Value::Nodes(vec![Node::Toc { title, depth }]))
}

fn bibliography(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let name = ctx.raw_text(require(a.get(0), "file")?).trim().to_string();
    let content = ctx
        .files
        .get(&name)
        .ok_or_else(|| format!("file '{name}' is not part of this document"))?;
    let style = opt_text(ctx, a.named("style")).unwrap_or_else(|| "numeric".into());
    let bib = crate::bib::Bib::parse(content, &style)?;
    ctx.bib = Some(bib);
    let title = match a.named("title") {
        Some(t) => {
            let t = t.clone();
            Some(ctx.to_inline(&t))
        }
        None => None,
    };
    Ok(Value::Nodes(vec![Node::Bibliography { title }]))
}

fn cite(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let raw = ctx.raw_text(require(a.get(0), "key")?);
    let keys: Vec<String> = raw
        .split(',')
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .collect();
    if keys.is_empty() {
        return Err("missing key".into());
    }
    Ok(Value::Nodes(vec![Node::Cite(keys)]))
}
