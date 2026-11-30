//! HTML and CSS rendering. All text and attribute values are escaped; URLs are
//! filtered so a note can never run script in the preview.

use std::fmt::Write as _;

use crate::ast::{Align, Span};
use crate::bib::Bib;
use crate::meta::{label, Meta};
use crate::node::{Item, Node};
use crate::resolve::{Resolution, TocEntry};

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Returns the URL if it is safe to put in `href`/`src`.
pub fn safe_url(url: &str, image: bool) -> Option<String> {
    let t = url.trim();
    let cleaned: String = t
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if let Some(colon) = cleaned.find(':') {
        let scheme = &cleaned[..colon];
        let is_scheme = !scheme.is_empty()
            && !scheme.contains(['/', '?', '#'])
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
        if is_scheme {
            let ok = match scheme {
                "http" | "https" => true,
                "mailto" | "tel" => !image,
                "qn-asset" => true,
                "data" => {
                    image
                        && [
                            "data:image/png",
                            "data:image/jpeg",
                            "data:image/gif",
                            "data:image/webp",
                        ]
                        .iter()
                        .any(|p| cleaned.starts_with(p))
                }
                _ => false,
            };
            if !ok {
                return None;
            }
        }
    }
    Some(t.to_string())
}

pub struct Rendered {
    pub html: String,
    pub css: String,
}

struct Renderer<'a> {
    out: String,
    css: String,
    meta: &'a Meta,
    res: &'a Resolution,
    bib: Option<&'a Bib>,
    margins: usize,
    missing_cites: Vec<String>,
    paged: bool,
}

fn src_attr(src: &Option<Span>) -> String {
    match src {
        Some(s) => format!(" data-src=\"{}-{}\"", s.start, s.end),
        None => String::new(),
    }
}

fn id_attr(id: &Option<String>) -> String {
    match id {
        Some(i) => format!(" id=\"{}\"", escape(i)),
        None => String::new(),
    }
}

fn margin_area(pos: &str) -> &'static str {
    match pos {
        "topleftcorner" => "top-left-corner",
        "topleft" => "top-left",
        "topcenter" => "top-center",
        "topright" => "top-right",
        "toprightcorner" => "top-right-corner",
        "righttop" => "right-top",
        "rightmiddle" => "right-middle",
        "rightbottom" => "right-bottom",
        "bottomrightcorner" => "bottom-right-corner",
        "bottomright" => "bottom-right",
        "bottomleft" => "bottom-left",
        "bottomleftcorner" => "bottom-left-corner",
        "leftbottom" => "left-bottom",
        "leftmiddle" => "left-middle",
        "lefttop" => "left-top",
        _ => "bottom-center",
    }
}

impl<'a> Renderer<'a> {
    fn push(&mut self, s: &str) {
        self.out.push_str(s);
    }

    fn text(&mut self, s: &str) {
        let e = escape(s);
        self.out.push_str(&e);
    }

    fn nodes(&mut self, nodes: &[Node]) {
        for n in nodes {
            self.node(n);
        }
    }

    fn caption(&mut self, kind: &str, number: &Option<String>, caption: &[Node]) {
        self.push("<figcaption>");
        if let Some(n) = number {
            let l = label(self.meta.lang_code(), kind);
            let _ = write!(
                self.out,
                "<span class=\"qd-caption-label\">{} {}</span> ",
                escape(l),
                escape(n)
            );
        }
        self.nodes(caption);
        self.push("</figcaption>");
    }

    fn list_items(&mut self, items: &[Item], tight: bool) {
        for it in items {
            match it.checked {
                Some(c) => {
                    self.push("<li class=\"qd-task\"><input type=\"checkbox\" disabled");
                    if c {
                        self.push(" checked");
                    }
                    self.push("> ");
                }
                None => self.push("<li>"),
            }
            for child in &it.children {
                match child {
                    Node::Para { content, .. } if tight => self.nodes(content),
                    other => self.node(other),
                }
            }
            self.push("</li>");
        }
    }

    fn toc(&mut self, title: &Option<Vec<Node>>, depth: u8) {
        self.push("<nav class=\"qd-toc\"><div class=\"qd-toc-title\">");
        match title {
            Some(t) => self.nodes(t),
            None => {
                let l = label(self.meta.lang_code(), "toc");
                self.text(l);
            }
        }
        self.push("</div>");
        let entries: Vec<&TocEntry> = self.res.toc.iter().filter(|e| e.level <= depth).collect();
        if entries.is_empty() {
            self.push("</nav>");
            return;
        }
        let base = entries.iter().map(|e| e.level).min().unwrap_or(1);
        let mut open = 0usize;
        let mut li_open = [false; 8];
        for e in &entries {
            let target = (e.level - base + 1) as usize;
            while open < target {
                self.push("<ol>");
                open += 1;
                li_open[open] = false;
            }
            while open > target {
                if li_open[open] {
                    self.push("</li>");
                }
                self.push("</ol>");
                open -= 1;
            }
            if li_open[open] {
                self.push("</li>");
            }
            let _ = write!(self.out, "<li><a href=\"#{}\">", escape(&e.id));
            if let Some(n) = &e.number {
                let _ = write!(self.out, "<span class=\"qd-number\">{}</span> ", escape(n));
            }
            self.text(&e.text);
            self.push("</a>");
            li_open[open] = true;
        }
        while open > 0 {
            if li_open[open] {
                self.push("</li>");
            }
            self.push("</ol>");
            open -= 1;
        }
        self.push("</nav>");
    }

    fn bibliography(&mut self, title: &Option<Vec<Node>>) {
        let Some(bib) = self.bib else {
            return;
        };
        self.push("<section class=\"qd-bibliography\"><div class=\"qd-bib-title\">");
        match title {
            Some(t) => self.nodes(t),
            None => {
                let l = label(self.meta.lang_code(), "bibliography");
                self.text(l);
            }
        }
        self.push("</div><ol class=\"qd-bib-list\">");
        for (i, e) in bib.entries.iter().enumerate() {
            let _ = write!(
                self.out,
                "<li class=\"qd-bib-entry\" id=\"bib-{}\">",
                escape(&e.key)
            );
            let l = bib.label(i);
            if !l.is_empty() {
                let _ = write!(
                    self.out,
                    "<span class=\"qd-bib-label\">{}</span> ",
                    escape(&l)
                );
            }
            if !e.authors.is_empty() {
                self.text(&e.authors.join(", "));
                self.push(". ");
            }
            if let Some(t) = &e.title {
                let _ = write!(self.out, "<em>{}</em>. ", escape(t));
            }
            if let Some(c) = &e.container {
                self.text(c);
                self.push(if e.year.is_some() { ", " } else { ". " });
            }
            if let Some(y) = &e.year {
                self.text(y);
                self.push(". ");
            }
            if let Some(doi) = &e.doi {
                let href = format!("https://doi.org/{doi}");
                let _ = write!(
                    self.out,
                    "<a href=\"{}\">doi:{}</a>",
                    escape(&href),
                    escape(doi)
                );
            } else if let Some(u) = e.url.as_deref().and_then(|u| safe_url(u, false)) {
                let _ = write!(self.out, "<a href=\"{}\">{}</a>", escape(&u), escape(&u));
            }
            self.push("</li>");
        }
        self.push("</ol></section>");
    }

    fn node(&mut self, node: &Node) {
        match node {
            Node::Heading {
                level,
                content,
                id,
                number,
                numbered,
                src,
            } => {
                let l = (*level).clamp(1, 6);
                let class = if *numbered {
                    ""
                } else {
                    " class=\"qd-decorative\""
                };
                let _ = write!(self.out, "<h{l}{}{}{class}>", id_attr(id), src_attr(src));
                if let Some(n) = number {
                    let _ = write!(self.out, "<span class=\"qd-number\">{}</span> ", escape(n));
                }
                self.nodes(content);
                let _ = write!(self.out, "</h{l}>");
            }
            Node::Para { content, src } => {
                let _ = write!(self.out, "<p{}>", src_attr(src));
                self.nodes(content);
                self.push("</p>");
            }
            Node::Text(t) => self.text(t),
            Node::Emph(c) => {
                self.push("<em>");
                self.nodes(c);
                self.push("</em>");
            }
            Node::Strong(c) => {
                self.push("<strong>");
                self.nodes(c);
                self.push("</strong>");
            }
            Node::Strike(c) => {
                self.push("<del>");
                self.nodes(c);
                self.push("</del>");
            }
            Node::Code(c) => {
                self.push("<code>");
                self.text(c);
                self.push("</code>");
            }
            Node::CodeBlock {
                lang,
                text,
                caption,
                id,
                number,
                src,
            } => {
                if caption.is_some() {
                    let _ = write!(
                        self.out,
                        "<figure class=\"qd-code-figure\"{}{}>",
                        id_attr(id),
                        src_attr(src)
                    );
                }
                let lang_cls = lang
                    .as_deref()
                    .map(|l| {
                        l.chars()
                            .filter(|c| c.is_ascii_alphanumeric() || "+-#_".contains(*c))
                            .collect::<String>()
                    })
                    .unwrap_or_default();
                let src_a = if caption.is_some() {
                    String::new()
                } else {
                    src_attr(src)
                };
                if lang_cls.is_empty() {
                    let _ = write!(self.out, "<pre class=\"qd-code\"{src_a}><code>");
                } else {
                    let _ = write!(
                        self.out,
                        "<pre class=\"qd-code\" data-lang=\"{lang_cls}\"{src_a}><code class=\"language-{lang_cls}\">"
                    );
                }
                self.text(text);
                self.push("</code></pre>");
                if let Some(c) = caption {
                    self.caption("code", number, c);
                    self.push("</figure>");
                }
            }
            Node::MathInline(tex) => {
                let e = escape(tex);
                let _ = write!(
                    self.out,
                    "<span class=\"qd-math\" data-tex=\"{e}\">{e}</span>"
                );
            }
            Node::MathBlock {
                tex,
                id,
                number,
                src,
            } => {
                let e = escape(tex);
                let _ = write!(
                    self.out,
                    "<div class=\"qd-math-block\"{}{}><span class=\"qd-math qd-display\" data-tex=\"{e}\">{e}</span>",
                    id_attr(id),
                    src_attr(src)
                );
                if let Some(n) = number {
                    let _ = write!(
                        self.out,
                        "<span class=\"qd-eq-number\">{}</span>",
                        escape(n)
                    );
                }
                self.push("</div>");
            }
            Node::Link {
                href,
                title,
                content,
            } => {
                match safe_url(href, false) {
                    Some(u) => {
                        let _ = write!(self.out, "<a href=\"{}\"", escape(&u));
                        if let Some(t) = title {
                            let _ = write!(self.out, " title=\"{}\"", escape(t));
                        }
                        self.push(">");
                    }
                    None => self.push("<a class=\"qd-unsafe-link\">"),
                }
                self.nodes(content);
                self.push("</a>");
            }
            Node::Image {
                src,
                alt,
                title,
                width,
                height,
            } => {
                let Some(u) = safe_url(src, true) else {
                    let _ = write!(
                        self.out,
                        "<span class=\"qd-unsafe-image\">{}</span>",
                        escape(alt)
                    );
                    return;
                };
                let _ = write!(
                    self.out,
                    "<img src=\"{}\" alt=\"{}\"",
                    escape(&u),
                    escape(alt)
                );
                if let Some(t) = title {
                    let _ = write!(self.out, " title=\"{}\"", escape(t));
                }
                let mut style = String::new();
                if let Some(w) = width {
                    let _ = write!(style, "width: {w};");
                }
                if let Some(h) = height {
                    let _ = write!(style, "height: {h};");
                }
                if !style.is_empty() {
                    let _ = write!(self.out, " style=\"{}\"", escape(&style));
                }
                self.push(" loading=\"lazy\">");
            }
            Node::Figure {
                content,
                caption,
                id,
                number,
                src,
            } => {
                let _ = write!(
                    self.out,
                    "<figure class=\"qd-figure\"{}{}>",
                    id_attr(id),
                    src_attr(src)
                );
                self.nodes(content);
                if let Some(c) = caption {
                    self.caption("figure", number, c);
                }
                self.push("</figure>");
            }
            Node::Table {
                aligns,
                head,
                rows,
                caption,
                id,
                number,
                src,
            } => {
                let wrap = caption.is_some();
                if wrap {
                    let _ = write!(
                        self.out,
                        "<figure class=\"qd-table-figure\"{}{}><table class=\"qd-table\">",
                        id_attr(id),
                        src_attr(src)
                    );
                } else {
                    let _ = write!(self.out, "<table class=\"qd-table\"{}>", src_attr(src));
                }
                let align = |i: usize| match aligns.get(i) {
                    Some(Align::Left) => " style=\"text-align: left\"",
                    Some(Align::Center) => " style=\"text-align: center\"",
                    Some(Align::Right) => " style=\"text-align: right\"",
                    _ => "",
                };
                if head.iter().any(|c| !c.is_empty()) {
                    self.push("<thead><tr>");
                    for (i, c) in head.iter().enumerate() {
                        let _ = write!(self.out, "<th{}>", align(i));
                        self.nodes(c);
                        self.push("</th>");
                    }
                    self.push("</tr></thead>");
                }
                self.push("<tbody>");
                for r in rows {
                    self.push("<tr>");
                    for (i, c) in r.iter().enumerate() {
                        let _ = write!(self.out, "<td{}>", align(i));
                        self.nodes(c);
                        self.push("</td>");
                    }
                    self.push("</tr>");
                }
                self.push("</tbody></table>");
                if let Some(c) = caption {
                    self.caption("table", number, c);
                    self.push("</figure>");
                }
            }
            Node::List {
                ordered,
                start,
                tight,
                items,
                src,
            } => {
                if *ordered {
                    let start_attr = if *start != 1 {
                        format!(" start=\"{start}\"")
                    } else {
                        String::new()
                    };
                    let _ = write!(self.out, "<ol{start_attr}{}>", src_attr(src));
                    self.list_items(items, *tight);
                    self.push("</ol>");
                } else {
                    let _ = write!(self.out, "<ul{}>", src_attr(src));
                    self.list_items(items, *tight);
                    self.push("</ul>");
                }
            }
            Node::Quote { children, src } => {
                let _ = write!(self.out, "<blockquote{}>", src_attr(src));
                self.nodes(children);
                self.push("</blockquote>");
            }
            Node::Rule => self.push("<hr>"),
            Node::LineBreak => self.push("<br>"),
            Node::SoftBreak => self.push("\n"),
            Node::Element {
                tag,
                class,
                style,
                attrs,
                children,
                src,
            } => {
                let _ = write!(self.out, "<{tag}");
                if !class.is_empty() {
                    let _ = write!(self.out, " class=\"{}\"", escape(class));
                }
                if !style.is_empty() {
                    let _ = write!(self.out, " style=\"{}\"", escape(style));
                }
                for (k, v) in attrs {
                    if v.is_empty() {
                        let _ = write!(self.out, " {k}");
                    } else {
                        let _ = write!(self.out, " {k}=\"{}\"", escape(v));
                    }
                }
                let s = src_attr(src);
                self.push(&s);
                self.push(">");
                self.nodes(children);
                let _ = write!(self.out, "</{tag}>");
            }
            Node::Ref(id) => match self.res.labels.get(id) {
                Some(l) => {
                    let shown = l.number.clone().unwrap_or_else(|| l.text.clone());
                    let _ = write!(
                        self.out,
                        "<a class=\"qd-ref\" href=\"#{}\">{}</a>",
                        escape(id),
                        escape(&shown)
                    );
                }
                None => self.push("<span class=\"qd-ref qd-unresolved\">??</span>"),
            },
            Node::Toc { title, depth } => self.toc(title, *depth),
            Node::Bibliography { title } => self.bibliography(title),
            Node::Cite(keys) => match self.bib {
                Some(b) => {
                    let (text, missing) = b.cite(keys);
                    self.missing_cites.extend(missing);
                    let target = keys
                        .first()
                        .map(|k| format!("#bib-{}", escape(k)))
                        .unwrap_or_default();
                    let _ = write!(
                        self.out,
                        "<a class=\"qd-cite\" href=\"{target}\">{}</a>",
                        escape(&text)
                    );
                }
                None => {
                    self.missing_cites.extend(keys.iter().cloned());
                    let _ = write!(
                        self.out,
                        "<span class=\"qd-cite qd-unresolved\">[{}]</span>",
                        escape(&keys.join(", "))
                    );
                }
            },
            Node::PageBreak => self.push("<div class=\"qd-pagebreak\"></div>"),
            Node::PageMargin { position, content } => {
                if !self.paged {
                    return;
                }
                let name = format!("qd-pm-{}", self.margins);
                self.margins += 1;
                let _ = write!(
                    self.out,
                    "<div class=\"qd-pagemargin\" style=\"position: running({name})\">"
                );
                self.nodes(content);
                self.push("</div>");
                let _ = writeln!(
                    self.css,
                    "@page {{ @{} {{ content: element({name}); }} }}",
                    margin_area(position)
                );
            }
            Node::CurrentPage => self.push("<span class=\"qd-currentpage\"></span>"),
            Node::TotalPages => self.push("<span class=\"qd-totalpages\"></span>"),
            Node::Fragment(c) => self.nodes(c),
        }
    }
}

fn page_css(meta: &Meta) -> String {
    let mut css = String::new();
    let p = &meta.page;
    let size = match (&p.width, &p.height) {
        (Some(w), Some(h)) => Some(format!("{w} {h}")),
        _ => {
            let f = p.format.clone().unwrap_or_else(|| "A4".into());
            Some(match &p.orientation {
                Some(o) => format!("{f} {o}"),
                None => f,
            })
        }
    };
    let margin = p.margin.clone().unwrap_or_else(|| "2cm".into());
    let _ = writeln!(
        css,
        "@page {{ size: {}; margin: {margin}; }}",
        size.unwrap_or_default()
    );
    css.push_str(".qd-currentpage::after { content: counter(page); }\n");
    css.push_str(".qd-totalpages::after { content: counter(pages); }\n");
    css.push_str(".qd-pagebreak { break-after: page; }\n");
    css
}

pub struct RenderReport {
    pub rendered: Rendered,
    pub missing_cites: Vec<String>,
}

pub fn render(nodes: &[Node], meta: &Meta, res: &Resolution, bib: Option<&Bib>) -> RenderReport {
    let paged = meta.doctype == "paged";
    let mut r = Renderer {
        out: String::new(),
        css: if paged { page_css(meta) } else { String::new() },
        meta,
        res,
        bib,
        margins: 0,
        missing_cites: Vec::new(),
        paged,
    };
    let mut classes = format!("qd-doc qd-doctype-{}", meta.doctype);
    if let Some(t) = &meta.theme {
        let _ = write!(classes, " qd-theme-{t}");
    }
    if let Some(l) = &meta.layout {
        let _ = write!(classes, " qd-layout-{l}");
    }
    let lang = meta
        .lang
        .as_deref()
        .map(|l| format!(" lang=\"{}\"", escape(l)))
        .unwrap_or_default();
    let _ = write!(r.out, "<article class=\"{classes}\"{lang}>");
    r.nodes(nodes);
    r.out.push_str("</article>");
    let mut missing = std::mem::take(&mut r.missing_cites);
    missing.dedup();
    RenderReport {
        rendered: Rendered {
            html: r.out,
            css: r.css,
        },
        missing_cites: missing,
    }
}

/// Groups top-level nodes into slides, starting a new slide at each h1/h2.
pub fn into_slides(nodes: Vec<Node>) -> Vec<Node> {
    let mut slides: Vec<Vec<Node>> = Vec::new();
    for n in nodes {
        let starts = matches!(&n, Node::Heading { level, .. } if *level <= 2)
            || matches!(n, Node::PageBreak);
        if starts || slides.is_empty() {
            slides.push(Vec::new());
        }
        if !matches!(n, Node::PageBreak) {
            slides.last_mut().unwrap().push(n);
        }
    }
    slides
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| Node::element("section", "qd-slide", s))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_filter() {
        assert!(safe_url("javascript:alert(1)", false).is_none());
        assert!(safe_url(" JaVa\tScRiPt:alert(1)", false).is_none());
        assert!(safe_url("data:text/html,x", true).is_none());
        assert!(safe_url("data:image/png;base64,AAA", true).is_some());
        assert!(safe_url("https://x.y", false).is_some());
        assert!(safe_url("notes/other.qd#a:b", false).is_some());
        assert!(safe_url("qn-asset:1234", true).is_some());
    }
}
