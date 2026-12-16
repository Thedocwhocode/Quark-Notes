//! The sound as the voiceprint model hears it: 80 Kaldi-style log mel
//! filter banks every 10 ms (phase 20, deliverable 6b).
//!
//! The model was trained on these exact numbers, so they are computed the
//! way Kaldi computes them (and kaldi-native-fbank, which sherpa-onnx uses
//! with the same model): 25 ms frames every 10 ms, the DC offset removed,
//! pre-emphasis 0.97, Povey window, a 512-point FFT, 80 triangular mel
//! filters from 20 Hz to 8 kHz, then the log. Like an ear that splits sound
//! into 80 bands, from bass to treble, and reports how loud each band is,
//! a hundred times a second. Each band's average over the stretch is then
//! taken away, so a louder or muffled line does not look like another voice.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;
use zeroize::{Zeroize, Zeroizing};

/// Samples per frame: 25 ms at 16 kHz.
const FRAME: usize = 400;
/// Samples between frames: 10 ms.
const SHIFT: usize = 160;
/// The FFT's size: the frame rounded up to a power of two.
const FFT: usize = 512;
/// Mel filter banks per frame.
pub const BANKS: usize = 80;
/// Where the filters start and stop, in Hz.
const LOW_HZ: f32 = 20.0;
const HIGH_HZ: f32 = 8000.0;
/// Pre-emphasis, as Kaldi applies it.
const PREEMPH: f32 = 0.97;
/// Kaldi reads samples as 16-bit numbers; ours are from -1 to 1.
const SCALE: f32 = 32768.0;

/// How many frames `samples` give: whole frames only, as Kaldi cuts them.
pub fn frames(samples: usize) -> usize {
    if samples < FRAME {
        0
    } else {
        1 + (samples - FRAME) / SHIFT
    }
}

/// The mel scale as Kaldi has it.
fn mel(hz: f32) -> f32 {
    1127.0 * (1.0 + hz / 700.0).ln()
}

/// Turns 16 kHz mono sound into its filter banks, already made ready for
/// the model.
pub struct Fbank {
    /// The Povey window, one weight per sample of a frame.
    window: Vec<f32>,
    /// Each filter's first FFT bin and its weights from there.
    filters: Vec<(usize, Vec<f32>)>,
    fft: std::sync::Arc<dyn rustfft::Fft<f32>>,
}

impl Default for Fbank {
    fn default() -> Self {
        Self::new()
    }
}

/// Complex numbers that held the sound (a frame's spectrum, or the FFT's
/// scratch): both parts of every value are wiped when dropped, as
/// `Zeroizing` does for plain numbers.
struct Wiped(Vec<Complex32>);

impl Wiped {
    /// `n` zeros.
    fn zeros(n: usize) -> Self {
        Self(vec![Complex32::new(0.0, 0.0); n])
    }
}

impl Drop for Wiped {
    fn drop(&mut self) {
        for c in &mut self.0 {
            c.re.zeroize();
            c.im.zeroize();
        }
    }
}

impl Fbank {
    /// Works out the window and the filters once.
    pub fn new() -> Self {
        let window = (0..FRAME)
            .map(|j| {
                let a = 2.0 * std::f32::consts::PI * j as f32 / (FRAME - 1) as f32;
                (0.5 - 0.5 * a.cos()).powf(0.85)
            })
            .collect();
        let (low, high) = (mel(LOW_HZ), mel(HIGH_HZ));
        let step = (high - low) / (BANKS + 1) as f32;
        let bin_hz = 16_000.0 / FFT as f32;
        let filters = (0..BANKS)
            .map(|b| {
                let left = low + b as f32 * step;
                let (center, right) = (left + step, left + 2.0 * step);
                // Kaldi weighs the bins below Nyquist only.
                let weights: Vec<(usize, f32)> = (0..FFT / 2)
                    .filter_map(|i| {
                        let m = mel(bin_hz * i as f32);
                        if m <= left || m >= right {
                            return None;
                        }
                        let w = if m <= center {
                            (m - left) / (center - left)
                        } else {
                            (right - m) / (right - center)
                        };
                        Some((i, w))
                    })
                    .collect();
                let first = weights.first().map_or(0, |w| w.0);
                (first, weights.into_iter().map(|w| w.1).collect())
            })
            .collect();
        Self {
            window,
            filters,
            fft: FftPlanner::new().plan_fft_forward(FFT),
        }
    }

    /// The filter banks of `pcm`, one row of [`BANKS`] per frame, with each
    /// band's average over all the frames taken away. Empty when `pcm` is
    /// shorter than one frame. Every buffer is wiped when dropped.
    pub fn compute(&self, pcm: &[f32]) -> Zeroizing<Vec<f32>> {
        let n = frames(pcm.len());
        let mut out = Zeroizing::new(vec![0.0f32; n * BANKS]);
        let mut frame = Zeroizing::new(vec![0.0f32; FRAME]);
        let mut spectrum = Wiped::zeros(FFT);
        let mut scratch = Wiped::zeros(self.fft.get_inplace_scratch_len());
        let mut power = Zeroizing::new(vec![0.0f32; FFT / 2 + 1]);
        for (f, row) in out.as_chunks_mut::<BANKS>().0.iter_mut().enumerate() {
            let start = f * SHIFT;
            for (d, s) in frame.iter_mut().zip(&pcm[start..start + FRAME]) {
                *d = s * SCALE;
            }
            let mean = frame.iter().sum::<f32>() / FRAME as f32;
            frame.iter_mut().for_each(|x| *x -= mean);
            for j in (1..FRAME).rev() {
                frame[j] -= PREEMPH * frame[j - 1];
            }
            frame[0] -= PREEMPH * frame[0];
            for (c, (x, w)) in spectrum.0.iter_mut().zip(frame.iter().zip(&self.window)) {
                *c = Complex32::new(x * w, 0.0);
            }
            spectrum.0[FRAME..].fill(Complex32::new(0.0, 0.0));
            // With a scratch of our own: the library's would be freed unwiped.
            self.fft
                .process_with_scratch(&mut spectrum.0, &mut scratch.0);
            for (p, c) in power.iter_mut().zip(&spectrum.0) {
                *p = c.norm_sqr();
            }
            for (r, (first, weights)) in row.iter_mut().zip(&self.filters) {
                let energy: f32 = weights
                    .iter()
                    .zip(&power[*first..])
                    .map(|(w, p)| w * p)
                    .sum();
                *r = energy.max(f32::EPSILON).ln();
            }
        }
        if n > 0 {
            for b in 0..BANKS {
                let mean = out.iter().skip(b).step_by(BANKS).sum::<f32>() / n as f32;
                out.iter_mut()
                    .skip(b)
                    .step_by(BANKS)
                    .for_each(|x| *x -= mean);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two tones with a little rise in loudness over a soft hiss, 0.5 s
    /// long. The hiss comes from a fixed number sequence, so every run
    /// hears the same sound, and it keeps every band well above silence:
    /// a band with almost nothing in it is all rounding noise, and two
    /// right ways of computing it would still disagree there.
    fn tones() -> Vec<f32> {
        let mut seed: u32 = 12_345;
        (0..8000)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hiss = (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
                let t = i as f32 / 16_000.0;
                (0.1 + 0.2 * t)
                    * ((2.0 * std::f32::consts::PI * 440.0 * t).sin()
                        + 0.5 * (2.0 * std::f32::consts::PI * 2500.0 * t).sin())
                    + 0.05 * hiss
            })
            .collect()
    }

    #[test]
    fn frames_are_cut_whole_every_10_ms() {
        assert_eq!(frames(0), 0);
        assert_eq!(frames(399), 0);
        assert_eq!(frames(400), 1);
        assert_eq!(frames(559), 1);
        assert_eq!(frames(560), 2);
        assert_eq!(frames(16_000), 98);
    }

    #[test]
    fn matches_kaldi_on_a_known_sound() {
        // Values from kaldi-native-fbank 1.24.0 (Apache-2.0) on the same
        // sound with this module's options (dither 0, snip edges, Povey,
        // 80 banks, 20 Hz to 8 kHz, samples times 32768), each band's mean
        // over the 48 frames then taken away.
        let got = Fbank::new().compute(&tones());
        assert_eq!(got.len(), frames(8000) * BANKS);
        let want: [(usize, usize, f32); 6] = REFERENCE;
        for (frame, bank, value) in want {
            let g = got[frame * BANKS + bank];
            assert!(
                (g - value).abs() < 1e-3,
                "frame {frame} bank {bank}: {g} vs {value}"
            );
        }
    }

    #[test]
    fn each_band_averages_zero_and_loudness_alone_changes_nothing() {
        let f = Fbank::new();
        let quiet = f.compute(&tones());
        let loud: Vec<f32> = tones().iter().map(|x| x * 3.0).collect();
        let loud = f.compute(&loud);
        let n = frames(8000);
        for b in 0..BANKS {
            let mean: f32 = quiet.iter().skip(b).step_by(BANKS).sum::<f32>() / n as f32;
            assert!(mean.abs() < 1e-3, "band {b} mean {mean}");
        }
        for (a, b) in quiet.iter().zip(loud.iter()) {
            assert!((a - b).abs() < 1e-3);
        }
    }

    #[test]
    fn shorter_than_a_frame_gives_nothing() {
        assert!(Fbank::new().compute(&[0.1; 399]).is_empty());
    }

    /// (frame, bank, value) pairs from the reference.
    const REFERENCE: [(usize, usize, f32); 6] = [
        (0, 0, 0.42573),
        (0, 10, 0.11044),
        (5, 40, -0.076643),
        (20, 63, -0.47412),
        (30, 79, 0.12572),
        (47, 25, 1.1943),
    ];
}
