//! Where a Quarkdown text's blocks of non-prose lines start and end: code
//! (```` ``` ```` or `~~~`), formulas (`$$$`, the closing line may carry an
//! equation id such as `$$$ {#eq}`) and display math (`$$`). A block ends
//! only at a closer of its own kind, as the renderer reads it
//! (engine/qd-engine/src/block.rs): a code block opened with `~~~~` closes
//! at a line of four or more tildes and nothing else, so a `$$` or a
//! shorter fence inside it is just one more line of code.
//!
//! Analogy: brackets in a sentence. A round bracket is closed by a round
//! one; a square bracket inside it changes nothing, and neither does a
//! stray square closer.

/// The block a text is inside, if any.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Open {
    /// Code opened by `n` of `ch` (a backtick or a tilde).
    Code(char, usize),
    /// A formula opened by `$$$`.
    Formula,
    /// Display math opened by a line of `$$`.
    Display,
}

/// How many columns `line` is indented (a tab reaches the next multiple
/// of four), as the renderer counts them.
fn indent_cols(line: &str) -> usize {
    line.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .fold(0, |cols, c| {
            if c == '\t' {
                cols + 4 - cols % 4
            } else {
                cols + 1
            }
        })
}

/// A code fence's mark and length, and the words after it, when `line` is
/// one (three or more backticks or tildes, indented at most three columns;
/// a backtick fence whose words hold a backtick is inline code instead, as
/// Markdown reads it). A fence indented four columns or more is a line of
/// text, so it neither opens nor closes a block.
fn code_fence(line: &str) -> Option<(char, usize, &str)> {
    if indent_cols(line) > 3 {
        return None;
    }
    let t = line.trim();
    let ch = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = t.chars().take_while(|c| *c == ch).count();
    let rest = t[n..].trim();
    (n >= 3 && !(ch == '`' && rest.contains('`'))).then_some((ch, n, rest))
}

/// The block a fence line opens, when `line` opens one.
fn opens(line: &str) -> Option<Open> {
    let t = line.trim();
    if let Some((ch, n, _)) = code_fence(line) {
        Some(Open::Code(ch, n))
    } else if t.starts_with("$$$") {
        Some(Open::Formula)
    } else if t == "$$" {
        Some(Open::Display)
    } else {
        None
    }
}

/// Whether `line` closes the block `open`.
fn closes(open: Open, line: &str) -> bool {
    let t = line.trim();
    match open {
        Open::Code(ch, n) => {
            code_fence(line).is_some_and(|(c, m, rest)| c == ch && m >= n && rest.is_empty())
        }
        Open::Formula => t.starts_with("$$$"),
        Open::Display => t == "$$",
    }
}

/// Reads a text line by line and tells which lines are prose: outside
/// every block and not a fence. Feed it the lines in order.
#[derive(Default)]
pub(crate) struct Fences {
    /// The block the last line left open.
    open: Option<Open>,
}

impl Fences {
    /// Whether `line`, the next line of the text, is prose.
    pub(crate) fn prose(&mut self, line: &str) -> bool {
        match self.open {
            Some(open) => {
                if closes(open, line) {
                    self.open = None;
                }
                false
            }
            None => {
                self.open = opens(line);
                self.open.is_none()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which lines of `text` are prose, as 1 (prose) and 0 (not).
    fn marks(text: &str) -> String {
        let mut f = Fences::default();
        text.lines()
            .map(|l| if f.prose(l) { '1' } else { '0' })
            .collect()
    }

    #[test]
    fn ordinary_fences_open_and_close() {
        assert_eq!(marks("a\n```rust\nx\n```\nb"), "10001");
        assert_eq!(marks("a\n~~~\nx\n~~~\nb"), "10001");
        assert_eq!(marks("a\n$$\nx\n$$\nb"), "10001");
    }

    #[test]
    fn a_block_closes_only_at_its_own_kind_of_fence() {
        // A `$$` inside a tilde block is code, and so is a backtick fence.
        assert_eq!(marks("~~~\n$$\n# x\n~~~\ny"), "00001");
        assert_eq!(marks("~~~\n```\nx\n~~~\ny"), "00001");
        // A shorter fence does not close a longer one; a longer one does.
        assert_eq!(marks("````\n```\nx\n`````\ny"), "00001");
        // A fence with words after it opens, it never closes.
        assert_eq!(marks("```\n``` rust\nx\n```\ny"), "00001");
    }

    #[test]
    fn formulas_close_at_any_triple_dollar_line() {
        assert_eq!(marks("$$$\nx^2\n$$$\ny"), "0001");
        assert_eq!(marks("$$$ \nx^2\n$$$ {#eq-1}\ny"), "0001");
        // `$$` inside a formula is part of it.
        assert_eq!(marks("$$$\n$$\nx\n$$$\ny"), "00001");
    }

    #[test]
    fn a_fence_indented_four_columns_is_a_line_of_text() {
        // Inside a block, it does not close it; the real closer does.
        assert_eq!(marks("```\n    ```\n# code\n```\nprose"), "00001");
        // A tab is four columns too; up to three spaces still count.
        assert_eq!(marks("```\n\t```\nx\n   ```\ny"), "00001");
        // Outside a block, it opens nothing.
        assert_eq!(marks("    ```\nprose"), "11");
    }

    #[test]
    fn inline_code_with_backticks_is_not_a_fence() {
        assert_eq!(marks("```a```\nb"), "11");
    }
}
