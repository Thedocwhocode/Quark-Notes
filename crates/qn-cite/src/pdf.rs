//! What a PDF says about itself: the article's DOI and the details its
//! maker wrote inside the file, read with `lopdf`. This is the first layer
//! of a reference made from a PDF; nothing is looked up online.
//!
//! The places looked at, in order of trust:
//! 1. the XMP metadata (`prism:doi`, `dc:title`, `dc:creator`, the journal
//!    and its date), which publishers fill in;
//! 2. the document information dictionary (Title, Author, Subject,
//!    Keywords, and a `doi` key some publishers add);
//! 3. the text of the first two pages, for a DOI printed there. That one
//!    is never taken as the article's DOI, since it may belong to an
//!    article the pages cite: it is handed back apart, as `printed_doi`,
//!    for the person to check, and only when those pages print one DOI and
//!    no other.
//!
//! The file comes from anywhere, so the reader is bounded: each stream
//! inflates to a few megabytes at most, and all the object streams of a
//! file share one budget, so a file made of many small streams that each
//! inflate a lot cannot use memory without end. `lopdf` also opens an
//! object stream on its own when a stream's `/Length` is kept in one; those
//! share a second budget, by a limit on each stream that the file's count
//! of such lengths divides out. A document that will not
//! parse gives nothing (never an error the person has to understand), and a
//! panic in the parser is caught and treated the same way.

use std::cell::Cell;

use lopdf::{Document, LoadOptions, Object, ObjectId};

use crate::{Date, Name, Reference, find_doi, find_dois, normalize_doi};

/// The most a single stream may inflate to while the file is read.
const MAX_INFLATE: usize = 16 * 1024 * 1024;
/// The most all the object streams of one file may inflate to, together.
const MAX_INFLATE_TOTAL: usize = 64 * 1024 * 1024;
/// An encrypted file shares [`MAX_INFLATE_TOTAL`] out among its streams;
/// below this much for each, it is not read at all.
const MIN_ENCRYPTED_INFLATE: usize = 64 * 1024;
/// The most the object streams that `lopdf` opens to read a `/Length` may
/// inflate to, together (see [`load_options`]).
const MAX_LENGTH_INFLATE_TOTAL: usize = 64 * 1024 * 1024;
/// The most one page's text may inflate to.
const MAX_PAGE_TEXT: usize = 4 * 1024 * 1024;
/// How many leading pages are searched for a printed DOI.
const DOI_PAGES: u32 = 2;
/// The longest a title or name read from the file may be.
const MAX_FIELD: usize = 1000;

/// Where the article's DOI was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoiSource {
    /// The XMP metadata or the document information dictionary.
    Metadata,
}

/// What [`read_pdf`] found. `reference` is empty where the file says
/// nothing; `title` falls back to nothing (the caller names it after the
/// file).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfDetails {
    pub reference: Reference,
    pub doi_source: Option<DoiSource>,
    /// The one DOI the first pages print, when the metadata gave none. It
    /// is not in `reference`: it may be the DOI of an article those pages
    /// cite, so it is never used to match or kept as the article's own.
    pub printed_doi: Option<String>,
    /// The file is encrypted (it has an owner or user password): its
    /// details may be unreadable, but it is still kept.
    pub encrypted: bool,
}

/// True when `bytes` starts like a PDF ("%PDF-", after at most a few
/// bytes some writers put first).
pub fn looks_like_pdf(bytes: &[u8]) -> bool {
    bytes.windows(5).take(1024).any(|w| w == b"%PDF-")
}

/// Reads the DOI and details a PDF carries. Never fails: a file it cannot
/// read gives empty details.
pub fn read_pdf(bytes: &[u8]) -> PdfDetails {
    read_bounded(bytes, MAX_INFLATE_TOTAL)
}

/// [`read_pdf`] with the budget for all the object streams together.
fn read_bounded(bytes: &[u8], total: usize) -> PdfDetails {
    std::panic::catch_unwind(|| read_inner(bytes, total)).unwrap_or_default()
}

thread_local! {
    /// What the object streams of the file being read may still inflate to.
    static BUDGET: Cell<usize> = const { Cell::new(0) };
}

/// Called by `lopdf` on each object as the file is read, before an object
/// stream is opened: the stream is inflated here, against what is left of
/// the budget, and handed back already inflated, so it is inflated once.
/// One that does not fit is left out (its objects go missing, as in a
/// damaged file), and nothing after it is opened.
fn spend_budget(id: ObjectId, object: &mut Object) -> Option<(ObjectId, Object)> {
    if let Object::Stream(s) = object
        && s.dict.has_type(b"ObjStm")
    {
        let left = BUDGET.with(Cell::get);
        match s.decompressed_content_with_limit(left.min(MAX_INFLATE)) {
            Ok(plain) => {
                BUDGET.with(|b| b.set(left - plain.len()));
                s.set_plain_content(plain);
            }
            Err(_) => {
                BUDGET.with(|b| b.set(0));
                return None;
            }
        }
    }
    // `lopdf` keeps the object it passed in for one read from the file, and
    // the one handed back for one read from an object stream.
    Some((id, object.clone()))
}

/// The options to read `bytes` with, or `None` when it is encrypted and has
/// too many streams to read safely.
///
/// `lopdf` opens an encrypted file's object streams without calling the
/// filter, each up to the limit for one stream; so for such a file that
/// limit is the budget shared out among every stream the file could have.
fn load_options(bytes: &[u8], total: usize) -> Option<LoadOptions> {
    if names_encrypt(bytes) {
        let each = (total / count_streams(bytes).max(1)).min(MAX_INFLATE);
        return (each >= MIN_ENCRYPTED_INFLATE).then(|| LoadOptions {
            max_decompressed_size: Some(each),
            ..LoadOptions::default()
        });
    }
    BUDGET.with(|b| b.set(total));
    Some(LoadOptions {
        max_decompressed_size: Some(each_stream_limit(bytes, MAX_LENGTH_INFLATE_TOTAL)),
        filter: Some(spend_budget),
        ..LoadOptions::default()
    })
}

/// The limit on each stream `lopdf` inflates while it loads a file that
/// is not encrypted.
///
/// To read a stream whose `/Length` is a reference to an object kept in an
/// object stream, `lopdf` opens that object stream itself, before the
/// filter sees anything, and keeps it until the file is read. Each such
/// object stream is opened once, and is reached only through one of those
/// references, so there are at most as many as there are distinct objects
/// named as a `/Length`. Sharing `total` out among them bounds what they
/// can use together; a file with none keeps the usual limit.
fn each_stream_limit(bytes: &[u8], total: usize) -> usize {
    total
        .checked_div(indirect_lengths(bytes))
        .map_or(MAX_INFLATE, |share| share.min(MAX_INFLATE))
}

/// How many distinct objects the file names as a `/Length` (the name
/// written plainly or with `#xx` escapes, then a reference `N G R`, with
/// white space and comments between as `lopdf` reads them). A stream's
/// dictionary is never inside a compressed stream, so a file that is not
/// encrypted has each one in plain sight; one counted that is not a
/// stream's length only makes the limit stricter.
fn indirect_lengths(bytes: &[u8]) -> usize {
    let mut targets = std::collections::HashSet::new();
    each_name(bytes, |name, end| {
        if name == b"Length"
            && let Some(target) = reference_at(bytes, end)
        {
            targets.insert(target);
        }
        false
    });
    targets.len()
}

/// The object number of a reference `N G R` at `at`, after white space and
/// comments.
fn reference_at(bytes: &[u8], at: usize) -> Option<u64> {
    let mut i = skip_space(bytes, at);
    let digits = |i: usize| bytes[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    let n = digits(i);
    if n == 0 {
        return None;
    }
    // A number too long for u64 is still a reference to count; it stands
    // for itself by its last digits.
    let number = bytes[i..i + n].iter().fold(0u64, |acc, &d| {
        acc.wrapping_mul(10).wrapping_add(u64::from(d - b'0'))
    });
    i = skip_space(bytes, i + n);
    let g = digits(i);
    if g == 0 {
        return None;
    }
    i = skip_space(bytes, i + g);
    (bytes.get(i) == Some(&b'R')).then_some(number)
}

/// The index after the white space and comments that start at `i`.
fn skip_space(bytes: &[u8], mut i: usize) -> usize {
    loop {
        while i < bytes.len() && b" \t\n\r\0\x0C".contains(&bytes[i]) {
            i += 1;
        }
        if bytes.get(i) != Some(&b'%') {
            return i;
        }
        while i < bytes.len() && !b"\r\n".contains(&bytes[i]) {
            i += 1;
        }
    }
}

/// True when the file has a name that reads `/Encrypt`, written plainly or
/// with `#xx` escapes, as `lopdf` reads names. A file `lopdf` takes as
/// encrypted has it in its trailer, which is never inside a compressed
/// stream; a name elsewhere only makes the reading more careful.
fn names_encrypt(bytes: &[u8]) -> bool {
    each_name(bytes, |name, _| name == b"Encrypt")
}

/// Hands each short name in the file (`/` and up to [`SHORT_NAME`] bytes,
/// read as `lopdf` reads names, `#xx` escapes and all) to `found`, with the
/// index just after it; a longer name is skipped. Stops when `found`
/// returns true, and says whether it did.
fn each_name(bytes: &[u8], mut found: impl FnMut(&[u8], usize) -> bool) -> bool {
    let regular = |c: u8| !b" \t\n\r\0\x0C()<>[]{}/%".contains(&c);
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'/' {
            i += 1;
            continue;
        }
        i += 1;
        let mut name = Vec::with_capacity(SHORT_NAME + 1);
        while i < bytes.len() {
            let c = bytes[i];
            let byte = if c == b'#' {
                match (
                    bytes.get(i + 1).and_then(|&h| hex(h)),
                    bytes.get(i + 2).and_then(|&l| hex(l)),
                ) {
                    (Some(h), Some(l)) => {
                        i += 3;
                        h << 4 | l
                    }
                    _ => break,
                }
            } else if regular(c) {
                i += 1;
                c
            } else {
                break;
            };
            // Past the longest name looked for, the rest is only read over.
            if name.len() <= SHORT_NAME {
                name.push(byte);
            }
        }
        if name.len() <= SHORT_NAME && found(&name, i) {
            return true;
        }
    }
    false
}

/// The longest name [`each_name`] hands on: enough for the ones looked for.
const SHORT_NAME: usize = 16;

/// How many streams the file could have, at most: every "stream" keyword
/// that is not part of "endstream".
fn count_streams(bytes: &[u8]) -> usize {
    bytes
        .windows(6)
        .enumerate()
        .filter(|&(i, w)| w == b"stream" && (i < 3 || &bytes[i - 3..i] != b"end"))
        .count()
}

fn read_inner(bytes: &[u8], total: usize) -> PdfDetails {
    let Some(options) = load_options(bytes, total) else {
        return PdfDetails {
            encrypted: true,
            ..PdfDetails::default()
        };
    };
    let Ok(doc) = Document::load_mem_with_options(bytes, options) else {
        return PdfDetails::default();
    };
    let mut out = PdfDetails {
        encrypted: doc.is_encrypted() || doc.encryption_state.is_some(),
        ..PdfDetails::default()
    };
    let r = &mut out.reference;

    if let Some(xmp) = xmp(&doc) {
        if let Some(doi) = ["prism:doi", "pdfx:doi", "crossmark:DOI", "dc:identifier"]
            .iter()
            .flat_map(|tag| values(&xmp, tag))
            .find_map(|v| normalize_doi(&v).or_else(|| find_doi(&v)))
        {
            r.doi = doi;
            out.doi_source = Some(DoiSource::Metadata);
        }
        if let Some(t) = values(&xmp, "dc:title").into_iter().next() {
            r.title = clip(&t);
        }
        r.authors = values(&xmp, "dc:creator")
            .iter()
            .map(|n| Name::parse(&clip(n)))
            .filter(|n| !n.is_empty())
            .collect();
        if let Some(j) = values(&xmp, "prism:publicationName").into_iter().next() {
            r.container = clip(&j);
        }
        for tag in ["prism:volume", "prism:number"] {
            if let Some(v) = values(&xmp, tag).into_iter().next() {
                if tag == "prism:volume" {
                    r.volume = clip(&v);
                } else {
                    r.issue = clip(&v);
                }
            }
        }
        if let Some(p) = values(&xmp, "dc:publisher").into_iter().next() {
            r.publisher = clip(&p);
        }
        r.issued = [
            "prism:coverDate",
            "prism:publicationDate",
            "prism:coverDisplayDate",
        ]
        .iter()
        .flat_map(|tag| values(&xmp, tag))
        .find_map(|d| year_of(&d));
    }

    if let Some(info) = info(&doc) {
        let text = |key: &[u8]| -> Option<String> {
            info.get(key)
                .ok()
                .and_then(|o| doc.dereference(o).ok())
                .and_then(|(_, o)| lopdf::decode_text_string(o).ok())
                .map(|s| clip(&s))
                .filter(|s| !s.is_empty())
        };
        if r.doi.is_empty()
            && let Some(doi) = [&b"doi"[..], b"DOI", b"Subject", b"Keywords", b"Title"]
                .iter()
                .filter_map(|k| text(k))
                .find_map(|v| normalize_doi(&v).or_else(|| find_doi(&v)))
        {
            r.doi = doi;
            out.doi_source = Some(DoiSource::Metadata);
        }
        if r.title.is_empty()
            && let Some(t) = text(b"Title").filter(|t| plausible_title(t))
        {
            r.title = t;
        }
        if r.authors.is_empty()
            && let Some(a) = text(b"Author")
        {
            r.authors = split_authors(&a);
        }
    }

    if r.doi.is_empty() {
        let pages: Vec<u32> = doc
            .get_pages()
            .keys()
            .copied()
            .take(DOI_PAGES as usize)
            .collect();
        // A DOI the first pages print may be this article's or one they
        // cite, and nothing in the file tells the two apart: it is handed
        // back apart, for the person to check, and only when it is the one
        // DOI there. The search stops at the second.
        let mut found: Vec<String> = Vec::new();
        'pages: for p in pages {
            if let Ok(text) = doc.extract_text_with_limit(&[p], MAX_PAGE_TEXT) {
                for doi in find_dois(&text) {
                    if !found.contains(&doi) {
                        found.push(doi);
                        if found.len() > 1 {
                            break 'pages;
                        }
                    }
                }
            }
        }
        if let [doi] = found.as_slice() {
            out.printed_doi = Some(doi.clone());
        }
    }
    out
}

/// The document information dictionary, if the file has one.
fn info(doc: &Document) -> Option<&lopdf::Dictionary> {
    let o = doc.trailer.get(b"Info").ok()?;
    doc.dereference(o).ok()?.1.as_dict().ok()
}

/// The catalog's XMP metadata, as text.
fn xmp(doc: &Document) -> Option<String> {
    let o = doc.catalog().ok()?.get(b"Metadata").ok()?;
    let (_, o) = doc.dereference(o).ok()?;
    let Object::Stream(s) = o else { return None };
    let raw = if s.dict.get(b"Filter").is_ok() {
        s.decompressed_content_with_limit(MAX_INFLATE).ok()?
    } else {
        s.content.clone()
    };
    String::from_utf8(raw).ok()
}

/// Every value XMP gives for `tag`: the text inside `<tag>…</tag>` (or each
/// `<rdf:li>` in it), or the `tag="…"` attribute form.
fn values(xmp: &str, tag: &str) -> Vec<String> {
    let mut out = Vec::new();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut from = 0;
    while let Some(i) = xmp[from..].find(&open) {
        let start = from + i + open.len();
        from = start;
        // `<prism:doi>` but not `<prism:doiX>`.
        let Some(next) = xmp[start..].chars().next() else {
            break;
        };
        if !(next == '>' || next == '/' || next.is_whitespace()) {
            continue;
        }
        let Some(gt) = xmp[start..].find('>') else {
            break;
        };
        if xmp[start..start + gt].ends_with('/') {
            continue;
        }
        let body_start = start + gt + 1;
        let Some(end) = xmp[body_start..].find(&close) else {
            break;
        };
        let body = &xmp[body_start..body_start + end];
        from = body_start + end + close.len();
        let items = li_items(body);
        if items.is_empty() {
            push_text(&mut out, body);
        } else {
            for item in items {
                push_text(&mut out, item);
            }
        }
    }
    // The attribute form: `<rdf:Description prism:doi="10.1/x">`, with
    // either quote, as XML allows.
    for quote in ['"', '\''] {
        let attr = format!("{tag}={quote}");
        let mut from = 0;
        while let Some(i) = xmp[from..].find(&attr) {
            let at = from + i;
            let before = xmp[..at].chars().next_back();
            from = at + attr.len();
            if before.is_some_and(|c| !c.is_whitespace()) {
                continue;
            }
            if let Some(end) = xmp[from..].find(quote) {
                push_text(&mut out, &xmp[from..from + end]);
            }
        }
    }
    out
}

/// The text of each `<rdf:li>` in `body`.
fn li_items(body: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = body[from..].find("<rdf:li") {
        let start = from + i + "<rdf:li".len();
        let Some(gt) = body[start..].find('>') else {
            break;
        };
        let text_start = start + gt + 1;
        let Some(end) = body[text_start..].find("</rdf:li>") else {
            break;
        };
        out.push(&body[text_start..text_start + end]);
        from = text_start + end;
    }
    out
}

/// Keeps one XMP value: markup inside it (a nested element the reader does
/// not know) means it is not plain text, but an escaped `&lt;` is the
/// text's own "<" and stays.
fn push_text(out: &mut Vec<String>, raw: &str) {
    if raw.contains('<') {
        return;
    }
    let t = unescape(raw.trim());
    let t = t.trim();
    if !t.is_empty() {
        out.push(t.to_string());
    }
}

/// XML's five named entities and numeric character references.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        // The longest entity, "&#x10FFFF;", has its ";" at 10: looking no
        // further keeps a long run of "&" with no ";" from being read again
        // from each one.
        let Some(semi) = rest.bytes().take(11).position(|b| b == b';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..semi];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => ent
                .strip_prefix("#x")
                .or_else(|| ent.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// One line, without control characters, at most [`MAX_FIELD`] characters.
fn clip(s: &str) -> String {
    let one: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let one = one.split_whitespace().collect::<Vec<_>>().join(" ");
    one.chars().take(MAX_FIELD).collect()
}

/// Many writers put the file name or the program in Title ("Microsoft Word
/// - draft.docx", "untitled.pdf"); those are not the article's title.
fn plausible_title(t: &str) -> bool {
    let lower = t.to_lowercase();
    !(lower.ends_with(".pdf")
        || lower.ends_with(".doc")
        || lower.ends_with(".docx")
        || lower.ends_with(".tex")
        || lower.ends_with(".dvi")
        || lower.starts_with("microsoft word")
        || lower == "untitled"
        || t.chars().filter(|c| c.is_alphabetic()).count() < 3)
}

/// The Info dictionary's Author: one string, with the names joined by
/// ";", " and ", or "," between full names. "Smith, John and Doe, Jane"
/// is two names, each written family first.
fn split_authors(s: &str) -> Vec<Name> {
    let parts: Vec<&str> = if s.contains(';') {
        s.split(';').collect()
    } else {
        s.split(" and ").flat_map(split_commas).collect()
    };
    parts
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(Name::parse)
        .filter(|n| !n.is_empty())
        .collect()
}

/// A run of names joined by commas ("John Smith, Jane Doe") is split; a
/// comma inside one name ("Smith, John") is not: that comma has a single
/// word before it.
fn split_commas(s: &str) -> Vec<&str> {
    let full_names = s
        .split(',')
        .filter(|p| !p.trim().is_empty())
        .all(|p| p.trim().contains(' '));
    if s.contains(',') && full_names {
        s.split(',').collect()
    } else {
        vec![s]
    }
}

/// The year at the start of an XMP date ("2021-03-04", "2021").
fn year_of(s: &str) -> Option<Date> {
    let digits: String = s.trim().chars().take(4).collect();
    let year: i32 = digits.parse().ok()?;
    (1000..=9999).contains(&year).then(|| Date::year(year))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::{Stream, dictionary};

    /// A one-page PDF with optional Info entries, XMP and page text.
    fn pdf(info: &[(&str, &str)], xmp: Option<&str>, page_text: &str) -> Vec<u8> {
        let mut doc = document(info, xmp, page_text);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    /// The document [`pdf`] saves.
    fn document(info: &[(&str, &str)], xmp: Option<&str>, page_text: &str) -> Document {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal(page_text)]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page_id.into()],
                "Count" => 1,
                "Resources" => resources_id,
            }),
        );
        let mut catalog = dictionary! { "Type" => "Catalog", "Pages" => pages_id };
        if let Some(x) = xmp {
            let id = doc.add_object(Stream::new(
                dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
                x.as_bytes().to_vec(),
            ));
            catalog.set("Metadata", id);
        }
        let catalog_id = doc.add_object(catalog);
        doc.trailer.set("Root", catalog_id);
        if !info.is_empty() {
            let mut d = lopdf::Dictionary::new();
            for (k, v) in info {
                d.set(k.as_bytes().to_vec(), lopdf::text_string(v));
            }
            let id = doc.add_object(d);
            doc.trailer.set("Info", id);
        }
        doc
    }

    const XMP: &str = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:prism="http://prismstandard.org/namespaces/basic/2.0/">
<dc:title><rdf:Alt><rdf:li xml:lang="x-default">Insulin &amp; glucose in type 2 diabetes</rdf:li></rdf:Alt></dc:title>
<dc:creator><rdf:Seq><rdf:li>Maria Silva</rdf:li><rdf:li>Souza, João</rdf:li></rdf:Seq></dc:creator>
<prism:doi>10.1016/J.Diab.2021.01.002</prism:doi>
<prism:publicationName>Diabetes Research</prism:publicationName>
<prism:volume>12</prism:volume>
<prism:coverDate>2021-03-04</prism:coverDate>
</rdf:Description></rdf:RDF></x:xmpmeta>
<?xpacket end="w"?>"#;

    #[test]
    fn xmp_gives_the_doi_title_authors_and_journal() {
        let d = read_pdf(&pdf(&[("Title", "untitled.pdf")], Some(XMP), "no doi here"));
        assert_eq!(d.doi_source, Some(DoiSource::Metadata));
        let r = d.reference;
        assert_eq!(r.doi, "10.1016/j.diab.2021.01.002");
        assert_eq!(r.title, "Insulin & glucose in type 2 diabetes");
        assert_eq!(r.authors.len(), 2);
        assert_eq!(r.authors[0].family, "Silva");
        assert_eq!(r.authors[1].family, "Souza");
        assert_eq!(r.authors[1].given, "João");
        assert_eq!(r.container, "Diabetes Research");
        assert_eq!(r.volume, "12");
        assert_eq!(r.issued, Some(Date::year(2021)));
    }

    #[test]
    fn the_info_dictionary_fills_in_what_xmp_lacks() {
        let d = read_pdf(&pdf(
            &[
                ("Title", "A trial of statins"),
                ("Author", "Ana Lima; Pedro Costa"),
                ("Subject", "Heart, doi:10.5555/ABC-123"),
            ],
            None,
            "",
        ));
        assert_eq!(d.doi_source, Some(DoiSource::Metadata));
        assert_eq!(d.reference.doi, "10.5555/abc-123");
        assert_eq!(d.reference.title, "A trial of statins");
        let fam: Vec<_> = d
            .reference
            .authors
            .iter()
            .map(|n| n.family.as_str())
            .collect();
        assert_eq!(fam, ["Lima", "Costa"]);
    }

    #[test]
    fn a_doi_printed_on_the_first_page_is_handed_back_apart() {
        // It may be an article the page cites: never the article's own DOI.
        let d = read_pdf(&pdf(
            &[],
            None,
            "Received 2020. https://doi.org/10.1093/nar/gkab123.",
        ));
        assert_eq!(d.printed_doi.as_deref(), Some("10.1093/nar/gkab123"));
        assert_eq!(d.reference.doi, "");
        assert_eq!(d.doi_source, None);
    }

    #[test]
    fn a_file_name_in_title_is_not_taken_as_the_title() {
        let d = read_pdf(&pdf(
            &[("Title", "Microsoft Word - rascunho final.docx")],
            None,
            "",
        ));
        assert_eq!(d.reference.title, "");
        let d = read_pdf(&pdf(&[("Title", "scan_0001.pdf")], None, ""));
        assert_eq!(d.reference.title, "");
    }

    #[test]
    fn a_file_that_is_not_a_pdf_gives_nothing_and_does_not_fail() {
        assert_eq!(read_pdf(b"hello"), PdfDetails::default());
        assert_eq!(read_pdf(b"%PDF-1.7\n garbage"), PdfDetails::default());
        assert_eq!(read_pdf(&[]), PdfDetails::default());
        // A cut file: the first half of a real one.
        let full = pdf(&[("Title", "Something long enough")], Some(XMP), "x");
        let _ = read_pdf(&full[..full.len() / 2]);
    }

    #[test]
    fn looks_like_pdf_wants_the_header() {
        assert!(looks_like_pdf(b"%PDF-1.4\n..."));
        assert!(looks_like_pdf(b"\xef\xbb\xbf%PDF-1.4"));
        assert!(!looks_like_pdf(b"PK\x03\x04"));
        assert!(!looks_like_pdf(b""));
    }

    #[test]
    fn xmp_values_handle_the_attribute_form_and_near_names() {
        let x = r#"<rdf:Description prism:doi="10.1/abc" prism:doiX="nope"><prism:doiType>x</prism:doiType></rdf:Description>"#;
        assert_eq!(values(x, "prism:doi"), vec!["10.1/abc".to_string()]);
    }

    #[test]
    fn unescape_reads_entities_and_leaves_stray_ampersands() {
        assert_eq!(
            unescape("a &amp; b &#233; &#xE9; &bogus; & c"),
            "a & b é é &bogus; & c"
        );
    }

    #[test]
    fn info_authors_are_split_by_semicolon_and_or_comma_between_full_names() {
        let fam =
            |s: &str| -> Vec<String> { split_authors(s).into_iter().map(|n| n.family).collect() };
        assert_eq!(fam("A. Smith and B. Jones"), ["Smith", "Jones"]);
        assert_eq!(fam("John Smith, Jane Doe"), ["Smith", "Doe"]);
        assert_eq!(fam("Smith, John"), ["Smith"]);
    }

    #[test]
    fn info_authors_written_family_first_and_joined_by_and_are_two() {
        let names = split_authors("Smith, John and Doe, Jane");
        let got: Vec<_> = names
            .iter()
            .map(|n| (n.family.as_str(), n.given.as_str()))
            .collect();
        assert_eq!(got, [("Smith", "John"), ("Doe", "Jane")]);
        let fam: Vec<_> = split_authors("A. Smith, B. Jones and C. Lee")
            .into_iter()
            .map(|n| n.family)
            .collect();
        assert_eq!(fam, ["Smith", "Jones", "Lee"]);
    }

    #[test]
    fn a_page_that_prints_two_dois_gives_none() {
        // The second is most likely an article the first page cites.
        let d = read_pdf(&pdf(
            &[],
            None,
            "doi:10.1093/nar/gkab123 ... as shown before (doi:10.1038/s41586-020-2649-2).",
        ));
        assert_eq!(d.printed_doi, None);
        assert_eq!(d.reference.doi, "");
        // The same one printed twice is still one.
        let d = read_pdf(&pdf(
            &[],
            None,
            "https://doi.org/10.1093/nar/gkab123 doi:10.1093/NAR/gkab123",
        ));
        assert_eq!(d.printed_doi.as_deref(), Some("10.1093/nar/gkab123"));
        assert_eq!(d.reference.doi, "");
    }

    #[test]
    fn a_metadata_doi_leaves_the_printed_one_unread() {
        let d = read_pdf(&pdf(
            &[("doi", "10.1000/own")],
            None,
            "References: doi:10.1038/s41586-020-2649-2",
        ));
        assert_eq!(d.reference.doi, "10.1000/own");
        assert_eq!(d.doi_source, Some(DoiSource::Metadata));
        assert_eq!(d.printed_doi, None);
    }

    #[test]
    fn lengths_kept_elsewhere_are_counted_however_they_are_written() {
        let bytes = b"<</Length 5 0 R>> <</Len#67th 6 0 R>> <</Length %c\n 7\n0 R>> \
            <</Length 5 0 R>> <</Length 12>> <</LengthX 8 0 R>> <</Length 9 0>>";
        // 5, 6 and 7; 5 again is the same object, and the rest are no
        // references to a length.
        assert_eq!(indirect_lengths(bytes), 3);
        assert_eq!(indirect_lengths(b"<</Length 12 /Filter /FlateDecode>>"), 0);
    }

    #[test]
    fn lengths_kept_elsewhere_share_out_the_limit_on_each_stream() {
        let plain = pdf(&[("Title", "A trial of statins")], None, "");
        assert_eq!(
            each_stream_limit(&plain, MAX_LENGTH_INFLATE_TOTAL),
            MAX_INFLATE
        );
        let mut many = plain.clone();
        for n in 0..1000 {
            many.extend_from_slice(format!("<</Length {} 0 R>>\n", 100_000 + n).as_bytes());
        }
        let each = MAX_LENGTH_INFLATE_TOTAL / 1000;
        assert_eq!(each_stream_limit(&many, MAX_LENGTH_INFLATE_TOTAL), each);
        let Some(options) = load_options(&many, MAX_INFLATE_TOTAL) else {
            panic!("a file that is not encrypted is read")
        };
        assert_eq!(options.max_decompressed_size, Some(each));
        // A file without them is read as before.
        assert_eq!(read_pdf(&plain).reference.title, "A trial of statins");
    }

    #[test]
    fn xmp_attributes_may_use_single_quotes() {
        let x = "<rdf:Description prism:doi='10.1/abc' dc:x=\"y\">";
        assert_eq!(values(x, "prism:doi"), vec!["10.1/abc".to_string()]);
    }

    #[test]
    fn an_escaped_less_than_stays_in_the_title_and_markup_does_not() {
        assert_eq!(
            values("<dc:title>Na &lt; K &amp; Cl</dc:title>", "dc:title"),
            vec!["Na < K & Cl".to_string()]
        );
        assert!(values("<dc:title><b>bold</b></dc:title>", "dc:title").is_empty());
    }

    #[test]
    fn a_long_run_of_ampersands_is_read_in_one_pass() {
        let s = format!("{}amp;", "&".repeat(1_000_000));
        let t = std::time::Instant::now();
        let out = unescape(&s);
        assert!(t.elapsed().as_secs() < 2, "took {:?}", t.elapsed());
        assert_eq!(out, format!("{}&", "&".repeat(999_999)));
    }

    #[test]
    fn object_streams_share_one_budget() {
        let packed = |n: usize| {
            let mut s = Stream::new(dictionary! { "Type" => "ObjStm" }, vec![b' '; n]);
            s.compress().unwrap();
            Object::Stream(s)
        };
        BUDGET.with(|b| b.set(150));
        let mut first = packed(100);
        assert!(spend_budget((1, 0), &mut first).is_some());
        assert_eq!(BUDGET.with(Cell::get), 50);
        // Handed back inflated, so `lopdf` does not inflate it again.
        let Object::Stream(s) = &first else { panic!() };
        assert!(s.dict.get(b"Filter").is_err());
        assert_eq!(s.content.len(), 100);
        // The second no longer fits: it is left out and the budget is spent.
        let mut second = packed(100);
        assert!(spend_budget((2, 0), &mut second).is_none());
        assert_eq!(BUDGET.with(Cell::get), 0);
        // Anything else passes untouched.
        let mut other = Object::Integer(7);
        assert_eq!(
            spend_budget((3, 0), &mut other),
            Some(((3, 0), Object::Integer(7)))
        );
    }

    #[test]
    fn details_in_an_object_stream_are_read_within_the_budget() {
        let mut doc = document(
            &[("Title", "A trial of statins"), ("Author", "Ana Lima")],
            None,
            "",
        );
        let mut bytes = Vec::new();
        doc.save_with_options(
            &mut bytes,
            lopdf::SaveOptions::builder()
                .use_object_streams(true)
                .use_xref_streams(true)
                .build(),
        )
        .unwrap();
        assert_eq!(read_pdf(&bytes).reference.title, "A trial of statins");
        // With a budget smaller than the stream that holds them, the
        // details are not read, and nothing fails.
        assert_eq!(read_bounded(&bytes, 16).reference.title, "");
    }

    #[test]
    fn an_encrypted_file_with_too_many_streams_is_not_read() {
        let mut doc = document(&[("Title", "A trial of statins")], None, "");
        let id = Object::string_literal(vec![0x42u8; 16]);
        doc.trailer.set("ID", vec![id.clone(), id]);
        let state = lopdf::EncryptionState::try_from(lopdf::EncryptionVersion::V2 {
            document: &doc,
            owner_password: "owner",
            user_password: "",
            key_length: 128,
            permissions: lopdf::Permissions::PRINTABLE,
        })
        .unwrap();
        doc.encrypt(&state).unwrap();
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        assert!(names_encrypt(&bytes));
        let d = read_pdf(&bytes);
        assert!(d.encrypted);
        assert_eq!(d.reference.title, "A trial of statins");
        // Shared out among its streams, a small budget leaves each too
        // little, so the file is kept but not read.
        let d = read_bounded(&bytes, 1024);
        assert!(d.encrypted);
        assert_eq!(d.reference.title, "");
    }

    #[test]
    fn the_encrypt_name_is_found_however_it_is_written() {
        assert!(names_encrypt(b"trailer << /Encrypt 5 0 R >>"));
        assert!(names_encrypt(b"<</Encr#79pt 5 0 R>>"));
        assert!(names_encrypt(b"/Encrypt"));
        assert!(!names_encrypt(b"<< /EncryptMetadata false >>"));
        assert!(!names_encrypt(b"(Encrypt) /Encryp"));
        assert_eq!(count_streams(b"stream\nx\nendstream\nstream\r\n"), 2);
    }
}
