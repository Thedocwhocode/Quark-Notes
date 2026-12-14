//! Formatted references and citations: the reference list and the
//! "(Silva, 2020, p. 15)" marks a text carries, written in a citation style.
//!
//! The work is done by hayagriva, a CSL processor (CSL is the style language
//! Zotero and Mendeley use). The app ships one style of its own, ABNT
//! (`styles/abnt.csl`), and can take any other independent CSL style as XML.
//! Each record goes to the processor as the CSL-JSON item `to_csl_item`
//! writes; for the built-in ABNT style the item is first prepared the way
//! that style expects (see `prepare`).
//!
//! Output comes in two forms: plain text, and HTML with only `<b>`, `<i>`,
//! `<u>`, `<sup>`, `<sub>`, small-caps `<span>` and `<a>` for http(s)
//! links, every piece of text escaped, so a title such as `<script>` stays
//! text. hayagriva's own HTML writer does not escape, which is why this
//! module walks the result itself.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

use hayagriva::citationberg::json::{Item, NameValue};
use hayagriva::citationberg::taxonomy::Locator;
use hayagriva::citationberg::{
    FontStyle, FontVariant, FontWeight, IndependentStyle, Style as CslStyle, TextDecoration,
    VerticalAlign,
};
use hayagriva::{
    BibliographyDriver, BibliographyRequest, CitationItem, CitationRequest, ElemChild,
    ElemChildren, LocatorPayload, RenderedBibliography, SpecificLocator, TransparentLocator,
};
use serde_json::{Map, Value};

use crate::{Reference, to_csl_item};

/// The built-in ABNT style, written for this app.
const ABNT_XML: &str = include_str!("../styles/abnt.csl");

/// The largest style file taken from the user: real CSL styles are a few
/// dozen kilobytes, and the parser keeps the whole tree in memory.
pub const MAX_STYLE_BYTES: usize = 512 * 1024;

/// The most attributes one tag of a user's style may carry. CSL elements use
/// a handful; the XML reader (quick-xml 0.38, the version the CSL parser is
/// built on) spends time quadratic in the attributes of one tag and memory in
/// its namespace declarations (RUSTSEC-2026-0194 and -0195), so a style file
/// is refused before parsing when any tag goes past this.
pub const MAX_STYLE_ATTRIBUTES: usize = 32;

/// Why a style could not be used or a list could not be written.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FormatError {
    #[error("the style file is larger than {MAX_STYLE_BYTES} bytes")]
    StyleTooLarge,
    #[error("a tag of the style file has more than {MAX_STYLE_ATTRIBUTES} attributes")]
    TooManyAttributes,
    #[error("not a CSL style: {0}")]
    BadStyle(String),
    #[error("this style only points to another one; open that one instead")]
    DependentStyle,
    #[error("the style could not format this reference: {0}")]
    Render(String),
}

/// A citation style ready to format with.
#[derive(Clone, Debug)]
pub struct Style {
    csl: IndependentStyle,
    /// Whether records get the ABNT preparation (only for the built-in style,
    /// which is written to expect it; another style gets the record as is).
    abnt: bool,
}

impl Style {
    /// The built-in ABNT style (references after NBR 6023, author-date
    /// citations after NBR 10520). Parsed once and copied after that.
    pub fn abnt() -> Style {
        static PARSED: OnceLock<IndependentStyle> = OnceLock::new();
        let csl = PARSED
            .get_or_init(|| {
                IndependentStyle::from_xml(ABNT_XML)
                    .expect("the built-in ABNT style is valid CSL (checked by a test)")
            })
            .clone();
        Style { csl, abnt: true }
    }

    /// A style from a CSL file the user picked. Only independent styles are
    /// taken: a dependent one names another style the app does not have.
    pub fn from_csl(xml: &str) -> Result<Style, FormatError> {
        if xml.len() > MAX_STYLE_BYTES {
            return Err(FormatError::StyleTooLarge);
        }
        if most_attributes(xml) > MAX_STYLE_ATTRIBUTES {
            return Err(FormatError::TooManyAttributes);
        }
        let parsed = catch_unwind(|| CslStyle::from_xml(xml))
            .map_err(|_| FormatError::BadStyle("the file could not be read".into()))?;
        match parsed.map_err(|e| FormatError::BadStyle(e.to_string()))? {
            CslStyle::Independent(csl) => Ok(Style { csl, abnt: false }),
            CslStyle::Dependent(_) => Err(FormatError::DependentStyle),
        }
    }

    /// The style's own name, as its file gives it.
    pub fn title(&self) -> &str {
        &self.csl.info.title.value
    }
}

/// A stretch of formatted text with one look: what an interface draws as
/// one styled span, without having to read HTML.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub small_caps: bool,
    pub underline: bool,
    pub sup: bool,
    pub sub: bool,
    /// An http(s) address the run links to; other schemes are never links.
    pub link: Option<String>,
}

impl Run {
    /// Whether two runs differ only in their text.
    fn same_look(&self, other: &Run) -> bool {
        (
            self.bold,
            self.italic,
            self.small_caps,
            self.underline,
            self.sup,
            self.sub,
        ) == (
            other.bold,
            other.italic,
            other.small_caps,
            other.underline,
            other.sup,
            other.sub,
        ) && self.link == other.link
    }
}

/// The most attributes any one tag of `xml` has, counted as the `=` signs
/// inside it outside quoted values, in one pass. Comments, CDATA and
/// processing instructions (`<?...?>`) are skipped, so a stray quote in them
/// cannot hide the tags after; it does not check the XML is well formed, the
/// parser does that.
fn most_attributes(xml: &str) -> usize {
    let bytes = xml.as_bytes();
    let (mut most, mut i) = (0, 0);
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &xml[i..];
        if let Some(end) = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")]
            .iter()
            .find(|(open, _)| rest.starts_with(open))
            .map(|(open, close)| {
                rest[open.len()..]
                    .find(close)
                    .map(|at| open.len() + at + close.len())
            })
        {
            // An unclosed section runs to the end; the parser refuses it.
            i += end.unwrap_or(rest.len());
            continue;
        }
        let (mut count, mut quote) = (0, None);
        i += 1;
        while i < bytes.len() {
            match (bytes[i], quote) {
                (b'"' | b'\'', None) => quote = Some(bytes[i]),
                (c, Some(q)) if c == q => quote = None,
                (b'=', None) => count += 1,
                (b'>', None) => break,
                _ => {}
            }
            i += 1;
        }
        most = most.max(count);
        i += 1;
    }
    most
}

/// A piece of formatted text in three forms that say the same: plain text,
/// escaped HTML (for the clipboard) and styled runs (for the screen).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Formatted {
    pub text: String,
    pub html: String,
    pub runs: Vec<Run>,
}

/// One entry of the reference list, with the record it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The record's id (its citation key).
    pub key: String,
    pub formatted: Formatted,
}

/// One work cited at a point in the text, with the page it points to.
#[derive(Clone, Copy, Debug)]
pub struct Cite<'a> {
    pub reference: &'a Reference,
    /// "15" or "15-17"; written after the year as "p. 15".
    pub page: Option<&'a str>,
}

/// Whether an item is prepared for the reference list or for a citation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    List,
    Cite,
    /// One record serving as both, for a whole document.
    Both,
}

/// The reference list for these records, sorted the way the style says.
/// Records that share an id are listed once.
pub fn bibliography(style: &Style, refs: &[Reference]) -> Result<Vec<Entry>, FormatError> {
    let items = refs
        .iter()
        .map(|r| csl_item(r, style.abnt, Purpose::List))
        .collect::<Result<Vec<_>, _>>()?;
    run(|| {
        let mut driver = BibliographyDriver::new();
        for item in &items {
            driver.citation(CitationRequest::from_items(
                vec![CitationItem::with_entry(item)],
                &style.csl,
                &[],
            ));
        }
        let rendered = driver.finish(BibliographyRequest::new(&style.csl, None, &[]));
        entries(rendered.bibliography)
    })
}

/// The entries of a rendered reference list, each with the key of its work;
/// none when the style has no list.
fn entries(list: Option<RenderedBibliography>) -> Vec<Entry> {
    list.map(|b| {
        b.items
            .into_iter()
            .map(|i| Entry {
                formatted: render(&i.content, &[]),
                key: i.key,
            })
            .collect()
    })
    .unwrap_or_default()
}

/// A whole document's citations: each mark in the order of the text, and
/// the reference list of every work they cite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// One mark per group given, in the same order.
    pub marks: Vec<Formatted>,
    pub list: Vec<Entry>,
}

/// The marks of every citation of a document (`groups`, one per mark, in
/// the order of the text) and its reference list, made in one pass so the
/// letters that tell apart works of one author and year ("2021a",
/// "2021b") are the same in the text and in the list. Records that share
/// an id are one work.
///
/// Like a teller numbering tickets for the whole day rather than per
/// customer: two people never hold the same number.
pub fn document(style: &Style, groups: &[Vec<&Reference>]) -> Result<Document, FormatError> {
    // One item per work, shaped for both uses, so the mark and the entry
    // the processor pairs are the same record.
    let mut ids: Vec<String> = Vec::new();
    let mut items: Vec<Item> = Vec::new();
    let mut picks: Vec<Vec<usize>> = Vec::with_capacity(groups.len());
    for group in groups {
        let mut pick = Vec::with_capacity(group.len());
        for r in group {
            let item = csl_item(r, style.abnt, Purpose::Both)?;
            let id = item
                .id()
                .map(std::borrow::Cow::into_owned)
                .unwrap_or_default();
            let at = match ids.iter().position(|i| *i == id) {
                Some(at) => at,
                None => {
                    ids.push(id);
                    items.push(item);
                    items.len() - 1
                }
            };
            pick.push(at);
        }
        picks.push(pick);
    }
    run(|| {
        let mut driver = BibliographyDriver::new();
        for pick in &picks {
            let cites = pick
                .iter()
                .map(|&i| CitationItem::with_entry(&items[i]))
                .collect();
            driver.citation(CitationRequest::from_items(cites, &style.csl, &[]));
        }
        let rendered = driver.finish(BibliographyRequest::new(&style.csl, None, &[]));
        let marks = rendered
            .citations
            .iter()
            .map(|c| render(&c.citation, &[]))
            .collect();
        let list = entries(rendered.bibliography);
        Document { marks, list }
    })
}

/// One citation mark for these works, such as "(Silva, 2020, p. 15; Souza, 2021)".
/// Works with the same author and year get letters ("2020a") only among the
/// works given here.
pub fn citation(style: &Style, cites: &[Cite<'_>]) -> Result<Formatted, FormatError> {
    let items = cites
        .iter()
        .map(|c| csl_item(c.reference, style.abnt, Purpose::Cite))
        .collect::<Result<Vec<_>, _>>()?;
    let pages: Vec<Option<&str>> = cites
        .iter()
        .map(|c| c.page.map(str::trim).filter(|p| !p.is_empty()))
        .collect();
    run(|| {
        let mut driver = BibliographyDriver::new();
        let request = items
            .iter()
            .zip(pages.iter().copied())
            .map(|(item, page)| {
                // The page goes in as a placeholder the output walk fills in,
                // so it is written as typed: the processor would turn the
                // hyphen of "15-17" into an en dash, and ABNT keeps the hyphen.
                CitationItem::with_locator(
                    item,
                    page.map(|p| {
                        SpecificLocator(
                            Locator::Page,
                            LocatorPayload::Transparent(TransparentLocator::new(p.to_owned())),
                        )
                    }),
                )
            })
            .collect();
        driver.citation(CitationRequest::from_items(request, &style.csl, &[]));
        let rendered = driver.finish(BibliographyRequest::new(&style.csl, None, &[]));
        rendered
            .citations
            .first()
            .map(|c| render(&c.citation, &pages))
            .unwrap_or_default()
    })
}

/// Runs the processor, turning a panic inside it into an error: hayagriva
/// panics on a few inputs it does not expect (such as some date ranges), and
/// a bad record must not take the app down.
fn run<T>(work: impl FnOnce() -> T) -> Result<T, FormatError> {
    catch_unwind(AssertUnwindSafe(work))
        .map_err(|_| FormatError::Render("the formatter stopped on this record".into()))
}

/// The record as the CSL-JSON item the processor reads.
fn csl_item(r: &Reference, abnt: bool, purpose: Purpose) -> Result<Item, FormatError> {
    let mut item = match serde_json::from_str::<Value>(&to_csl_item(r)) {
        Ok(Value::Object(map)) => map,
        _ => {
            return Err(FormatError::Render(
                "the record is not a CSL-JSON object".into(),
            ));
        }
    };
    if item
        .get("id")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        // The processor keys the list by id; a record without one still gets listed.
        item.insert("id".into(), Value::String(format!("ref-{}", r.title)));
    }
    if abnt {
        prepare(&mut item, purpose);
    }
    fit_for_processor(&mut item);
    let parsed = catch_unwind(|| serde_json::from_value::<Item>(Value::Object(item)))
        .map_err(|_| FormatError::Render("a field in the record could not be read".into()))?;
    parsed.map_err(|e| FormatError::Render(e.to_string()))
}

/// The CSL-JSON date variables.
const DATE_KEYS: &[&str] = &[
    "accessed",
    "available-date",
    "event-date",
    "issued",
    "original-date",
    "submitted",
];

/// Trims the processor's copy of a record to what it can read, so one odd
/// field does not cost the whole entry (the stored record keeps everything):
/// - every date becomes its first day as checked numbers (see `first_date`),
///   since hayagriva cannot write a range and wraps or panics on a month 0
///   or a day 40; a date with no such day ("in press") is left out, and the
///   style then writes [s. d.];
/// - other fields stay only as text, whole numbers or lists of names (a
///   fraction becomes text); anything else, such as an extension object,
///   is left out, as the processor would refuse the whole record over it.
fn fit_for_processor(item: &mut Map<String, Value>) {
    item.retain(|key, value| {
        if DATE_KEYS.contains(&key.as_str()) {
            let Some(parts) = first_date(value) else {
                return false;
            };
            *value = serde_json::json!({ "date-parts": [parts] });
            return true;
        }
        match value {
            Value::String(_) => true,
            Value::Number(n) if n.is_i64() => true,
            Value::Number(n) => {
                *value = Value::String(n.to_string());
                true
            }
            Value::Array(_) => serde_json::from_value::<Vec<NameValue>>(value.clone()).is_ok(),
            _ => false,
        }
    });
}

/// The first day of a CSL-JSON date as year, then month and day when known,
/// from its "date-parts" or its "raw" text ("2024-05-10/2024-06-01" gives
/// 2024, 5, 10). `None` when it has neither, or when the year is outside
/// -9999..=9999, the month outside 1..=12 or the day not in that month. A
/// season (months 13 to 24) keeps only the year.
fn first_date(value: &Value) -> Option<Vec<i64>> {
    let parts: Vec<i64> = if let Some(first) = value
        .get("date-parts")
        .and_then(Value::as_array)
        .and_then(|ranges| ranges.first())
    {
        first
            .as_array()?
            .iter()
            .filter(|p| p.as_str() != Some(""))
            .map(|p| match p {
                Value::Number(n) => n.as_i64(),
                Value::String(s) => s.trim().parse().ok(),
                _ => None,
            })
            .collect::<Option<_>>()?
    } else {
        let raw = value.get("raw")?.as_str()?;
        let first = raw.split('/').next()?.trim().trim_end_matches(['~', '?']);
        first
            .split('-')
            .map(|p| p.parse().ok())
            .collect::<Option<_>>()?
    };
    let (&year, rest) = parts.split_first()?;
    if !(-9999..=9999).contains(&year) {
        return None;
    }
    let Some(&month) = rest.first() else {
        return Some(vec![year]);
    };
    if (13..=24).contains(&month) {
        return Some(vec![year]);
    }
    if !(1..=12).contains(&month) {
        return None;
    }
    match rest.get(1) {
        None => Some(vec![year, month]),
        Some(&day) if (1..=days_in_month(year, month)).contains(&day) => {
            Some(vec![year, month, day])
        }
        Some(_) => None,
    }
}

/// How many days `month` (1 to 12) of `year` has, leap years included.
fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Readies a record for the built-in ABNT style:
/// - titles split at the first ": " into main title and subtitle, since only
///   the main title is highlighted ("part-title" and "volume-title" carry the
///   subtitles of the work and of the book or journal it is in);
/// - a first edition dropped, as ABNT leaves it out;
/// - a work with no author or editor entered by its title: in the list the
///   title starts with its first word in capitals, and in a citation that
///   word (with a leading article) stands for the author, followed by "...".
fn prepare(item: &mut Map<String, Value>, purpose: Purpose) {
    split_title(item, "title", "part-title");
    split_title(item, "container-title", "volume-title");
    if item
        .get("edition")
        .and_then(|e| match e {
            Value::String(s) => s.trim().trim_end_matches('.').parse::<u32>().ok(),
            Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
            _ => None,
        })
        .is_some_and(|n| n == 1)
    {
        item.remove("edition");
    }
    let has_people = ["author", "editor"].iter().any(|k| {
        item.get(*k)
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
    });
    if has_people {
        return;
    }
    let Some(title) = item.get("title").and_then(Value::as_str).map(str::to_owned) else {
        return;
    };
    let (lead, rest) = title_lead(&title);
    // The citation shows the lead word as written ("O peso..."), the list
    // shows it in capitals ("O PESO das notas").
    if purpose != Purpose::List {
        let short = if rest.trim().is_empty() {
            lead.to_owned()
        } else {
            format!("{lead}...")
        };
        item.insert("title-short".into(), Value::String(short));
    }
    if purpose != Purpose::Cite {
        item.insert(
            "title".into(),
            Value::String(format!("{}{rest}", lead.to_uppercase())),
        );
    }
}

/// Splits `key` at the first ": " into itself and `sub`, unless `sub` is
/// already set or a side would be empty.
fn split_title(item: &mut Map<String, Value>, key: &str, sub: &str) {
    if item.contains_key(sub) {
        return;
    }
    let Some(whole) = item.get(key).and_then(Value::as_str) else {
        return;
    };
    let Some((main, rest)) = whole.split_once(": ") else {
        return;
    };
    let (main, rest) = (main.trim().to_owned(), rest.trim().to_owned());
    if main.is_empty() || rest.is_empty() {
        return;
    }
    item.insert(key.into(), Value::String(main));
    item.insert(sub.into(), Value::String(rest));
}

/// Articles that ABNT keeps together with the word after them when a title
/// stands for the author ("O PESO da prova", not "O peso da prova").
const ARTICLES: &[&str] = &[
    "a", "o", "as", "os", "um", "uma", "uns", "umas", "the", "an", "el", "la", "los", "las", "lo",
    "le", "les", "un", "une", "der", "die", "das",
];

/// The title's first word (with a leading article, if any) and the rest.
fn title_lead(title: &str) -> (&str, &str) {
    let title = title.trim_start();
    let word_end = |s: &str, from: usize| {
        s[from..]
            .find(char::is_whitespace)
            .map_or(s.len(), |i| from + i)
    };
    let first = word_end(title, 0);
    let mut end = first;
    if ARTICLES.contains(&title[..first].to_lowercase().as_str()) {
        let next = title[first..]
            .find(|c: char| !c.is_whitespace())
            .map(|i| first + i);
        if let Some(start) = next {
            end = word_end(title, start);
        }
    }
    title.split_at(end)
}

/// The processor's output in the three forms. `pages` fills the
/// placeholders a citation's locators left, by the position of the cited work.
fn render(children: &ElemChildren, pages: &[Option<&str>]) -> Formatted {
    let mut runs = Vec::new();
    collect_runs(&mut runs, children, pages);
    let text = runs.iter().map(|r| r.text.as_str()).collect();
    let mut html = String::new();
    for run in &runs {
        write_html(&mut html, run);
    }
    Formatted { text, html, runs }
}

/// Flattens the processor's tree into runs, joining neighbours that look alike.
fn collect_runs(runs: &mut Vec<Run>, children: &ElemChildren, pages: &[Option<&str>]) {
    for child in &children.0 {
        match child {
            ElemChild::Text(t) => push_run(runs, t.formatting, &t.text, None),
            ElemChild::Elem(e) => collect_runs(runs, &e.children, pages),
            // Markup is text hayagriva passes through for Typst; here it is text.
            ElemChild::Markup(m) => push_run(runs, hayagriva::Formatting::default(), m, None),
            ElemChild::Link { text, url } => {
                let safe = url.starts_with("https://") || url.starts_with("http://");
                push_run(runs, text.formatting, &text.text, safe.then(|| url.clone()));
            }
            ElemChild::Transparent { cite_idx, format } => {
                if let Some(Some(page)) = pages.get(*cite_idx) {
                    push_run(runs, *format, page, None);
                }
            }
        }
    }
}

/// Adds one stretch of text with its look, joined to the last run when it
/// looks the same; empty text adds nothing.
fn push_run(runs: &mut Vec<Run>, f: hayagriva::Formatting, text: &str, link: Option<String>) {
    if text.is_empty() {
        return;
    }
    let run = Run {
        text: text.to_owned(),
        bold: f.font_weight == FontWeight::Bold,
        italic: f.font_style == FontStyle::Italic,
        small_caps: f.font_variant == FontVariant::SmallCaps,
        underline: f.text_decoration == TextDecoration::Underline,
        sup: f.vertical_align == VerticalAlign::Sup,
        sub: f.vertical_align == VerticalAlign::Sub,
        link,
    };
    match runs.last_mut() {
        Some(last) if last.same_look(&run) => last.text.push_str(&run.text),
        _ => runs.push(run),
    }
}

/// One run as HTML, inside the tags its look asks for.
fn write_html(out: &mut String, run: &Run) {
    let mut close: Vec<&str> = Vec::new();
    if let Some(url) = &run.link {
        out.push_str("<a href=\"");
        escape_markup(out, url);
        out.push_str("\">");
        close.push("</a>");
    }
    let tags = [
        (run.bold, "<b>", "</b>"),
        (run.italic, "<i>", "</i>"),
        (
            run.small_caps,
            "<span style=\"font-variant:small-caps\">",
            "</span>",
        ),
        (run.underline, "<u>", "</u>"),
        (run.sup, "<sup>", "</sup>"),
        (run.sub, "<sub>", "</sub>"),
    ];
    for (on, open, end) in tags {
        if on {
            out.push_str(open);
            close.push(end);
        }
    }
    escape_markup(out, &run.text);
    for end in close.iter().rev() {
        out.push_str(end);
    }
}

/// Writes text with the five HTML and XML special characters escaped (the
/// apostrophe as `&#39;`, which both read), so it is safe inside HTML text
/// or a quoted attribute. Control characters pass unchanged: an XML caller
/// leaves out first those XML 1.0 forbids (as `sheet.rs` in qn-core does).
pub fn escape_markup(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests;
