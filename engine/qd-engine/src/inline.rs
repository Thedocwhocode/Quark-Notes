//! Inline parser: emphasis, code, math, links, images, autolinks and inline
//! function calls. `base` is the byte offset of `src` in the document, so spans
//! of inline calls point back to the original source.

use crate::ast::Inline;
use crate::call::{is_name_start, parse_call};

const MAX_INLINE_NESTING: usize = 48;

thread_local! {
    static NESTING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn parse_inlines(src: &str, base: usize) -> Vec<Inline> {
    let depth = NESTING.with(|n| n.get());
    if depth >= MAX_INLINE_NESTING {
        return vec![Inline::Text(src.to_string())];
    }
    NESTING.with(|n| n.set(depth + 1));
    let out = parse_inlines_inner(src, base);
    NESTING.with(|n| n.set(depth));
    out
}

fn parse_inlines_inner(src: &str, base: usize) -> Vec<Inline> {
    let mut p = InlineParser {
        s: src,
        base,
        out: Vec::new(),
        text: String::new(),
    };
    p.run();
    p.out
}

struct InlineParser<'a> {
    s: &'a str,
    base: usize,
    out: Vec<Inline>,
    text: String,
}

fn prev_char(s: &str, i: usize) -> Option<char> {
    s[..i].chars().next_back()
}

fn next_char(s: &str, i: usize) -> Option<char> {
    s[i..].chars().next()
}

/// True when a call or a math opener may start at `i`.
fn at_boundary(s: &str, i: usize) -> bool {
    match prev_char(s, i) {
        None => true,
        Some(c) => c.is_whitespace() || matches!(c, '(' | '[' | '"' | '\'' | '{' | '“'),
    }
}

/// Finds a run of exactly `n` backticks after `from`; returns its start.
fn find_backtick_run(bytes: &[u8], from: usize, n: usize) -> Option<usize> {
    let mut j = from;
    while j < bytes.len() {
        if bytes[j] == b'`' {
            let start = j;
            while j < bytes.len() && bytes[j] == b'`' {
                j += 1;
            }
            if j - start == n {
                return Some(start);
            }
        } else {
            j += 1;
        }
    }
    None
}

fn run_len(bytes: &[u8], i: usize, c: u8) -> usize {
    let mut j = i;
    while j < bytes.len() && bytes[j] == c {
        j += 1;
    }
    j - i
}

impl<'a> InlineParser<'a> {
    fn flush(&mut self) {
        if !self.text.is_empty() {
            let t = std::mem::take(&mut self.text);
            if let Some(Inline::Text(prev)) = self.out.last_mut() {
                prev.push_str(&t);
            } else {
                self.out.push(Inline::Text(t));
            }
        }
    }

    fn push(&mut self, node: Inline) {
        self.flush();
        self.out.push(node);
    }

    fn skip_spaces(&self, mut i: usize) -> usize {
        let b = self.s.as_bytes();
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        i
    }

    fn run(&mut self) {
        let s = self.s;
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let c = bytes[i];
            let next = match c {
                b'\\' => self.escape(i),
                b'\n' => Some(self.newline(i)),
                b'`' => self.code_span(i),
                b'$' => self.math(i),
                b'!' if bytes.get(i + 1) == Some(&b'[') => self.image(i),
                b'[' => self.link(i),
                b'<' => self.autolink(i),
                b'*' | b'_' | b'~' => self.emphasis(i),
                b'.' => self.call(i),
                _ => None,
            };
            match next {
                Some(n) => i = n,
                None => {
                    let ch = next_char(s, i).unwrap();
                    self.text.push(ch);
                    i += ch.len_utf8();
                }
            }
        }
        // Trailing spaces at the end of a paragraph are not significant.
        let trimmed = self.text.trim_end_matches([' ', '\t']).len();
        self.text.truncate(trimmed);
        self.flush();
    }

    fn escape(&mut self, i: usize) -> Option<usize> {
        let b = self.s.as_bytes();
        let n = *b.get(i + 1)?;
        if n == b'\n' {
            self.push(Inline::LineBreak);
            return Some(self.skip_spaces(i + 2));
        }
        if n.is_ascii_punctuation() {
            self.text.push(n as char);
            return Some(i + 2);
        }
        None
    }

    fn newline(&mut self, i: usize) -> usize {
        let trailing = self.text.len() - self.text.trim_end_matches(' ').len();
        let keep = self.text.trim_end_matches([' ', '\t']).len();
        self.text.truncate(keep);
        self.push(if trailing >= 2 {
            Inline::LineBreak
        } else {
            Inline::SoftBreak
        });
        self.skip_spaces(i + 1)
    }

    fn code_span(&mut self, i: usize) -> Option<usize> {
        let b = self.s.as_bytes();
        let n = run_len(b, i, b'`');
        match find_backtick_run(b, i + n, n) {
            Some(close) => {
                let mut content = self.s[i + n..close].replace('\n', " ");
                if content.len() >= 2
                    && content.starts_with(' ')
                    && content.ends_with(' ')
                    && !content.trim().is_empty()
                {
                    content = content[1..content.len() - 1].to_string();
                }
                self.push(Inline::Code(content));
                Some(close + n)
            }
            None => {
                self.text.push_str(&self.s[i..i + n]);
                Some(i + n)
            }
        }
    }

    /// Quarkdown inline math: `$ x $` with whitespace inside both delimiters.
    fn math(&mut self, i: usize) -> Option<usize> {
        let s = self.s;
        let b = s.as_bytes();
        if !at_boundary(s, i) || !matches!(b.get(i + 1), Some(b' ') | Some(b'\t')) {
            return None;
        }
        let mut j = i + 2;
        while j < b.len() {
            if b[j] == b'$' && matches!(b[j - 1], b' ' | b'\t') {
                let after_ok = match next_char(s, j + 1) {
                    None => true,
                    Some(c) => c.is_whitespace() || c.is_ascii_punctuation(),
                };
                if after_ok {
                    let tex = s[i + 1..j].trim().to_string();
                    if tex.is_empty() {
                        return None;
                    }
                    self.push(Inline::Math(tex));
                    return Some(j + 1);
                }
            }
            if b[j] == b'\n' && b.get(j + 1) == Some(&b'\n') {
                break;
            }
            j += 1;
        }
        None
    }

    /// Finds the `]` matching the `[` at `open`, skipping escapes and code spans.
    fn matching_bracket(&self, open: usize) -> Option<usize> {
        let b = self.s.as_bytes();
        let mut depth = 0usize;
        let mut j = open;
        while j < b.len() {
            match b[j] {
                b'\\' => {
                    j += 2;
                    continue;
                }
                b'`' => {
                    let n = run_len(b, j, b'`');
                    match find_backtick_run(b, j + n, n) {
                        Some(close) => j = close + n,
                        None => j += n,
                    }
                    continue;
                }
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(j);
                    }
                }
                _ => {}
            }
            j += 1;
        }
        None
    }

    /// Parses `(dest "title")` starting at `open` (pointing at `(`).
    fn link_tail(&self, open: usize) -> Option<(String, Option<String>, usize)> {
        let s = self.s;
        let b = s.as_bytes();
        if b.get(open) != Some(&b'(') {
            return None;
        }
        let mut j = self.skip_ws_nl(open + 1);
        let dest;
        if b.get(j) == Some(&b'<') {
            let close = s[j..].find('>')? + j;
            dest = s[j + 1..close].to_string();
            j = close + 1;
        } else {
            let start = j;
            let mut depth = 0i32;
            while j < b.len() {
                match b[j] {
                    b'\\' => {
                        j += 2;
                        continue;
                    }
                    b'(' => depth += 1,
                    b')' => {
                        if depth == 0 {
                            break;
                        }
                        depth -= 1;
                    }
                    c if c.is_ascii_whitespace() => break,
                    _ => {}
                }
                j += 1;
            }
            dest = s[start..j.min(b.len())].to_string();
        }
        j = self.skip_ws_nl(j);
        let mut title = None;
        if let Some(&q) = b.get(j) {
            if q == b'"' || q == b'\'' {
                let close = s[j + 1..].find(q as char)? + j + 1;
                title = Some(s[j + 1..close].to_string());
                j = self.skip_ws_nl(close + 1);
            }
        }
        if b.get(j) != Some(&b')') {
            return None;
        }
        Some((unescape(&dest), title, j + 1))
    }

    fn skip_ws_nl(&self, mut i: usize) -> usize {
        let b = self.s.as_bytes();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        i
    }

    fn link(&mut self, i: usize) -> Option<usize> {
        let close = self.matching_bracket(i)?;
        let (href, title, end) = self.link_tail(close + 1)?;
        let content = parse_inlines(&self.s[i + 1..close], self.base + i + 1);
        self.push(Inline::Link {
            href,
            title,
            content,
        });
        Some(end)
    }

    fn image(&mut self, i: usize) -> Option<usize> {
        let close = self.matching_bracket(i + 1)?;
        let (src, title, end) = self.link_tail(close + 1)?;
        let alt = crate::inline::plain(&parse_inlines(&self.s[i + 2..close], 0));
        self.push(Inline::Image { src, alt, title });
        Some(end)
    }

    fn autolink(&mut self, i: usize) -> Option<usize> {
        let rest = &self.s[i + 1..];
        let close = rest.find('>')?;
        let url = &rest[..close];
        let lower = url.to_ascii_lowercase();
        let ok = (lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("mailto:"))
            && !url.contains(char::is_whitespace);
        if !ok {
            return None;
        }
        self.push(Inline::Link {
            href: url.to_string(),
            title: None,
            content: vec![Inline::Text(url.to_string())],
        });
        Some(i + 1 + close + 1)
    }

    fn emphasis(&mut self, i: usize) -> Option<usize> {
        let s = self.s;
        let b = s.as_bytes();
        let c = b[i];
        let n = run_len(b, i, c);
        if (c == b'~' && n != 2) || n > 3 {
            self.text.push_str(&s[i..i + n]);
            return Some(i + n);
        }
        // Left-flanking opener.
        match next_char(s, i + n) {
            Some(ch) if !ch.is_whitespace() => {}
            _ => {
                self.text.push_str(&s[i..i + n]);
                return Some(i + n);
            }
        }
        if c == b'_' && prev_char(s, i).is_some_and(|p| p.is_alphanumeric()) {
            self.text.push_str(&s[i..i + n]);
            return Some(i + n);
        }
        let mut j = i + n;
        while j < b.len() {
            match b[j] {
                b'\\' => {
                    j += 2;
                    continue;
                }
                b'`' => {
                    let m = run_len(b, j, b'`');
                    match find_backtick_run(b, j + m, m) {
                        Some(close) => j = close + m,
                        None => j += m,
                    }
                    continue;
                }
                x if x == c => {
                    let m = run_len(b, j, c);
                    let right_flanking = prev_char(s, j).is_some_and(|p| !p.is_whitespace());
                    let word_ok =
                        c != b'_' || !next_char(s, j + m).is_some_and(|nx| nx.is_alphanumeric());
                    if m == n && right_flanking && word_ok {
                        let inner = parse_inlines(&s[i + n..j], self.base + i + n);
                        let node = match (c, n) {
                            (b'~', _) => Inline::Strike(inner),
                            (_, 1) => Inline::Emph(inner),
                            (_, 2) => Inline::Strong(inner),
                            _ => Inline::Strong(vec![Inline::Emph(inner)]),
                        };
                        self.push(node);
                        return Some(j + m);
                    }
                    j += m;
                    continue;
                }
                _ => {}
            }
            j += 1;
        }
        self.text.push_str(&s[i..i + n]);
        Some(i + n)
    }

    fn call(&mut self, i: usize) -> Option<usize> {
        let s = self.s;
        if !at_boundary(s, i) || !next_char(s, i + 1).is_some_and(is_name_start) {
            return None;
        }
        let (call, end) = parse_call(s, i, self.base)?;
        self.push(Inline::Call(call));
        Some(end)
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(&n) = chars.peek() {
                if n.is_ascii_punctuation() {
                    out.push(n);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(c);
    }
    out
}

/// Plain-text projection of inline content (used for alt text and slugs).
pub fn plain(nodes: &[Inline]) -> String {
    let mut out = String::new();
    for n in nodes {
        match n {
            Inline::Text(t) | Inline::Code(t) | Inline::Math(t) => out.push_str(t),
            Inline::Emph(c) | Inline::Strong(c) | Inline::Strike(c) => out.push_str(&plain(c)),
            Inline::Link { content, .. } => out.push_str(&plain(content)),
            Inline::Image { alt, .. } => out.push_str(alt),
            Inline::LineBreak | Inline::SoftBreak => out.push(' '),
            Inline::Call(c) => {
                out.push('.');
                out.push_str(&c.name);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Inline::*;

    fn t(s: &str) -> Inline {
        Text(s.to_string())
    }

    #[test]
    fn emphasis_and_strong() {
        assert_eq!(
            parse_inlines("a *b* **c** ***d*** ~~e~~", 0),
            vec![
                t("a "),
                Emph(vec![t("b")]),
                t(" "),
                Strong(vec![t("c")]),
                t(" "),
                Strong(vec![Emph(vec![t("d")])]),
                t(" "),
                Strike(vec![t("e")]),
            ]
        );
    }

    #[test]
    fn intraword_underscore_is_literal() {
        assert_eq!(
            parse_inlines("snake_case_name", 0),
            vec![t("snake_case_name")]
        );
    }

    #[test]
    fn code_span_beats_emphasis() {
        assert_eq!(
            parse_inlines("`*x*` y", 0),
            vec![Code("*x*".into()), t(" y")]
        );
    }

    #[test]
    fn math_requires_inner_spaces() {
        assert_eq!(
            parse_inlines("cost $5 and $ x^2 $.", 0),
            vec![t("cost $5 and "), Math("x^2".into()), t(".")]
        );
    }

    #[test]
    fn links_and_images() {
        assert_eq!(
            parse_inlines("[a *b*](http://x.y \"T\") ![alt](p.png)", 0),
            vec![
                Link {
                    href: "http://x.y".into(),
                    title: Some("T".into()),
                    content: vec![t("a "), Emph(vec![t("b")])]
                },
                t(" "),
                Image {
                    src: "p.png".into(),
                    alt: "alt".into(),
                    title: None
                },
            ]
        );
    }

    #[test]
    fn inline_call_with_span() {
        let out = parse_inlines("x .sum {1} {2} y", 10);
        match &out[1] {
            Call(c) => {
                assert_eq!(c.name, "sum");
                assert_eq!(c.span.start, 12);
                assert_eq!(c.span.end, 24);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn dot_inside_word_is_text() {
        assert_eq!(parse_inlines("e.g.done", 0), vec![t("e.g.done")]);
    }

    #[test]
    fn hard_and_soft_breaks() {
        assert_eq!(
            parse_inlines("a  \nb\nc", 0),
            vec![t("a"), LineBreak, t("b"), SoftBreak, t("c")]
        );
    }
}
