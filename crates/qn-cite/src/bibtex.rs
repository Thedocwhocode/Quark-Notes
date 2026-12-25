//! BibTeX and BibLaTeX: reading what Zotero, Mendeley, JabRef and Google
//! Scholar export, and writing files they read back.
//!
//! Reading handles braced and quoted values, `#` concatenation, `@string`
//! macros, the month macros, `@comment` and `@preamble`, and the LaTeX
//! accents and escapes people actually use. Writing escapes LaTeX's special
//! characters and leaves other Unicode as UTF-8, which Zotero, BibLaTeX
//! and current BibTeX read.

use std::collections::HashMap;
use std::fmt::Write as _;

use unicode_normalization::UnicodeNormalization;

use crate::{CiteError, Date, Kind, Name, Reference, Result, assign_keys, normalize_doi};

/// Parses a BibTeX file. Entries with no fields are skipped; a syntax
/// error stops with the line where it happened.
pub fn from_bibtex(text: &str) -> Result<Vec<Reference>> {
    let mut p = Parser::new(text);
    let mut refs = Vec::new();
    while p.next_entry() {
        refs.extend(p.entry()?);
    }
    Ok(refs)
}

/// An entry [`from_bibtex_sparing`] could not read.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct BrokenEntry {
    /// The line its "@" is on.
    pub line: usize,
    /// Its citation key, or nothing when the entry has none to read.
    pub key: String,
}

/// How many broken entries [`from_bibtex_sparing`] passes over. Each may
/// be read to the end of the file before it is known to be broken, and a
/// file with more than this is not one with a few slips in it.
const MAX_BROKEN: usize = 100;

/// Parses a BibTeX file, passing over the entries it cannot read: those
/// come back apart, and reading goes on at the next "@" that opens an
/// entry. An error when nothing could be read, or too much is broken.
pub fn from_bibtex_sparing(text: &str) -> Result<(Vec<Reference>, Vec<BrokenEntry>)> {
    let mut p = Parser::new(text);
    let (mut refs, mut broken) = (Vec::new(), Vec::new());
    let mut first = None;
    while p.next_entry() {
        let start = p.i;
        let Err(e) = p.entry().map(|r| refs.extend(r)) else {
            continue;
        };
        if broken.len() == MAX_BROKEN {
            return Err(e);
        }
        first.get_or_insert(e);
        p.i = start;
        broken.push(BrokenEntry {
            line: p.line(),
            key: p.key_ahead(),
        });
        p.i = start;
        p.skip_to_opening();
    }
    match first {
        Some(e) if refs.is_empty() => Err(e),
        _ => Ok((refs, broken)),
    }
}

struct Parser<'a> {
    s: &'a [u8],
    text: &'a str,
    i: usize,
    macros: HashMap<String, String>,
    /// Bytes copied in from macros so far, against `MAX_EXPANDED`.
    expanded: usize,
}

/// How long one value may grow from macros, and how much macro text one
/// file may copy in all. A few nested `@string`s can otherwise double a
/// value each time and fill the memory; real files stay far below both.
const MAX_VALUE: usize = 1 << 20;
const MAX_EXPANDED: usize = 64 << 20;

impl<'a> Parser<'a> {
    /// A parser at the start of `text`, knowing the month macros.
    fn new(text: &'a str) -> Self {
        Self {
            s: text.as_bytes(),
            text,
            i: 0,
            macros: month_macros(),
            expanded: 0,
        }
    }

    /// Moves the cursor past the next "@"; false when there is none.
    fn next_entry(&mut self) -> bool {
        match self.text[self.i..].find('@') {
            Some(at) => {
                self.i += at + 1;
                true
            }
            None => false,
        }
    }

    /// Moves the cursor to the next "@" that opens an entry ("@article{"),
    /// or to the end of the text. On the same line too, so an entry is
    /// never lost unsaid; and going from "@" to "@" reads no text twice.
    fn skip_to_opening(&mut self) {
        while self.next_entry() {
            let start = self.i - 1;
            let named = !self.ident().is_empty();
            self.ws();
            if named && matches!(self.peek(), Some(b'{' | b'(')) {
                self.i = start;
                return;
            }
            self.i = start + 1;
        }
        self.i = self.s.len();
    }

    /// The citation key of the entry whose "@" was just passed: what its
    /// first line has before the comma.
    fn key_ahead(&mut self) -> String {
        self.ident();
        self.ws();
        self.i = (self.i + 1).min(self.s.len());
        let line = self.text.get(self.i..).unwrap_or_default();
        let line = line.lines().next().unwrap_or_default();
        match line.split_once(',') {
            Some((key, _)) if !key.contains(['=', '{', '}']) => {
                key.trim().chars().take(80).collect()
            }
            _ => String::new(),
        }
    }

    /// Reads the entry whose "@" was just passed: a reference, when it is
    /// one with fields. A `@string` adds its macro.
    fn entry(&mut self) -> Result<Option<Reference>> {
        let kind = self.ident().to_ascii_lowercase();
        self.ws();
        let close = match self.peek() {
            Some(b'{') => b'}',
            Some(b'(') => b')',
            // "@" in free text between entries is a comment.
            _ => return Ok(None),
        };
        self.i += 1;
        match kind.as_str() {
            "comment" | "preamble" => self.skip_group(close)?,
            "string" => {
                self.ws();
                let name = self.ident().to_ascii_lowercase();
                self.ws();
                self.expect(b'=')?;
                let value = self.value()?;
                self.ws();
                self.expect(close)?;
                // Only now: a broken definition must not reach the entries
                // that are kept (`from_bibtex_sparing`).
                self.macros.insert(name, value);
            }
            _ => {
                self.ws();
                let key = self.until(&[b',', close]).trim().to_string();
                let mut fields: Vec<(String, String)> = Vec::new();
                loop {
                    self.ws();
                    match self.peek() {
                        Some(c) if c == close => {
                            self.i += 1;
                            break;
                        }
                        Some(b',') => {
                            self.i += 1;
                            continue;
                        }
                        None => return Err(self.err("entry not closed")),
                        _ => {}
                    }
                    let name = self.ident().to_ascii_lowercase();
                    if name.is_empty() {
                        return Err(self.err("expected a field name"));
                    }
                    self.ws();
                    self.expect(b'=')?;
                    let value = self.value()?;
                    fields.push((name, value));
                }
                if !fields.is_empty() {
                    return Ok(Some(entry_to_reference(&kind, key, &fields)));
                }
            }
        }
        Ok(None)
    }

    /// The byte at the cursor, or `None` at the end of the text.
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    /// The line the cursor is on, counting from 1, for error messages.
    fn line(&self) -> usize {
        self.s[..self.i.min(self.s.len())]
            .iter()
            .filter(|&&c| c == b'\n')
            .count()
            + 1
    }

    /// A BibTeX error at the cursor's line, with `why` as the reason.
    fn err(&self, why: &str) -> CiteError {
        CiteError::Bibtex {
            line: self.line(),
            why: why.into(),
        }
    }

    /// Moves the cursor past any white space.
    fn ws(&mut self) {
        while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }

    /// Skips white space and then the byte `c`; an error naming `c` when another byte is there.
    fn expect(&mut self, c: u8) -> Result<()> {
        self.ws();
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(self.err(&format!("expected '{}'", c as char)))
        }
    }

    /// Reads an entry type, key or field name: letters, digits and `_ - : . + /`.
    /// Empty when the cursor is on none of them.
    fn ident(&mut self) -> &str {
        let start = self.i;
        while self.peek().is_some_and(|c| {
            c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b':' | b'.' | b'+' | b'/')
        }) {
            self.i += 1;
        }
        &self.text[start..self.i]
    }

    /// Reads up to (not including) the first of `stops`, or to the end of the text.
    fn until(&mut self, stops: &[u8]) -> &str {
        let start = self.i;
        while self.peek().is_some_and(|c| !stops.contains(&c)) {
            self.i += 1;
        }
        &self.text[start..self.i]
    }

    /// Skips to the `close` that ends the current group, minding braces.
    fn skip_group(&mut self, close: u8) -> Result<()> {
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                b'{' => depth += 1,
                b'}' if depth > 0 => depth -= 1,
                c if c == close && depth == 0 => return Ok(()),
                _ => {}
            }
        }
        Err(self.err("group not closed"))
    }

    /// A braced group's raw content, with the braces inside kept. "\{" and
    /// "\}" are escaped braces, as Zotero writes them, and do not count, so
    /// one unpaired literal brace does not swallow the rest of the file.
    /// Only when the group never closes that way is it read again counting
    /// every brace, as BibTeX itself does ("{C:\temp\}").
    fn braced(&mut self) -> Result<String> {
        let start = self.i;
        for escapes in [true, false] {
            self.i = start;
            let mut depth = 1usize;
            while let Some(c) = self.peek() {
                self.i += 1;
                match c {
                    b'\\' if escapes && matches!(self.peek(), Some(b'{' | b'}')) => self.i += 1,
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            // Skipping "\}" can run past the field's own end,
                            // as in {C:\temp\}: a value is followed by a
                            // comma, "#" or the entry's end, else count again.
                            let next = self.text[self.i..].trim_start().bytes().next();
                            if escapes && !matches!(next, Some(b',' | b'}' | b')' | b'#')) {
                                break;
                            }
                            return Ok(self.text[start..self.i - 1].to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
        Err(self.err("braces not closed"))
    }

    /// Reads a `"..."` value after its opening quote, up to the quote outside braces;
    /// a backslash escapes the next byte. An error when the quote is never closed.
    fn quoted(&mut self) -> Result<String> {
        let start = self.i;
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                b'\\' => self.i += 1,
                b'{' => depth += 1,
                b'}' => depth = depth.saturating_sub(1),
                b'"' if depth == 0 => return Ok(self.text[start..self.i - 1].to_string()),
                _ => {}
            }
        }
        Err(self.err("quote not closed"))
    }

    /// A field value: pieces joined by `#`, each braced, quoted, a number
    /// or a macro name. Returns the raw (still LaTeX) text.
    fn value(&mut self) -> Result<String> {
        let mut out = String::new();
        loop {
            self.ws();
            match self.peek() {
                Some(b'{') => {
                    self.i += 1;
                    out += &self.braced()?;
                }
                Some(b'"') => {
                    self.i += 1;
                    out += &self.quoted()?;
                }
                Some(c) if c.is_ascii_alphanumeric() => {
                    let word = self.ident().to_string();
                    let name = word.to_ascii_lowercase();
                    match self.macros.get(&name).map(String::len) {
                        Some(len) => {
                            self.expanded += len;
                            if out.len() + len > MAX_VALUE || self.expanded > MAX_EXPANDED {
                                return Err(self.err("macros expand too far"));
                            }
                            out += &self.macros[&name];
                        }
                        None => out += &word,
                    }
                }
                _ => return Err(self.err("expected a value")),
            }
            self.ws();
            if self.peek() == Some(b'#') {
                self.i += 1;
            } else {
                return Ok(out);
            }
        }
    }
}

/// The month macros BibTeX defines (`jan` to `dec`), each as its number.
fn month_macros() -> HashMap<String, String> {
    crate::MONTHS
        .iter()
        .enumerate()
        .map(|(i, m)| (m.to_string(), (i + 1).to_string()))
        .collect()
}

/// The kind of reference a BibTeX entry type stands for; an unknown type is a document.
fn kind_of(entry: &str) -> Kind {
    match entry {
        "article" => Kind::Article,
        "book" | "mvbook" => Kind::Book,
        "inbook" | "incollection" | "inreference" => Kind::Chapter,
        "inproceedings" | "conference" => Kind::Conference,
        "phdthesis" | "mastersthesis" | "thesis" => Kind::Thesis,
        "techreport" | "report" => Kind::Report,
        "online" | "electronic" | "www" => Kind::Webpage,
        "unpublished" => Kind::Preprint,
        "dataset" => Kind::Dataset,
        _ => Kind::Other("document".into()),
    }
}

/// The BibTeX entry type a kind of reference is written as; a kind with no type of
/// its own is `misc`, and a thesis is `phdthesis` until `thesis_entry` settles it.
fn entry_of(kind: &Kind) -> &'static str {
    match kind.base() {
        Kind::Article => "article",
        Kind::Book => "book",
        Kind::Chapter => "incollection",
        Kind::Conference => "inproceedings",
        Kind::Thesis => "phdthesis",
        Kind::Report => "techreport",
        Kind::Webpage => "online",
        Kind::Preprint => "unpublished",
        Kind::Dataset => "dataset",
        Kind::Other(_) => "misc",
    }
}

/// Splits an author list on "and" between spaces, tabs or line breaks,
/// outside braces; braced names stay whole (a corporate author is written
/// "{World Health Organization}").
fn split_names(raw: &str) -> Vec<Name> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            // "\{" is a literal brace, as `Parser::braced` reads it.
            b'\\' if matches!(bytes.get(i + 1), Some(b'{' | b'}')) => {
                i += 2;
                continue;
            }
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            c if depth == 0 && c.is_ascii_whitespace() => {
                let word = i + bytes[i..]
                    .iter()
                    .take_while(|c| c.is_ascii_whitespace())
                    .count();
                let after = word + 3;
                if bytes.len() > after
                    && bytes[word..after].eq_ignore_ascii_case(b"and")
                    && bytes[after].is_ascii_whitespace()
                {
                    out.push(&raw[start..i]);
                    start = after;
                    i = after;
                    continue;
                }
                i = word;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&raw[start..]);
    out.into_iter()
        .map(str::trim)
        .filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("others"))
        .map(|n| {
            let whole = n.starts_with('{') && n.ends_with('}') && outer_group(n);
            if whole {
                Name::literal(&decode(&n[1..n.len() - 1]))
            } else {
                Name::parse(&decode(n))
            }
        })
        .collect()
}

/// True when the first brace of `s` closes at its very end. Escaped
/// braces ("\{") do not count.
fn outer_group(s: &str) -> bool {
    let mut depth = 0usize;
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if std::mem::take(&mut escaped) {
            continue;
        }
        match c {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' if depth == 0 => return false,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return i == s.len() - 1;
                }
            }
            _ => {}
        }
    }
    false
}

/// One BibTeX entry as a Reference: fields decoded from LaTeX, the first of the
/// alternative names that is there (`journal` or `journaltitle`, ...), and a date
/// built from `date`, `year`, `month` and `day`.
fn entry_to_reference(entry: &str, key: String, fields: &[(String, String)]) -> Reference {
    let get = |names: &[&str]| -> String {
        names
            .iter()
            .find_map(|n| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()))
            .unwrap_or_default()
    };
    let text = |names: &[&str]| decode(&get(names));
    let kind = kind_of(entry);
    let mut issued = Date::parse(&text(&["date"])).or_else(|| Date::parse(&text(&["year"])));
    if let Some(d) = issued.as_mut() {
        if d.month.is_none() {
            d.month = crate::month_of(text(&["month"]).trim());
        }
        // "day" fills a day the date left out, once a month is known.
        if d.month.is_some() && d.day.is_none() {
            d.day = text(&["day"])
                .trim()
                .parse()
                .ok()
                .filter(|d| (1..=31).contains(d));
        }
    }
    let mut publisher = text(&["publisher"]);
    if publisher.is_empty() {
        publisher = text(&["school", "institution", "organization"]);
    }
    let doi_raw = unescape_url(&get(&["doi"]));
    Reference {
        id: key,
        kind,
        title: text(&["title"]),
        authors: split_names(&get(&["author"])),
        editors: split_names(&get(&["editor"])),
        container: text(&["journal", "journaltitle", "booktitle"]),
        issued,
        volume: text(&["volume"]),
        issue: text(&["number", "issue"]),
        pages: decode_pages(&get(&["pages"])),
        doi: normalize_doi(&doi_raw).unwrap_or(doi_raw),
        url: unescape_url(&get(&["url"])),
        isbn: text(&["isbn"]),
        issn: text(&["issn"]),
        publisher,
        place: text(&["address", "location"]),
        abstract_: paragraphs(&get(&["abstract"])),
        keywords: keywords(&get(&["keywords"])),
        language: text(&["langid", "language"]),
        extra: {
            let mut extra = extra_of(entry, fields);
            // "in press", "forthcoming": kept as written, since it is no date.
            let year = text(&["date", "year"]);
            if issued.is_none() && !year.is_empty() {
                extra.insert("issued".into(), serde_json::json!({ "literal": year }));
            }
            extra
        },
    }
}

/// Keywords, one per line when the list has no other separator (as some
/// exporters write them), otherwise split on ";" or "," outside braces, so
/// "{alpha; beta}, gamma" is two keywords.
fn keywords(raw: &str) -> Vec<String> {
    if !raw.contains([',', ';']) && raw.trim().contains('\n') {
        raw.lines().map(decode).filter(|k| !k.is_empty()).collect()
    } else {
        crate::split_grouped(raw)
            .into_iter()
            .map(decode)
            .filter(|k| !k.is_empty())
            .collect()
    }
}

/// BibTeX fields that have a CSL variable but no field of their own in a
/// Reference: read into `extra` under the CSL name and written back.
const EXTRA: &[(&str, &str)] = &[
    ("note", "note"),
    ("edition", "edition"),
    ("series", "collection-title"),
    ("chapter", "chapter-number"),
    ("howpublished", "medium"),
    ("pmid", "PMID"),
    ("pmcid", "PMCID"),
    ("eprint", "eprint"),
    ("eprinttype", "eprinttype"),
    ("archiveprefix", "archiveprefix"),
    ("primaryclass", "primaryclass"),
];

/// The fields kept in `extra` under their CSL name: those in `EXTRA`, `urldate` as
/// `accessed`, and `type` as the genre (a master's thesis with no type gets one).
fn extra_of(
    entry: &str,
    fields: &[(String, String)],
) -> serde_json::Map<String, serde_json::Value> {
    use serde_json::{Value, json};
    let mut extra = serde_json::Map::new();
    for (bib, csl) in EXTRA {
        if let Some((_, v)) = fields.iter().find(|(k, _)| k == bib) {
            let v = decode(v);
            if !v.is_empty() {
                extra.insert((*csl).into(), Value::String(v));
            }
        }
    }
    if let Some((_, v)) = fields.iter().find(|(k, _)| k == "urldate")
        && let Some(d) = Date::parse(&decode(v))
    {
        extra.insert("accessed".into(), crate::csl::date_value(d));
    }
    let typ = fields
        .iter()
        .find(|(k, _)| k == "type")
        .map(|(_, v)| decode(v))
        .filter(|v| !v.is_empty());
    match (entry, typ) {
        (_, Some(t)) => {
            // "@mastersthesis" with type "Dissertação": the genre alone
            // would be written back as a PhD thesis, so the entry type is
            // kept too, in CSL's "custom" object.
            let thesis = matches!(entry, "mastersthesis" | "phdthesis");
            if thesis && is_masters(&t) != (entry == "mastersthesis") {
                extra.insert("custom".into(), json!({ ENTRY_TYPE: entry }));
            }
            extra.insert("genre".into(), Value::String(t));
        }
        ("mastersthesis", None) => {
            extra.insert("genre".into(), Value::String(MASTERS.into()));
        }
        _ => {}
    }
    extra
}

/// The key in CSL's "custom" object that keeps a thesis's BibTeX entry
/// type when its genre would say otherwise.
const ENTRY_TYPE: &str = "bibtex-entry";

/// "mastersthesis" or "phdthesis" for a thesis, from the kept entry type
/// or else from the genre.
fn thesis_entry(r: &Reference) -> &'static str {
    let kept = r
        .extra
        .get("custom")
        .and_then(|c| c.get(ENTRY_TYPE))
        .and_then(|v| v.as_str());
    match kept {
        Some("mastersthesis") => "mastersthesis",
        Some("phdthesis") => "phdthesis",
        _ if is_masters(r.extra.get("genre").and_then(|v| v.as_str()).unwrap_or("")) => {
            "mastersthesis"
        }
        _ => "phdthesis",
    }
}

/// The genre a @mastersthesis entry gets, so it is written back as one.
const MASTERS: &str = "Master's thesis";

/// Whether a thesis genre names a master's degree (in English, Portuguese or Spanish).
fn is_masters(genre: &str) -> bool {
    let g = genre.to_lowercase();
    g.contains("master") || g.contains("mestrado") || g.contains("maestr")
}

/// The URL or DOI as written, with the LaTeX escapes some exporters add
/// ("{\_}", "\%", "\textless{}") undone and braces dropped. A tilde stays a
/// tilde: in a URL it is a character, not a space.
fn unescape_url(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '{' | '}' => {}
            c if c.is_whitespace() => {}
            '\\' => {
                let name: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
                if name.is_empty() {
                    if let Some(n) = rest.chars().next() {
                        out.push(n);
                        rest = &rest[n.len_utf8()..];
                    }
                } else {
                    rest = &rest[name.len()..];
                    rest = rest.strip_prefix("{}").unwrap_or(rest);
                    match name.as_str() {
                        "textunderscore" => out.push('_'),
                        "textasciitilde" => out.push('~'),
                        _ => out.push_str(symbol(&name).unwrap_or("")),
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out.trim().to_string()
}

/// An abstract keeps its paragraph breaks (a blank line); inside a
/// paragraph, line breaks are spaces.
fn paragraphs(raw: &str) -> String {
    let mut out = Vec::new();
    let mut current = String::new();
    for line in raw.lines() {
        if line.trim().is_empty() {
            if !current.trim().is_empty() {
                out.push(decode(&current));
            }
            current.clear();
        } else {
            current.push_str(line);
            current.push('\n');
        }
    }
    if !current.trim().is_empty() {
        out.push(decode(&current));
    }
    out.join("\n\n")
}

/// A page range decoded from LaTeX, with every kind of dash as a plain "-" and no
/// spaces around it.
fn decode_pages(raw: &str) -> String {
    let s = decode_with(raw, false, 0);
    let s = s.replace("--", "-").replace(['–', '—'], "-");
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" - ", "-")
}

/// LaTeX to plain Unicode text: accents, escapes, dashes and ties; braces
/// and unknown commands are dropped, their arguments kept.
pub(crate) fn decode(raw: &str) -> String {
    decode_with(raw, true, 0)
}

/// How deep accents may nest ("\'{\'{e}}") before the rest is taken as
/// plain text. Real files nest one or two levels; the limit keeps a
/// hostile file from overflowing the stack.
const MAX_DEPTH: usize = 16;

/// [`decode`]'s work: `dashes` turns `--` and `---` into en and em dashes. Past
/// `MAX_DEPTH` nested accents the rest only loses its braces and backslashes.
fn decode_with(raw: &str, dashes: bool, depth: usize) -> String {
    if depth > MAX_DEPTH {
        return raw
            .chars()
            .filter(|c| !matches!(c, '{' | '}' | '\\'))
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
    }
    let mut out = String::new();
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' => {
                i += 1;
                let Some(&next) = chars.get(i) else { break };
                // "\c" is a cedilla, "\cite" is a command.
                let lone = !next.is_ascii_alphabetic()
                    || !chars.get(i + 1).is_some_and(char::is_ascii_alphabetic);
                if let Some(mark) = accent(next).filter(|_| lone) {
                    i += 1;
                    let (base, used) = accent_arg(&chars[i..], next.is_ascii_alphabetic(), depth);
                    i += used;
                    // The mark goes right after the first letter of its argument.
                    let composed = match base.chars().next() {
                        Some(first) => format!("{first}{mark}{}", &base[first.len_utf8()..]),
                        None => base,
                    };
                    out.extend(composed.nfc());
                } else if next.is_ascii_alphabetic() {
                    let start = i;
                    while chars.get(i).is_some_and(char::is_ascii_alphabetic) {
                        i += 1;
                    }
                    let name: String = chars[start..i].iter().collect();
                    let ended_by_space = chars.get(i) == Some(&' ');
                    // \emph{x}, \textit{x}, \url{x} are not symbols: the
                    // command goes and its argument stays.
                    if let Some(s) = symbol(&name) {
                        out.push_str(s);
                        if ended_by_space {
                            i += 1;
                        } else if chars.get(i) == Some(&'{') && chars.get(i + 1) == Some(&'}') {
                            i += 2;
                        }
                    }
                } else {
                    // \& \% \$ \# \_ \{ \} \\ and "\ " (a space).
                    out.push(next);
                    i += 1;
                }
            }
            '{' | '}' => i += 1,
            '~' => {
                out.push(' ');
                i += 1;
            }
            '-' if dashes && chars.get(i + 1) == Some(&'-') => {
                if chars.get(i + 2) == Some(&'-') {
                    out.push('—');
                    i += 3;
                } else {
                    out.push('–');
                    i += 2;
                }
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The combining mark a LaTeX accent command (`\'`, `\"`, `\c`, ...) puts on a letter.
fn accent(c: char) -> Option<char> {
    Some(match c {
        '\'' => '\u{301}',
        '`' => '\u{300}',
        '^' => '\u{302}',
        '"' => '\u{308}',
        '~' => '\u{303}',
        '=' => '\u{304}',
        '.' => '\u{307}',
        'c' => '\u{327}',
        'r' => '\u{30A}',
        'v' => '\u{30C}',
        'u' => '\u{306}',
        'H' => '\u{30B}',
        'k' => '\u{328}',
        _ => return None,
    })
}

/// The letter an accent sits on: "{e}", "e", "{\i}", or after a letter
/// command, " c" (as in "\c c"). Returns the decoded text and how many
/// characters were read. A letter command followed by more letters is not
/// an accent ("\cite", "\url"), so nothing is read.
fn accent_arg(rest: &[char], letter_command: bool, depth: usize) -> (String, usize) {
    match rest.first() {
        Some('{') => {
            let mut level = 0;
            for (j, c) in rest.iter().enumerate() {
                match c {
                    '{' => level += 1,
                    '}' => {
                        level -= 1;
                        if level == 0 {
                            let inner: String = rest[1..j].iter().collect();
                            return (decode_with(&inner, false, depth + 1), j + 1);
                        }
                    }
                    _ => {}
                }
            }
            (String::new(), rest.len())
        }
        Some(' ') if letter_command => {
            let skip = rest.iter().take_while(|c| **c == ' ').count();
            match rest.get(skip) {
                Some(c) if c.is_alphabetic() => (c.to_string(), skip + 1),
                _ => (String::new(), skip),
            }
        }
        Some('\\') => {
            // \'\i
            let name: String = rest[1..]
                .iter()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect();
            let s = symbol(&name).unwrap_or("").to_string();
            (s, 1 + name.chars().count())
        }
        Some(c) if !letter_command && c.is_alphabetic() => (c.to_string(), 1),
        _ => (String::new(), 0),
    }
}

/// The text a LaTeX symbol command stands for (`\ss` is ß, `\o` is ø, ...); `None`
/// for any other command.
fn symbol(name: &str) -> Option<&'static str> {
    Some(match name {
        "ss" => "ß",
        "o" => "ø",
        "O" => "Ø",
        "ae" => "æ",
        "AE" => "Æ",
        "oe" => "œ",
        "OE" => "Œ",
        "aa" => "å",
        "AA" => "Å",
        "l" => "ł",
        "L" => "Ł",
        "i" => "i",
        "j" => "j",
        "textbackslash" => "\\",
        "textasciitilde" => "~",
        "textasciicircum" => "^",
        "textendash" => "–",
        "textemdash" => "—",
        "textregistered" => "®",
        "texttrademark" => "™",
        "textcopyright" | "copyright" => "©",
        "textdegree" => "°",
        "textmu" => "µ",
        "textpm" | "pm" => "±",
        "textless" => "<",
        "textbraceleft" => "{",
        "textbraceright" => "}",
        "textgreater" => ">",
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "kappa" => "κ",
        "mu" => "μ",
        "chi" => "χ",
        _ => return None,
    })
}

/// Escapes LaTeX's special characters so the text reads back as written.
/// A literal "--" is written "-{}-", or it would read back as a dash.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev = '\0';
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '{' => out.push_str("\\textbraceleft{}"),
            '}' => out.push_str("\\textbraceright{}"),
            '&' | '%' | '$' | '#' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '\n' | '\r' | '\t' => out.push(' '),
            '-' if prev == '-' => out.push_str("{}-"),
            _ => out.push(c),
        }
        prev = c;
    }
    out
}

/// A title, escaped, with every word that has a capital after its first
/// letter ("DNA", "mRNA", "COVID-19") in braces, so bibliography styles
/// that lowercase titles leave it as written.
fn encode_title(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            if w.chars().skip(1).any(char::is_uppercase) {
                format!("{{{}}}", encode(w))
            } else {
                encode(w)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// An abstract, escaped, with its paragraphs split by a blank line.
fn encode_paragraphs(s: &str) -> String {
    s.split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(encode)
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Fields read verbatim by BibLaTeX: only braces would break the file, so
/// braces are percent-encoded, as a URL allows.
fn verbatim(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\n' | '\r'))
        .map(|c| match c {
            '{' => "%7B".to_string(),
            '}' => "%7D".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// Writes the references as BibTeX. Each gets a unique citation key (made
/// from author, year and title when it has none; a CSL "citation-key"
/// comes first). The year and month go in BibTeX's fields, and a full
/// date also in BibLaTeX's `date`.
pub fn to_bibtex(refs: &[Reference]) -> String {
    let mut refs = refs.to_vec();
    for r in &mut refs {
        // A key with characters BibTeX cannot read is made anew below.
        r.id = r.usable_key().unwrap_or_default().to_owned();
    }
    assign_keys(&mut refs);
    let mut out = String::new();
    for r in &refs {
        let entry = match entry_of(&r.kind) {
            "phdthesis" => thesis_entry(r),
            e => e,
        };
        let _ = writeln!(out, "@{entry}{{{},", r.id);
        let head = out.len();
        let mut field = |name: &str, value: String| {
            if !value.is_empty() {
                let _ = writeln!(out, "  {name} = {{{value}}},");
            }
        };
        let names = |list: &[Name]| -> String {
            list.iter()
                .map(|n| {
                    if n.literal.is_empty() {
                        encode(&n.sortable())
                    } else {
                        format!("{{{}}}", encode(&n.literal))
                    }
                })
                .collect::<Vec<_>>()
                .join(" and ")
        };
        field("title", encode_title(&r.title));
        field("author", names(&r.authors));
        field("editor", names(&r.editors));
        let kind = r.kind.base();
        let container = match kind {
            Kind::Chapter | Kind::Conference => "booktitle",
            _ => "journal",
        };
        field(container, encode(&r.container));
        match r.issued {
            Some(d) => {
                field("year", d.year.to_string());
                // BibLaTeX's date keeps the day; BibTeX reads year and month.
                if d.valid_day().is_some() {
                    field("date", d.iso());
                }
            }
            None => {
                let literal = r.issued_literal().unwrap_or("");
                field("year", encode(literal));
            }
        }
        field("volume", encode(&r.volume));
        field("number", encode(&r.issue));
        field(
            "pages",
            encode(&r.pages.replace(['–', '—'], "-")).replace('-', "--"),
        );
        let publisher = match kind {
            Kind::Thesis => "school",
            Kind::Report => "institution",
            _ => "publisher",
        };
        field(publisher, encode(&r.publisher));
        field("address", encode(&r.place));
        field("doi", verbatim(&r.doi));
        field("url", verbatim(&r.url));
        field("isbn", encode(&r.isbn));
        field("issn", encode(&r.issn));
        field("abstract", encode_paragraphs(&r.abstract_));
        field(
            "keywords",
            crate::join_grouped(&r.keywords, |k, _| encode(k)),
        );
        field("langid", encode(&r.language));
        let text = |k: &str| r.extra.get(k).and_then(|v| v.as_str()).unwrap_or("");
        for (bib, csl) in EXTRA {
            field(bib, encode(text(csl)));
        }
        let genre = text("genre");
        if !(kind == Kind::Thesis && genre == MASTERS) {
            field("type", encode(genre));
        }
        if let Some(d) = r.extra.get("accessed").and_then(accessed) {
            field("urldate", d.iso());
        }
        if let Some(m) = r.issued.and_then(Date::month_macro) {
            let _ = writeln!(out, "  month = {m},");
        }
        // An entry with no field at all is skipped by readers, this one
        // included: an empty title keeps the reference in the file.
        if out.len() == head {
            out += "  title = {},\n";
        }
        out += "}\n\n";
    }
    out
}

/// A CSL date ({"date-parts": [[2022, 1, 5]]}) as a Date; without usable
/// date parts, its "raw" or "literal" form when that reads as a date.
fn accessed(v: &serde_json::Value) -> Option<Date> {
    let parts = || {
        let parts = v.get("date-parts")?.get(0)?.as_array()?;
        let num = |i: usize| {
            parts
                .get(i)
                .and_then(|p| p.as_i64().or_else(|| p.as_str()?.trim().parse().ok()))
        };
        Some(Date {
            year: i32::try_from(num(0)?).ok()?,
            month: num(1).and_then(|m| u8::try_from(m).ok()),
            day: num(2).and_then(|d| u8::try_from(d).ok()),
        })
    };
    parts().or_else(|| {
        ["raw", "literal"]
            .iter()
            .find_map(|k| v.get(*k)?.as_str().and_then(Date::parse))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latex_accents_and_escapes() {
        assert_eq!(decode(r"Gon{\c{c}}alves"), "Gonçalves");
        assert_eq!(decode(r"Gon\c calves"), "Gonçalves");
        assert_eq!(decode(r"Jo{\~a}o S\~ao Paulo"), "João São Paulo");
        assert_eq!(decode(r#"Schr\"{o}dinger M\"uller"#), "Schrödinger Müller");
        assert_eq!(decode(r"Mar{\'\i}a \'{E}cole"), "María École");
        assert_eq!(decode(r"Stra{\ss}e \o{} \aa"), "Straße ø å");
        assert_eq!(decode(r"R\&D 50\% \$5 a\_b"), "R&D 50% $5 a_b");
        assert_eq!(decode(r"pages 1--2 and---so~on"), "pages 1–2 and—so on");
        assert_eq!(decode(r"The {DNA} of \emph{E. coli}"), "The DNA of E. coli");
        assert_eq!(decode(r"\textbackslash{} \textasciitilde{}"), "\\ ~");
        assert_eq!(decode(r"\cite{x}"), "x");
    }

    const SAMPLE: &str = r#"
% Um comentário de arquivo
@string{rs = "Revista de Sa{\'u}de"}
@comment{ isto { não } é uma entrada }
@preamble{ "\newcommand{\noop}[1]{}" }

@article{silva_exercicio_2021,
  title = {Exerc{\'\i}cio e sono: um {ECR}},
  author = {Silva, Ana Maria and van der Berg, Jan and {Grupo de Estudos do Sono}},
  journal = rs,
  year = 2021,
  month = mar,
  volume = {12},
  number = "3",
  pages = {101--110},
  doi = {https://doi.org/10.5555/RS.2021.12},
  keywords = {sono, exerc\'icio},
}

@InCollection( lima2019,
  author = "Lima, Pedro",
  title = "Cap{\'\i}tulo " # "um",
  booktitle = {Manual},
  date = {2019-06-02},
  publisher = {Editora},
  address = {S{\~a}o Paulo}
)

Texto solto entre entradas, com um @ no meio.
@misc{vazia,}
"#;

    #[test]
    fn reads_what_reference_managers_write() {
        let refs = from_bibtex(SAMPLE).unwrap();
        assert_eq!(refs.len(), 2, "the empty entry is skipped");
        let a = &refs[0];
        assert_eq!(a.id, "silva_exercicio_2021");
        assert_eq!(a.kind, Kind::Article);
        assert_eq!(a.title, "Exercício e sono: um ECR");
        assert_eq!(
            a.authors,
            [
                Name::new("Ana Maria", "Silva"),
                Name {
                    particle: "van der".into(),
                    ..Name::new("Jan", "Berg")
                },
                Name::literal("Grupo de Estudos do Sono")
            ]
        );
        assert_eq!(a.container, "Revista de Saúde");
        assert_eq!(
            a.issued,
            Some(Date {
                year: 2021,
                month: Some(3),
                day: None
            })
        );
        assert_eq!((a.volume.as_str(), a.issue.as_str()), ("12", "3"));
        assert_eq!(a.pages, "101-110");
        assert_eq!(a.doi, "10.5555/rs.2021.12");
        assert_eq!(a.keywords, ["sono", "exercício"]);
        let b = &refs[1];
        assert_eq!(b.kind, Kind::Chapter);
        assert_eq!(b.title, "Capítulo um");
        assert_eq!(
            b.issued,
            Some(Date {
                year: 2019,
                month: Some(6),
                day: Some(2)
            })
        );
        assert_eq!(b.place, "São Paulo");
    }

    #[test]
    fn errors_name_the_line() {
        let err = from_bibtex("@article{x,\n  title = {aberto,\n}\n").unwrap_err();
        assert!(matches!(err, CiteError::Bibtex { .. }), "{err:?}");
        let err = from_bibtex("@article{x,\n\n  = {sem nome}}").unwrap_err();
        assert_eq!(
            err,
            CiteError::Bibtex {
                line: 3,
                why: "expected a field name".into()
            }
        );
    }

    #[test]
    fn a_broken_entry_does_not_take_the_others_with_it() {
        let text = "@article{boa1, title = {Um}, year = 2020}\n\
            @article{ruim, title = {aberto,\n  year = {2021}\n}\n\
            \n@article{boa2,\n  title = {Dois}, note = {fala com ana@exemplo.org}}\n\
            @article{semcampo,\n  = {sem nome}}\n\
            @article{boa3, title = {Três}}\n\
            @book{fim, title = {nunca fecha";
        let (refs, broken) = from_bibtex_sparing(text).unwrap();
        let titles: Vec<&str> = refs.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, ["Um", "Dois", "Três"]);
        let broken: Vec<(usize, &str)> = broken.iter().map(|b| (b.line, b.key.as_str())).collect();
        assert_eq!(broken, [(2, "ruim"), (8, "semcampo"), (11, "fim")]);
        // Nothing to keep: the file is refused, as `from_bibtex` does.
        assert!(from_bibtex_sparing("@article{x,\n  title = {aberto,\n}\n").is_err());
        // A whole file reads the same both ways.
        assert_eq!(
            from_bibtex_sparing(SAMPLE).unwrap(),
            (from_bibtex(SAMPLE).unwrap(), vec![])
        );
    }

    #[test]
    fn a_broken_macro_does_not_change_the_entries_that_are_kept() {
        let text = "@string{j = \"Heart\"}\n@string{j = \"Errada\" sobra}\n\
                    @article{a, title = {Um}, journal = j}";
        let (refs, broken) = from_bibtex_sparing(text).unwrap();
        assert_eq!(refs[0].container, "Heart");
        assert_eq!(broken.len(), 1);
    }

    #[test]
    fn an_entry_after_a_broken_one_on_the_same_line_is_read() {
        let text = "@misc{ruim, = 1} @misc{boa, title = {Boa}}\n@misc{ruim2, = ana@exemplo.org}";
        let (refs, broken) = from_bibtex_sparing(text).unwrap();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].title, "Boa");
        let keys: Vec<&str> = broken.iter().map(|b| b.key.as_str()).collect();
        assert_eq!(keys, ["ruim", "ruim2"]);
    }

    /// Recovering reads what follows a broken entry once, not once per
    /// line: a file of blank lines would otherwise hold the vault.
    #[test]
    fn blank_lines_after_a_broken_entry_do_not_slow_the_reading() {
        let text = format!(
            "@misc{{boa, title = {{Boa}}}}\n@misc{{ruim, = 1}}{}",
            "\n".repeat(1_000_000)
        );
        let start = std::time::Instant::now();
        assert_eq!(from_bibtex_sparing(&text).unwrap().1.len(), 1);
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn a_file_with_too_much_broken_is_refused() {
        let text = |n: usize| {
            format!(
                "@misc{{boa, title = {{Boa}}}}\n{}",
                "@misc{x, = 1}\n".repeat(n)
            )
        };
        assert_eq!(
            from_bibtex_sparing(&text(MAX_BROKEN)).unwrap().1.len(),
            MAX_BROKEN
        );
        assert!(from_bibtex_sparing(&text(MAX_BROKEN + 1)).is_err());
    }

    #[test]
    fn writing_then_reading_gives_the_same_references() {
        let refs = from_bibtex(SAMPLE).unwrap();
        // The day goes out as a BibLaTeX "date" field and comes back.
        let again = from_bibtex(&to_bibtex(&refs)).unwrap();
        assert_eq!(again, refs);
    }

    #[test]
    fn special_characters_survive_a_round_trip() {
        let r = Reference {
            id: "chave com espaço".into(),
            title: "50% de R&D em C# com {chaves} e a_b ~ ^ \\".into(),
            url: "https://ex.org/a?b=1&c=%20".into(),
            authors: vec![Name::new("José", "O'Neil")],
            issued: Some(Date::year(2020)),
            ..Default::default()
        };
        let text = to_bibtex(std::slice::from_ref(&r));
        assert!(text.starts_with("@article{oneil2020rd,"), "{text}");
        let back = &from_bibtex(&text).unwrap()[0];
        assert_eq!(back.title, r.title);
        assert_eq!(back.url, r.url, "the URL is written verbatim");
        assert_eq!(back.authors, r.authors);
    }

    #[test]
    fn kinds_map_both_ways() {
        for kind in [
            Kind::Article,
            Kind::Book,
            Kind::Chapter,
            Kind::Conference,
            Kind::Thesis,
            Kind::Report,
            Kind::Webpage,
            Kind::Preprint,
            Kind::Dataset,
        ] {
            assert_eq!(kind_of(entry_of(&kind)), kind);
        }
        assert_eq!(kind_of("mastersthesis"), Kind::Thesis);
        assert_eq!(kind_of("patent"), Kind::Other("document".into()));
    }

    #[test]
    fn deeply_nested_accents_neither_overflow_nor_hang() {
        let n = 50_000;
        let text = format!("{}e{}", r"\'{".repeat(n), "}".repeat(n));
        let start = std::time::Instant::now();
        let out = decode(&text);
        assert!(
            out.ends_with('e'),
            "{}",
            &out[out.len().saturating_sub(20)..]
        );
        assert!(start.elapsed().as_secs() < 5, "took {:?}", start.elapsed());
        assert_eq!(decode(r"\'{\'{e}}"), "é\u{301}".nfc().collect::<String>());
    }

    #[test]
    fn a_month_out_of_range_is_not_written() {
        let r = Reference {
            title: "X".into(),
            issued: Some(Date {
                year: 2021,
                month: Some(13),
                day: None,
            }),
            ..Default::default()
        };
        let text = to_bibtex(&[r]);
        assert!(!text.contains("month"), "{text}");
        let zero = Reference {
            issued: Some(Date {
                year: 2021,
                month: Some(0),
                day: None,
            }),
            ..Default::default()
        };
        assert!(!to_bibtex(&[zero]).contains("month"));
    }

    #[test]
    fn authors_split_on_and_across_line_breaks_and_tabs() {
        let text = "@article{x, author = {Silva, Ana\n  and Costa, Rui\tAND\r\nLima, Pedro and Andrade, Sara}, title={T}}";
        let names: Vec<_> = from_bibtex(text).unwrap()[0]
            .authors
            .iter()
            .map(|n| n.family.clone())
            .collect();
        assert_eq!(names, ["Silva", "Costa", "Lima", "Andrade"]);
    }

    #[test]
    fn braces_are_counted_the_way_bibtex_counts_them() {
        let refs = from_bibtex(
            "@article{a, abstract = {the set \\{0, 1 was used.}, title={First}}\n@article{b, title={Second}}",
        )
        .unwrap();
        assert_eq!(
            refs.len(),
            2,
            "an unpaired escaped brace does not break the file"
        );
        assert_eq!(refs[0].abstract_, "the set {0, 1 was used.");
        assert_eq!(refs[1].title, "Second");
        let refs = from_bibtex(r"@misc{x, title = {Pasta C:\temp\}}").unwrap();
        // Read counting every brace; "\temp" is an unknown command.
        assert_eq!(refs[0].title, "Pasta C:");
        let r = Reference {
            title: "um { solto e } outro }".into(),
            ..Default::default()
        };
        let text = to_bibtex(std::slice::from_ref(&r));
        assert_eq!(from_bibtex(&text).unwrap()[0].title, r.title, "{text}");
    }

    #[test]
    fn fields_without_a_place_of_their_own_survive_a_round_trip() {
        let text = r"@mastersthesis{m,
  title = {Uma {dissertação}},
  author = {Lima, Pedro},
  school = {USP},
  year = {2020},
  note = {Versão corrigida},
  edition = {2},
  series = {Teses},
  urldate = {2022-01-05},
  pmid = {123},
}";
        let refs = from_bibtex(text).unwrap();
        assert_eq!(refs[0].extra["note"], "Versão corrigida");
        assert_eq!(refs[0].extra["collection-title"], "Teses");
        let out = to_bibtex(&refs);
        assert!(out.starts_with("@mastersthesis{m,"), "{out}");
        for line in [
            "note = {Versão corrigida}",
            "edition = {2}",
            "series = {Teses}",
            "urldate = {2022-01-05}",
            "pmid = {123}",
        ] {
            assert!(out.contains(line), "{line} in {out}");
        }
        assert!(!out.contains("type ="), "{out}");
        assert_eq!(from_bibtex(&out).unwrap(), refs);
    }

    #[test]
    fn capitals_inside_words_and_literal_dashes_are_protected() {
        let r = Reference {
            title: "mRNA vaccines and COVID-19 -- a review".into(),
            ..Default::default()
        };
        let text = to_bibtex(std::slice::from_ref(&r));
        assert!(
            text.contains("title = {{mRNA} vaccines and {COVID-19} -{}- a review}"),
            "{text}"
        );
        assert_eq!(from_bibtex(&text).unwrap()[0].title, r.title);
    }

    #[test]
    fn urls_and_dois_lose_their_latex_escapes() {
        let refs = from_bibtex(
            r"@misc{x, title={T}, url = {https://ex.org/a{\_}b?c=1\&d=\textless{}e~f}, doi = {10.1000/a\_b}}",
        )
        .unwrap();
        assert_eq!(refs[0].url, "https://ex.org/a_b?c=1&d=<e~f");
        assert_eq!(refs[0].doi, "10.1000/a_b");
        let r = Reference {
            url: "https://ex.org/{x}".into(),
            ..Default::default()
        };
        let text = to_bibtex(&[r]);
        assert!(text.contains("url = {https://ex.org/%7Bx%7D}"), "{text}");
    }

    #[test]
    fn an_abstract_keeps_its_paragraphs() {
        let r = Reference {
            title: "T".into(),
            abstract_: "Primeiro parágrafo.\n\nSegundo, com 50%.".into(),
            ..Default::default()
        };
        let back = from_bibtex(&to_bibtex(std::slice::from_ref(&r))).unwrap();
        assert_eq!(back[0].abstract_, r.abstract_);
    }

    #[test]
    fn a_csl_subtype_is_written_as_its_base_entry() {
        let r = Reference {
            kind: Kind::from_csl("article-magazine"),
            title: "T".into(),
            container: "Revista".into(),
            ..Default::default()
        };
        let text = to_bibtex(&[r]);
        assert!(text.starts_with("@article{"), "{text}");
        assert!(text.contains("journal = {Revista}"), "{text}");
    }

    #[test]
    fn a_year_that_is_no_date_and_the_day_of_a_date_survive() {
        let refs = from_bibtex(
            "@article{p, title={T}, year={in press}}\n@article{d, title={U}, date={2021-03-09}}",
        )
        .unwrap();
        assert_eq!(refs[0].issued, None);
        let out = to_bibtex(&refs);
        assert!(out.contains("year = {in press}"), "{out}");
        assert_eq!(from_bibtex(&out).unwrap(), refs);
        let with_day =
            from_bibtex("@article{d, title={U}, year=2021, month=mar, day={9}}").unwrap();
        assert_eq!(with_day[0].issued.and_then(|d| d.day), Some(9));
    }

    #[test]
    fn a_wrapped_url_and_keywords_one_per_line() {
        let refs = from_bibtex(
            "@misc{x, title={T}, doi = {10.1000/abc\n    def}, keywords = {sono\n  vigília}}",
        )
        .unwrap();
        assert_eq!(refs[0].doi, "10.1000/abcdef");
        assert_eq!(refs[0].keywords, ["sono", "vigília"]);
    }

    #[test]
    fn macros_cannot_blow_up() {
        let mut text = String::from("@string{m0 = \"xxxxxxxxxxxxxxxx\"}\n");
        for i in 1..40 {
            let _ = writeln!(text, "@string{{m{i} = m{p} # m{p}}}", p = i - 1);
        }
        text += "@article{a, title = m39}\n";
        let err = from_bibtex(&text).unwrap_err();
        assert!(matches!(err, CiteError::Bibtex { .. }), "{err:?}");
        // Ordinary macros still expand.
        let refs = from_bibtex(
            "@string{j = \"Rev\"}\n@article{a, journal = j # \" X\", month = mar, year = 2020}",
        )
        .unwrap();
        assert_eq!(refs[0].container, "Rev X");
        assert_eq!(refs[0].issued.and_then(|d| d.month), Some(3));
    }

    #[test]
    fn escaped_braces_do_not_join_authors() {
        let refs = from_bibtex(r"@article{a, author = {Silva, Ana \{ and Costa, Rui}}").unwrap();
        assert_eq!(refs[0].authors.len(), 2);
        assert_eq!(refs[0].authors[1], Name::new("Rui", "Costa"));
        let refs = from_bibtex(r"@article{a, author = {{Grupo A and B} and Costa, Rui}}").unwrap();
        assert_eq!(refs[0].authors[0], Name::literal("Grupo A and B"));
    }

    #[test]
    fn day_fills_a_date_that_has_a_month() {
        let refs = from_bibtex("@article{a, date = {2021-03}, day = {9}}").unwrap();
        assert_eq!(refs[0].issued, Date::parse("2021-03-09"));
        let refs = from_bibtex("@article{a, date = {2021-03-05}, day = {9}}").unwrap();
        assert_eq!(refs[0].issued, Date::parse("2021-03-05"));
    }

    #[test]
    fn a_masters_thesis_with_a_type_stays_one() {
        let text =
            "@mastersthesis{a, title = {T}, type = {Dissertação}, school = {USP}, year = 2020}";
        let refs = from_bibtex(text).unwrap();
        assert_eq!(refs[0].extra["genre"], "Dissertação");
        let out = to_bibtex(&refs);
        assert!(out.starts_with("@mastersthesis{"), "{out}");
        assert!(out.contains("type = {Dissertação}"), "{out}");
        assert_eq!(from_bibtex(&out).unwrap(), refs);
        // Through CSL-JSON too.
        let csl = crate::to_csl_json(&refs);
        assert!(to_bibtex(&crate::from_csl_json(&csl).unwrap()).starts_with("@mastersthesis{"));
        // Without a type, nothing extra is kept.
        let refs = from_bibtex("@phdthesis{b, title = {T}, type = {Tese}}").unwrap();
        assert!(!refs[0].extra.contains_key("custom"));
    }

    #[test]
    fn the_csl_citation_key_is_the_bibtex_key() {
        let refs = crate::from_csl_json(
            r#"[{"id": "item-42", "citation-key": "silva2021", "title": "T"},
                {"id": "x", "citation-key": "tem espaço", "title": "U"}]"#,
        )
        .unwrap();
        let out = to_bibtex(&refs);
        assert!(out.contains("{silva2021,"), "{out}");
        assert!(out.contains("{x,"), "{out}");
        assert!(crate::to_csl_json(&refs).contains("\"item-42\""));
    }

    #[test]
    fn an_entry_with_nothing_but_a_key_is_read_back() {
        let r = Reference {
            id: "item-42".into(),
            ..Default::default()
        };
        let back = from_bibtex(&to_bibtex(&[r])).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].id, "item-42");
    }

    #[test]
    fn an_access_date_written_as_raw_is_kept() {
        let refs = crate::from_csl_json(
            r#"[{"id": "a", "title": "T", "accessed": {"raw": "2022-01-05"}}]"#,
        )
        .unwrap();
        assert!(to_bibtex(&refs).contains("urldate = {2022-01-05}"));
        let refs = crate::from_csl_json(
            r#"[{"id": "a", "title": "T", "accessed": {"date-parts": [[2022, 2]], "raw": "2021"}}]"#,
        )
        .unwrap();
        assert!(to_bibtex(&refs).contains("urldate = {2022-02}"));
    }

    #[test]
    fn keywords_with_both_separators_survive_bibtex() {
        let r = Reference {
            id: "a".into(),
            title: "T".into(),
            keywords: vec!["alpha; beta".into(), "gamma".into(), "x_{y}".into()],
            ..Default::default()
        };
        let back = from_bibtex(&to_bibtex(std::slice::from_ref(&r))).unwrap();
        assert_eq!(back[0].keywords, r.keywords);
    }
}
