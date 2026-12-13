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
//! Everything is bounded, so a comparison of two long, very different
//! texts still answers quickly and in little memory: the whole comparison
//! may do at most [`WORK`] steps of its inner loops, and lining up one
//! rewritten paragraph's words at most [`PAIR_WORK`] of them; past
//! [`MAX_EDITS`] changes a stretch is given as taken out whole and written
//! anew; only runs of at most [`MAX_PAIRED`] pairs are matched one with
//! another; and a paragraph of more than [`MAX_TOKENS`] tokens is never
//! weighed word by word. Whatever runs out, the answer stays right, only
//! coarser: paragraphs shown removed and added whole instead of marked up.

use std::collections::HashMap;
use std::ops::Range;

use serde::Serialize;

/// Most changes a stretch is lined up with, item by item: past this, the
/// stretch is given as all removed, then all added.
pub(crate) const MAX_EDITS: usize = 2_000;

/// Largest run of removed paragraphs times added paragraphs whose best
/// pairing is looked for; a larger run pairs them in order instead.
const MAX_PAIRED: usize = 10_000;

/// Most steps one whole comparison may take, all its parts together (the
/// paragraphs lined up, the pairs weighed, the words of each pair lined
/// up): about a fifth of a second of work. Once spent, what is left is
/// shown coarse.
const WORK: usize = 20_000_000;

/// Most of [`WORK`] lining up the words of one rewritten paragraph may
/// take, so one huge pair can't leave the others with nothing.
const PAIR_WORK: usize = 2_000_000;

/// Most tokens (words, blanks, marks) a paragraph may have to be weighed
/// against another and lined up word by word; a longer one is shown
/// removed or added whole. Keeps the memory of a pair small too.
const MAX_TOKENS: usize = MAX_EDITS * 32;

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

/// Takes one step of the work left in `work`; false once none is left.
fn spend(work: &mut usize) -> bool {
    match work.checked_sub(1) {
        Some(left) => {
            *work = left;
            true
        }
        None => false,
    }
}

/// The shortest list of steps that turns `a` into `b`: the common start
/// and end are kept as they are, and the middle is lined up with Myers'
/// diff when it takes at most `max_edits` removals and additions and the
/// steps left in `work` (each comparison of two items is one); past that,
/// the middle is given as all of it removed, then all of it added. The
/// steps taken come off `work`.
///
/// Each round `d` holds, per diagonal `k` (`x - y`), how far into `a` a
/// path of `d` changes reaches; the rounds are kept, `-d..=d` each (memory
/// in `d²`, not in the lengths), to walk the path back once it arrives.
pub(crate) fn steps<T: PartialEq>(
    a: &[T],
    b: &[T],
    max_edits: usize,
    work: &mut usize,
) -> Vec<Step> {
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
    out.extend(middle(mid_a, mid_b, max_edits, work));
    out.extend(std::iter::repeat_n(Step::Keep, tail));
    out
}

/// [`steps`] for lists with no common start or end.
fn middle<T: PartialEq>(a: &[T], b: &[T], max_edits: usize, work: &mut usize) -> Vec<Step> {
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
            if !spend(work) {
                return whole();
            }
            let at = |k: isize| (k + off as isize) as usize;
            let down = k == -di || (k != di && v[at(k - 1)] < v[at(k + 1)]);
            let mut x = if down { v[at(k + 1)] } else { v[at(k - 1)] + 1 };
            let mut y = (x as isize - k) as usize;
            while x < n && y < m && a[x] == b[y] {
                if !spend(work) {
                    return whole();
                }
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

/// `a` and `b` with each distinct text replaced by a number, the same
/// number for the same text on both sides: lined up as numbers, two items
/// compare in one step however long they are.
fn numbered<'t>(a: &[&'t str], b: &[&'t str]) -> (Vec<u32>, Vec<u32>) {
    let mut seen: HashMap<&'t str, u32> = HashMap::new();
    let mut number = |t: &'t str| {
        let next = u32::try_from(seen.len()).unwrap_or(u32::MAX);
        *seen.entry(t).or_insert(next)
    };
    let a = a.iter().map(|t| number(t)).collect();
    let b = b.iter().map(|t| number(t)).collect();
    (a, b)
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

/// Paragraphs `before` and `after` compared. `words` gives a paragraph's
/// words as the manuscript counts them, each as its byte range in the
/// paragraph, in order: a word counts as changed when a change touches
/// it, read in its own paragraph (a word inside a code block is no word,
/// whichever piece of it changed).
pub(crate) fn compare(
    before: &[&str],
    after: &[&str],
    words: impl Fn(&str) -> Vec<Range<usize>>,
) -> Comparison {
    let mut out = Comparison {
        paragraphs: Vec::new(),
        added_words: 0,
        removed_words: 0,
    };
    let mut work = WORK;
    let (a, b) = numbered(before, after);
    let (mut i, mut j) = (0, 0);
    let (mut gone, mut came): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    for step in steps(&a, &b, MAX_EDITS, &mut work) {
        match step {
            Step::Keep => {
                pair_up(&gone, &came, &words, &mut out, &mut work);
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
    pair_up(&gone, &came, &words, &mut out, &mut work);
    out
}

/// One run of paragraphs that went (`gone`) and came (`came`) between two
/// kept ones, put in `out`: those matched as rewritten as one changed
/// paragraph, each other one as removed or added, in the order they stood.
fn pair_up(
    gone: &[&str],
    came: &[&str],
    words: &impl Fn(&str) -> Vec<Range<usize>>,
    out: &mut Comparison,
    work: &mut usize,
) {
    let pairs = matches(gone, came, work);
    let (mut i, mut j) = (0, 0);
    for (pi, pj) in pairs
        .into_iter()
        .chain(std::iter::once((gone.len(), came.len())))
    {
        for text in &gone[i..pi] {
            out.removed_words += words(text).len() as u64;
            out.paragraphs.push(Paragraph::Removed {
                text: (*text).to_owned(),
            });
        }
        for text in &came[j..pj] {
            out.added_words += words(text).len() as u64;
            out.paragraphs.push(Paragraph::Added {
                text: (*text).to_owned(),
            });
        }
        if pi < gone.len() && pj < came.len() {
            let r = rewrite(gone[pi], came[pj], work);
            out.removed_words += touched(&words(gone[pi]), &r.gone);
            out.added_words += touched(&words(came[pj]), &r.came);
            out.paragraphs.push(Paragraph::Changed { pieces: r.pieces });
        }
        (i, j) = (pi + 1, pj + 1);
    }
}

/// How many of `words` (byte ranges, in order) any of `changed` (byte
/// ranges, in order, apart) touches.
fn touched(words: &[Range<usize>], changed: &[Range<usize>]) -> u64 {
    let mut at = 0;
    let mut out = 0;
    for w in words {
        while at < changed.len() && changed[at].end <= w.start {
            at += 1;
        }
        if at < changed.len() && changed[at].start < w.end {
            out += 1;
        }
    }
    out
}

/// The pairs `(gone, came)` of paragraphs that read alike, in order and
/// as many as can be: the longest common run where "alike" stands for
/// "equal". A run too large for that is paired in order instead, each
/// paragraph with the one at its place when they read alike. Each pair
/// weighed costs `work` the words of its smaller side; once `work` is
/// spent, no other pair reads alike.
fn matches(gone: &[&str], came: &[&str], work: &mut usize) -> Vec<(usize, usize)> {
    if gone.is_empty() || came.is_empty() {
        return Vec::new();
    }
    let gone_bags: Vec<_> = gone.iter().map(|p| Bag::of(p)).collect();
    let came_bags: Vec<_> = came.iter().map(|p| Bag::of(p)).collect();
    let mut alike = |i: usize, j: usize| match (&gone_bags[i], &came_bags[j]) {
        (Some(a), Some(b)) => a.alike(b, work),
        _ => false,
    };
    let (n, m) = (gone.len(), came.len());
    if n.saturating_mul(m) > MAX_PAIRED {
        return (0..n.min(m))
            .filter(|&i| alike(i, i))
            .map(|i| (i, i))
            .collect();
    }
    // Each pair weighed once: `is[i * m + j]`, gone[i] reads like came[j].
    let mut is = vec![false; n * m];
    for i in 0..n {
        for j in 0..m {
            is[i * m + j] = alike(i, j);
        }
    }
    let alike = |i: usize, j: usize| is[i * m + j];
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

/// The words of a paragraph with how often each comes, lowercased, and
/// how many there are in all (counted once, not at every weighing).
struct Bag {
    words: HashMap<String, u32>,
    total: u32,
    /// The bytes of all the distinct words, summed once: walking the bag
    /// hashes each of them, so this is what a walk costs.
    bytes: usize,
}

impl Bag {
    /// The bag of paragraph `text`, or none when it has more than
    /// [`MAX_TOKENS`] tokens: so long a paragraph is never weighed.
    fn of(text: &str) -> Option<Self> {
        let mut words: HashMap<String, u32> = HashMap::new();
        let mut total = 0u32;
        for (seen, t) in token_iter(text).enumerate() {
            if seen >= MAX_TOKENS {
                return None;
            }
            if t.chars().any(char::is_alphanumeric) {
                *words.entry(t.to_lowercase()).or_insert(0) += 1;
                total += 1;
            }
        }
        let bytes = words.keys().map(String::len).sum();
        Some(Self {
            words,
            total,
            bytes,
        })
    }

    /// Whether the two paragraphs share at least [`SIMILAR`] of their
    /// words. Two bags too far apart in size can't, and are told so at
    /// once; otherwise the bag with fewer bytes of words is walked, at the
    /// cost of those bytes in `work` (each word is hashed whole, so one
    /// very long word costs as much as its length), and with too little
    /// left they don't read alike.
    fn alike(&self, other: &Self, work: &mut usize) -> bool {
        let total = f64::from(self.total) + f64::from(other.total);
        let most = f64::from(self.total.min(other.total));
        if total == 0.0 || 2.0 * most < SIMILAR * total {
            return false;
        }
        let (small, large) = if self.bytes <= other.bytes {
            (self, other)
        } else {
            (other, self)
        };
        match work.checked_sub(small.bytes) {
            Some(left) => *work = left,
            None => return false,
        }
        let common: u32 = small
            .words
            .iter()
            .map(|(w, c)| (*c).min(large.words.get(w).copied().unwrap_or(0)))
            .sum();
        2.0 * f64::from(common) >= SIMILAR * total
    }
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
/// Japanese character counts as a word of its own). One at a time, so a
/// caller can stop counting them early.
fn token_iter(text: &str) -> impl Iterator<Item = &str> {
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
    let mut chars = text.char_indices().peekable();
    std::iter::from_fn(move || {
        let (start, first) = chars.next()?;
        let mut last = class(first);
        while let Some(&(at, c)) = chars.peek() {
            let mut now = class(c);
            if now == Class::Alone && combining(c) && last == Class::Word {
                now = Class::Word;
            }
            let joins = matches!(
                (last, now),
                (Class::Word, Class::Word) | (Class::Space, Class::Space)
            );
            if !joins {
                return Some(&text[start..at]);
            }
            last = now;
            chars.next();
        }
        Some(&text[start..])
    })
}

/// [`token_iter`] all at once.
#[cfg(test)]
pub(crate) fn tokens(text: &str) -> Vec<&str> {
    token_iter(text).collect()
}

/// One paragraph rewritten, lined up: its pieces, and the byte ranges of
/// the old text that went (`gone`) and of the new text that came
/// (`came`), in order and apart, for counting the words they touch.
struct Rewrite {
    pieces: Vec<Piece>,
    gone: Vec<Range<usize>>,
    came: Vec<Range<usize>>,
}

/// Adds `at` to the ranges in `out`, joined to the last one when it
/// follows it at once.
fn note_range(out: &mut Vec<Range<usize>>, at: Range<usize>) {
    match out.last_mut() {
        Some(last) if last.end == at.start => last.end = at.end,
        _ => out.push(at),
    }
}

/// The words of `before` and `after`, one paragraph rewritten, lined up:
/// stretches kept, removed and added, in order, taking at most
/// [`PAIR_WORK`] of the steps left in `work`. A blank between two changes
/// goes with them, so "a b" replaced by "c d" reads as one stretch out and
/// one in, not four pieces. A side with more than [`MAX_TOKENS`] tokens is
/// not cut up at all: the whole text went and the whole text came.
fn rewrite(before: &str, after: &str, work: &mut usize) -> Rewrite {
    let cut = |text| {
        let t: Vec<&str> = token_iter(text).take(MAX_TOKENS + 1).collect();
        (t.len() <= MAX_TOKENS).then_some(t)
    };
    let (Some(a), Some(b)) = (cut(before), cut(after)) else {
        return Rewrite {
            pieces: vec![
                Piece {
                    change: Change::Removed,
                    text: before.to_owned(),
                },
                Piece {
                    change: Change::Added,
                    text: after.to_owned(),
                },
            ],
            // The whole of each side, as the one range changed.
            gone: std::iter::once(0..before.len()).collect(),
            came: std::iter::once(0..after.len()).collect(),
        };
    };
    let (na, nb) = numbered(&a, &b);
    let mut mine = (*work).min(PAIR_WORK);
    let had = mine;
    let lined = steps(&na, &nb, MAX_EDITS, &mut mine);
    *work -= had - mine;
    let mut raw: Vec<(Change, &str)> = Vec::with_capacity(lined.len());
    let (mut gone, mut came) = (Vec::new(), Vec::new());
    let (mut i, mut j, mut at_a, mut at_b) = (0, 0, 0, 0);
    for step in lined {
        match step {
            Step::Keep => {
                raw.push((Change::Same, a[i]));
                at_a += a[i].len();
                at_b += b[j].len();
                i += 1;
                j += 1;
            }
            Step::Drop => {
                raw.push((Change::Removed, a[i]));
                note_range(&mut gone, at_a..at_a + a[i].len());
                at_a += a[i].len();
                i += 1;
            }
            Step::Add => {
                raw.push((Change::Added, b[j]));
                note_range(&mut came, at_b..at_b + b[j].len());
                at_b += b[j].len();
                j += 1;
            }
        }
    }
    Rewrite {
        pieces: pieces(&raw),
        gone,
        came,
    }
}

/// The tokens of a rewritten paragraph, each kept, removed or added, put
/// together in pieces: a kept blank between two changes joins both sides
/// of the change, and inside each run of changes what went comes first,
/// then what came.
fn pieces(raw: &[(Change, &str)]) -> Vec<Piece> {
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
            let s = steps(&a, &b, MAX_EDITS, &mut { usize::MAX });
            assert_eq!(rebuilt(&a, &b, &s), (a.clone(), b.clone()));
            assert_eq!(edits(&s), fewest, "{a:?} → {b:?}");
        }
    }

    #[test]
    fn past_the_limit_the_middle_is_taken_out_and_written_anew() {
        let a: Vec<char> = "xabcdefy".chars().collect();
        let b: Vec<char> = "xbadcfey".chars().collect();
        let s = steps(&a, &b, 2, &mut { usize::MAX });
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
    /// The paragraphs of a side made in the test, borrowed as the
    /// comparison takes them.
    fn borrowed(side: &[String]) -> Vec<&str> {
        side.iter().map(String::as_str).collect()
    }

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

    /// Words as spaces split them, each as its byte range, for tests.
    fn count(text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut start = None;
        for (at, c) in text
            .char_indices()
            .chain(std::iter::once((text.len(), ' ')))
        {
            if c.is_whitespace() {
                if let Some(from) = start.take() {
                    out.push(from..at);
                }
            } else if start.is_none() {
                start = Some(at);
            }
        }
        out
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
        let (b, a) = (borrowed(&before), borrowed(&after));
        let started = std::time::Instant::now();
        let c = compare(&b, &a, count);
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert_eq!((c.removed_words, c.added_words), (6_000, 6_000));
    }

    #[test]
    fn past_the_work_left_the_middle_is_taken_out_and_written_anew() {
        let a: Vec<char> = "xabcdefy".chars().collect();
        let b: Vec<char> = "xbadcfey".chars().collect();
        let mut work = 3;
        let s = steps(&a, &b, MAX_EDITS, &mut work);
        assert_eq!(rebuilt(&a, &b, &s), (a.clone(), b.clone()));
        assert_eq!(edits(&s), 12);
        assert_eq!(work, 0);
    }

    #[test]
    fn a_word_counts_as_changed_in_its_own_paragraph() {
        // Inside a code block the manuscript counts no word, whichever
        // piece of the block changed; in prose the same edit is one out
        // and one in. The marks still show what changed.
        let words = |t: &str| crate::manuscript::word_spans(t);
        let code = compare(
            &["```\nlet old = 1;\n```"],
            &["```\nlet new = 1;\n```"],
            words,
        );
        assert_eq!(labels(&code), ["~ ```\nlet [-old][+new] = 1;\n```"]);
        assert_eq!((code.added_words, code.removed_words), (0, 0));
        let prose = compare(&["let old = 1;"], &["let new = 1;"], words);
        assert_eq!((prose.added_words, prose.removed_words), (1, 1));
        // A word changed in part ("e-mail" to "e-mails") is one word.
        let part = compare(&["mande o e-mail hoje"], &["mande os e-mails hoje"], words);
        assert_eq!((part.added_words, part.removed_words), (2, 2));
    }

    #[test]
    fn weighing_two_paragraphs_costs_the_bytes_of_the_shorter_words() {
        // One very long word costs its length, not one step: a paragraph
        // of it weighed against many short ones spends the work allowed.
        let long = Bag::of(&"w".repeat(100_000)).unwrap();
        let short = Bag::of("w").unwrap();
        let mut work = WORK;
        assert!(long.alike(&long, &mut work));
        assert_eq!(WORK - work, 100_000);
        // Against a short word, the short one is walked: one byte.
        let mut work = WORK;
        assert!(!long.alike(&short, &mut work));
        assert_eq!(WORK - work, 1);
        // With too little work left, the long one is not walked at all.
        let mut work = 10;
        assert!(!long.alike(&long, &mut work));
        assert_eq!(work, 10);
    }

    #[test]
    fn only_the_words_a_change_touches_are_counted() {
        assert_eq!(
            touched(&[0..3, 4..7, 8..11], std::slice::from_ref(&(5..6))),
            1
        );
        assert_eq!(
            touched(&[0..3, 4..7, 8..11], std::slice::from_ref(&(2..9))),
            3
        );
        assert_eq!(touched(&[0..3, 4..7], std::slice::from_ref(&(3..4))), 0);
        assert_eq!(touched(&[], std::slice::from_ref(&(0..9))), 0);
    }

    #[test]
    fn a_huge_paragraph_beside_many_small_ones_answers_at_once() {
        // One paragraph of many distinct words against ten thousand short
        // ones: told apart by their sizes, not weighed one by one.
        let big: String = (0..30_000).map(|i| format!("w{i} ")).collect();
        let small = vec!["z"; 10_000];
        let started = std::time::Instant::now();
        let c = compare(&[big.as_str()], &small, count);
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
        assert_eq!((c.removed_words, c.added_words), (30_000, 10_000));
    }

    #[test]
    fn paragraphs_too_long_to_weigh_go_and_come_whole() {
        // Two long paragraphs sharing one word: each has more tokens than
        // are ever lined up, so each stays whole, cut into no tokens.
        let mut before = String::from("a ");
        before.push_str(&"!".repeat(MAX_TOKENS * 2));
        before.push_str(" cat");
        let mut after = String::from("a ");
        after.push_str(&"?".repeat(MAX_TOKENS * 2));
        after.push_str(" dog");
        let c = compare(&[before.as_str()], &[after.as_str()], count);
        assert_eq!(c.paragraphs.len(), 2);
        assert!(matches!(&c.paragraphs[0], Paragraph::Removed { .. }));
        assert!(matches!(&c.paragraphs[1], Paragraph::Added { .. }));
        // Lined up directly, the pair is given whole as well.
        let mut work = WORK;
        let r = rewrite(&before, &after, &mut work);
        assert_eq!(r.pieces.len(), 2);
        assert_eq!(
            (r.gone.as_slice(), r.came.as_slice()),
            (
                std::slice::from_ref(&(0..before.len())),
                std::slice::from_ref(&(0..after.len()))
            )
        );
        assert_eq!(work, WORK);
    }

    #[test]
    fn weighing_many_alike_sized_paragraphs_stops_at_the_work_allowed() {
        // A hundred paragraphs against a hundred, each of thousands of
        // words, none in common: weighing every pair would take far more
        // than the comparison may, so it stops and shows them whole.
        let side = |p: char| -> Vec<String> {
            (0..100)
                .map(|i| (0..5_000).map(|k| format!("{p}{i}x{k} ")).collect())
                .collect()
        };
        let (before, after) = (side('a'), side('b'));
        let (b, a) = (borrowed(&before), borrowed(&after));
        let mut work = WORK;
        assert!(matches(&b, &a, &mut work).is_empty());
        assert!(work < 5_000, "the work allowed was spent: {work} left");
        let started = std::time::Instant::now();
        let c = compare(&b, &a, count);
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        assert_eq!((c.removed_words, c.added_words), (500_000, 500_000));
    }
}
