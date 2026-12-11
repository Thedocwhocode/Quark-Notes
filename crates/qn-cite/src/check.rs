//! The reference checker (phase 15, deliverable 2): what a manuscript
//! cites and whether each reference has what the ABNT asks for.
//!
//! A note cites with Quarkdown's own function, `.cite {key}` or
//! `.cite {key1, key2}`. This module only reads text and records; the
//! workspace matches the keys against the library and the window shows
//! the result. Nothing here touches the network: a DOI is only checked for
//! its shape, never looked up.
//!
//! The fields asked of each kind of work follow the essential elements of
//! NBR 6023:2018, read by us and written in our own words (the norm is
//! sold by the ABNT and is not copied here). Authorship is not asked for:
//! a work without a known author enters by its title, as the norm allows.

use std::collections::HashMap;

use crate::{Kind, Reference, normalize_doi};

/// One `.cite` in the text: the key and the line it is on, counted from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CiteUse {
    pub key: String,
    pub line: usize,
}

/// A field the ABNT asks for that a reference lacks, as a code the window
/// turns into words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// The title of the work.
    Title,
    /// The journal, book, proceedings or repository the work is in.
    Container,
    /// The date of publication (the year, at least).
    Issued,
    /// The volume or the issue of the journal.
    VolumeOrIssue,
    /// The first and last page.
    Pages,
    /// Where it was published.
    Place,
    /// Who published it (for a thesis, the institution).
    Publisher,
    /// For a thesis: the kind of work (thesis, dissertation).
    Genre,
    /// For an online work: the address or the DOI.
    Address,
    /// For a work read online: the day it was accessed.
    Accessed,
}

impl Field {
    /// The code the window reads ("title", "volume_or_issue", ...).
    pub fn code(self) -> &'static str {
        match self {
            Field::Title => "title",
            Field::Container => "container",
            Field::Issued => "issued",
            Field::VolumeOrIssue => "volume_or_issue",
            Field::Pages => "pages",
            Field::Place => "place",
            Field::Publisher => "publisher",
            Field::Genre => "genre",
            Field::Address => "address",
            Field::Accessed => "accessed",
        }
    }
}

/// How many lines a `.cite {` may run over, counting its own, before its
/// `}`. A brace still open after that is taken for a typo, not a long list
/// of keys.
const MAX_CITE_LINES: usize = 10;

/// Every `.cite {...}` key in `text`, in order, with the line its `.cite`
/// is on. The text is read block by block, the way the engine does:
/// fenced code (``` or ~~~, indented at most three spaces, also after a
/// list marker or inside a `>` quote, where it ends with the quote),
/// indented code (four spaces after a blank line, outside a list) and
/// inline code (also across the lines of a paragraph) are left out. So is
/// an escaped `\.cite` or a `.cite` glued to a word ("x.cite"), which
/// Quarkdown does not read as a call either. Blank keys between commas
/// are skipped. A brace may close on a later line of the same paragraph;
/// a blank line, a new block (a list item, a heading, a quote, a fence) or
/// [`MAX_CITE_LINES`] lines drop it.
pub fn cite_uses(text: &str) -> Vec<CiteUse> {
    let mut out = Vec::new();
    // The fenced code block we are in.
    let mut fence: Option<Fence> = None;
    // Inside an indented code block, and whether the line before was blank
    // (indented code only starts after one, or at the top of the text).
    let mut indented = false;
    let mut after_blank = true;
    // Inside a list, where an indented line is the item's text, not code.
    let mut in_list = false;
    // The paragraph being gathered, read for calls when it ends.
    let mut para = Paragraph::default();
    for (i, raw) in text.lines().enumerate() {
        let line = strip_quote(raw);
        let quoted = line.len() < raw.len();
        let trimmed = line.trim_start();
        let ind = indent(line);
        if let Some(f) = &fence {
            // A fence opened in a quote ends with the quote, closed or not.
            if !(f.quoted && !quoted) {
                if ind <= f.base + 3 && f.closed_by(trimmed) {
                    fence = None;
                }
                continue;
            }
            fence = None;
        }
        if trimmed.is_empty() {
            para.flush(&mut out);
            after_blank = true;
            continue;
        }
        let marker = if ind <= 3 { list_marker(trimmed) } else { None };
        // A fence opens on the line itself, or right after a list marker.
        let opens = (ind <= 3 || in_list)
            .then(|| fence_open(trimmed).map(|f| (f, ind)))
            .flatten()
            .or_else(|| marker.and_then(|w| fence_open(&trimmed[w..]).map(|f| (f, ind + w))));
        if let Some(((ch, len), base)) = opens {
            para.flush(&mut out);
            fence = Some(Fence {
                ch,
                len,
                base,
                quoted,
            });
            in_list |= marker.is_some();
            indented = false;
            after_blank = false;
            continue;
        }
        if marker.is_some() {
            in_list = true;
        } else if ind < 2 && after_blank {
            in_list = false;
        }
        // Indented code cannot break into a paragraph.
        indented = ind >= 4 && !in_list && para.is_empty() && (indented || after_blank);
        after_blank = false;
        if indented {
            continue;
        }
        let heading = ind <= 3 && atx_heading(trimmed);
        if marker.is_some() || heading || (quoted && !para.quoted) {
            para.flush(&mut out);
        }
        para.push(line, i + 1, quoted);
        if heading {
            para.flush(&mut out);
        }
    }
    para.flush(&mut out);
    out
}

/// An open fenced code block: its character, its length (only a fence as
/// long, of the same character, closes it), the column its content starts
/// at, and whether it was opened inside a `>` quote.
struct Fence {
    ch: char,
    len: usize,
    base: usize,
    quoted: bool,
}

impl Fence {
    /// Whether the (unindented) line closes this block.
    fn closed_by(&self, trimmed: &str) -> bool {
        fence_of(trimmed)
            .is_some_and(|(c, n)| c == self.ch && n >= self.len && trimmed[n..].trim().is_empty())
    }
}

/// The lines of one paragraph joined by newlines, with where each line
/// starts in the joined text and its number in the note.
#[derive(Default)]
struct Paragraph {
    text: String,
    starts: Vec<(usize, usize)>,
    /// Whether it began inside a `>` quote.
    quoted: bool,
}

impl Paragraph {
    /// Whether no line has been gathered yet.
    fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    /// Adds one line (its quote markers already gone) and its number.
    fn push(&mut self, line: &str, number: usize, quoted: bool) {
        if self.is_empty() {
            self.quoted = quoted;
        } else {
            self.text.push('\n');
        }
        self.starts.push((self.text.len(), number));
        self.text.push_str(line);
    }

    /// Reads the calls of the paragraph into `out` and starts a new one.
    fn flush(&mut self, out: &mut Vec<CiteUse>) {
        for (key, at) in cites_in_block(&self.text) {
            let k = self.starts.partition_point(|(start, _)| *start <= at) - 1;
            out.push(CiteUse {
                key,
                line: self.starts[k].1,
            });
        }
        self.text.clear();
        self.starts.clear();
    }
}

/// The keys between commas in `body`, trimmed, blanks left out.
fn split_keys(body: &str) -> impl Iterator<Item = String> + '_ {
    body.split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_owned)
}

/// The line without its `>` quote markers (each indented at most three
/// spaces, with the one space after it), so a quoted block reads as text.
fn strip_quote(mut line: &str) -> &str {
    loop {
        let t = line.trim_start_matches(' ');
        match t.strip_prefix('>') {
            Some(r) if line.len() - t.len() <= 3 => line = r.strip_prefix(' ').unwrap_or(r),
            _ => return line,
        }
    }
}

/// How far the line is indented, in columns: a tab moves to the next
/// multiple of four, as in CommonMark.
fn indent(line: &str) -> usize {
    let mut col = 0;
    for c in line.chars() {
        match c {
            ' ' => col += 1,
            '\t' => col += 4 - col % 4,
            _ => break,
        }
    }
    col
}

/// If the (unindented) line starts a list item ("- ", "* ", "+ ", or a
/// number with "." or ")"), how many bytes the marker and the spaces after
/// it take; a marker must be followed by a space or end the line.
fn list_marker(t: &str) -> Option<usize> {
    let width = |m: usize| {
        let rest = &t[m..];
        let gap = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        (rest.is_empty() || gap > 0).then_some(m + gap)
    };
    if t.starts_with(['-', '*', '+']) {
        return width(1);
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let numbered = (1..=9).contains(&digits) && t[digits..].starts_with(['.', ')']);
    numbered.then(|| width(digits + 1)).flatten()
}

/// Whether the (unindented) line is an ATX heading: one to six `#` and a
/// space, or nothing after them.
fn atx_heading(t: &str) -> bool {
    let n = t.bytes().take_while(|b| *b == b'#').count();
    (1..=6).contains(&n) && (t.len() == n || t[n..].starts_with([' ', '\t']))
}

/// The run of three or more ` or ~ a line starts with, if any.
fn fence_of(trimmed: &str) -> Option<(char, usize)> {
    let c = trimmed.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = trimmed.chars().take_while(|x| *x == c).count();
    (n >= 3).then_some((c, n))
}

/// The fence a line opens with: a backtick fence whose info string holds
/// a backtick is no fence, as in the engine and in CommonMark.
fn fence_open(trimmed: &str) -> Option<(char, usize)> {
    let (c, n) = fence_of(trimmed)?;
    (c == '~' || !trimmed[n..].contains('`')).then_some((c, n))
}

/// Each `.cite {...}` key of one paragraph outside inline code, with the
/// byte where its `.cite` starts. A run of backticks opens a code span
/// only when a later run exactly as long closes it; one escaped by a
/// backslash loses its first backtick, and a lone run is plain text.
fn cites_in_block(text: &str) -> Vec<(String, usize)> {
    let bytes = text.as_bytes();
    // Every run of backticks, and for each length the last run that long,
    // so whether a closer follows is one look-up, not a scan.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut last: HashMap<usize, usize> = HashMap::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let n = bytes[i..].iter().take_while(|b| **b == b'`').count();
            last.insert(n, runs.len());
            runs.push((i, n));
            i += n;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    let mut plain = 0;
    let mut r = 0;
    while r < runs.len() {
        let (start, n) = runs[r];
        cites_in_plain(text, plain, start, &mut out);
        let slashes = bytes[..start]
            .iter()
            .rev()
            .take_while(|b| **b == b'\\')
            .count();
        let open = n - slashes % 2;
        plain = start + n;
        r += 1;
        if open > 0 && last.get(&open).is_some_and(|&j| j >= r) {
            // Skip to the closer: the first later run exactly as long.
            while runs[r].1 != open {
                r += 1;
            }
            plain = runs[r].0 + open;
            r += 1;
        }
    }
    cites_in_plain(text, plain, text.len(), &mut out);
    out
}

/// The `.cite {...}` keys in `text[from..to]`, a stretch with no code.
fn cites_in_plain(text: &str, from: usize, to: usize, out: &mut Vec<(String, usize)>) {
    const CALL: &str = ".cite";
    let mut i = from;
    while let Some(found) = text[i..to].find(CALL) {
        let at = i + found;
        i = at + CALL.len();
        let before = text[..at].chars().next_back();
        let glued = before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '\\');
        let after = &text[i..to];
        // ".cite" is the whole name: ".citea" is another function.
        let whole = !after.chars().next().is_some_and(char::is_alphanumeric);
        if glued || !whole {
            continue;
        }
        let Some(body) = after.trim_start_matches([' ', '\t']).strip_prefix('{') else {
            continue;
        };
        let Some(end) = body.find('}') else {
            continue;
        };
        let keys = &body[..end];
        if keys.matches('\n').count() < MAX_CITE_LINES {
            out.extend(split_keys(keys).map(|k| (k, at)));
            i = to - body.len() + end + 1;
        }
    }
}

/// The fields the ABNT asks of `r` that it lacks, in a fixed order.
pub fn missing_fields(r: &Reference) -> Vec<Field> {
    let blank = |s: &str| s.trim().is_empty();
    let extra = |key: &str| {
        r.extra.get(key).is_some_and(|v| match v {
            serde_json::Value::Null => false,
            serde_json::Value::String(s) => !s.trim().is_empty(),
            serde_json::Value::Object(o) => !o.is_empty(),
            serde_json::Value::Array(a) => !a.is_empty(),
            _ => true,
        })
    };
    let mut out = Vec::new();
    let mut need = |missing: bool, f: Field| {
        if missing {
            out.push(f);
        }
    };
    let dated = r.issued.is_some() || r.issued_literal().is_some();
    let online = !blank(&r.url) || !blank(&r.doi);
    need(blank(&r.title), Field::Title);
    match r.kind.base() {
        Kind::Article => {
            need(blank(&r.container), Field::Container);
            need(!dated, Field::Issued);
            need(blank(&r.volume) && blank(&r.issue), Field::VolumeOrIssue);
            need(blank(&r.pages), Field::Pages);
        }
        Kind::Book | Kind::Report => {
            need(blank(&r.place), Field::Place);
            need(blank(&r.publisher), Field::Publisher);
            need(!dated, Field::Issued);
        }
        Kind::Chapter => {
            need(blank(&r.container), Field::Container);
            need(blank(&r.place), Field::Place);
            need(blank(&r.publisher), Field::Publisher);
            need(!dated, Field::Issued);
            need(blank(&r.pages), Field::Pages);
        }
        Kind::Conference => {
            need(
                blank(&r.container) && !extra("event-title") && !extra("event"),
                Field::Container,
            );
            need(!dated, Field::Issued);
            need(blank(&r.pages), Field::Pages);
        }
        Kind::Thesis => {
            need(!extra("genre"), Field::Genre);
            need(blank(&r.publisher), Field::Publisher);
            need(blank(&r.place), Field::Place);
            need(!dated, Field::Issued);
        }
        Kind::Webpage => {
            need(!online, Field::Address);
        }
        Kind::Preprint | Kind::Dataset => {
            need(!dated, Field::Issued);
            need(!online, Field::Address);
        }
        Kind::Other(_) => {
            need(!dated, Field::Issued);
        }
    }
    // A work read at an address carries the day it was read: a date that
    // can be read, or one written out by hand, not an empty object.
    let accessed = r.extra.get("accessed").is_some_and(|v| {
        let written = |s: &str| !s.trim().is_empty();
        crate::csl::csl_date(v).is_some()
            || v.as_str().is_some_and(written)
            || ["literal", "raw"]
                .iter()
                .any(|k| v.get(*k).and_then(|x| x.as_str()).is_some_and(written))
    });
    need(!blank(&r.url) && !accessed, Field::Accessed);
    out
}

/// Whether `r` has something in its DOI field that is no DOI ("10.1000"
/// with no suffix, "doi.org/abc"). An empty field is no problem.
pub fn bad_doi(r: &Reference) -> bool {
    !r.doi.trim().is_empty() && normalize_doi(&r.doi).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Date, Name};
    use serde_json::json;

    fn keys(text: &str) -> Vec<(String, usize)> {
        cite_uses(text)
            .into_iter()
            .map(|c| (c.key, c.line))
            .collect()
    }

    #[test]
    fn reads_one_and_many_keys_with_their_lines() {
        let text = "Intro .cite {silva2021} here.\n\nBoth .cite {a, b ,c} and .cite{d}.";
        assert_eq!(
            keys(text),
            vec![
                ("silva2021".into(), 1),
                ("a".into(), 3),
                ("b".into(), 3),
                ("c".into(), 3),
                ("d".into(), 3)
            ]
        );
    }

    #[test]
    fn skips_code_escapes_glued_calls_and_other_functions() {
        let text = "```\n.cite {in_fence}\n```\n`.cite {inline}` \\.cite {escaped} x.cite {glued} .citeall {other}\n~~~~\n.cite {tilde}\n~~~\nstill fenced .cite {short_close}\n~~~~\n.cite {after}";
        assert_eq!(keys(text), vec![("after".into(), 10)]);
    }

    #[test]
    fn a_fence_of_another_kind_does_not_close_the_block() {
        let text = "```\n~~~\n.cite {inside}\n```\n.cite {out}";
        assert_eq!(keys(text), vec![("out".into(), 5)]);
    }

    #[test]
    fn fences_follow_commonmark_indent_quotes_and_indented_code() {
        // Four spaces make no fence: that line is indented code, and the
        // paragraph after it is read.
        assert_eq!(keys("    ```\n.cite {a}"), vec![("a".into(), 2)]);
        // A fence inside a quote hides what it holds.
        let quoted = "> ```\n> .cite {q}\n> ```\n> .cite {seen}";
        assert_eq!(keys(quoted), vec![("seen".into(), 4)]);
        // A quote that ends ends the fence opened in it, closed or not.
        assert_eq!(
            keys("> ```\n> .cite {q}\n\n.cite {out}"),
            vec![("out".into(), 4)]
        );
        // Indented code after a blank line is code, also past a blank line.
        let code = "Texto\n\n    .cite {c1}\n\n    .cite {c2}\nvolta .cite {x}";
        assert_eq!(keys(code), vec![("x".into(), 6)]);
        // An indented line that goes on a paragraph, or an item's text in a
        // list, is plain text.
        assert_eq!(keys("Texto\n    .cite {p}"), vec![("p".into(), 2)]);
        assert_eq!(keys("- item\n\n    .cite {li}"), vec![("li".into(), 3)]);
        assert_eq!(keys("1. item\n\n\t.cite {tab}"), vec![("tab".into(), 3)]);
    }

    #[test]
    fn a_brace_may_close_on_a_later_line_of_the_paragraph() {
        let text = "Veja .cite {a,\n  b} e .cite {c}";
        assert_eq!(
            keys(text),
            vec![("a".into(), 1), ("b".into(), 1), ("c".into(), 2)]
        );
        // A blank line, a fence or too many lines drop the open brace.
        assert!(keys(".cite {a,\n\nb}").is_empty());
        assert!(keys(".cite {a,\n```\nb}\n```").is_empty());
        let long = format!(".cite {{a\n{}}}", "x\n".repeat(MAX_CITE_LINES + 1));
        assert!(keys(&long).is_empty());
        let fits = format!(".cite {{a,\n{}b}}", "x,\n".repeat(MAX_CITE_LINES - 2));
        assert_eq!(keys(&fits).last(), Some(&("b".into(), 1)));
        // Closing on line ten counts; on line eleven it is a typo.
        let late = format!(".cite {{a,\n{}b}}", "x,\n".repeat(MAX_CITE_LINES - 1));
        assert!(keys(&late).is_empty());
    }

    #[test]
    fn a_new_block_drops_an_open_brace() {
        // A list item, a heading or a quote that starts ends the paragraph.
        assert!(keys(".cite {a,\n- b}").is_empty());
        assert!(keys("# .cite {a,\nb}").is_empty());
        assert!(keys(".cite {a,\n> b}").is_empty());
        // A quoted paragraph may go on unquoted (a lazy line).
        assert_eq!(keys("> .cite {a,\nb}").len(), 2);
    }

    #[test]
    fn fences_in_list_items_hide_their_calls() {
        let text = "- ```\n  .cite {in}\n  ```\n.cite {out}";
        assert_eq!(keys(text), vec![("out".into(), 4)]);
        let numbered = "1. ~~~\n   .cite {x}\n   ~~~\n- .cite {y}";
        assert_eq!(keys(numbered), vec![("y".into(), 4)]);
        // In a list, a fence indented to the item's text opens too.
        let nested = "- item\n\n    ```\n    .cite {f}\n    ```\n.cite {z}";
        assert_eq!(keys(nested), vec![("z".into(), 6)]);
    }

    #[test]
    fn inline_code_follows_escapes_and_spans_lines() {
        // A code span may run over two lines of a paragraph.
        assert_eq!(
            keys("a `code\n.cite {hid}` b .cite {s}"),
            vec![("s".into(), 2)]
        );
        // An escaped backtick is a plain one, so it opens nothing.
        assert_eq!(keys("\\` .cite {e} ` .cite {f}`"), vec![("e".into(), 1)]);
        // Many lone backticks are read in one pass.
        assert!(keys(&"`a ".repeat(50_000)).is_empty());
    }

    #[test]
    fn a_backtick_in_the_info_string_makes_no_fence() {
        assert_eq!(keys("``` a`b\n.cite {x}"), vec![("x".into(), 2)]);
        // A tilde fence may hold one.
        assert!(keys("~~~ a`b\n.cite {t}\n~~~").is_empty());
    }

    #[test]
    fn blank_keys_and_unclosed_braces_give_nothing() {
        assert_eq!(keys(".cite {a,, } .cite {open"), vec![("a".into(), 1)]);
        assert!(keys(".cite {} and .cite").is_empty());
    }

    #[test]
    fn keys_after_accents_and_double_backtick_code_are_read() {
        let text = "Ação .cite {joão} ``a ` b`` .cite {k}";
        assert_eq!(keys(text), vec![("joão".into(), 1), ("k".into(), 1)]);
        // A lone backtick opens no code span, so the call after it counts.
        assert_eq!(keys("5` de altura .cite {m}"), vec![("m".into(), 1)]);
    }

    fn article() -> Reference {
        Reference {
            id: "silva2021".into(),
            kind: Kind::Article,
            title: "Um estudo".into(),
            authors: vec![Name::new("Ana", "Silva")],
            container: "Revista X".into(),
            issued: Some(Date::year(2021)),
            volume: "12".into(),
            pages: "1-10".into(),
            ..Reference::default()
        }
    }

    #[test]
    fn a_full_article_lacks_nothing_and_an_empty_one_lacks_its_parts() {
        assert!(missing_fields(&article()).is_empty());
        let empty = Reference::default();
        assert_eq!(
            missing_fields(&empty),
            vec![
                Field::Title,
                Field::Container,
                Field::Issued,
                Field::VolumeOrIssue,
                Field::Pages
            ]
        );
        // The issue alone is enough numbering.
        let mut r = article();
        r.volume.clear();
        r.issue = "3".into();
        assert!(missing_fields(&r).is_empty());
    }

    #[test]
    fn books_chapters_and_theses_need_place_and_publisher() {
        let mut book = article();
        book.kind = Kind::Book;
        assert_eq!(missing_fields(&book), vec![Field::Place, Field::Publisher]);
        book.place = "São Paulo".into();
        book.publisher = "Atlas".into();
        assert!(missing_fields(&book).is_empty());

        let mut chapter = book.clone();
        chapter.kind = Kind::Chapter;
        chapter.pages.clear();
        assert_eq!(missing_fields(&chapter), vec![Field::Pages]);

        let mut thesis = book;
        thesis.kind = Kind::Thesis;
        assert_eq!(missing_fields(&thesis), vec![Field::Genre]);
        thesis
            .extra
            .insert("genre".into(), json!("Tese (Doutorado)"));
        assert!(missing_fields(&thesis).is_empty());
    }

    #[test]
    fn online_works_need_the_address_and_the_access_day() {
        let mut page = Reference {
            kind: Kind::Webpage,
            title: "Página".into(),
            ..Reference::default()
        };
        assert_eq!(missing_fields(&page), vec![Field::Address]);
        page.url = "https://example.org".into();
        assert_eq!(missing_fields(&page), vec![Field::Accessed]);
        // An empty or unreadable access day is no day.
        for none in [
            json!({}),
            json!({"date-parts": [[]]}),
            json!({"raw": " "}),
            json!(""),
        ] {
            page.extra.insert("accessed".into(), none);
            assert_eq!(missing_fields(&page), vec![Field::Accessed]);
        }
        page.extra
            .insert("accessed".into(), json!({"literal": "1 dez. 2026"}));
        assert!(missing_fields(&page).is_empty());
        page.extra
            .insert("accessed".into(), json!({"date-parts": [[2026, 12, 1]]}));
        assert!(missing_fields(&page).is_empty());
        // An article read at an address needs the day too; one with a DOI only does not.
        let mut a = article();
        a.doi = "10.1000/xyz".into();
        assert!(missing_fields(&a).is_empty());
        a.url = "https://example.org/a".into();
        assert_eq!(missing_fields(&a), vec![Field::Accessed]);
    }

    #[test]
    fn a_literal_date_counts_and_a_conference_takes_the_event_name() {
        let mut r = article();
        r.issued = None;
        r.extra
            .insert("issued".into(), json!({"literal": "no prelo"}));
        assert!(missing_fields(&r).is_empty());
        // A blank one is no date.
        r.extra.insert("issued".into(), json!({"literal": "  "}));
        assert_eq!(missing_fields(&r), vec![Field::Issued]);

        let mut c = article();
        c.kind = Kind::Conference;
        c.container.clear();
        assert_eq!(missing_fields(&c), vec![Field::Container]);
        c.extra.insert("event-title".into(), json!("Congresso"));
        assert!(missing_fields(&c).is_empty());
    }

    #[test]
    fn a_magazine_article_is_checked_as_an_article() {
        let mut r = article();
        r.kind = Kind::Other("article-magazine".into());
        r.pages.clear();
        assert_eq!(missing_fields(&r), vec![Field::Pages]);
    }

    #[test]
    fn only_a_doi_field_holding_no_doi_is_bad() {
        let mut r = article();
        assert!(!bad_doi(&r));
        r.doi = "10.1000/abc".into();
        assert!(!bad_doi(&r));
        r.doi = "https://doi.org/10.1000/abc".into();
        assert!(!bad_doi(&r));
        r.doi = "10.1000".into();
        assert!(bad_doi(&r));
        r.doi = "abc".into();
        assert!(bad_doi(&r));
    }

    #[test]
    fn every_field_has_its_own_code() {
        let all = [
            Field::Title,
            Field::Container,
            Field::Issued,
            Field::VolumeOrIssue,
            Field::Pages,
            Field::Place,
            Field::Publisher,
            Field::Genre,
            Field::Address,
            Field::Accessed,
        ];
        let codes: std::collections::HashSet<_> = all.iter().map(|f| f.code()).collect();
        assert_eq!(codes.len(), all.len());
    }
}
