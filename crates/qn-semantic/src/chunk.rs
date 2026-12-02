//! Cutting a note into the passages that get one vector each.
//!
//! A vector stands for the meaning of its whole passage, so one vector for
//! a long note would blur everything it says. Passages of about 120 words,
//! overlapping by 30, keep each idea close to its own vector, and the
//! overlap keeps a sentence that straddles a cut findable from both sides.
//! The title leads every passage, because it says what the passage is about.

use sha2::{Digest, Sha256};

/// Words per passage. multilingual-e5 reads up to 512 tokens; 120
/// Portuguese words are about 180 tokens, which leaves room for the title.
pub const WORDS: usize = 120;
/// Words repeated at the start of the next passage.
pub const OVERLAP: usize = 30;
/// A note longer than this many passages (about 27 000 words) has only its
/// first part indexed by meaning; the full-text index still covers it all.
pub const MAX_CHUNKS: usize = 300;

/// The passages of a note, in order. A note with no text gives none.
pub fn chunks(title: &str, body: &str) -> Vec<String> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let words: Vec<&str> = body.split_whitespace().collect();
    if words.is_empty() {
        return if title.is_empty() {
            Vec::new()
        } else {
            vec![title]
        };
    }
    let step = WORDS - OVERLAP;
    let mut out = Vec::new();
    let mut start = 0;
    while start < words.len() && out.len() < MAX_CHUNKS {
        let end = (start + WORDS).min(words.len());
        let passage = words[start..end].join(" ");
        out.push(if title.is_empty() {
            passage
        } else {
            format!("{title}\n{passage}")
        });
        if end == words.len() {
            break;
        }
        start += step;
    }
    out
}

/// The most passages one PDF gets, as for a note ([`MAX_CHUNKS`]): about
/// 27 000 words, more than a long article with its references.
pub const MAX_PDF_CHUNKS: usize = MAX_CHUNKS;

/// The passages of a PDF, cut as a note's are, each with its page, so a
/// passage found can say where it is. A passage never runs from one page
/// onto the next: the page it names is then where every word of it is
/// printed, which matters more to someone checking a quote than keeping
/// a sentence that crosses a page break in one piece. A word broken at the
/// end of a line with a hyphen ("infor-" then "mação") is joined again
/// first, or neither half would match the word. No title leads the
/// passages: a PDF never changes, and its vectors stay right when the
/// note it hangs on is renamed.
pub fn page_chunks(pages: &[(u32, String)]) -> Vec<(u32, String)> {
    let step = WORDS - OVERLAP;
    let mut out = Vec::new();
    for (page, text) in pages {
        let joined = join_hyphenated(text);
        let words: Vec<&str> = joined.split_whitespace().collect();
        let mut start = 0;
        while start < words.len() {
            if out.len() == MAX_PDF_CHUNKS {
                return out;
            }
            let end = (start + WORDS).min(words.len());
            out.push((*page, words[start..end].join(" ")));
            if end == words.len() {
                break;
            }
            start += step;
        }
    }
    out
}

/// Joins a word a line break split with a hyphen: a letter, "-", the end
/// of the line, and a lowercase letter starting the next one. A hyphen
/// before a capital or a digit ("COVID-" then "19") stays, since it is
/// more likely part of the word.
fn join_hyphenated(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for i in 0..lines.len().saturating_sub(1) {
        let trimmed = lines[i].trim_end();
        let broken = trimmed
            .strip_suffix('-')
            .is_some_and(|head| head.chars().last().is_some_and(char::is_alphabetic));
        let next = lines[i + 1].trim_start();
        if !broken || !next.chars().next().is_some_and(char::is_lowercase) {
            continue;
        }
        // The rest of the word moves up to this line; what is left of the
        // next line is looked at on the next turn, so two broken words in
        // a row are both joined.
        let (word, rest) = next.split_once(char::is_whitespace).unwrap_or((next, ""));
        let joined = format!("{}{word}", &trimmed[..trimmed.len() - 1]);
        let rest = rest.to_owned();
        lines[i] = joined;
        lines[i + 1] = rest;
    }
    lines.join("\n")
}

/// A fingerprint of the text a note's vectors were made from, so the
/// indexer redoes only the notes whose text changed.
pub fn text_hash(title: &str, body: &str) -> String {
    let mut h = Sha256::new();
    h.update(title.as_bytes());
    h.update([0]);
    h.update(body.as_bytes());
    h.finalize()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_notes_have_no_passages_and_titles_alone_have_one() {
        assert!(chunks("", "  ").is_empty());
        assert_eq!(chunks("Compras", ""), vec!["Compras".to_string()]);
    }

    #[test]
    fn long_text_is_cut_with_overlap_and_the_title_in_front() {
        let body: Vec<String> = (0..250).map(|i| format!("w{i}")).collect();
        let c = chunks("Título", &body.join(" "));
        assert_eq!(c.len(), 3);
        assert!(c.iter().all(|p| p.starts_with("Título\n")));
        assert!(c[0].ends_with("w119"));
        assert!(c[1].contains("\nw90 ") && c[1].ends_with("w209"));
        assert!(c[2].ends_with("w249"));
    }

    #[test]
    fn pdf_passages_stay_on_their_page() {
        let p1: Vec<String> = (0..150).map(|i| format!("a{i}")).collect();
        let p3: Vec<String> = (0..20).map(|i| format!("b{i}")).collect();
        let c = page_chunks(&[(1, p1.join(" ")), (2, " \n ".into()), (3, p3.join(" "))]);
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].0, 1);
        assert!(c[0].1.starts_with("a0 ") && c[0].1.ends_with("a119"));
        assert_eq!(c[1].0, 1);
        assert!(c[1].1.starts_with("a90 ") && c[1].1.ends_with("a149"));
        // Page 2 has no words; page 3's passage holds only page 3.
        assert_eq!(c[2], (3, p3.join(" ")));
        assert!(page_chunks(&[(1, "  \n ".into())]).is_empty());
    }

    #[test]
    fn a_word_broken_at_a_line_end_is_joined_but_a_real_hyphen_stays() {
        let c = page_chunks(&[(
            2,
            "a infor-\nmação do\nCOVID-\n19 e pós-\nOperatório".into(),
        )]);
        assert_eq!(
            c,
            vec![(2, "a informação do COVID- 19 e pós- Operatório".to_string())]
        );
        // Two broken words in a row, and one at the very end of the page.
        let c = page_chunks(&[(1, "sep-\nse grave hipo-\ntensão fim-".into())]);
        assert_eq!(c[0].1, "sepse grave hipotensão fim-");
    }

    #[test]
    fn a_pdf_gets_at_most_its_share_of_passages() {
        let words: Vec<String> = (0..40_000).map(|i| format!("w{i}")).collect();
        assert_eq!(page_chunks(&[(1, words.join(" "))]).len(), MAX_PDF_CHUNKS);
        let pages: Vec<(u32, String)> = (1..=400).map(|p| (p, "uma linha".to_string())).collect();
        let c = page_chunks(&pages);
        assert_eq!(c.len(), MAX_PDF_CHUNKS);
        assert_eq!(c.last().unwrap().0, MAX_PDF_CHUNKS as u32);
    }

    #[test]
    fn hash_changes_with_title_or_body() {
        let a = text_hash("a", "b");
        assert_eq!(a, text_hash("a", "b"));
        assert_ne!(a, text_hash("ab", ""));
        assert_ne!(a, text_hash("a", "c"));
    }
}
