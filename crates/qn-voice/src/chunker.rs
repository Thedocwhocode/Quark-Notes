//! Cutting a live recording into pieces at the pauses.
//!
//! Whisper reads in pieces, not as a stream. A good stenographer waits for
//! the speaker to take a breath before writing the sentence down; the
//! chunker does the same: it lets sound pile up and hands over a piece
//! when it hears a pause, or when the speaker has gone on too long without
//! one (then it cuts at the quietest moment it can find). Pieces that are
//! all silence are dropped, because Whisper invents words in silence.

use crate::audio::{Pcm, RATE, rms};
use zeroize::Zeroize;

/// Below this loudness a stretch counts as silence.
pub const QUIET: f32 = 0.01;
/// Frames of 20 ms, the unit loudness is measured in.
const FRAME: usize = RATE as usize / 50;

/// Whether any 20 ms of `pcm` is loud enough to hold speech. Below that,
/// Whisper has nothing to hear and only makes words up.
pub fn audible(pcm: &[f32]) -> bool {
    pcm.chunks(FRAME).any(|f| rms(f) >= QUIET)
}

/// How many samples at 16 kHz make `n` milliseconds.
const fn ms(n: u64) -> usize {
    (n * RATE as u64 / 1000) as usize
}

pub struct Chunker {
    buf: Vec<f32>,
    /// A piece is never shorter than this, unless it is the last one.
    min: usize,
    /// Nor longer than this.
    max: usize,
    /// How long a pause has to be to end a piece.
    pause: usize,
}

impl Default for Chunker {
    fn default() -> Self {
        Self::new(ms(2_500), ms(20_000), ms(600))
    }
}

impl Chunker {
    /// Lengths in samples at 16 kHz.
    pub fn new(min: usize, max: usize, pause: usize) -> Self {
        let pause = pause.max(FRAME);
        let max = max.max(min + pause).max(FRAME * 4);
        Self {
            buf: Vec::with_capacity(max),
            min,
            max,
            pause,
        }
    }

    /// How much sound is waiting, in milliseconds.
    pub fn pending_ms(&self) -> u64 {
        self.buf.len() as u64 * 1000 / u64::from(RATE)
    }

    /// Adds 16 kHz mono samples; returns the pieces that are ready.
    pub fn push(&mut self, samples: &[f32]) -> Vec<Pcm> {
        self.buf.extend_from_slice(samples);
        let mut ready = Vec::new();
        loop {
            if self.buf.len() >= self.max {
                let cut = self.quietest_cut();
                ready.extend(self.take(cut));
            } else if self.buf.len() >= self.min.max(self.pause)
                && rms(&self.buf[self.buf.len() - self.pause..]) < QUIET
            {
                let all = self.buf.len();
                ready.extend(self.take(all));
                break;
            } else {
                break;
            }
        }
        ready
    }

    /// The rest of the recording, when it stops.
    pub fn finish(&mut self) -> Option<Pcm> {
        let all = self.buf.len();
        self.take(all)
    }

    /// Where to cut a piece that reached the maximum: the quietest frame
    /// in its second half, so a word is not split if it can be helped.
    fn quietest_cut(&self) -> usize {
        let end = self.max.min(self.buf.len());
        let start = (end / 2) / FRAME * FRAME;
        (start..end.saturating_sub(FRAME))
            .step_by(FRAME)
            .min_by(|&a, &b| rms(&self.buf[a..a + FRAME]).total_cmp(&rms(&self.buf[b..b + FRAME])))
            .map_or(end, |at| at + FRAME)
    }

    /// Takes the first `n` samples as a piece; `None` (and the samples zeroed) when the
    /// piece holds nothing loud enough to be speech.
    fn take(&mut self, n: usize) -> Option<Pcm> {
        let rest = self.buf.split_off(n);
        let piece = std::mem::replace(&mut self.buf, rest);
        if audible(&piece) {
            Some(Pcm::new(piece))
        } else {
            let mut piece = piece;
            piece.zeroize();
            None
        }
    }
}

impl Drop for Chunker {
    fn drop(&mut self) {
        self.buf.zeroize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_faint_hum_is_not_audible_but_speech_is() {
        let hum: Vec<f32> = (0..16_000)
            .map(|i| 0.003 * (2.0 * std::f32::consts::PI * 50.0 * i as f32 / 16_000.0).sin())
            .collect();
        assert!(!audible(&hum));
        assert!(!audible(&[]));
        assert!(audible(&speech(300)));
    }

    fn speech(ms_: u64) -> Vec<f32> {
        (0..ms(ms_))
            .map(|i| 0.3 * ((i as f32) * 0.07).sin())
            .collect()
    }

    fn silence(ms_: u64) -> Vec<f32> {
        vec![0.0; ms(ms_)]
    }

    #[test]
    fn a_pause_after_enough_speech_hands_over_a_piece() {
        let mut c = Chunker::default();
        assert!(c.push(&speech(3_000)).is_empty());
        let ready = c.push(&silence(700));
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].duration_ms(), 3_700);
        assert_eq!(c.pending_ms(), 0);
    }

    #[test]
    fn a_short_breath_does_not_end_a_piece_too_early() {
        let mut c = Chunker::default();
        assert!(c.push(&speech(1_000)).is_empty());
        assert!(c.push(&silence(700)).is_empty(), "under the minimum length");
        assert_eq!(c.pending_ms(), 1_700);
    }

    #[test]
    fn nonstop_speech_is_cut_at_the_quietest_moment() {
        let mut c = Chunker::default();
        let mut s = speech(12_000);
        s.extend(vec![0.001; ms(100)]);
        s.extend(speech(9_000));
        let ready = c.push(&s);
        assert_eq!(ready.len(), 1);
        let d = ready[0].duration_ms();
        assert!((12_000..=12_120).contains(&d), "cut at {d} ms");
        assert!(c.pending_ms() > 8_000);
    }

    #[test]
    fn silence_is_never_handed_over() {
        let mut c = Chunker::default();
        assert!(c.push(&silence(30_000)).is_empty());
        assert!(c.finish().is_none());
    }

    #[test]
    fn the_rest_comes_out_when_the_recording_stops() {
        let mut c = Chunker::default();
        c.push(&speech(800));
        let last = c.finish().expect("the last words");
        assert_eq!(last.duration_ms(), 800);
        assert!(c.finish().is_none());
    }
}
