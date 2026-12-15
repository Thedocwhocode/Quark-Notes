//! Link suggestions by meaning (phase 18, deliverable 5): the notes that
//! read most like a note and are not linked with it yet, found with the
//! passage vectors semantic search already keeps on this device. Nothing
//! is linked until the person accepts; a suggestion set aside stays
//! aside on this device.
//!
//! Like a librarian who, seeing the book you are reading, points at two
//! others on the same shelf that your notes never mention: you choose
//! whether to note them down.

use qn_semantic::knn;
use qn_store::NoteKind;
use serde::Serialize;

use crate::error::{CoreError, Result};
use crate::links::is_note_id;
use crate::semantic::excerpt;
use crate::workspace::{NoteSummary, Workspace};

/// The most notes suggested at once.
pub const MAX_RELATED: usize = 5;
/// How many standard deviations above the vault's mean a note's topic
/// must score to stand out as related, so that in a vault where every
/// note reads alike (one subject, one style) only the ones that read most
/// alike are suggested.
const STANDOUT: f32 = 2.0;
/// Below this many notes to compare with, the spread says little, and
/// only the model's floor decides.
const MIN_SPREAD: usize = 20;
/// How many notes, the closest in topic, are compared passage by passage.
const SHORTLIST: usize = 50;
/// How many of the note's passages are compared with each shortlisted
/// note's, spread evenly over a long note, so the work stays bounded.
const MAX_SOURCE_PASSAGES: usize = 64;

/// A note suggested as a link: the note, and the start of its passage
/// that reads most like the note it is suggested for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RelatedNote {
    pub note: NoteSummary,
    pub excerpt: String,
}

/// The link suggestions for a note, best first. `indexed` is false while
/// semantic search has not read the note's current text yet, so the list
/// cannot be worked out yet rather than being empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Related {
    pub notes: Vec<RelatedNote>,
    pub indexed: bool,
}

impl Workspace {
    /// Up to [`MAX_RELATED`] notes outside the trash that read like text
    /// note `id` by the vectors of `model` and are not linked with it yet,
    /// either way, in a text or by an arrow on a board, nor set aside for
    /// it on this device.
    ///
    /// In two steps, so a vault of 10,000 notes stays quick while the
    /// vault is held: every note is first compared by its topic (the mean
    /// of its passages), and only the notes whose topic stands out from
    /// the rest ([`STANDOUT`]) are kept, the closest [`SHORTLIST`] of
    /// them; those are then compared passage by passage, and a note is
    /// suggested when its best pair of passages reaches `floor` (the
    /// model's [`qn_semantic::Embedder::related_floor`]).
    pub fn related_notes(&mut self, id: &str, model: &str, floor: f32) -> Result<Related> {
        let row = self.store.note(id)?;
        if row.kind != NoteKind::Doc || row.trashed_at.is_some() {
            return Err(CoreError::Invalid("only a text note takes a link".into()));
        }
        // Until the note's current text has been read by this model, its
        // passages (if any) describe an older text: the list cannot be
        // worked out yet. Once read, a note with no passage (an empty
        // note, or one never written) has nothing to compare, and its
        // list is simply empty.
        if !self.store.semantic_current(id, model)? {
            return Ok(Related {
                notes: Vec::new(),
                indexed: false,
            });
        }
        self.load_vectors(model)?;
        let cache = self.vectors.as_ref().expect("loaded above");
        let Some(source) = cache.by_note.get(id).filter(|p| !p.is_empty()) else {
            return Ok(Related {
                notes: Vec::new(),
                indexed: true,
            });
        };
        let source = spread_evenly(source, MAX_SOURCE_PASSAGES);
        let Some(topic) = mean_of(&source, source[0].1.len()) else {
            return Ok(Related {
                notes: Vec::new(),
                indexed: true,
            });
        };
        // A note in the trash keeps its passages (it may come back): only
        // notes outside it are compared, so the spread is theirs. A note
        // edited since it was read is left out too, until it is read
        // again: its passages describe a text it no longer has, and must
        // neither be suggested nor shift the spread.
        let mut live = self.store.live_note_ids()?;
        for stale in self.store.semantic_stale(model)? {
            live.remove(&stale);
        }
        let topics: Vec<(&str, f32)> = cache
            .by_note
            .iter()
            .filter(|(other, _)| other.as_str() != id && live.contains(other.as_str()))
            .filter_map(|(other, passages)| {
                mean_of(passages, topic.len()).map(|m| (other.as_str(), knn::dot(&topic, &m)))
            })
            .collect();
        let mut leave_out = self.store.linked_either_way(id)?;
        leave_out.extend(self.store.dismissed_suggestions(id)?);
        let mut close: Vec<(&str, u32, f32)> = shortlist(&topics)
            .into_iter()
            .filter(|other| !leave_out.contains(*other))
            .take(SHORTLIST)
            .filter_map(|other| {
                let (seq, s) = best_pair(&source, &cache.by_note[other])?;
                (s >= floor).then_some((other, seq, s))
            })
            .collect();
        close.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(b.0)));
        let picked: Vec<(String, u32)> = close
            .into_iter()
            .take(MAX_RELATED)
            .map(|(other, seq, _)| (other.to_owned(), seq))
            .collect();
        let mut notes = Vec::with_capacity(picked.len());
        for (other, seq) in picked {
            let passage = self
                .store
                .chunk_text(&other, model, seq)?
                .unwrap_or_default();
            notes.push(RelatedNote {
                note: self.store.note(&other)?.into(),
                excerpt: excerpt(&passage),
            });
        }
        Ok(Related {
            notes,
            indexed: true,
        })
    }

    /// Stops suggesting note `other` as a link for note `id` on this
    /// device (the "Dispensar" button). Refused when either is not a note
    /// id or `id` is not in the vault.
    pub fn dismiss_related(&mut self, id: &str, other: &str) -> Result<()> {
        if id == other || !is_note_id(id) || !is_note_id(other) {
            return Err(CoreError::Invalid("not a note to set aside".into()));
        }
        self.store.note(id)?;
        Ok(self.store.dismiss_suggestion(id, other)?)
    }
}

/// At most `max` of `passages`, spread evenly from the first to the last,
/// so a long note is read across, not only from its start.
fn spread_evenly(passages: &[(u32, Vec<f32>)], max: usize) -> Vec<(u32, Vec<f32>)> {
    if passages.len() <= max {
        return passages.to_vec();
    }
    (0..max)
        .map(|i| passages[i * passages.len() / max].clone())
        .collect()
}

/// The topic of a note: the mean of its passages of length `dim`, scaled
/// to length 1; none when it has no such passage.
fn mean_of(passages: &[(u32, Vec<f32>)], dim: usize) -> Option<Vec<f32>> {
    let mut sum = vec![0.0; dim];
    let mut any = false;
    for (_, v) in passages.iter().filter(|(_, v)| v.len() == dim) {
        sum.iter_mut().zip(v).for_each(|(s, x)| *s += x);
        any = true;
    }
    any.then(|| {
        knn::normalize(&mut sum);
        sum
    })
}

/// The best match between one of `source`'s passages and one of
/// `passages`: the passage of `passages` and the score, or none when
/// either has no passage of the same length.
fn best_pair(source: &[(u32, Vec<f32>)], passages: &[(u32, Vec<f32>)]) -> Option<(u32, f32)> {
    passages
        .iter()
        .flat_map(|(seq, v)| {
            source
                .iter()
                .filter(move |(_, s)| s.len() == v.len())
                .map(move |(_, s)| (*seq, knn::dot(s, v)))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// The notes of `topics` (id, topic score) worth comparing passage by
/// passage, closest first (ties by id, so the same vault always gives the
/// same list): all of them in a small vault, and in a larger one only
/// those [`STANDOUT`] deviations above the mean.
fn shortlist<'a>(topics: &[(&'a str, f32)]) -> Vec<&'a str> {
    // Above the bar strictly: in a vault where every note scores the
    // same, none stands out.
    let bar = (topics.len() >= MIN_SPREAD).then(|| {
        let n = topics.len() as f32;
        let mean = topics.iter().map(|t| t.1).sum::<f32>() / n;
        let var = topics.iter().map(|t| (t.1 - mean).powi(2)).sum::<f32>() / n;
        mean + STANDOUT * var.sqrt()
    });
    let mut kept: Vec<&(&str, f32)> = topics
        .iter()
        .filter(|t| bar.is_none_or(|bar| t.1 > bar))
        .collect();
    kept.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    kept.into_iter().map(|t| t.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_pair_of_passages_decides() {
        let source = vec![(0, vec![1.0, 0.0]), (1, vec![0.0, 1.0])];
        let other = vec![(0, vec![0.6, 0.8]), (1, vec![-1.0, 0.0])];
        assert_eq!(best_pair(&source, &other), Some((0, 0.8)));
        // A vector of another length (another model) is never compared.
        assert_eq!(best_pair(&source, &[(0, vec![1.0, 0.0, 0.0])]), None);
    }

    #[test]
    fn a_small_vault_compares_every_note_closest_first() {
        let topics = [("b", 0.9), ("a", 0.9), ("c", 0.1)];
        assert_eq!(shortlist(&topics), vec!["a", "b", "c"]);
    }

    #[test]
    fn in_a_large_vault_only_what_stands_out_is_compared() {
        // Thirty notes alike in topic at 0.85, one at 0.95: only the one
        // that stands out goes on to be compared passage by passage.
        let ids: Vec<String> = (0..30).map(|i| format!("n{i:02}")).collect();
        let mut topics: Vec<(&str, f32)> = ids.iter().map(|i| (i.as_str(), 0.85)).collect();
        topics[7].1 = 0.95;
        assert_eq!(shortlist(&topics), vec!["n07"]);
        // Every note alike: none stands out.
        topics[7].1 = 0.85;
        assert!(shortlist(&topics).is_empty());
    }

    #[test]
    fn a_note_s_topic_is_the_mean_of_its_passages() {
        let passages = vec![
            (0, vec![1.0, 0.0]),
            (1, vec![0.0, 1.0]),
            (2, vec![1.0, 0.0, 0.0]),
        ];
        let m = mean_of(&passages, 2).unwrap();
        assert!((m[0] - m[1]).abs() < 1e-6 && (knn::dot(&m, &m) - 1.0).abs() < 1e-5);
        assert_eq!(mean_of(&passages[2..], 2), None);
    }

    #[test]
    fn a_long_note_is_read_across_not_only_from_its_start() {
        let passages: Vec<(u32, Vec<f32>)> = (0..10).map(|i| (i, vec![1.0])).collect();
        let seqs: Vec<u32> = spread_evenly(&passages, 4).iter().map(|p| p.0).collect();
        assert_eq!(seqs, vec![0, 2, 5, 7]);
        assert_eq!(spread_evenly(&passages, 20).len(), 10);
    }
}
