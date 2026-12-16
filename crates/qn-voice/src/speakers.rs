//! Telling apart the voices on one channel (phase 20, deliverable 6b).
//!
//! A meeting's system sound carries everyone on the other end of the call
//! at once. To say which of them spoke a line, a model (see `voiceprint`,
//! feature `falantes`) turns the stretch of sound behind that line into a
//! voiceprint: a list of numbers that comes out alike for the same voice
//! and apart for different ones. [`Speakers`] then sorts the voiceprints as
//! they come, like a host at a party who has never been told anyone's name
//! but recognises a voice heard a minute ago: close enough to someone heard
//! before, it is them; too far from everyone, it is somebody new.
//!
//! The groups get numbers ("Outro 1", "Outro 2"…), never names: names are
//! the person's to give. Voiceprints identify people, so they live only in
//! memory, are wiped when dropped and are never written anywhere.

use zeroize::Zeroizing;

use crate::Result;

/// How alike two voiceprints must be (their cosine, from -1 to 1) to count
/// as the same voice. Set from the four-speaker recording the real model
/// is checked against in CI (`tests/voiceprint_real.rs`): every line of
/// 1.5 s or more went to its own speaker for any value from 0.45 to 0.55,
/// and 0.5 sits in the middle of that range.
pub const SAME_VOICE: f32 = 0.5;

/// Something that turns a stretch of 16 kHz mono speech into a voiceprint.
pub trait Voiceprinter: Send {
    /// The voiceprint of `pcm`, with length 1, or none when the stretch is
    /// too short to tell a voice by.
    fn voiceprint(&mut self, pcm: &[f32]) -> Result<Option<Zeroizing<Vec<f32>>>>;
}

/// One voice heard so far: the sum of its voiceprints, whose direction is
/// the voice's average.
struct Voice {
    sum: Zeroizing<Vec<f32>>,
}

impl Voice {
    /// How alike `print` (length 1) is to this voice: the cosine between it
    /// and the voice's average.
    fn likeness(&self, print: &[f32]) -> f32 {
        let norm = length(&self.sum);
        if norm == 0.0 {
            return -1.0;
        }
        dot(&self.sum, print) / norm
    }
}

/// The voices heard on one channel so far, numbered from 1 in the order
/// they first spoke.
pub struct Speakers {
    voices: Vec<Voice>,
    same: f32,
    max: u8,
}

impl Speakers {
    /// No voice heard yet; `same` is how alike two voiceprints must be to be
    /// one voice and `max` the most voices told apart (at least 1).
    pub fn new(same: f32, max: u8) -> Self {
        Self {
            voices: Vec::new(),
            same,
            max: max.max(1),
        }
    }

    /// Who spoke `print` (a voiceprint of length 1): the voice heard before
    /// that it is most like, when alike enough, or a new one. Returns the
    /// voice's number, from 1. The voice it joins moves a little towards it,
    /// so a voice is recognised by all it said, not only its first words.
    pub fn who(&mut self, print: &[f32]) -> u8 {
        let best = self
            .voices
            .iter()
            .enumerate()
            .map(|(i, v)| (i, v.likeness(print)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let full = self.voices.len() >= usize::from(self.max);
        let i = match best {
            Some((i, likeness)) if likeness >= self.same || full => i,
            _ => {
                self.voices.push(Voice {
                    sum: Zeroizing::new(vec![0.0; print.len()]),
                });
                self.voices.len() - 1
            }
        };
        for (s, p) in self.voices[i].sum.iter_mut().zip(print) {
            *s += p;
        }
        // At most `max` voices, and `max` fits in a u8.
        u8::try_from(i + 1).unwrap_or(self.max)
    }

    /// How many voices were heard (only the tests ask).
    #[cfg(test)]
    fn count(&self) -> usize {
        self.voices.len()
    }
}

/// The dot product of two lists of numbers.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The length of a list of numbers seen as a vector.
fn length(a: &[f32]) -> f32 {
    dot(a, a).sqrt()
}

/// `v` scaled to length 1; none when it has no length (or is not a number).
pub fn unit(mut v: Zeroizing<Vec<f32>>) -> Option<Zeroizing<Vec<f32>>> {
    let n = length(&v);
    if !n.is_finite() || n == 0.0 {
        return None;
    }
    v.iter_mut().for_each(|x| *x /= n);
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A voiceprint pointing mostly along axis `axis`, nudged by `wobble`
    /// along the next one, scaled to length 1.
    fn print(axis: usize, wobble: f32) -> Zeroizing<Vec<f32>> {
        let mut v = vec![0.0; 8];
        v[axis] = 1.0;
        v[(axis + 1) % 8] = wobble;
        unit(Zeroizing::new(v)).unwrap()
    }

    #[test]
    fn the_same_voice_gets_the_same_number_and_a_new_voice_the_next() {
        let mut s = Speakers::new(SAME_VOICE, 8);
        assert_eq!(s.who(&print(0, 0.0)), 1);
        assert_eq!(s.who(&print(0, 0.3)), 1);
        assert_eq!(s.who(&print(3, 0.0)), 2);
        assert_eq!(s.who(&print(0, -0.2)), 1);
        assert_eq!(s.who(&print(3, 0.4)), 2);
        assert_eq!(s.who(&print(6, 0.0)), 3);
        assert_eq!(s.count(), 3);
    }

    #[test]
    fn a_voice_just_short_of_alike_enough_is_someone_new() {
        // cos = 0.6 to the first: one voice at 0.5, two at 0.7.
        let a = unit(Zeroizing::new(vec![1.0, 0.0])).unwrap();
        let b = unit(Zeroizing::new(vec![0.6, 0.8])).unwrap();
        let mut loose = Speakers::new(0.5, 8);
        assert_eq!((loose.who(&a), loose.who(&b)), (1, 1));
        let mut strict = Speakers::new(0.7, 8);
        assert_eq!((strict.who(&a), strict.who(&b)), (1, 2));
    }

    #[test]
    fn past_the_most_voices_a_new_one_joins_the_closest() {
        let mut s = Speakers::new(0.9, 2);
        assert_eq!(s.who(&print(0, 0.0)), 1);
        assert_eq!(s.who(&print(4, 0.0)), 2);
        // Far from both, but no room: closest is voice 2 (axis 4 vs 5).
        assert_eq!(s.who(&print(4, 3.0)), 2);
        assert_eq!(s.count(), 2);
    }

    #[test]
    fn a_voice_is_recognised_by_all_it_said() {
        // The first print sits between two directions; later ones lean to
        // the second. Each stays near the running average, never a jump.
        let mut s = Speakers::new(0.7, 8);
        let first = unit(Zeroizing::new(vec![1.0, 1.0, 0.0])).unwrap();
        let second = unit(Zeroizing::new(vec![0.2, 1.0, 0.0])).unwrap();
        assert_eq!(s.who(&first), 1);
        assert_eq!(s.who(&second), 1);
        // Close enough to the average of the two (0.71), though only 0.47
        // from `first` alone.
        let third = unit(Zeroizing::new(vec![-0.3, 1.0, 0.0])).unwrap();
        assert!(dot(&first, &third) < 0.7);
        assert_eq!(s.who(&third), 1);
    }

    #[test]
    fn nothing_has_no_direction() {
        assert!(unit(Zeroizing::new(vec![0.0; 4])).is_none());
        assert!(unit(Zeroizing::new(vec![f32::NAN, 1.0])).is_none());
        let u = unit(Zeroizing::new(vec![3.0, 4.0])).unwrap();
        assert!((u[0] - 0.6).abs() < 1e-6 && (u[1] - 0.8).abs() < 1e-6);
    }
}
