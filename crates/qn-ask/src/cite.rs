//! Reading the citations back out of an answer.
//!
//! The model writes "[2]" or "[1, 3]" after the sentences it took from a
//! passage. Here those marks become passage numbers, so the window can
//! turn each one into a link to its note. A number with no passage behind
//! it (the model miscounted) is dropped rather than shown as a dead link.

/// The passage numbers (counting from 1) cited in `answer`, in the order
/// they first appear, each once. Numbers above `sources` are ignored.
pub fn cited(answer: &str, sources: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for mark in marks(answer) {
        for n in mark.numbers {
            if (1..=sources).contains(&n) && !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// One bracketed mark: where it sits in the text (byte range) and the
/// numbers inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub start: usize,
    pub end: usize,
    pub numbers: Vec<usize>,
}

/// Every "[n]", "[n, m]" or "[n-m]" in the text. Brackets holding anything
/// else (a link text, a checkbox "[ ]"), or followed by a link's "(", are
/// not marks.
pub fn marks(text: &str) -> Vec<Mark> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'[' {
            i += 1;
            continue;
        }
        let Some(close) = text[i + 1..].find(']') else {
            break;
        };
        let inner = &text[i + 1..i + 1 + close];
        // "[1](https://…)" is a Markdown link, not a citation.
        let link = bytes.get(i + close + 2) == Some(&b'(');
        if let Some(numbers) = parse_inner(inner).filter(|_| !link) {
            out.push(Mark {
                start: i,
                end: i + close + 2,
                numbers,
            });
            i += close + 2;
        } else {
            i += 1;
        }
    }
    out
}

/// The numbers inside one pair of brackets: plain numbers from 1 and short ranges
/// (up to 11 numbers), split by commas or semicolons; `None` for anything else.
fn parse_inner(inner: &str) -> Option<Vec<usize>> {
    if inner.trim().is_empty() || inner.len() > 40 {
        return None;
    }
    let mut out = Vec::new();
    for part in inner.split([',', ';']) {
        let part = part.trim();
        if let Some((a, b)) = part.split_once(['-', '–']) {
            let (a, b) = (number(a.trim())?, number(b.trim())?);
            if a == 0 || b < a || b - a > 10 {
                return None;
            }
            out.extend(a..=b);
        } else {
            let n = number(part)?;
            if n == 0 {
                return None;
            }
            out.push(n);
        }
    }
    Some(out)
}

/// Plain digits only. `usize::from_str` would also take a leading "+",
/// which the window does not read as a citation.
fn number(s: &str) -> Option<usize> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_lists_and_ranges_are_read_in_order_of_appearance() {
        let a = "Volte em março [2]. A receita leva cenoura [1, 3]. Ver também [2-4].";
        assert_eq!(cited(a, 4), vec![2, 1, 3, 4]);
    }

    #[test]
    fn numbers_without_a_passage_and_other_brackets_are_ignored() {
        assert_eq!(cited("Algo [7] e [ ] e [link](x) e [0] e [2]", 3), vec![2]);
        assert!(cited("Não encontrei isso nas suas notas.", 3).is_empty());
        assert!(cited("Veja [1](https://example.org).", 1).is_empty());
        assert_eq!(cited("[1][2] e [1] (ver)", 2), vec![1, 2]);
    }

    #[test]
    fn big_numbers_read_the_same_as_in_the_window() {
        // Same cases as askCitations.test.ts, so both sides stay in step.
        assert_eq!(cited("[1,9007199254740992]", 3), vec![1]);
        assert_eq!(cited("[2, 9007199254740990-9007199254740995]", 3), vec![2]);
        assert_eq!(cited("[1,18446744073709551615]", 3), vec![1]);
        assert!(cited("[1,18446744073709551616]", 3).is_empty());
    }

    #[test]
    fn spaces_inside_and_signs_read_the_same_as_in_the_window() {
        // Same cases as askCitations.test.ts.
        assert_eq!(cited("Veja [ 1] e [2 ] e [ 3 , 1 ].", 3), vec![1, 2, 3]);
        assert!(cited("Veja [+1] e [1, +2] e [1-+2].", 3).is_empty());
        // The length limit counts the spaces and bytes, as the window does.
        let long = format!("[{}1]", " ".repeat(40));
        assert!(cited(&long, 3).is_empty());
        let fits = format!("[{}1]", " ".repeat(39));
        assert_eq!(cited(&fits, 3), vec![1]);
        assert!(cited("[1–2,3–4,5–6,7–8,9–10,1–2,3–4]", 10).is_empty());
        assert_eq!(cited("[1–2,3–4,5–6,7–8,9–10]", 10).len(), 10);
    }

    #[test]
    fn marks_know_where_they_sit() {
        let t = "a [1][2] b";
        let m = marks(t);
        assert_eq!(m.len(), 2);
        assert_eq!(&t[m[0].start..m[0].end], "[1]");
        assert_eq!(&t[m[1].start..m[1].end], "[2]");
    }

    #[test]
    fn unicode_around_the_marks_does_not_break_the_reading() {
        assert_eq!(cited("Ação é [1]; 漢字 [2]", 2), vec![1, 2]);
        assert_eq!(cited("[1", 2), Vec::<usize>::new());
    }
}
