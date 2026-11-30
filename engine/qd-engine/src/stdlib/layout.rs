//! Layout building blocks: containers, alignment, rows/columns/grids, boxes,
//! collapsibles, figures, images and slide helpers.

use super::{b, class_token, css_value, opt_text, require, Builtin, Style};
use crate::eval::{Args, Ctx, Value};
use crate::node::Node;

pub(super) fn functions() -> Vec<Builtin> {
    vec![
        b("container", container, "layout", ".container width:{} height:{} fullwidth:{} foreground:{} background:{} border:{} borderwidth:{} borderstyle:{} radius:{} padding:{} margin:{} alignment:{} textalignment:{} <body>", "Generic box with size, colors, borders and spacing.", ".container padding:{${1:1cm}} background:{${2:#f2f2f2}}\n    ${3:Content}", true),
        b("align", align, "layout", ".align {left|center|right|justify} <body>", "Aligns its content.", ".align {${1:center}}\n    ${2:Content}", true),
        b("center", center, "layout", ".center <body>", "Centers its content.", ".center\n    ${1:Content}", true),
        b("row", row, "layout", ".row alignment:{start|center|end|spacebetween|spacearound|spaceevenly} cross:{start|center|end|stretch} gap:{} <body>", "Places blocks side by side.", ".row alignment:{${1:center}} gap:{${2:1cm}}\n    ${3:Left}\n\n    ${4:Right}", true),
        b("column", column, "layout", ".column alignment:{} cross:{} gap:{} <body>", "Stacks blocks vertically.", ".column gap:{${1:1em}}\n    ${2:Top}\n\n    ${3:Bottom}", true),
        b("grid", grid, "layout", ".grid columns:{2} gap:{} <body>", "Places blocks in a grid.", ".grid columns:{${1:2}}\n    ${2:A}\n\n    ${3:B}", true),
        b("box", box_, "layout", ".box {title?} type:{callout|tip|note|warning|error} <body>", "Highlighted box with an optional title.", ".box {${1:Note}} type:{${2:tip}}\n    ${3:Content}", true),
        b("collapse", collapse, "layout", ".collapse {title} open:{false} <body>", "Section that opens on click.", ".collapse {${1:Details}}\n    ${2:Hidden content}", true),
        b("clip", clip, "layout", ".clip {circle} <body>", "Clips its content to a shape.", ".clip {${1:circle}}\n    ${2:![Photo](photo.png)}", true),
        b("float", float, "layout", ".float {left|right} <body>", "Floats content so text wraps around it.", ".float {${1:right}}\n    ${2:Content}", true),
        b("figure", figure, "layout", ".figure caption:{} <body>", "Numbered figure with a caption.", ".figure caption:{${1:Caption}}\n    ${2:Content}", true),
        b("image", image, "layout", ".image {source} width:{} height:{} alt:{} caption:{}", "Image with an optional size and caption.", ".image {${1:image.png}} width:{${2:50%}}", false),
        b("whitespace", whitespace, "layout", ".whitespace width:{} height:{}", "Empty space.", ".whitespace height:{${1:1cm}}", false),
        b("fragment", fragment, "slides", ".fragment behavior:{show|hide|semihide} <body>", "Slide content revealed step by step.", ".fragment\n    ${1:Revealed later}", true),
        b("speakernote", speakernote, "slides", ".speakernote <body>", "Notes visible only to the presenter.", ".speakernote\n    ${1:Remember to...}", true),
    ]
}

fn element(tag: &'static str, class: String, style: String, children: Vec<Node>) -> Value {
    Value::Nodes(vec![Node::Element {
        tag,
        class,
        style,
        attrs: Vec::new(),
        children,
        src: None,
    }])
}

fn body(ctx: &mut Ctx, a: &Args, i: usize) -> Result<Vec<Node>, String> {
    let v = require(a.body_or(i), "body")?.clone();
    Ok(ctx.to_blocks(&v))
}

fn flex_align(s: &str) -> String {
    match s {
        "start" | "left" => "flex-start",
        "end" | "right" => "flex-end",
        "spacebetween" => "space-between",
        "spacearound" => "space-around",
        "spaceevenly" => "space-evenly",
        other => other,
    }
    .to_string()
}

fn container(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let children = body(ctx, a, 0)?;
    let mut st = Style::default();
    st.set("width", opt_text(ctx, a.named("width")));
    st.set("height", opt_text(ctx, a.named("height")));
    if let Some(v) = a.named("fullwidth") {
        if ctx.to_bool(v)? {
            st.set("width", Some("100%".into()));
        }
    }
    st.set("color", opt_text(ctx, a.named("foreground")));
    st.set("background", opt_text(ctx, a.named("background")));
    if let Some(c) = opt_text(ctx, a.named("border")) {
        let w = opt_text(ctx, a.named("borderwidth")).unwrap_or_else(|| "1px".into());
        let s = opt_text(ctx, a.named("borderstyle")).unwrap_or_else(|| "solid".into());
        st.set("border", Some(format!("{w} {s} {c}")));
    }
    st.set("border-radius", opt_text(ctx, a.named("radius")));
    st.set("padding", opt_text(ctx, a.named("padding")));
    st.set("margin", opt_text(ctx, a.named("margin")));
    if let Some(al) = opt_text(ctx, a.named("alignment")) {
        st.set("display", Some("flex".into()));
        st.set("flex-direction", Some("column".into()));
        st.set("align-items", Some(flex_align(&al)));
    }
    st.set("text-align", opt_text(ctx, a.named("textalignment")));
    Ok(element(
        "div",
        "qd-container".into(),
        st.into_string(),
        children,
    ))
}

fn align(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let dir = ctx.to_text(require(a.get(0), "alignment")?);
    let dir = match dir.as_str() {
        "left" | "start" => "left",
        "right" | "end" => "right",
        "justify" => "justify",
        _ => "center",
    };
    let children = body(ctx, a, 1)?;
    Ok(element(
        "div",
        format!("qd-align qd-align-{dir}"),
        format!("text-align: {dir};"),
        children,
    ))
}

fn center(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let children = body(ctx, a, 0)?;
    Ok(element(
        "div",
        "qd-align qd-align-center".into(),
        "text-align: center;".into(),
        children,
    ))
}

fn stack(ctx: &mut Ctx, a: &Args, dir: &str) -> Result<Value, String> {
    let children = body(ctx, a, 0)?;
    let mut st = Style::default();
    st.set(
        "justify-content",
        opt_text(ctx, a.named("alignment")).map(|s| flex_align(&s)),
    );
    st.set(
        "align-items",
        opt_text(ctx, a.named("cross")).map(|s| flex_align(&s)),
    );
    st.set("gap", opt_text(ctx, a.named("gap")));
    Ok(element(
        "div",
        format!("qd-{dir}"),
        st.into_string(),
        children,
    ))
}

fn row(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    stack(ctx, a, "row")
}

fn column(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    stack(ctx, a, "column")
}

fn grid(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let cols = match a.named("columns") {
        Some(v) => ctx.to_num(v)?.clamp(1.0, 12.0) as usize,
        None => 2,
    };
    let children = body(ctx, a, 0)?;
    let mut st = Style::default();
    st.set(
        "grid-template-columns",
        Some(format!("repeat({cols}, minmax(0, 1fr))")),
    );
    st.set("gap", opt_text(ctx, a.named("gap")));
    Ok(element("div", "qd-grid".into(), st.into_string(), children))
}

fn box_(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let kind = opt_text(ctx, a.named("type"))
        .and_then(|t| class_token(&t))
        .filter(|t| matches!(t.as_str(), "callout" | "tip" | "note" | "warning" | "error"))
        .unwrap_or_else(|| "callout".into());
    // The title is the first positional argument unless the body was passed positionally.
    let (title, children) = match (&a.body, a.pos.len()) {
        (Some(_), _) => (a.get(0).cloned(), body(ctx, a, 0)?),
        (None, 2..) => (a.get(0).cloned(), body(ctx, a, 1)?),
        (None, _) => (None, body(ctx, a, 0)?),
    };
    let mut parts = Vec::new();
    if let Some(t) = title {
        let t = ctx.to_inline(&t);
        if !t.is_empty() {
            parts.push(Node::element("div", "qd-box-title", t));
        }
    }
    parts.push(Node::element("div", "qd-box-body", children));
    let mut st = Style::default();
    st.set("padding", opt_text(ctx, a.named("padding")));
    Ok(element(
        "div",
        format!("qd-box qd-box-{kind}"),
        st.into_string(),
        parts,
    ))
}

fn collapse(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let title = require(a.get(0), "title")?.clone();
    let title = ctx.to_inline(&title);
    let children = body(ctx, a, 1)?;
    let open = match a.named("open") {
        Some(v) => ctx.to_bool(v)?,
        None => false,
    };
    let mut kids = vec![Node::element("summary", "qd-collapse-title", title)];
    kids.extend(children);
    Ok(Value::Nodes(vec![Node::Element {
        tag: "details",
        class: "qd-collapse".into(),
        style: String::new(),
        attrs: if open {
            vec![("open", String::new())]
        } else {
            Vec::new()
        },
        children: kids,
        src: None,
    }]))
}

fn clip(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let shape = ctx.to_text(require(a.get(0), "shape")?);
    let shape = class_token(&shape).unwrap_or_else(|| "circle".into());
    let children = body(ctx, a, 1)?;
    Ok(element(
        "div",
        format!("qd-clip qd-clip-{shape}"),
        String::new(),
        children,
    ))
}

fn float(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let side = ctx.to_text(require(a.get(0), "side")?);
    let side = if side == "left" || side == "start" {
        "left"
    } else {
        "right"
    };
    let children = body(ctx, a, 1)?;
    Ok(element(
        "div",
        format!("qd-float qd-float-{side}"),
        format!("float: {side};"),
        children,
    ))
}

fn figure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let children = body(ctx, a, 0)?;
    let caption = match a.named("caption") {
        Some(c) => {
            let c = c.clone();
            Some(ctx.to_inline(&c))
        }
        None => None,
    };
    Ok(Value::Nodes(vec![Node::Figure {
        content: children,
        caption,
        id: None,
        number: None,
        src: None,
    }]))
}

fn image(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let src = ctx
        .raw_text(require(a.get(0), "source")?)
        .trim()
        .to_string();
    let img = Node::Image {
        src,
        alt: opt_text(ctx, a.named("alt")).unwrap_or_default(),
        title: None,
        width: opt_text(ctx, a.named("width")).and_then(|w| css_value(&w)),
        height: opt_text(ctx, a.named("height")).and_then(|h| css_value(&h)),
    };
    match a.named("caption") {
        Some(c) => {
            let c = c.clone();
            let caption = Some(ctx.to_inline(&c));
            Ok(Value::Nodes(vec![Node::Figure {
                content: vec![img],
                caption,
                id: None,
                number: None,
                src: None,
            }]))
        }
        None => Ok(Value::Nodes(vec![img])),
    }
}

fn whitespace(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let mut st = Style::default();
    st.set("display", Some("inline-block".into()));
    st.set("width", opt_text(ctx, a.named("width")));
    st.set("height", opt_text(ctx, a.named("height")));
    Ok(element(
        "span",
        "qd-whitespace".into(),
        st.into_string(),
        Vec::new(),
    ))
}

fn fragment(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let behavior = opt_text(ctx, a.named("behavior"))
        .and_then(|b| class_token(&b))
        .unwrap_or_else(|| "show".into());
    let children = body(ctx, a, 0)?;
    Ok(element(
        "div",
        format!("qd-fragment qd-fragment-{behavior}"),
        String::new(),
        children,
    ))
}

fn speakernote(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let children = body(ctx, a, 0)?;
    Ok(element(
        "aside",
        "qd-speaker-notes".into(),
        String::new(),
        children,
    ))
}
