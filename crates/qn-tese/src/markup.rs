//! Writing text into Typst markup safely.
//!
//! Typst markup gives meaning to many plain characters (`*` is bold, `#`
//! starts code, `=` at a line start is a heading, `@` a reference...). A
//! note's text must come out as the same letters, so every such character
//! is escaped with a backslash, the way a quotation is set in quotes so its
//! words are not read as the speaker's own.

use std::fmt::Write as _;

/// Characters Typst markup reads as syntax somewhere: escaped everywhere.
/// Quotes stay as they are, so Typst can turn them into the typographic
/// quotes of the document's language.
const SPECIAL: &[char] = &[
    '\\', '#', '$', '*', '_', '`', '<', '>', '@', '=', '-', '+', '/', '~', '[', ']', '.', ':',
    // Right after a call (`#emph[..]`, `#raw(..)`), a `(` would be read as
    // more arguments to it, with the text inside as code.
    '(',
];

/// `text` as Typst markup that shows exactly these characters. Line breaks
/// become spaces (a paragraph is built by the caller), control characters
/// are dropped.
pub fn text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    for c in text.chars() {
        match c {
            // Line and paragraph separators (U+2028, U+2029) end a line in
            // Typst too, so like a newline they become a space.
            '\n' | '\r' | '\t' | '\u{2028}' | '\u{2029}' => out.push(' '),
            c if SPECIAL.contains(&c) => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// A Typst label for an id of the note (a heading's or a figure's), behind
/// a prefix of our own. ASCII letters, digits, `-` and `_` stay; every
/// other character (`.` and `:` included) is written as its code point
/// between dots (`é` is `.e9.`, `:` is `.3a.`). A dot only ever opens or
/// closes a code point, so two different ids never give the same label,
/// and the label holds only characters Typst takes in one (`²`, a letter
/// but not one for Typst, would break the source). The template's own
/// labels have a `:` (`<qn:inicio-textual>`), which no label made here
/// can, so a note can never clash with them. `None` for an empty id.
pub fn label(id: &str) -> Option<String> {
    let mut clean = String::with_capacity(id.len());
    for c in id.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
            clean.push(c);
        } else {
            let _ = write!(clean, ".{:x}.", u32::from(c));
        }
    }
    (!clean.is_empty()).then(|| format!("qn-{clean}"))
}

/// A link target the PDF may carry: http(s) and mailto only, never a
/// local file or a script.
pub fn safe_href(href: &str) -> Option<&str> {
    let lower = href.trim_start().to_ascii_lowercase();
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
        .then_some(href.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntax_characters_are_escaped_and_quotes_kept() {
        assert_eq!(text("= *a* #b"), "\\= \\*a\\* \\#b");
        assert_eq!(text("1. item"), "1\\. item");
        assert_eq!(text("\"citação\"\nlinha"), "\"citação\" linha");
        assert_eq!(text("a\u{0}b"), "ab");
        assert_eq!(text("(a)"), "\\(a)");
        assert_eq!(text("a\u{2028}b\u{2029}c"), "a b c");
    }

    #[test]
    fn labels_keep_only_safe_characters() {
        assert_eq!(label("intro"), Some("qn-intro".into()));
        assert_eq!(label("fig:1 <x>"), Some("qn-fig.3a.1.20..3c.x.3e.".into()));
        assert_eq!(label(""), None);
        assert_eq!(label("método²"), Some("qn-m.e9.todo.b2.".into()));
        // The template's labels have a colon: no id reaches them.
        assert_eq!(
            label("qn:inicio-textual"),
            Some("qn-qn.3a.inicio-textual".into())
        );
    }

    #[test]
    fn different_ids_never_share_a_label() {
        assert_ne!(label("a:b"), label("ab"));
        assert_ne!(label("a.b"), label("ab"));
        assert_ne!(label("a.2e.b"), label("a.b"));
        // Long ids are kept whole: two that differ only past any cut
        // still differ.
        let long = "x".repeat(200);
        assert_ne!(label(&format!("{long}1")), label(&format!("{long}2")));
    }

    #[test]
    fn only_web_and_mail_links_are_kept() {
        assert_eq!(
            safe_href(" https://exemplo.org "),
            Some("https://exemplo.org")
        );
        assert_eq!(safe_href("mailto:a@b.c"), Some("mailto:a@b.c"));
        assert_eq!(safe_href("file:///etc/passwd"), None);
        assert_eq!(safe_href("javascript:alert(1)"), None);
    }
}
