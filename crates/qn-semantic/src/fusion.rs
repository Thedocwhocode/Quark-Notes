//! Merging the word ranking and the meaning ranking.
//!
//! Reciprocal rank fusion gives each note 1 / (60 + rank) from every list
//! it appears in, and sums. It uses only positions, never raw scores, so it
//! can merge FTS5's bm25 (where lower is better, unbounded) with cosine
//! (between -1 and 1) without tuning. A note near the top of both lists
//! beats one that tops only one; a note found only by meaning still shows.

use std::collections::HashMap;

/// The usual constant: it damps the gap between first and second place.
pub const K: f32 = 60.0;

/// Fuses ranked lists of ids, best first. Ties keep the order in which ids
/// were first seen, so the result is stable.
pub fn rrf(lists: &[&[String]]) -> Vec<(String, f32)> {
    let mut score: HashMap<&str, (f32, usize)> = HashMap::new();
    let mut seen = 0;
    for list in lists {
        for (rank, id) in list.iter().enumerate() {
            let e = score.entry(id.as_str()).or_insert_with(|| {
                seen += 1;
                (0.0, seen)
            });
            e.0 += 1.0 / (K + rank as f32 + 1.0);
        }
    }
    let mut out: Vec<(String, f32, usize)> = score
        .into_iter()
        .map(|(id, (s, order))| (id.to_owned(), s, order))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.2.cmp(&b.2)));
    out.into_iter().map(|(id, s, _)| (id, s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(std::string::ToString::to_string).collect()
    }

    #[test]
    fn notes_in_both_lists_win_and_singles_still_show() {
        let words = ids(&["a", "b", "c"]);
        let meaning = ids(&["d", "b", "a"]);
        let fused: Vec<String> = rrf(&[&words, &meaning]).into_iter().map(|x| x.0).collect();
        assert_eq!(fused[..2], ["a", "b"]);
        assert!(fused.contains(&"d".to_string()) && fused.contains(&"c".to_string()));
        assert_eq!(fused.len(), 4);
    }
}
