//! What a PDF says about itself: the article's DOI and the details its
//! maker wrote inside the file, read with `lopdf`. This is the first layer
//! of a reference made from a PDF; nothing is looked up online.
//!
//! The places looked at, in order of trust:
//! 1. the XMP metadata (`prism:doi`, `dc:title`, `dc:creator`, the journal
//!    and its date), which publishers fill in;
//! 2. the document information dictionary (Title, Author, Subject,
//!    Keywords, and a `doi` key some publishers add);
//! 3. the text of the first two pages, for a DOI printed on the article.
//!
//! The file comes from anywhere, so the reader is bounded: streams inflate
//! to a few megabytes at most, a document that will not parse gives
//! nothing (never an error the person has to understand), and a panic in
//! the parser is caught and treated the same way.

use lopdf::{Document, LoadOptions, Object};

use crate::{Date, Name, Reference, find_doi, normalize_doi};

/// The most a single stream may inflate to while the file is read.
const MAX_INFLATE: usize = 16 * 1024 * 1024;
/// The most one page's text may inflate to.
const MAX_PAGE_TEXT: usize = 4 * 1024 * 1024;
/// How many leading pages are searched for a printed DOI.
const DOI_PAGES: u32 = 2;
/// The longest a title or name read from the file may be.
const MAX_FIELD: usize = 1000;

/// Where the DOI was found, so the window can say how sure it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoiSource {
    Metadata,
    Text,
}

/// What [`read_pdf`] found. `reference` is empty where the file says
/// nothing; `title` falls back to nothing (the caller names it after the
/// file).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfDetails {
    pub reference: Reference,
    pub doi_source: Option<DoiSource>,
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
    std::panic::catch_unwind(|| read_inner(bytes)).unwrap_or_default()
}

fn read_inner(bytes: &[u8]) -> PdfDetails {
    let options = LoadOptions {
        max_decompressed_size: Some(MAX_INFLATE),
        ..LoadOptions::default()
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
        for p in pages {
            if let Ok(text) = doc.extract_text_with_limit(&[p], MAX_PAGE_TEXT)
                && let Some(doi) = find_doi(&text)
            {
                r.doi = doi;
                out.doi_source = Some(DoiSource::Text);
                break;
            }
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
    // The attribute form: `<rdf:Description prism:doi="10.1/x">`.
    let attr = format!("{tag}=\"");
    let mut from = 0;
    while let Some(i) = xmp[from..].find(&attr) {
        let at = from + i;
        let before = xmp[..at].chars().next_back();
        from = at + attr.len();
        if before.is_some_and(|c| !c.is_whitespace()) {
            continue;
        }
        if let Some(end) = xmp[from..].find('"') {
            push_text(&mut out, &xmp[from..from + end]);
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

fn push_text(out: &mut Vec<String>, raw: &str) {
    let t = unescape(raw.trim());
    let t = t.trim();
    if !t.is_empty() && !t.contains('<') {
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
        let Some(semi) = rest.find(';').filter(|&j| j <= 10) else {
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
/// ";", " and ", or "," between full names.
fn split_authors(s: &str) -> Vec<Name> {
    let parts: Vec<&str> = if s.contains(';') {
        s.split(';').collect()
    } else if s.contains(" and ") {
        s.split(" and ").flat_map(|p| p.split(',')).collect()
    } else if s
        .split(',')
        .filter(|p| !p.trim().is_empty())
        .all(|p| p.trim().contains(' '))
        && s.contains(',')
    {
        s.split(',').collect()
    } else {
        vec![s]
    };
    parts
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(Name::parse)
        .filter(|n| !n.is_empty())
        .collect()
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
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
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
    fn a_doi_printed_on_the_first_page_is_found() {
        let d = read_pdf(&pdf(
            &[],
            None,
            "Received 2020. https://doi.org/10.1093/nar/gkab123.",
        ));
        assert_eq!(d.doi_source, Some(DoiSource::Text));
        assert_eq!(d.reference.doi, "10.1093/nar/gkab123");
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
}
