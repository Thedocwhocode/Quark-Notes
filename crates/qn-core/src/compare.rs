//! Comparing two versions of a text (phase 17, deliverable 1b): which
//! paragraphs stayed, which went, which came in, and, inside a paragraph
//! that was rewritten, which words changed.
//!
//! The paragraphs are lined up first, as whole units, with the shortest
//! list of changes that turns one list into the other (Myers' diff, 1986).
//! Where a run of paragraphs went out and another came in, each one that
//! went is matched with one that came when the two share most of their
//! words: that pair is one paragraph rewritten, and its words are lined up
//! the same way. The others stay a paragraph removed and one added.
//!
//! Analogy: two photocopies of a thesis laid side by side. First the pages
//! that match are paired; then, between them, a page that reads almost the
//! same is marked up word by word with a red pen, and a page with nothing
//! in common is crossed out or stapled in whole.
//!
//! Everything is bounded: past [`MAX_EDITS`] changes a stretch is given as
//! taken out whole and written anew, and only runs of at most
//! [`MAX_PAIRED`] pairs are matched one with another, so a comparison of
//! two long, very different texts still answers quickly.

use std::collections::HashMap;

use serde::Serialize;

/// Most changes a stretch is lined up with, item by item: past this, the
/// stretch is given as all removed, then all added.
pub(crate) const MAX_EDITS: usize = 2_000;

/// Largest run of removed paragraphs times added paragraphs whose best
/// pairing is looked for; a larger run pairs them in order instead.
const MAX_PAIRED: usize = 10_000;

/// Share of words two paragraphs must have in common (counted from both
/// sides) for one to be shown as the other rewritten.
const SIMILAR: f64 = 0.5;

/// One step of turning list `a` into list `b`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// The next item of each is the same.
    Keep,
    /// The next item of `a` goes.
    Drop,
    /// The next item of `b` comes in.
    Add,
}

/// The shortest list of steps that turns `a` into `b`: the common start
/// and end are kept as they are, and the middle is lined up with Myers'
/// diff when it takes at most `max_edits` removals and additions; past
/// that, the middle is given as all of it removed, then all of it added.
///
/// Each round `d` holds, per diagonal `k` (`x - y`), how far into `a` a
/// path of `d` changes reaches; the rounds are kept, `-d..=d` each (memory
/// in `d²`, not in the lengths), to walk the path back once it arrives.
pub(crate) fn steps<T: PartialEq>(a: &[T], b: &[T], max_edits: usize) -> Vec<Step> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a_rest, b_rest) = (&a[head..], &b[head..]);
    let tail = a_rest
        .iter()
        .rev()
        .zip(b_rest.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (mid_a, mid_b) = (
        &a_rest[..a_rest.len() - tail],
        &b_rest[..b_rest.len() - tail],
    );
    let mut out = vec![Step::Keep; head];
    out.extend(middle(mid_a, mid_b, max_edits));
    out.extend(std::iter::repeat_n(Step::Keep, tail));
    out
}

/// [`steps`] for lists with no common start or end.
fn middle<T: PartialEq>(a: &[T], b: &[T], max_edits: usize) -> Vec<Step> {
    let (n, m) = (a.len(), b.len());
    let whole = || {
        let mut out = vec![Step::Drop; n];
        out.extend(std::iter::repeat_n(Step::Add, m));
        out
    };
    if n == 0 || m == 0 || n + m > max_edits.saturating_mul(64) {
        // Nothing to line up, or so long that even a path of few changes
        // would take too long to find.
        return whole();
    }
    let limit = max_edits.min(n + m);
    // `v[k + off]`: the furthest x reached on diagonal k.
    let off = limit + 1;
    let mut v = vec![0usize; 2 * limit + 3];
    let mut rounds: Vec<Vec<usize>> = Vec::new();
    for d in 0..=limit {
        let di = d as isize;
        for k in (-di..=di).step_by(2) {
            let at = |k: isize| (k + off as isize) as usize;
            let down = k == -di || (k != di && v[at(k - 1)] < v[at(k + 1)]);
            let mut x = if down { v[at(k + 1)] } else { v[at(k - 1)] + 1 };
            let mut y = (x as isize - k) as usize;
            while x < n && y < m && a[x] == b[y] {
                x += 1;
                y += 1;
            }
            v[at(k)] = x;
            if x >= n && y >= m {
                rounds.push(v[off - d..=off + d].to_vec());
                return walk_back(&rounds, n, m);
            }
        }
        rounds.push(v[off - d..=off + d].to_vec());
    }
    whole()
}

/// The steps of the path that reached `(n, m)` after the rounds in
/// `rounds` (round `d` keeps diagonals `-d..=d`), in order.
fn walk_back(rounds: &[Vec<usize>], n: usize, m: usize) -> Vec<Step> {
    let mut out = Vec::with_capacity(n + m);
    let (mut x, mut y) = (n, m);
    for d in (1..rounds.len()).rev() {
        let di = d as isize;
        let k = x as isize - y as isize;
        let prev = &rounds[d - 1];
        // Round d-1 keeps diagonals -(d-1)..=(d-1), at k + d - 1.
        let at = |k: isize| prev[(k + di - 1) as usize];
        let down = k == -di || (k != di && at(k - 1) < at(k + 1));
        let pk = if down { k + 1 } else { k - 1 };
        let px = at(pk);
        let py = (px as isize - pk) as usize;
        // The change itself leads from (px, py) to (mx, my); the snake
        // after it, items kept, from there to (x, y).
        let (mx, my) = if down { (px, py + 1) } else { (px + 1, py) };
        while x > mx && y > my {
            out.push(Step::Keep);
            x -= 1;
            y -= 1;
        }
        out.push(if down { Step::Add } else { Step::Drop });
        (x, y) = (px, py);
    }
    // Round 0: a run of kept items from the start.
    out.extend(std::iter::repeat_n(Step::Keep, x));
    debug_assert_eq!(x, y);
    out.reverse();
    out
}

/// What became of a piece of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Same,
    Added,
    Removed,
}

/// A stretch of words inside a rewritten paragraph.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Piece {
    pub change: Change,
    pub text: String,
}

/// One paragraph of the comparison, in the order of the newer text, with
/// removed paragraphs where they stood in the older one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Paragraph {
    Same {
        text: String,
    },
    Added {
        text: String,
    },
    Removed {
        text: String,
    },
    /// The same paragraph rewritten: its pieces, in order.
    Changed {
        pieces: Vec<Piece>,
    },
}

/// Two texts compared: their paragraphs, and how many words came in and
/// went out, counted the way the manuscript counts its words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub paragraphs: Vec<Paragraph>,
    pub added_words: u64,
    pub removed_words: u64,
}

/// Paragraphs `before` and `after` compared, words counted with `words`.
pub(crate) fn compare(before: &[&str], after: &[&str], words: impl Fn(&str) -> u64) -> Comparison {
    let mut out = Comparison {
        paragraphs: Vec::new(),
        added_words: 0,
        removed_words: 0,
    };
    let (mut i, mut j) = (0, 0);
    let (mut gone, mut came): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    for step in steps(before, after, MAX_EDITS) {
        match step {
            Step::Keep => {
                pair_up(&gone, &came, &words, &mut out);
                gone.clear();
                came.clear();
                out.paragraphs.push(Paragraph::Same {
                    text: before[i].to_owned(),
                });
                i += 1;
                j += 1;
            }
            Step::Drop => {
                gone.push(before[i]);
                i += 1;
            }
            Step::Add => {
                came.push(after[j]);
                j += 1;
            }
        }
    }
    pair_up(&gone, &came, &words, &mut out);
    out
}

/// One run of paragraphs that went (`gone`) and came (`came`) between two
/// kept ones, put in `out`: those matched as rewritten as one changed
/// paragraph, each other one as removed or added, in the order they stood.
fn pair_up(gone: &[&str], came: &[&str], words: &impl Fn(&str) -> u64, out: &mut Comparison) {
    let pairs = matches(gone, came);
    let (mut i, mut j) = (0, 0);
    for (pi, pj) in pairs
        .into_iter()
        .chain(std::iter::once((gone.len(), came.len())))
    {
        for text in &gone[i..pi] {
            out.removed_words += words(text);
            out.paragraphs.push(Paragraph::Removed {
                text: (*text).to_owned(),
            });
        }
        for text in &came[j..pj] {
            out.added_words += words(text);
            out.paragraphs.push(Paragraph::Added {
                text: (*text).to_owned(),
            });
        }
        if pi < gone.len() && pj < came.len() {
            let pieces = word_pieces(gone[pi], came[pj]);
            for p in &pieces {
                match p.change {
                    Change::Added => out.added_words += words(&p.text),
                    Change::Removed => out.removed_words += words(&p.text),
                    Change::Same => {}
                }
            }
            out.paragraphs.push(Paragraph::Changed { pieces });
        }
        (i, j) = (pi + 1, pj + 1);
    }
}

/// The pairs `(gone, came)` of paragraphs that read alike, in order and
/// as many as can be: the longest common run where "alike" stands for
/// "equal". A run too large for that is paired in order instead, each
/// paragraph with the one at its place when they read alike.
fn matches(gone: &[&str], came: &[&str]) -> Vec<(usize, usize)> {
    if gone.is_empty() || came.is_empty() {
        return Vec::new();
    }
    let gone_bags: Vec<_> = gone.iter().map(|p| bag(p)).collect();
    let came_bags: Vec<_> = came.iter().map(|p| bag(p)).collect();
    let alike = |i: usize, j: usize| similar(&gone_bags[i], &came_bags[j]);
    let (n, m) = (gone.len(), came.len());
    if n.saturating_mul(m) > MAX_PAIRED {
        return (0..n.min(m))
            .filter(|&i| alike(i, i))
            .map(|i| (i, i))
            .collect();
    }
    // best[i][j]: most pairs among gone[i..] and came[j..].
    let mut best = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            best[i][j] = if alike(i, j) {
                best[i + 1][j + 1] + 1
            } else {
                best[i + 1][j].max(best[i][j + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if alike(i, j) && best[i][j] == best[i + 1][j + 1] + 1 {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if best[i + 1][j] >= best[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

/// The words of a paragraph with how often each comes, lowercased.
fn bag(text: &str) -> HashMap<String, u32> {
    let mut out = HashMap::new();
    for t in tokens(text) {
        if t.chars().any(char::is_alphanumeric) {
            *out.entry(t.to_lowercase()).or_insert(0) += 1;
        }
    }
    out
}

/// Whether two paragraphs share at least [`SIMILAR`] of their words.
fn similar(a: &HashMap<String, u32>, b: &HashMap<String, u32>) -> bool {
    let total: u32 = a.values().sum::<u32>() + b.values().sum::<u32>();
    if total == 0 {
        return false;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let common: u32 = small
        .iter()
        .map(|(w, c)| (*c).min(large.get(w).copied().unwrap_or(0)))
        .sum();
    f64::from(2 * common) >= SIMILAR * f64::from(total)
}

/// Whether `c` goes with the letter before it: a combining accent, as in
/// a decomposed "é".
fn combining(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE20}'..='\u{FE2F}'
    )
}

/// The kind of a character, for cutting a text into tokens.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    /// A letter or digit of a word written with spaces.
    Word,
    /// Blank space.
    Space,
    /// Anything else, and each character of a script written without
    /// spaces: a token of its own.
    Alone,
}

/// A text cut into tokens that put together give it back: words, runs of
/// blank space, and every other character on its own (a Chinese or
/// Japanese character counts as a word of its own).
pub(crate) fn tokens(text: &str) -> Vec<&str> {
    let class = |c: char| {
        if crate::manuscript::spaceless(c) {
            Class::Alone
        } else if c.is_alphanumeric() {
            Class::Word
        } else if c.is_whitespace() {
            Class::Space
        } else {
            Class::Alone
        }
    };
    let mut out = Vec::new();
    let mut start = 0;
    let mut last: Option<Class> = None;
    for (at, c) in text.char_indices() {
        let mut now = class(c);
        if now == Class::Alone && combining(c) && last == Some(Class::Word) {
            now = Class::Word;
        }
        let joins = matches!(
            (last, now),
            (Some(Class::Word), Class::Word) | (Some(Class::Space), Class::Space)
        );
        if !joins && at > start {
            out.push(&text[start..at]);
            start = at;
        }
        last = Some(now);
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// The words of `before` and `after`, one paragraph rewritten, lined up:
/// stretches kept, removed and added, in order. A blank between two
/// changes goes with them, so "a b" replaced by "c d" reads as one
/// stretch out and one in, not four pieces.
fn word_pieces(before: &str, after: &str) -> Vec<Piece> {
    let (a, b) = (tokens(before), tokens(after));
    let mut raw: Vec<(Change, &str)> = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    for step in steps(&a, &b, MAX_EDITS) {
        match step {
            Step::Keep => {
                raw.push((Change::Same, a[i]));
                i += 1;
                j += 1;
            }
            Step::Drop => {
                raw.push((Change::Removed, a[i]));
                i += 1;
            }
            Step::Add => {
                raw.push((Change::Added, b[j]));
                j += 1;
            }
        }
    }
    // A kept blank between two changes joins both sides of the change.
    let mut joined: Vec<(Change, &str)> = Vec::with_capacity(raw.len());
    for (at, &(change, text)) in raw.iter().enumerate() {
        let between = change == Change::Same
            && text.trim().is_empty()
            && at > 0
            && raw[at - 1].0 != Change::Same
            && raw.get(at + 1).is_some_and(|n| n.0 != Change::Same);
        if between {
            joined.push((Change::Removed, text));
            joined.push((Change::Added, text));
        } else {
            joined.push((change, text));
        }
    }
    // Inside each run of changes, what went first, then what came.
    let mut out: Vec<Piece> = Vec::new();
    let mut run: (String, String) = (String::new(), String::new());
    let flush = |run: &mut (String, String), out: &mut Vec<Piece>| {
        for (change, text) in [(Change::Removed, &mut run.0), (Change::Added, &mut run.1)] {
            if !text.is_empty() {
                out.push(Piece {
                    change,
                    text: std::mem::take(text),
                });
            }
        }
    };
    for (change, text) in joined {
        match change {
            Change::Removed => run.0.push_str(text),
            Change::Added => run.1.push_str(text),
            Change::Same => {
                flush(&mut run, &mut out);
                match out.last_mut() {
                    Some(p) if p.change == Change::Same => p.text.push_str(text),
                    _ => out.push(Piece {
                        change,
                        text: text.to_owned(),
                    }),
                }
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `b` rebuilt from `a` and the steps: proves the steps are right.
    fn rebuilt(a: &[char], b: &[char], steps: &[Step]) -> (Vec<char>, Vec<char>) {
        let (mut i, mut j) = (0, 0);
        let (mut from_a, mut from_b) = (Vec::new(), Vec::new());
        for s in steps {
            match s {
                Step::Keep => {
                    assert_eq!(a[i], b[j]);
                    from_a.push(a[i]);
                    from_b.push(b[j]);
                    i += 1;
                    j += 1;
                }
                Step::Drop => {
                    from_a.push(a[i]);
                    i += 1;
                }
                Step::Add => {
                    from_b.push(b[j]);
                    j += 1;
                }
            }
        }
        (from_a, from_b)
    }

    /// How many removals and additions `steps` makes.
    fn edits(steps: &[Step]) -> usize {
        steps.iter().filter(|s| **s != Step::Keep).count()
    }

    #[test]
    fn the_steps_turn_one_list_into_the_other_with_the_fewest_changes() {
        for (a, b, fewest) in [
            ("ABCABBA", "CBABAC", 5),
            ("", "abc", 3),
            ("abc", "", 3),
            ("abc", "abc", 0),
            ("abcd", "acbd", 2),
            ("kitten", "sitting", 5),
            ("a", "b", 2),
        ] {
            let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
            let s = steps(&a, &b, MAX_EDITS);
            assert_eq!(rebuilt(&a, &b, &s), (a.clone(), b.clone()));
            assert_eq!(edits(&s), fewest, "{a:?} → {b:?}");
        }
    }

    #[test]
    fn past_the_limit_the_middle_is_taken_out_and_written_anew() {
        let a: Vec<char> = "xabcdefy".chars().collect();
        let b: Vec<char> = "xbadcfey".chars().collect();
        let s = steps(&a, &b, 2);
        assert_eq!(rebuilt(&a, &b, &s), (a.clone(), b.clone()));
        // The common start and end stay; the six in between go and come.
        assert_eq!(s.first(), Some(&Step::Keep));
        assert_eq!(s.last(), Some(&Step::Keep));
        assert_eq!(edits(&s), 12);
    }

    #[test]
    fn tokens_keep_the_text_and_cut_it_into_words_blanks_and_marks() {
        let text = "Olá,  mundo! 我爱Rust cafe\u{301}.";
        let t = tokens(text);
        assert_eq!(t.concat(), text);
        assert_eq!(
            t,
            [
                "Olá",
                ",",
                "  ",
                "mundo",
                "!",
                " ",
                "我",
                "爱",
                "Rust",
                " ",
                "cafe\u{301}",
                "."
            ]
        );
    }

    /// The comparison's paragraphs as short labels, for tests.
    fn labels(c: &Comparison) -> Vec<String> {
        c.paragraphs
            .iter()
            .map(|p| match p {
                Paragraph::Same { text } => format!("= {text}"),
                Paragraph::Added { text } => format!("+ {text}"),
                Paragraph::Removed { text } => format!("- {text}"),
                Paragraph::Changed { pieces } => {
                    let parts: Vec<String> = pieces
                        .iter()
                        .map(|p| match p.change {
                            Change::Same => p.text.clone(),
                            Change::Added => format!("[+{}]", p.text),
                            Change::Removed => format!("[-{}]", p.text),
                        })
                        .collect();
                    format!("~ {}", parts.concat())
                }
            })
            .collect()
    }

    /// Words as spaces split them, for tests.
    fn count(text: &str) -> u64 {
        text.split_whitespace().count() as u64
    }

    #[test]
    fn a_rewritten_paragraph_shows_its_words_and_the_others_stay_whole() {
        let before = [
            "Introdução",
            "O estudo avaliou cem pacientes no hospital.",
            "Parágrafo que sai inteiro.",
            "Conclusão",
        ];
        let after = [
            "Introdução",
            "O estudo avaliou duzentos pacientes no hospital.",
            "Um parágrafo novo, sem nada em comum.",
            "Conclusão",
        ];
        let c = compare(&before, &after, count);
        assert_eq!(
            labels(&c),
            [
                "= Introdução",
                "~ O estudo avaliou [-cem][+duzentos] pacientes no hospital.",
                "- Parágrafo que sai inteiro.",
                "+ Um parágrafo novo, sem nada em comum.",
                "= Conclusão",
            ]
        );
        assert_eq!((c.added_words, c.removed_words), (1 + 7, 1 + 4));
    }

    #[test]
    fn a_blank_between_two_changed_words_joins_one_stretch() {
        let c = compare(
            &["um dois três quatro cinco seis"],
            &["um sete oito quatro cinco seis"],
            count,
        );
        assert_eq!(
            labels(&c),
            ["~ um [-dois três][+sete oito] quatro cinco seis"]
        );
    }

    #[test]
    fn rewritten_paragraphs_are_paired_with_the_one_they_most_resemble() {
        let before = ["alfa beta gama delta", "épsilon zeta eta teta"];
        let after = ["novo texto qualquer aqui", "épsilon zeta eta iota"];
        let c = compare(&before, &after, count);
        assert_eq!(
            labels(&c),
            [
                "- alfa beta gama delta",
                "+ novo texto qualquer aqui",
                "~ épsilon zeta eta [-teta][+iota]",
            ]
        );
    }

    #[test]
    fn identical_texts_have_no_change() {
        let c = compare(&["a b", "c"], &["a b", "c"], count);
        assert_eq!(labels(&c), ["= a b", "= c"]);
        assert_eq!((c.added_words, c.removed_words), (0, 0));
    }

    #[test]
    fn long_very_different_texts_still_answer() {
        // No word in common anywhere: every paragraph goes and comes.
        let before: Vec<String> = (0..3_000).map(|i| format!("antes a{i}")).collect();
        let after: Vec<String> = (0..3_000).map(|i| format!("depois b{i}")).collect();
        let (b, a): (Vec<&str>, Vec<&str>) = (
            before.iter().map(String::as_str).collect(),
            after.iter().map(String::as_str).collect(),
        );
        let started = std::time::Instant::now();
        let c = compare(&b, &a, count);
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert_eq!((c.removed_words, c.added_words), (6_000, 6_000));
    }
}
