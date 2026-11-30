//! Parser for the function-call syntax shared by block and inline contexts:
//!
//! ```text
//! .name {positional} key:{named} {another}::chained {arg}
//! ```

use crate::ast::{Arg, Call, Span};

pub fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic()
}

pub fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Reads a function name starting at `pos` (which must point at the first letter).
fn read_name(src: &str, pos: usize) -> Option<(String, usize)> {
    let mut end = pos;
    let mut chars = src[pos..].char_indices();
    match chars.next() {
        Some((_, c)) if is_name_start(c) => end += c.len_utf8(),
        _ => return None,
    }
    for (_, c) in chars {
        if is_name_char(c) {
            end += c.len_utf8();
        } else {
            break;
        }
    }
    Some((src[pos..end].to_string(), end))
}

/// Reads a `{...}` group with balanced braces starting at `pos` (pointing at `{`).
/// Returns the inner text (trimmed) and the position after the closing brace.
pub fn read_braced(src: &str, pos: usize) -> Option<(String, usize)> {
    let bytes = src.as_bytes();
    if bytes.get(pos) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = pos;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if i + 1 < bytes.len() && (bytes[i + 1] == b'{' || bytes[i + 1] == b'}') => {
                i += 2;
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    let inner = &src[pos + 1..i];
                    let inner = inner.replace("\\{", "{").replace("\\}", "}");
                    return Some((inner.trim().to_string(), i + 1));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Skips spaces and tabs (never newlines).
fn skip_inline_ws(src: &str, mut pos: usize) -> usize {
    let bytes = src.as_bytes();
    while pos < bytes.len() && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
        pos += 1;
    }
    pos
}

/// Parses a call whose `.` is at `pos`. `base` is added to spans.
pub fn parse_call(src: &str, pos: usize, base: usize) -> Option<(Call, usize)> {
    if src.as_bytes().get(pos) != Some(&b'.') {
        return None;
    }
    let (mut call, mut end) = parse_single(src, pos + 1, base, pos)?;
    while src[end..].starts_with("::") {
        match parse_single(src, end + 2, base, end) {
            Some((c, e)) => {
                call.chain.push(c);
                end = e;
            }
            None => break,
        }
    }
    call.span.end = base + end;
    Some((call, end))
}

/// Parses one call (name and arguments) without following `::` chains.
fn parse_single(src: &str, name_pos: usize, base: usize, start: usize) -> Option<(Call, usize)> {
    let (name, mut pos) = read_name(src, name_pos)?;
    let mut args = Vec::new();
    loop {
        let after_ws = skip_inline_ws(src, pos);
        let rest = &src[after_ws..];
        if rest.starts_with('{') {
            let (value, end) = read_braced(src, after_ws)?;
            args.push(Arg { name: None, value });
            pos = end;
            continue;
        }
        // Named argument: key:{value}
        if let Some((key, key_end)) = read_name(src, after_ws) {
            if src[key_end..].starts_with(":{") {
                if let Some((value, end)) = read_braced(src, key_end + 1) {
                    args.push(Arg {
                        name: Some(key),
                        value,
                    });
                    pos = end;
                    continue;
                }
            }
        }
        break;
    }
    Some((
        Call {
            name,
            args,
            body: None,
            chain: Vec::new(),
            span: Span {
                start: base + start,
                end: base + pos,
            },
        },
        pos,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_positional_named_and_chain() {
        let src = ".pageformat {A4} margin:{2cm}::other {x}";
        let (call, end) = parse_call(src, 0, 0).unwrap();
        assert_eq!(end, src.len());
        assert_eq!(call.name, "pageformat");
        assert_eq!(call.args[0].value, "A4");
        assert_eq!(call.named("margin"), Some("2cm"));
        assert_eq!(call.chain[0].name, "other");
    }

    #[test]
    fn chains_are_flat() {
        let (call, _) = parse_call(".a {1}::b {2}::c {3}", 0, 0).unwrap();
        let names: Vec<_> = call.chain.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["b", "c"]);
        assert!(call.chain.iter().all(|c| c.chain.is_empty()));
    }

    #[test]
    fn nested_braces_are_kept() {
        let (call, _) = parse_call(".box {a {b} c}", 0, 0).unwrap();
        assert_eq!(call.args[0].value, "a {b} c");
    }

    #[test]
    fn rejects_non_letter_names() {
        assert!(parse_call(".5 {x}", 0, 0).is_none());
    }
}
