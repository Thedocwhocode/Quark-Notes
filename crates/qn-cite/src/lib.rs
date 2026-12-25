//! References for the Scientific tab: one record per article, book or
//! chapter, kept in CSL-JSON (the format reference managers share), and the
//! conversions to and from BibTeX and RIS, the two formats Zotero, Mendeley
//! and EndNote export.
//!
//! Everything here is plain text in, plain text out: no network, no files.
//! The record is what the vault stores inside a note; the formats are only
//! for import and export.

mod bibtex;
mod check;
mod csl;
mod doi;
mod format;
mod name;
mod pdf;
mod pmid;
mod registry;
mod retraction;
mod ris;

pub use bibtex::{BrokenEntry, from_bibtex, from_bibtex_sparing, to_bibtex};
pub use check::{CiteUse, Field, bad_doi, cite_uses, missing_fields};
pub use csl::{from_csl_json, to_csl_item, to_csl_json};
pub use doi::{find_doi, find_dois, normalize_doi};
pub use format::{
    Cite, Document, Entry, FormatError, Formatted, MAX_STYLE_ATTRIBUTES, MAX_STYLE_BYTES, Run,
    Style, bibliography, citation, document, escape_markup,
};
pub use name::Name;
pub use pdf::{
    DoiSource, PdfDetails, clean_pdf, first_pages_pdf, first_pages_text, first_pages_texts,
    joined_text, looks_like_pdf, read_pdf,
};
pub use pmid::normalize_pmid;
pub use registry::{from_crossref, from_openalex, from_pubmed};
pub use retraction::{Nature, Notice, RetractionError, Retractions};
pub use ris::{from_ris, to_ris};

use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, thiserror::Error, PartialEq, Eq)]
pub enum CiteError {
    #[error("not valid CSL-JSON: {why}")]
    Csl {
        /// Where the JSON breaks; none when it is JSON but not a list of works.
        line: Option<usize>,
        why: String,
    },
    #[error("not valid BibTeX at line {line}: {why}")]
    Bibtex { line: usize, why: String },
    #[error("not valid RIS at line {line}: {why}")]
    Ris { line: usize, why: String },
    #[error("not BibTeX, RIS or CSL-JSON")]
    UnknownFormat,
}

impl CiteError {
    /// The line of the file the error is at, when it has one.
    pub fn line(&self) -> Option<usize> {
        match self {
            CiteError::Csl { line, .. } => *line,
            CiteError::Bibtex { line, .. } | CiteError::Ris { line, .. } => Some(*line),
            CiteError::UnknownFormat => None,
        }
    }
}

pub type Result<T> = std::result::Result<T, CiteError>;

/// The three formats reference managers export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Bibtex,
    Ris,
    CslJson,
}

impl Format {
    /// "bibtex", "ris" or "csl-json", as the interface names them.
    pub fn parse(name: &str) -> Option<Format> {
        match name.trim().to_ascii_lowercase().as_str() {
            "bibtex" | "bib" | "biblatex" => Some(Format::Bibtex),
            "ris" => Some(Format::Ris),
            "csl-json" | "csl" | "json" => Some(Format::CslJson),
            _ => None,
        }
    }

    /// The format's name as the app and the commands write it.
    pub fn name(self) -> &'static str {
        match self {
            Format::Bibtex => "bibtex",
            Format::Ris => "ris",
            Format::CslJson => "csl-json",
        }
    }

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Bibtex => "bib",
            Format::Ris => "ris",
            Format::CslJson => "json",
        }
    }
}

/// Text as it is compared: letters and digits only, accents and case
/// set aside ("Ação Rápida" and "acao rapida" fold the same). Used to tell
/// whether two titles are one, and whether a value is printed in a text.
pub fn fold(s: &str) -> String {
    s.nfkd()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A citation key folded for comparing: no case and no accents, but every
/// other character kept, so "Sílva2021" meets "silva2021" while
/// "silva-2021" stays apart from it. [`fold`] is looser: it drops
/// punctuation too, which suits titles, not keys.
pub fn fold_key(s: &str) -> String {
    s.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// [`fold`], with where each byte of the folded text came from: the byte
/// offset, in `s`, of the character that gave it. So a value found in the
/// folded text can be found again in `s`, to read what is printed around
/// it.
pub fn fold_with_offsets(s: &str) -> (String, Vec<usize>) {
    let mut folded = String::new();
    let mut from = Vec::new();
    for (at, c) in s.char_indices() {
        for d in c
            .nfkd()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
        {
            folded.push(d);
            from.extend(std::iter::repeat_n(at, d.len_utf8()));
        }
    }
    (folded, from)
}

/// Which format a file is in, from its text, so the person does not have
/// to say: CSL-JSON starts with "[" or "{", RIS with a TY line, and
/// BibTeX has an entry like "@article{".
pub fn detect(text: &str) -> Option<Format> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    if first.starts_with('[') || first.starts_with('{') {
        return Some(Format::CslJson);
    }
    // RIS: the first line `from_ris` reads as a tag is TY, however many
    // header lines a database put above it, as `from_ris` skips them; the
    // same reading is used, so a file found to be RIS is one it can read.
    // A BibTeX entry seen first means the file is BibTeX.
    let strict = ris::strict(text);
    for line in text.lines() {
        let l = ris::clean(line);
        if bibtex_entry(l.trim().as_bytes()) {
            break;
        }
        if let Some((tag, _)) = ris::tagged(l, strict) {
            if tag == "TY" {
                return Some(Format::Ris);
            }
            break;
        }
    }
    let b = text.as_bytes();
    let entry = (0..b.len()).any(|i| bibtex_entry(&b[i..]));
    entry.then_some(Format::Bibtex)
}

/// "@article{" or "@book (": an entry starts at the first byte.
fn bibtex_entry(b: &[u8]) -> bool {
    if b.first() != Some(&b'@') {
        return false;
    }
    let name = b[1..]
        .iter()
        .take_while(|c| c.is_ascii_alphabetic())
        .count();
    let rest = b[1 + name..].iter().find(|c| !c.is_ascii_whitespace());
    name > 0 && matches!(rest, Some(b'{' | b'('))
}

/// A key with characters BibTeX cannot read in a citation key.
pub fn unreadable_key(id: &str) -> bool {
    id.contains(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                ',' | '{' | '}' | '(' | ')' | '"' | '#' | '%' | '\'' | '='
            )
    })
}

/// Reads a file in whichever of the three formats it is.
pub fn read(text: &str) -> Result<Vec<Reference>> {
    match detect(text).ok_or(CiteError::UnknownFormat)? {
        Format::Bibtex => from_bibtex(text),
        Format::Ris => from_ris(text),
        Format::CslJson => from_csl_json(text),
    }
}

/// Writes the references in the format asked for.
pub fn write(refs: &[Reference], format: Format) -> String {
    match format {
        Format::Bibtex => to_bibtex(refs),
        Format::Ris => to_ris(refs),
        Format::CslJson => to_csl_json(refs),
    }
}

/// What kind of work a reference is, in CSL's vocabulary. Kinds this
/// module does not know keep their CSL name in `Other`, so nothing is lost
/// on a round trip through CSL-JSON.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Article,
    Book,
    Chapter,
    Conference,
    Thesis,
    Report,
    Webpage,
    Preprint,
    Dataset,
    Other(String),
}

impl Kind {
    /// The CSL type for this kind; a kind CSL has no name for here keeps its own.
    pub fn csl(&self) -> &str {
        match self {
            Kind::Article => "article-journal",
            Kind::Book => "book",
            Kind::Chapter => "chapter",
            Kind::Conference => "paper-conference",
            Kind::Thesis => "thesis",
            Kind::Report => "report",
            Kind::Webpage => "webpage",
            Kind::Preprint => "article",
            Kind::Dataset => "dataset",
            Kind::Other(s) => s,
        }
    }

    /// Reads a CSL type. Only the names `csl()` writes become a named
    /// kind; every other type ("article-magazine", "post-weblog") is kept
    /// as written in `Other`, so CSL-JSON reads and writes it unchanged.
    pub fn from_csl(s: &str) -> Kind {
        match s {
            "article-journal" => Kind::Article,
            "book" => Kind::Book,
            "chapter" => Kind::Chapter,
            "paper-conference" => Kind::Conference,
            "thesis" => Kind::Thesis,
            "report" => Kind::Report,
            "webpage" => Kind::Webpage,
            "article" => Kind::Preprint,
            "dataset" => Kind::Dataset,
            other => Kind::Other(other.to_string()),
        }
    }

    /// The nearest named kind, for formats with fewer types than CSL:
    /// a magazine article is written to BibTeX as an article.
    pub fn base(&self) -> Kind {
        match self {
            Kind::Other(s) => match s.as_str() {
                "article-magazine" | "article-newspaper" | "review" | "review-book" => {
                    Kind::Article
                }
                "entry" | "entry-encyclopedia" | "entry-dictionary" => Kind::Chapter,
                "post" | "post-weblog" => Kind::Webpage,
                _ => self.clone(),
            },
            k => k.clone(),
        }
    }
}

/// A publication date. Year alone is the common case; month and day only
/// when the source gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: i32,
    pub month: Option<u8>,
    pub day: Option<u8>,
}

impl Date {
    /// A date with only a year.
    pub fn year(year: i32) -> Date {
        Date {
            year,
            month: None,
            day: None,
        }
    }

    /// Reads "2021", "2021-03", "2021-03-09", "2021/03/09/" (RIS) and
    /// "2021 Mar" style dates. The year must have four digits; a month or
    /// day out of range is dropped rather than kept wrong.
    pub fn parse(s: &str) -> Option<Date> {
        let s = s.trim();
        let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
        if digits.len() != 4 {
            // "c2019", "[2019]": find the first run of four digits.
            let bytes = s.as_bytes();
            let start = (0..bytes.len().saturating_sub(3)).find(|&i| {
                bytes[i..i + 4].iter().all(u8::is_ascii_digit)
                    && (i + 4 == bytes.len() || !bytes[i + 4].is_ascii_digit())
                    && (i == 0 || !bytes[i - 1].is_ascii_digit())
            })?;
            return Some(Date::year(s[start..start + 4].parse().ok()?));
        }
        let year: i32 = digits.parse().ok()?;
        let rest = &s[4..];
        let mut parts = rest.split(['-', '/', ' ', '.']).filter(|p| !p.is_empty());
        let month = parts.next().and_then(month_of);
        let day = if month.is_some() {
            parts
                .next()
                .and_then(|d| d.parse::<u8>().ok())
                .filter(|d| (1..=31).contains(d))
        } else {
            None
        };
        Some(Date { year, month, day })
    }

    /// The month, when it is a real one (1 to 12). The fields are public,
    /// so writers read them through this and never index with a bad month.
    pub fn valid_month(&self) -> Option<u8> {
        self.month.filter(|m| (1..=12).contains(m))
    }

    /// The day, when it is in range and the month is valid.
    pub fn valid_day(&self) -> Option<u8> {
        self.valid_month()
            .and_then(|_| self.day.filter(|d| (1..=31).contains(d)))
    }

    /// ISO form with as much precision as known: "2021", "2021-03",
    /// "2021-03-09". A month or day out of range is left out.
    pub fn iso(&self) -> String {
        match (self.valid_month(), self.valid_day()) {
            (Some(m), Some(d)) => format!("{:04}-{m:02}-{d:02}", self.year),
            (Some(m), None) => format!("{:04}-{m:02}", self.year),
            _ => format!("{:04}", self.year),
        }
    }

    /// The three-letter month BibTeX's macros use ("mar").
    pub(crate) fn month_macro(self) -> Option<&'static str> {
        self.valid_month().map(|m| MONTHS[usize::from(m) - 1])
    }
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// A month's number from "1" to "12" or from a name that starts with its English
/// abbreviation ("Mar", "march"); `None` otherwise.
fn month_of(s: &str) -> Option<u8> {
    if let Ok(n) = s.parse::<u8>() {
        return (1..=12).contains(&n).then_some(n);
    }
    let lower = s.to_ascii_lowercase();
    MONTHS
        .iter()
        .position(|m| lower.starts_with(m))
        .map(|i| i as u8 + 1)
}

/// One reference. Fields other than these, read from CSL-JSON, are kept in
/// `extra` and written back unchanged.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Reference {
    /// The citation key ("silva2021diabetes"); empty until one is made.
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub authors: Vec<Name>,
    pub editors: Vec<Name>,
    /// The journal, book or proceedings the work appeared in.
    pub container: String,
    pub issued: Option<Date>,
    pub volume: String,
    pub issue: String,
    /// Pages, with an en dash or hyphen between first and last.
    pub pages: String,
    /// Lowercase, without the https://doi.org/ prefix.
    pub doi: String,
    pub url: String,
    pub isbn: String,
    pub issn: String,
    pub publisher: String,
    pub place: String,
    pub abstract_: String,
    pub keywords: Vec<String>,
    pub language: String,
    pub extra: Map<String, Value>,
}

impl Reference {
    /// The issued date as the source wrote it ("in press"), kept in
    /// `extra` when it is no date that can be read. A blank one is none.
    pub(crate) fn issued_literal(&self) -> Option<&str> {
        self.extra
            .get("issued")
            .and_then(|v| v.get("literal").or_else(|| v.get("raw")))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && Date::parse(s).is_none())
    }

    /// The CSL "citation-key", when it has one BibTeX can read: the key
    /// existing `\cite{}` commands use, which CSL-JSON keeps apart from
    /// its "id" (often a Zotero address).
    pub fn citation_key(&self) -> Option<&str> {
        self.extra
            .get("citation-key")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|k| !k.is_empty() && !unreadable_key(k))
    }

    /// The key a `\cite` or `.cite` uses for this reference, as a BibTeX
    /// export writes it: the CSL "citation-key" when it has a readable one,
    /// otherwise the id, trimmed. None when neither is a key BibTeX can
    /// read: the export then makes one from author, year and title.
    pub fn usable_key(&self) -> Option<&str> {
        self.citation_key().or_else(|| {
            let id = self.id.trim();
            (!id.is_empty() && !unreadable_key(id)).then_some(id)
        })
    }

    /// What identifies the work across imports: its DOI when there is one,
    /// otherwise its title folded to lowercase letters and digits plus its
    /// year and first author's family name. Two records with the same
    /// fingerprint are the same work. A record with neither a DOI nor a
    /// title has none, and is never taken for another.
    pub fn fingerprint(&self) -> Option<String> {
        // Only a real DOI: "N/A" or "-" in the DOI field says nothing about
        // which work this is.
        if let Some(doi) = normalize_doi(&self.doi) {
            return Some(format!("doi:{doi}"));
        }
        self.title_key()
    }

    /// The work's title folded to lowercase letters and digits, with its
    /// year and first author's family name, whatever its DOI: how a copy
    /// with a DOI is matched to a copy without one when two databases
    /// export the same article. None without a title.
    pub fn title_key(&self) -> Option<String> {
        let title = fold(&self.title);
        if title.is_empty() {
            return None;
        }
        let year = self.issued.map(|d| d.year.to_string()).unwrap_or_default();
        let author = self
            .authors
            .first()
            .map(|a| fold(a.family_or_literal()))
            .unwrap_or_default();
        Some(format!("title:{title}:{year}:{author}"))
    }

    /// A citation key in the usual Zotero/Better BibTeX shape: first
    /// author's family name, year, first meaningful word of the title, all
    /// ASCII lowercase ("silva2021diabetes").
    pub fn make_key(&self) -> String {
        let ascii = |s: &str| -> String {
            s.nfkd()
                .filter(char::is_ascii_alphanumeric)
                .flat_map(char::to_lowercase)
                .collect()
        };
        let author = self
            .authors
            .first()
            .map(|a| ascii(a.family_or_literal()))
            .unwrap_or_default();
        let year = self.issued.map(|d| d.year.to_string()).unwrap_or_default();
        const SKIP: [&str; 14] = [
            "a", "an", "the", "of", "on", "in", "and", "for", "to", "o", "os", "um", "uma", "de",
        ];
        let word = self
            .title
            .split_whitespace()
            .map(ascii)
            .find(|w| w.chars().any(|c| c.is_ascii_alphabetic()) && !SKIP.contains(&w.as_str()))
            .unwrap_or_default();
        let key = format!("{author}{year}{word}");
        if key.is_empty() {
            "ref".to_string()
        } else {
            key
        }
    }
}

/// Gives every reference a citation key that is unique in the list, making
/// one where it is missing and adding "a", "b", ... to repeats, in order.
/// Keys already in the list are reserved first, so a key made for one
/// reference never takes the key another reference already has.
pub fn assign_keys(refs: &mut [Reference]) {
    let mut owner = std::collections::HashMap::new();
    for (i, r) in refs.iter().enumerate() {
        let id = r.id.trim();
        if !id.is_empty() {
            owner.entry(id.to_string()).or_insert(i);
        }
    }
    let mut seen: std::collections::HashSet<String> = owner.keys().cloned().collect();
    for (i, r) in refs.iter_mut().enumerate() {
        let id = r.id.trim().to_string();
        if !id.is_empty() && owner.get(&id) == Some(&i) {
            r.id = id;
            continue;
        }
        let base = if id.is_empty() { r.make_key() } else { id };
        let mut key = base.clone();
        let mut n = 0u32;
        while !seen.insert(key.clone()) {
            key = format!("{base}{}", suffix(n));
            n += 1;
        }
        r.id = key;
    }
}

/// Splits a keyword list: on ";" when one stands outside braces (so a
/// keyword may hold a comma), otherwise on ",". A keyword in braces is one
/// keyword whatever it holds ("{alpha; beta}, gamma"). Inside those braces
/// "\{" and "\}" are a literal brace, and a run of backslashes just before
/// a brace or the closing brace stands for half as many, as `join_keywords`
/// writes them. Nothing outside braces is unescaped, so text from another
/// program (`\\server\share`) comes back as it was.
pub(crate) fn split_keywords(s: &str) -> Vec<String> {
    split_grouped(s)
        .into_iter()
        .map(|k| match grouped(k) {
            Some(inner) => unescape_braces(inner.trim()),
            None => k.trim().to_string(),
        })
        .filter(|k| !k.is_empty())
        .collect()
}

/// A grouped keyword's braces escaped, and each run of backslashes that
/// ends at a brace or at the end doubled, so neither a brace with no pair
/// nor a trailing backslash can change where the group closes
/// ("alpha{; beta" stays one keyword). Other backslashes stay as they are.
fn escape_braces(k: &str) -> String {
    let mut out = String::with_capacity(k.len() + 4);
    let mut chars = k.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let mut run = 1;
            while chars.peek() == Some(&'\\') {
                chars.next();
                run += 1;
            }
            let touches = matches!(chars.peek(), None | Some('{' | '}'));
            let n = if touches { run * 2 } else { run };
            out.extend(std::iter::repeat_n('\\', n));
            continue;
        }
        if matches!(c, '{' | '}') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The other half of `escape_braces`. A run of backslashes that does not
/// touch a brace or the end stays as it is.
fn unescape_braces(k: &str) -> String {
    let mut out = String::with_capacity(k.len());
    let mut chars = k.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut run = 1;
        while chars.peek() == Some(&'\\') {
            chars.next();
            run += 1;
        }
        match chars.peek() {
            Some(&b @ ('{' | '}')) => {
                out.extend(std::iter::repeat_n('\\', run / 2));
                if run % 2 == 1 {
                    out.push(b);
                    chars.next();
                }
            }
            None => out.extend(std::iter::repeat_n('\\', run.div_ceil(2))),
            Some(_) => out.extend(std::iter::repeat_n('\\', run)),
        }
    }
    out
}

/// The pieces of a keyword list, braces kept, split as `split_keywords`
/// says. "\{" and "\}" are escaped braces and do not count (nor does a
/// brace after "\\", an escaped backslash); when the
/// braces do not pair up, they are plain text and split nothing apart.
pub(crate) fn split_grouped(s: &str) -> Vec<&str> {
    // Depth before each byte, or None when the braces do not pair up.
    let depths = {
        let b = s.as_bytes();
        let mut depths = Vec::with_capacity(b.len());
        let mut depth = 0isize;
        let mut i = 0;
        while i < b.len() {
            depths.push(depth);
            match b[i] {
                b'\\' if matches!(b.get(i + 1), Some(b'{' | b'}' | b'\\')) => {
                    depths.push(depth);
                    i += 1;
                }
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            if depth < 0 {
                break;
            }
            i += 1;
        }
        (depth == 0 && depths.len() == b.len()).then_some(depths)
    };
    let outside = |i: usize| depths.as_ref().is_none_or(|d| d[i] == 0);
    let sep = if s.bytes().enumerate().any(|(i, c)| c == b';' && outside(i)) {
        b';'
    } else {
        b','
    };
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in s.bytes().enumerate() {
        if c == sep && outside(i) {
            out.push(&s[start..i]);
            start = i + 1;
        }
    }
    out.push(&s[start..]);
    out.into_iter()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .collect()
}

/// "{alpha; beta}" without its outer braces, when the braces are the
/// keyword's own grouping; None for anything else.
fn grouped(k: &str) -> Option<&str> {
    k.strip_prefix('{')
        .and_then(|k| k.strip_suffix('}'))
        .filter(|inner| balanced(inner))
}

/// True when the braces of `s` pair up, minding escaped ones: a brace
/// after an odd run of backslashes is escaped.
fn balanced(s: &str) -> bool {
    let b = s.as_bytes();
    let mut depth = 0isize;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' if matches!(b.get(i + 1), Some(b'{' | b'}' | b'\\')) => i += 1,
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
        i += 1;
    }
    depth == 0
}

/// The other half of `split_keywords`: only a keyword that goes in braces
/// is escaped, so a plain one is written exactly as it is.
pub(crate) fn join_keywords(keywords: &[String]) -> String {
    join_grouped(keywords, |k, in_braces| {
        if in_braces {
            escape_braces(k)
        } else {
            k.to_string()
        }
    })
}

/// Joins keywords so `split_keywords` gives them back: ", " when none holds
/// a separator; "; " when some hold commas only; otherwise ", " with every
/// keyword that holds ",", ";" or a brace in braces. `enc` escapes each
/// keyword for the format first; it is told whether the keyword goes in
/// braces.
pub(crate) fn join_grouped(keywords: &[String], enc: impl Fn(&str, bool) -> String) -> String {
    let has = |k: &String, cs: &[char]| k.contains(cs);
    let special = [',', ';', '{', '}'];
    if !keywords.iter().any(|k| has(k, &special)) {
        return keywords
            .iter()
            .map(|k| enc(k, false))
            .collect::<Vec<_>>()
            .join(", ");
    }
    if keywords.len() > 1 && !keywords.iter().any(|k| has(k, &[';', '{', '}'])) {
        return keywords
            .iter()
            .map(|k| enc(k, false))
            .collect::<Vec<_>>()
            .join("; ");
    }
    keywords
        .iter()
        .map(|k| {
            if has(k, &special) {
                format!("{{{}}}", enc(k, true))
            } else {
                enc(k, false)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The letters added to a repeated citation key: 0 is "a", 25 is "z", 26 is "aa".
fn suffix(mut n: u32) -> String {
    // a, b, ..., z, aa, ab, ...
    let mut s = Vec::new();
    loop {
        s.push(b'a' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Drops references that repeat an earlier one's fingerprint, keeping the
/// first, and says how many were dropped.
pub fn dedupe(refs: Vec<Reference>) -> (Vec<Reference>, usize) {
    let mut seen = std::collections::HashSet::new();
    let before = refs.len();
    let kept: Vec<_> = refs
        .into_iter()
        .filter(|r| r.fingerprint().is_none_or(|f| seen.insert(f)))
        .collect();
    let dropped = before - kept.len();
    (kept, dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usable_key_is_the_citation_key_then_the_trimmed_id() {
        let mut r = Reference {
            id: "  silva2021 ".into(),
            ..Reference::default()
        };
        assert_eq!(r.usable_key(), Some("silva2021"));
        r.extra
            .insert("citation-key".into(), Value::String(" Silva:21 ".into()));
        assert_eq!(r.usable_key(), Some("Silva:21"));
        r.extra
            .insert("citation-key".into(), Value::String("a b".into()));
        assert_eq!(r.usable_key(), Some("silva2021"));
        r.id = "a,b".into();
        assert_eq!(r.usable_key(), None);
        r.id = "   ".into();
        assert_eq!(r.usable_key(), None);
    }

    #[test]
    fn folding_a_key_drops_case_and_accents_but_keeps_punctuation() {
        assert_eq!(fold_key("Sílva2021"), "silva2021");
        assert_eq!(fold_key("João_Ü:2"), "joao_u:2");
        assert_ne!(fold_key("silva-2021"), fold_key("silva2021"));
        assert_eq!(fold_key(""), "");
    }

    #[test]
    fn folding_with_offsets_finds_the_value_again_in_the_text() {
        for s in ["Ação Rápida, ﬁnal", "本研究纳入 200 名", "", "--"] {
            let (folded, from) = fold_with_offsets(s);
            assert_eq!(folded, fold(s));
            assert_eq!(from.len(), folded.len());
        }
        let s = "Ver: Ação Rápida!";
        let (folded, from) = fold_with_offsets(s);
        let at = folded.find("acaorapida").unwrap();
        let end = at + "acaorapida".len() - 1;
        assert_eq!(&s[from[at]..], "Ação Rápida!");
        assert_eq!(&s[from[end]..], "a!");
    }

    #[test]
    fn a_csl_json_file_saved_with_a_byte_order_mark_is_read() {
        // Windows Notepad and some exporters put U+FEFF before the text.
        let refs = read("\u{feff}[{\"id\": \"a\", \"type\": \"book\", \"title\": \"T\"}]").unwrap();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].title, "T");
        assert_eq!(from_csl_json("\u{feff}{\"id\": \"b\"}").unwrap().len(), 1);
    }

    #[test]
    fn the_format_is_told_from_the_text() {
        assert_eq!(detect("\u{feff}[{\"id\": \"a\"}]"), Some(Format::CslJson));
        assert_eq!(detect("\n{\"id\": \"a\"}"), Some(Format::CslJson));
        assert_eq!(
            detect("\r\nTY  - JOUR\r\nTI  - A\r\nER  - \r\n"),
            Some(Format::Ris)
        );
        assert_eq!(detect("Provider: X\nTY - BOOK\nER -\n"), Some(Format::Ris));
        assert_eq!(
            detect("% comentário\n@Article {a, title={T}}"),
            Some(Format::Bibtex)
        );
        assert_eq!(detect("@comment(x)"), Some(Format::Bibtex));
        assert_eq!(detect("escreva para ana@exemplo.com"), None);
        assert_eq!(detect("   \n"), None);
        assert_eq!(read("texto qualquer"), Err(CiteError::UnknownFormat));
        let refs = read("@book{b, title={Livro}, year={2020}}").unwrap();
        assert_eq!(refs[0].title, "Livro");
        for f in [Format::Bibtex, Format::Ris, Format::CslJson] {
            assert_eq!(Format::parse(f.name()), Some(f));
            let out = write(&refs, f);
            assert_eq!(detect(&out), Some(f), "{out}");
            assert_eq!(read(&out).unwrap()[0].title, "Livro");
        }
    }

    #[test]
    fn dates_in_the_shapes_sources_write_them() {
        assert_eq!(Date::parse("2021"), Some(Date::year(2021)));
        assert_eq!(
            Date::parse("2021-03-09"),
            Some(Date {
                year: 2021,
                month: Some(3),
                day: Some(9)
            })
        );
        assert_eq!(
            Date::parse("2021/03//"),
            Some(Date {
                year: 2021,
                month: Some(3),
                day: None
            })
        );
        assert_eq!(
            Date::parse("2019 Sep 4"),
            Some(Date {
                year: 2019,
                month: Some(9),
                day: Some(4)
            })
        );
        assert_eq!(Date::parse("c2018"), Some(Date::year(2018)));
        assert_eq!(Date::parse("[2017]"), Some(Date::year(2017)));
        assert_eq!(Date::parse("2021-13-40"), Some(Date::year(2021)));
        assert_eq!(Date::parse("sem data"), None);
        assert_eq!(Date::parse("12345"), None);
        assert_eq!(
            Date {
                year: 2021,
                month: Some(3),
                day: None
            }
            .iso(),
            "2021-03"
        );
    }

    #[test]
    fn the_doi_is_the_fingerprint_when_there_is_one() {
        let mut a = Reference {
            title: "Ensaio Clínico: Metformina".into(),
            ..Default::default()
        };
        a.issued = Some(Date::year(2020));
        let mut b = a.clone();
        b.title = "ensaio clinico metformina".into();
        assert_eq!(a.fingerprint(), b.fingerprint());
        b.issued = Some(Date::year(2021));
        assert_ne!(a.fingerprint(), b.fingerprint());
        a.doi = "10.1000/x".into();
        assert_eq!(a.fingerprint().as_deref(), Some("doi:10.1000/x"));
    }

    #[test]
    fn a_doi_that_is_not_one_does_not_merge_records() {
        let mk = |title: &str| Reference {
            title: title.into(),
            doi: "N/A".into(),
            ..Default::default()
        };
        let (kept, dropped) = dedupe(vec![mk("Primeiro"), mk("Segundo")]);
        assert_eq!((kept.len(), dropped), (2, 0));
        let doi = |d: &str| Reference {
            doi: d.into(),
            ..mk("x")
        };
        let (kept, dropped) = dedupe(vec![doi("10.1000/X"), doi("https://doi.org/10.1000/x")]);
        assert_eq!((kept.len(), dropped), (1, 1));
    }

    #[test]
    fn keys_are_made_and_kept_unique() {
        let mk = |family: &str, title: &str| Reference {
            title: title.into(),
            authors: vec![Name::new("Ana", family)],
            issued: Some(Date::year(2021)),
            ..Default::default()
        };
        let mut refs = vec![
            mk("Gonçalves", "The effect of exercise"),
            mk("Gonçalves", "Effect of sleep"),
            Reference {
                id: "minha".into(),
                ..Default::default()
            },
            Reference {
                id: "minha".into(),
                ..Default::default()
            },
            Reference::default(),
        ];
        assign_keys(&mut refs);
        let keys: Vec<_> = refs.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            keys,
            [
                "goncalves2021effect",
                "goncalves2021effecta",
                "minha",
                "minhaa",
                "ref"
            ]
        );
        assert_eq!(suffix(25), "z");
        assert_eq!(suffix(26), "aa");
    }

    #[test]
    fn dedupe_keeps_the_first() {
        let a = Reference {
            doi: "10.1000/a".into(),
            title: "primeiro".into(),
            ..Default::default()
        };
        let b = Reference {
            doi: "10.1000/a".into(),
            title: "segundo".into(),
            ..Default::default()
        };
        let (kept, dropped) = dedupe(vec![a, b]);
        assert_eq!(dropped, 1);
        assert_eq!(kept[0].title, "primeiro");
    }

    #[test]
    fn records_without_a_title_or_doi_are_never_merged() {
        let a = Reference {
            authors: vec![Name::new("Ana", "Silva")],
            ..Default::default()
        };
        let b = Reference {
            authors: vec![Name::new("Rui", "Costa")],
            ..Default::default()
        };
        assert_eq!(a.fingerprint(), None);
        let (kept, dropped) = dedupe(vec![a, b, Reference::default()]);
        assert_eq!((kept.len(), dropped), (3, 0));
    }

    #[test]
    fn same_title_and_year_by_different_authors_are_different_works() {
        let mk = |family: &str| Reference {
            title: "Editorial".into(),
            issued: Some(Date::year(2020)),
            authors: vec![Name::new("A.", family)],
            ..Default::default()
        };
        assert_ne!(mk("Silva").fingerprint(), mk("Costa").fingerprint());
        assert_eq!(mk("Silva").fingerprint(), mk("Silva").fingerprint());
    }

    #[test]
    fn a_made_key_never_takes_a_key_that_comes_later_in_the_list() {
        let mut refs = vec![
            Reference {
                title: "Effect of sleep".into(),
                authors: vec![Name::new("Ana", "Silva")],
                issued: Some(Date::year(2021)),
                ..Default::default()
            },
            Reference {
                id: "silva2021effect".into(),
                ..Default::default()
            },
        ];
        assign_keys(&mut refs);
        assert_eq!(refs[1].id, "silva2021effect", "the existing key is kept");
        assert_eq!(refs[0].id, "silva2021effecta");
    }

    #[test]
    fn a_month_out_of_range_is_never_written() {
        let d = Date {
            year: 2021,
            month: Some(13),
            day: Some(40),
        };
        assert_eq!(d.iso(), "2021");
        assert_eq!(d.month_macro(), None);
        let zero = Date {
            year: 2021,
            month: Some(0),
            day: None,
        };
        assert_eq!(zero.iso(), "2021");
        assert_eq!(zero.month_macro(), None);
    }

    #[test]
    fn csl_subtypes_are_kept_and_have_a_base_kind() {
        let k = Kind::from_csl("article-magazine");
        assert_eq!(k, Kind::Other("article-magazine".into()));
        assert_eq!(k.csl(), "article-magazine");
        assert_eq!(k.base(), Kind::Article);
        assert_eq!(Kind::from_csl("post-weblog").base(), Kind::Webpage);
        assert_eq!(
            Kind::from_csl("legal_case").base(),
            Kind::Other("legal_case".into())
        );
    }

    #[test]
    fn keywords_with_commas_survive() {
        let k = vec!["sono, REM".to_string(), "adultos".to_string()];
        assert_eq!(split_keywords(&join_keywords(&k)), k);
        assert_eq!(split_keywords("a, b; c"), ["a, b", "c"]);
        assert_eq!(split_keywords("a, b"), ["a", "b"]);
    }

    #[test]
    fn keywords_with_semicolons_and_braces_survive() {
        let cases: [&[&str]; 12] = [
            &["alpha; beta", "gamma"],
            &["alpha; beta", "gamma, delta"],
            &["só, uma"],
            &["{x}", "y"],
            &["a"],
            // A brace with no pair, and backslashes next to braces.
            &["alpha{; beta", "gamma"],
            &["a}, b", "c{"],
            &["C:\\{dir}\\", "x\\"],
            &["C:\\Users", "y"],
            &["\\\\server\\share", "y"],
            &["\\\\server\\share; x", "y"],
            &["a\\\\{b", "c\\\\"],
        ];
        for k in cases {
            let k: Vec<String> = k.iter().map(std::string::ToString::to_string).collect();
            let joined = join_keywords(&k);
            assert_eq!(split_keywords(&joined), k, "{joined}");
        }
        // Unpaired braces are plain text.
        assert_eq!(split_keywords("a{b, c"), ["a{b", "c"]);
        // Backslashes another program wrote outside braces are its own.
        assert_eq!(
            split_keywords("\\\\server\\share, C:\\, a\\{b"),
            ["\\\\server\\share", "C:\\", "a\\{b"]
        );
    }

    #[test]
    fn ris_is_found_after_a_long_header_and_bibtex_keeps_its_ty_lines() {
        let header = (1..=8)
            .map(|n| format!("Provider: Base {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let ris = format!("{header}\n\nTY  - JOUR\nTI  - Depois do cabeçalho\nER  - \n");
        assert_eq!(detect(&ris), Some(Format::Ris));
        assert_eq!(read(&ris).unwrap()[0].title, "Depois do cabeçalho");
        let bib = "@article{a,\n  title = {T},\n  abstract = {Linha\nTY  - parece RIS}\n}\n";
        assert_eq!(detect(bib), Some(Format::Bibtex));
        // A field line before TY is not a RIS file's start.
        assert_eq!(detect("AB  - resumo\nTY  - JOUR\nER  - \n"), None);
        // A header line that only looks like a loose tag is skipped, as
        // `from_ris` skips it.
        let loose = "UK - based database\nTY  - JOUR\nTI  - Test\nER  -\n";
        assert_eq!(detect(loose), Some(Format::Ris));
        assert_eq!(read(loose).unwrap()[0].title, "Test");
    }
}
