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
    fn hash_changes_with_title_or_body() {
        let a = text_hash("a", "b");
        assert_eq!(a, text_hash("a", "b"));
        assert_ne!(a, text_hash("ab", ""));
        assert_ne!(a, text_hash("a", "c"));
    }
}
