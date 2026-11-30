//! Block parser. Works line by line over a chunk of source; nested containers
//! (quotes, list items, function bodies) are de-indented and parsed recursively.
//!
//! Indented code blocks are intentionally not supported: indentation is how
//! Quarkdown passes body arguments to functions. Use fenced code instead.

use crate::ast::{Align, Block, Inline, ListItem, Span};
use crate::call::{is_name_start, parse_call};
use crate::inline::parse_inlines;

#[derive(Clone, Copy)]
struct Line<'a> {
    text: &'a str,
    /// Offset of the line start in the chunk.
    start: usize,
}

fn split_lines(src: &str) -> Vec<Line<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in src.char_indices() {
        if c == '\n' {
            let text = src[start..i].strip_suffix('\r').unwrap_or(&src[start..i]);
            out.push(Line { text, start });
            start = i + 1;
        }
    }
    if start < src.len() {
        out.push(Line {
            text: &src[start..],
            start,
        });
    }
    out
}

fn is_blank(s: &str) -> bool {
    s.trim().is_empty()
}

/// Leading indentation as (columns, bytes). A tab counts as 4 columns.
fn indent(s: &str) -> (usize, usize) {
    let mut cols = 0;
    let mut bytes = 0;
    for c in s.chars() {
        match c {
            ' ' => cols += 1,
            '\t' => cols += 4 - cols % 4,
            _ => break,
        }
        bytes += 1;
    }
    (cols, bytes)
}

/// Removes up to `cols` columns of indentation.
fn strip_cols(s: &str, cols: usize) -> &str {
    let mut c = 0;
    let mut b = 0;
    for ch in s.chars() {
        if c >= cols {
            break;
        }
        match ch {
            ' ' => c += 1,
            '\t' => c += 4 - c % 4,
            _ => break,
        }
        b += 1;
    }
    &s[b..]
}

fn is_id_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')
}

/// Splits a trailing `{#id}` off a line.
pub fn split_trailing_id(s: &str) -> (&str, Option<String>) {
    let t = s.trim_end();
    if t.ends_with('}') {
        if let Some(open) = t.rfind("{#") {
            let id = &t[open + 2..t.len() - 1];
            if !id.is_empty() && id.chars().all(is_id_char) {
                return (t[..open].trim_end(), Some(id.to_string()));
            }
        }
    }
    (s, None)
}

fn atx_heading(s: &str) -> Option<(u8, bool, &str)> {
    let (cols, bytes) = indent(s);
    if cols > 3 {
        return None;
    }
    let t = &s[bytes..];
    let level = t.bytes().take_while(|&b| b == b'#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let mut rest = &t[level..];
    let mut numbered = true;
    if let Some(r) = rest.strip_prefix('!') {
        numbered = false;
        rest = r;
    }
    if !(rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t')) {
        return None;
    }
    let mut content = rest.trim();
    // Optional closing sequence of #.
    let without = content.trim_end_matches('#');
    if without.len() != content.len() && (without.is_empty() || without.ends_with(' ')) {
        content = without.trim_end();
    }
    Some((level as u8, numbered, content))
}

fn is_rule(s: &str) -> bool {
    let (cols, bytes) = indent(s);
    if cols > 3 {
        return false;
    }
    let t: String = s[bytes..].chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3
        && (t.chars().all(|c| c == '-')
            || t.chars().all(|c| c == '*')
            || t.chars().all(|c| c == '_'))
}

fn setext_level(s: &str) -> Option<u8> {
    let (cols, bytes) = indent(s);
    if cols > 3 {
        return None;
    }
    let t = s[bytes..].trim_end();
    if !t.is_empty() && t.chars().all(|c| c == '=') {
        Some(1)
    } else if !t.is_empty() && t.chars().all(|c| c == '-') {
        Some(2)
    } else {
        None
    }
}

fn fence(s: &str) -> Option<(char, usize, &str)> {
    let (cols, bytes) = indent(s);
    if cols > 3 {
        return None;
    }
    let t = &s[bytes..];
    let ch = t.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let n = t.chars().take_while(|&c| c == ch).count();
    if n < 3 {
        return None;
    }
    let info = t[n..].trim();
    if ch == '`' && info.contains('`') {
        return None;
    }
    Some((ch, n, info))
}

fn is_math_fence(s: &str) -> bool {
    s.trim_start().starts_with("$$$")
}

fn is_quote(s: &str) -> bool {
    let (cols, bytes) = indent(s);
    cols <= 3 && s[bytes..].starts_with('>')
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Marker {
    ordered: bool,
    delim: char,
    start: u64,
    indent: usize,
    /// Column where item content starts.
    content_col: usize,
    /// Byte offset where item content starts in the line.
    content_byte: usize,
}

fn list_marker(s: &str) -> Option<Marker> {
    let (cols, bytes) = indent(s);
    if cols > 3 {
        return None;
    }
    let t = &s[bytes..];
    let (ordered, delim, start, mlen) =
        if let Some(c) = t.chars().next().filter(|c| "-*+".contains(*c)) {
            (false, c, 1, 1)
        } else {
            let digits = t.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits == 0 || digits > 9 {
                return None;
            }
            let d = t[digits..].chars().next()?;
            if d != '.' && d != ')' {
                return None;
            }
            (true, d, t[..digits].parse().ok()?, digits + 1)
        };
    let after = &t[mlen..];
    if !(after.is_empty() || after.starts_with(' ') || after.starts_with('\t')) {
        return None;
    }
    let spaces = after.bytes().take_while(|&b| b == b' ').count();
    let (pad, pad_bytes) = if after.trim().is_empty() || spaces > 4 {
        (1, after.len().min(1))
    } else {
        (spaces, spaces)
    };
    Some(Marker {
        ordered,
        delim,
        start,
        indent: cols,
        content_col: cols + mlen + pad,
        content_byte: bytes + mlen + pad_bytes,
    })
}

fn split_row(s: &str) -> Vec<(usize, &str)> {
    let t = s.trim();
    let lead = s.len() - s.trim_start().len();
    let mut start = lead;
    let mut inner = t;
    if let Some(r) = inner.strip_prefix('|') {
        inner = r;
        start += 1;
    }
    if inner.ends_with('|') && !inner.ends_with("\\|") {
        inner = &inner[..inner.len() - 1];
    }
    let mut cells = Vec::new();
    let b = inner.as_bytes();
    let mut cell_start = 0;
    let mut i = 0;
    let mut in_code = false;
    while i < b.len() {
        match b[i] {
            b'\\' => {
                i += 2;
                continue;
            }
            b'`' => in_code = !in_code,
            b'|' if !in_code => {
                cells.push((start + cell_start, &inner[cell_start..i]));
                cell_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    cells.push((start + cell_start, &inner[cell_start..]));
    cells
}

fn delimiter_row(s: &str) -> Option<Vec<Align>> {
    if !s.contains('-') {
        return None;
    }
    let cells = split_row(s);
    let mut aligns = Vec::new();
    for (_, c) in cells {
        let c = c.trim();
        let left = c.starts_with(':');
        let right = c.ends_with(':');
        let core = c.trim_matches(':');
        if core.is_empty() || !core.chars().all(|ch| ch == '-') {
            return None;
        }
        aligns.push(match (left, right) {
            (true, true) => Align::Center,
            (true, false) => Align::Left,
            (false, true) => Align::Right,
            _ => Align::None,
        });
    }
    Some(aligns)
}

fn starts_call(s: &str) -> bool {
    let t = s.trim_start();
    t.starts_with('.') && t[1..].chars().next().is_some_and(is_name_start)
}

/// Whether `s` starts a block that interrupts a paragraph.
fn interrupts_paragraph(s: &str) -> bool {
    atx_heading(s).is_some()
        || fence(s).is_some()
        || is_math_fence(s)
        || is_quote(s)
        || (is_rule(s) && !s.trim().starts_with('-'))
        || list_marker(s).is_some_and(|m| {
            (!m.ordered || m.start == 1) && !is_blank(&s[m.content_byte.min(s.len())..])
        })
}

pub fn parse_document(src: &str) -> Vec<Block> {
    parse_blocks(src, 0)
}

/// Maximum nesting of containers (quotes, list items) before the remaining
/// text is kept as a plain paragraph. Prevents stack overflows on hostile input.
pub const MAX_NESTING: usize = 48;

thread_local! {
    static NESTING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn parse_blocks(src: &str, base: usize) -> Vec<Block> {
    let depth = NESTING.with(|n| n.get());
    if depth >= MAX_NESTING {
        return vec![Block::Paragraph {
            content: vec![Inline::Text(src.to_string())],
            id: None,
            span: Span {
                start: base,
                end: base + src.len(),
            },
        }];
    }
    NESTING.with(|n| n.set(depth + 1));
    let out = parse_blocks_inner(src, base);
    NESTING.with(|n| n.set(depth));
    out
}

fn parse_blocks_inner(src: &str, base: usize) -> Vec<Block> {
    let mut p = Parser {
        src,
        base,
        lines: split_lines(src),
        i: 0,
        out: Vec::new(),
    };
    p.run();
    p.out
}

struct Parser<'a> {
    src: &'a str,
    base: usize,
    lines: Vec<Line<'a>>,
    i: usize,
    out: Vec<Block>,
}

impl<'a> Parser<'a> {
    fn span(&self, from_line: usize, to_line_excl: usize) -> Span {
        let start = self.lines[from_line].start;
        let last = &self.lines[to_line_excl - 1];
        Span {
            start: self.base + start,
            end: self.base + last.start + last.text.len(),
        }
    }

    fn line_end(&self, idx: usize) -> usize {
        let l = &self.lines[idx];
        l.start + l.text.len()
    }

    fn run(&mut self) {
        while self.i < self.lines.len() {
            let line = self.lines[self.i];
            if is_blank(line.text) {
                self.i += 1;
                continue;
            }
            if self.code_fence()
                || self.math_fence()
                || self.math_line()
                || self.heading()
                || self.rule()
                || self.quote()
                || self.list()
                || self.table()
                || self.call()
            {
                continue;
            }
            self.paragraph();
        }
    }

    fn code_fence(&mut self) -> bool {
        let first = self.i;
        let Some((ch, n, info)) = fence(self.lines[first].text) else {
            return false;
        };
        let (fence_indent, _) = indent(self.lines[first].text);
        let (info, caption) = match info.find('"') {
            Some(q) if info.ends_with('"') && info.len() > q + 1 => (
                info[..q].trim(),
                Some(info[q + 1..info.len() - 1].to_string()),
            ),
            _ => (info, None),
        };
        let lang = info.split_whitespace().next().map(str::to_string);
        let mut j = first + 1;
        let mut body = Vec::new();
        let mut closed = false;
        while j < self.lines.len() {
            let t = self.lines[j].text;
            if let Some((c2, n2, rest)) = fence(t) {
                if c2 == ch && n2 >= n && rest.is_empty() {
                    closed = true;
                    break;
                }
            }
            body.push(strip_cols(t, fence_indent));
            j += 1;
        }
        let end = if closed { j + 1 } else { j };
        let span = self.span(first, end.max(first + 1));
        self.out.push(Block::CodeBlock {
            lang,
            text: body.join("\n"),
            caption,
            span,
        });
        self.i = end;
        true
    }

    fn math_fence(&mut self) -> bool {
        let first = self.i;
        let open = self.lines[first].text.trim();
        if !open.starts_with("$$$") {
            return false;
        }
        let (_, mut id) = split_trailing_id(&open[3..]);
        let mut j = first + 1;
        let mut body = Vec::new();
        let mut closed = false;
        while j < self.lines.len() {
            let t = self.lines[j].text.trim();
            if let Some(rest) = t.strip_prefix("$$$") {
                let (_, close_id) = split_trailing_id(rest);
                if close_id.is_some() {
                    id = close_id;
                }
                closed = true;
                break;
            }
            body.push(self.lines[j].text);
            j += 1;
        }
        let end = if closed { j + 1 } else { j };
        let span = self.span(first, end.max(first + 1));
        self.out.push(Block::Math {
            tex: body.join("\n").trim().to_string(),
            id,
            span,
        });
        self.i = end;
        true
    }

    /// A paragraph made only of `$ ... $` is a block equation.
    fn math_line(&mut self) -> bool {
        let first = self.i;
        let next_blank = self.lines.get(first + 1).is_none_or(|l| is_blank(l.text));
        if !next_blank {
            return false;
        }
        let (t, id) = split_trailing_id(self.lines[first].text.trim());
        let t = t.trim();
        let b = t.as_bytes();
        if b.len() < 4 || b[0] != b'$' || b[b.len() - 1] != b'$' || t.starts_with("$$") {
            return false;
        }
        if !matches!(b[1], b' ' | b'\t') || !matches!(b[b.len() - 2], b' ' | b'\t') {
            return false;
        }
        let inner = &t[1..t.len() - 1];
        if inner.contains(" $ ") {
            return false;
        }
        let span = self.span(first, first + 1);
        self.out.push(Block::Math {
            tex: inner.trim().to_string(),
            id,
            span,
        });
        self.i += 1;
        true
    }

    fn heading(&mut self) -> bool {
        let line = self.lines[self.i];
        let Some((level, numbered, content)) = atx_heading(line.text) else {
            return false;
        };
        let (content, id) = split_trailing_id(content);
        let offset = line.start + content.as_ptr() as usize - line.text.as_ptr() as usize;
        let span = self.span(self.i, self.i + 1);
        self.out.push(Block::Heading {
            level,
            content: parse_inlines(content, self.base + offset),
            id,
            numbered,
            span,
        });
        self.i += 1;
        true
    }

    fn rule(&mut self) -> bool {
        if !is_rule(self.lines[self.i].text) {
            return false;
        }
        let span = self.span(self.i, self.i + 1);
        self.out.push(Block::Rule { span });
        self.i += 1;
        true
    }

    fn quote(&mut self) -> bool {
        let first = self.i;
        if !is_quote(self.lines[first].text) {
            return false;
        }
        let mut content = Vec::new();
        let mut j = first;
        let mut last_blank = false;
        while j < self.lines.len() {
            let t = self.lines[j].text;
            if is_quote(t) {
                let (_, b) = indent(t);
                let rest = &t[b + 1..];
                let rest = rest.strip_prefix(' ').unwrap_or(rest);
                last_blank = is_blank(rest);
                content.push(rest);
            } else if !is_blank(t) && !last_blank && !interrupts_paragraph(t) {
                content.push(t);
            } else {
                break;
            }
            j += 1;
        }
        let inner = content.join("\n");
        let children = parse_blocks(&inner, self.base + self.lines[first].start);
        let span = self.span(first, j);
        self.out.push(Block::Quote { children, span });
        self.i = j;
        true
    }

    fn list(&mut self) -> bool {
        let first = self.i;
        let Some(m0) = list_marker(self.lines[first].text) else {
            return false;
        };
        let mut items = Vec::new();
        let mut tight = true;
        let mut j = first;
        let mut m = m0;
        loop {
            let item_first = j;
            let first_text = self.lines[j].text;
            let mut content: Vec<String> =
                vec![first_text[m.content_byte.min(first_text.len())..].to_string()];
            j += 1;
            let mut pending_blanks = 0usize;
            let mut last_was_blank = false;
            while j < self.lines.len() {
                let t = self.lines[j].text;
                if is_blank(t) {
                    pending_blanks += 1;
                    last_was_blank = true;
                    j += 1;
                    continue;
                }
                let (cols, _) = indent(t);
                if cols >= m.content_col {
                    if pending_blanks > 0 {
                        tight = false;
                        content.extend(std::iter::repeat_n(String::new(), pending_blanks));
                        pending_blanks = 0;
                    }
                    content.push(strip_cols(t, m.content_col).to_string());
                    last_was_blank = false;
                    j += 1;
                    continue;
                }
                if !last_was_blank && list_marker(t).is_none() && !interrupts_paragraph(t) {
                    content.push(t.trim_start().to_string());
                    j += 1;
                    continue;
                }
                break;
            }
            // Give trailing blank lines back to the outer parser.
            let consumed_until = j - pending_blanks;
            let text = content.join("\n");
            let (checked, text) = task_marker(&text);
            let base =
                self.base + self.lines[item_first].start + m.content_byte.min(first_text.len());
            items.push(ListItem {
                checked,
                children: parse_blocks(text, base),
            });
            j = consumed_until;
            // Next item?
            let mut k = j;
            while k < self.lines.len() && is_blank(self.lines[k].text) {
                k += 1;
            }
            match self.lines.get(k).and_then(|l| list_marker(l.text)) {
                Some(next)
                    if next.ordered == m0.ordered
                        && next.delim == m0.delim
                        && next.indent < m.content_col
                        && !is_rule(self.lines[k].text) =>
                {
                    if k > j {
                        tight = false;
                    }
                    j = k;
                    m = next;
                }
                _ => break,
            }
        }
        let span = self.span(first, j);
        self.out.push(Block::List {
            ordered: m0.ordered,
            start: m0.start,
            tight,
            items,
            span,
        });
        self.i = j;
        true
    }

    fn table(&mut self) -> bool {
        let first = self.i;
        let head_line = self.lines[first];
        if !head_line.text.contains('|') || first + 1 >= self.lines.len() {
            return false;
        }
        let Some(aligns) = delimiter_row(self.lines[first + 1].text) else {
            return false;
        };
        let head_cells = split_row(head_line.text);
        if head_cells.len() != aligns.len() {
            return false;
        }
        let cell = |line: &Line, off: usize, txt: &str| {
            let lead = txt.len() - txt.trim_start().len();
            parse_inlines(txt.trim(), self.base + line.start + off + lead)
        };
        let head = head_cells
            .iter()
            .map(|(o, c)| cell(&head_line, *o, c))
            .collect();
        let mut rows = Vec::new();
        let mut j = first + 2;
        while j < self.lines.len() {
            let l = self.lines[j];
            if is_blank(l.text) || !l.text.contains('|') || interrupts_paragraph(l.text) {
                break;
            }
            let mut cells: Vec<Vec<Inline>> = split_row(l.text)
                .iter()
                .map(|(o, c)| cell(&l, *o, c))
                .collect();
            cells.resize(aligns.len(), Vec::new());
            rows.push(cells);
            j += 1;
        }
        let mut caption = None;
        let mut id = None;
        if let Some(l) = self.lines.get(j) {
            let (t, tid) = split_trailing_id(l.text.trim());
            let t = t.trim();
            if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
                caption = Some(parse_inlines(&t[1..t.len() - 1], self.base + l.start + 1));
                id = tid;
                j += 1;
            }
        }
        let span = self.span(first, j);
        self.out.push(Block::Table {
            aligns,
            head,
            rows,
            caption,
            id,
            span,
        });
        self.i = j;
        true
    }

    fn call(&mut self) -> bool {
        let first = self.i;
        let line = self.lines[first];
        if !starts_call(line.text) {
            return false;
        }
        let (call_indent, ind_bytes) = indent(line.text);
        let at = line.start + ind_bytes;
        let Some((mut call, end)) = parse_call(self.src, at, self.base) else {
            return false;
        };
        // The call must be the only thing on its (last) line.
        let line_end = self.src[end..]
            .find('\n')
            .map_or(self.src.len(), |p| end + p);
        if !self.src[end..line_end].trim().is_empty() {
            return false;
        }
        let mut j = first;
        while j + 1 < self.lines.len() && self.lines[j + 1].start <= end {
            j += 1;
        }
        j += 1;
        // Body: following lines indented by at least 2 more columns (blank lines allowed inside).
        let body_start = j;
        let mut last_content = None;
        let mut k = j;
        while k < self.lines.len() {
            let t = self.lines[k].text;
            if is_blank(t) {
                k += 1;
                continue;
            }
            if indent(t).0 >= call_indent + 2 {
                last_content = Some(k);
                k += 1;
                continue;
            }
            break;
        }
        if let Some(last) = last_content {
            let body_indent = indent(
                self.lines[body_start..=last]
                    .iter()
                    .find(|l| !is_blank(l.text))
                    .unwrap()
                    .text,
            )
            .0;
            let body: Vec<&str> = self.lines[body_start..=last]
                .iter()
                .map(|l| strip_cols(l.text, body_indent))
                .collect();
            call.body = Some(body.join("\n"));
            call.span.end = self.base + self.line_end(last);
            j = last + 1;
        }
        self.out.push(Block::Call(call));
        self.i = j;
        true
    }

    fn paragraph(&mut self) {
        let first = self.i;
        let mut j = first + 1;
        while j < self.lines.len() {
            let t = self.lines[j].text;
            if is_blank(t) {
                break;
            }
            if let Some(level) = setext_level(t) {
                let start = self.lines[first].start;
                let text = &self.src[start..self.line_end(j - 1)];
                let (text, id) = split_trailing_id(text);
                let span = self.span(first, j + 1);
                self.out.push(Block::Heading {
                    level,
                    content: parse_inlines(text.trim(), self.base + start),
                    id,
                    numbered: true,
                    span,
                });
                self.i = j + 1;
                return;
            }
            if interrupts_paragraph(t)
                || (t.contains('|')
                    && self
                        .lines
                        .get(j + 1)
                        .is_some_and(|n| delimiter_row(n.text).is_some()))
            {
                break;
            }
            j += 1;
        }
        let (cols, bytes) = indent(self.lines[first].text);
        let _ = cols;
        let start = self.lines[first].start + bytes;
        let text = &self.src[start..self.line_end(j - 1)];
        let (text, id) = split_trailing_id(text);
        let span = self.span(first, j);
        self.out.push(Block::Paragraph {
            content: parse_inlines(text, self.base + start),
            id,
            span,
        });
        self.i = j;
    }
}

fn task_marker(text: &str) -> (Option<bool>, &str) {
    for (m, v) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
        if let Some(rest) = text.strip_prefix(m) {
            return (Some(v), rest);
        }
    }
    (None, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(blocks: &[Block]) -> Vec<&'static str> {
        blocks
            .iter()
            .map(|b| match b {
                Block::Heading { .. } => "h",
                Block::Paragraph { .. } => "p",
                Block::CodeBlock { .. } => "code",
                Block::Math { .. } => "math",
                Block::Quote { .. } => "quote",
                Block::List { .. } => "list",
                Block::Table { .. } => "table",
                Block::Rule { .. } => "hr",
                Block::Call(_) => "call",
            })
            .collect()
    }

    #[test]
    fn mixed_document() {
        let src = "# Title {#top}\n\nPara one\nline two\n\n```rust\nfn x() {}\n```\n\n$ E = mc^2 $ {#eq}\n\n> quoted\n\n- a\n- b\n\n---\n";
        let b = parse_document(src);
        assert_eq!(kinds(&b), ["h", "p", "code", "math", "quote", "list", "hr"]);
        match &b[0] {
            Block::Heading { id, level, .. } => {
                assert_eq!(id.as_deref(), Some("top"));
                assert_eq!(*level, 1);
            }
            _ => unreachable!(),
        }
        match &b[3] {
            Block::Math { tex, id, .. } => {
                assert_eq!(tex, "E = mc^2");
                assert_eq!(id.as_deref(), Some("eq"));
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn block_call_with_indented_body() {
        let src = ".box {Note} type:{tip}\n    Inside **body**\n\n    second para\n\nafter";
        let b = parse_document(src);
        assert_eq!(kinds(&b), ["call", "p"]);
        match &b[0] {
            Block::Call(c) => {
                assert_eq!(c.name, "box");
                assert_eq!(c.named("type"), Some("tip"));
                assert_eq!(c.body.as_deref(), Some("Inside **body**\n\nsecond para"));
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn call_followed_by_text_is_a_paragraph() {
        let b = parse_document(".sum {1} {2} is three");
        assert_eq!(kinds(&b), ["p"]);
    }

    #[test]
    fn multiline_braced_argument() {
        let b = parse_document(".container {a\nb}\n\nnext");
        assert_eq!(kinds(&b), ["call", "p"]);
    }

    #[test]
    fn table_with_caption() {
        let src = "| a | b |\n|:--|--:|\n| 1 | 2 |\n\"My table\" {#t1}\n";
        let b = parse_document(src);
        match &b[0] {
            Block::Table {
                aligns,
                rows,
                caption,
                id,
                ..
            } => {
                assert_eq!(aligns, &[Align::Left, Align::Right]);
                assert_eq!(rows.len(), 1);
                assert!(caption.is_some());
                assert_eq!(id.as_deref(), Some("t1"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn nested_and_loose_lists() {
        let src = "1. one\n   - nested\n2. two\n\n3. three\n";
        let b = parse_document(src);
        match &b[0] {
            Block::List {
                ordered,
                items,
                tight,
                ..
            } => {
                assert!(*ordered);
                assert_eq!(items.len(), 3);
                assert!(!tight);
                assert_eq!(kinds(&items[0].children), ["p", "list"]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn task_list() {
        let b = parse_document("- [x] done\n- [ ] todo");
        match &b[0] {
            Block::List { items, .. } => {
                assert_eq!(items[0].checked, Some(true));
                assert_eq!(items[1].checked, Some(false));
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn setext_and_decorative_headings() {
        let b = parse_document("Title\n=====\n\n#! Deco");
        match (&b[0], &b[1]) {
            (
                Block::Heading { level: 1, .. },
                Block::Heading {
                    numbered: false, ..
                },
            ) => {}
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn spans_point_into_source() {
        let src = "intro\n\n## Sub\n";
        let b = parse_document(src);
        match &b[1] {
            Block::Heading { span, .. } => assert_eq!(&src[span.start..span.end], "## Sub"),
            _ => unreachable!(),
        }
    }

    #[test]
    fn multiline_math_fence() {
        let b = parse_document("$$$\na = b\n\\\\ c\n$$$ {#m}\n");
        match &b[0] {
            Block::Math { tex, id, .. } => {
                assert_eq!(tex, "a = b\n\\\\ c");
                assert_eq!(id.as_deref(), Some("m"));
            }
            other => panic!("{other:?}"),
        }
    }
}
