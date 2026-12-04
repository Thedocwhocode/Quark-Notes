//! Getting sound into the shape Whisper expects: one channel, 16 000
//! samples per second, values between -1 and 1.
//!
//! A microphone usually records at 44.1 or 48 kHz, often in stereo. Going
//! down to 16 kHz is like photocopying a page at a smaller size: done
//! carelessly, fine stripes turn into false patterns (aliasing). So the
//! resampler first blurs away everything finer than the new page can hold
//! (a low-pass filter, here a windowed sinc) and only then picks the new
//! samples.

use std::ops::Deref;
use zeroize::Zeroize;

/// Samples per second Whisper works at.
pub const RATE: u32 = 16_000;

/// 16 kHz mono samples. A recording is as private as the note it becomes,
/// so the buffer is overwritten with zeros when it is dropped.
#[derive(Default, PartialEq)]
pub struct Pcm(Vec<f32>);

impl Pcm {
    /// Wraps samples that are already 16 kHz mono.
    pub fn new(samples: Vec<f32>) -> Self {
        Self(samples)
    }

    /// Length in milliseconds.
    pub fn duration_ms(&self) -> u64 {
        self.0.len() as u64 * 1000 / u64::from(RATE)
    }
}

impl Deref for Pcm {
    type Target = [f32];
    fn deref(&self) -> &[f32] {
        &self.0
    }
}

impl Drop for Pcm {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for Pcm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the samples themselves.
        write!(f, "Pcm({} ms)", self.duration_ms())
    }
}

/// Root mean square: how loud a stretch of sound is, on average.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (sum / samples.len() as f64).sqrt() as f32
}

/// Averages interleaved channels into one.
pub fn downmix(interleaved: &[f32], channels: u16) -> Vec<f32> {
    let n = usize::from(channels.max(1));
    if n == 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks_exact(n)
        .map(|frame| frame.iter().sum::<f32>() / n as f32)
        .collect()
}

/// Taps on each side of the sinc, at the output rate.
const HALF_TAPS: f64 = 12.0;

/// Converts mono samples from `from` Hz to 16 kHz in one go.
pub fn resample(mono: &[f32], from: u32) -> Vec<f32> {
    let mut r = Resampler::new(from);
    let mut out = r.push(mono);
    out.extend(r.finish());
    out
}

/// The same conversion for sound that arrives a little at a time, as from
/// a microphone. It keeps just enough of the past to filter across the
/// joins, so the result is the same as converting the whole recording at
/// once.
pub struct Resampler {
    step: f64,
    cutoff: f64,
    half: i64,
    passthrough: bool,
    /// Input not yet fully used; `buf[0]` is input sample number `base`.
    buf: Vec<f32>,
    base: i64,
    seen: u64,
    next_out: u64,
}

impl Resampler {
    /// A resampler from `from` Hz to 16 kHz; one that passes samples through untouched
    /// when the rate is already 16 kHz or unknown (0).
    pub fn new(from: u32) -> Self {
        let passthrough = from == RATE || from == 0;
        let step = if passthrough {
            1.0
        } else {
            f64::from(from) / f64::from(RATE)
        };
        // Cut a little below the new Nyquist frequency when going down;
        // keep the full band when going up.
        let cutoff = if step > 1.0 { 0.95 / step } else { 0.95 };
        Self {
            step,
            cutoff,
            half: (HALF_TAPS / cutoff).ceil() as i64,
            passthrough,
            buf: Vec::new(),
            base: 0,
            seen: 0,
            next_out: 0,
        }
    }

    /// Adds input; returns the output samples that are now certain.
    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        if self.passthrough {
            return input.to_vec();
        }
        self.buf.extend_from_slice(input);
        self.seen += input.len() as u64;
        let have = self.base + self.buf.len() as i64;
        let mut out = Vec::new();
        loop {
            let t = self.next_out as f64 * self.step;
            if t.floor() as i64 + self.half >= have {
                break;
            }
            out.push(self.sample_at(t, have - 1));
            self.next_out += 1;
        }
        self.forget();
        out
    }

    /// The last samples, once the input has ended.
    pub fn finish(&mut self) -> Vec<f32> {
        if self.passthrough {
            return Vec::new();
        }
        let total = ((self.seen as f64) / self.step).round() as u64;
        let last = self.base + self.buf.len() as i64 - 1;
        let mut out = Vec::new();
        while self.next_out < total {
            let t = self.next_out as f64 * self.step;
            out.push(self.sample_at(t, last));
            self.next_out += 1;
        }
        self.buf.zeroize();
        self.buf.clear();
        out
    }

    /// The output sample at input position `t`: a windowed-sinc sum over the input
    /// around it that it still holds, up to sample `last`, scaled by its weights.
    fn sample_at(&self, t: f64, last: i64) -> f32 {
        let centre = t.floor() as i64;
        let mut acc = 0.0f64;
        let mut weight = 0.0f64;
        for k in (centre - self.half + 1)..=(centre + self.half) {
            if k < 0 || k > last || k < self.base {
                continue;
            }
            let x = t - k as f64;
            let w = self.cutoff * sinc(self.cutoff * x) * blackman(x / (self.half as f64 + 1.0));
            acc += w * f64::from(self.buf[(k - self.base) as usize]);
            weight += w;
        }
        // Normalizing keeps the level right near the edges too.
        if weight.abs() > 1e-9 {
            (acc / weight) as f32
        } else {
            0.0
        }
    }

    /// Drops input no future output sample will look at.
    fn forget(&mut self) {
        let t = self.next_out as f64 * self.step;
        let keep_from = (t.floor() as i64 - self.half + 1).max(self.base);
        let n = ((keep_from - self.base) as usize).min(self.buf.len());
        self.buf[..n].zeroize();
        self.buf.drain(..n);
        self.base += n as i64;
    }
}

impl Drop for Resampler {
    fn drop(&mut self) {
        self.buf.zeroize();
    }
}

/// The normalized sinc, sin(πx)/(πx), with 1 at 0.
fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

/// A Blackman window over [-1, 1]; zero outside.
fn blackman(u: f64) -> f64 {
    if u.abs() >= 1.0 {
        return 0.0;
    }
    let a = std::f64::consts::PI * (u + 1.0);
    0.42 - 0.5 * a.cos() + 0.08 * (2.0 * a).cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freq: f64, rate: u32, secs: f64) -> Vec<f32> {
        let n = (f64::from(rate) * secs) as usize;
        (0..n)
            .map(|i| {
                (0.5 * (2.0 * std::f64::consts::PI * freq * i as f64 / f64::from(rate)).sin())
                    as f32
            })
            .collect()
    }

    fn crossings(s: &[f32]) -> usize {
        s.windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count()
    }

    #[test]
    fn speech_band_tones_survive_going_from_48_to_16_khz() {
        let input = tone(1000.0, 48_000, 1.0);
        let out = resample(&input, 48_000);
        assert_eq!(out.len(), 16_000);
        // A 1 kHz tone crosses zero 2000 times a second.
        let c = crossings(&out) as i64;
        assert!((c - 2000).abs() <= 4, "{c} crossings");
        let level = rms(&out[200..out.len() - 200]);
        assert!((level - 0.5 / 2f32.sqrt()).abs() < 0.02, "level {level}");
    }

    #[test]
    fn tones_above_the_new_limit_are_filtered_out_not_folded_back() {
        // 12 kHz cannot exist at 16 kHz; without the filter it would come
        // back as a false 4 kHz tone at full strength.
        let out = resample(&tone(12_000.0, 48_000, 1.0), 48_000);
        let level = rms(&out[200..out.len() - 200]);
        assert!(level < 0.02, "level {level}");
    }

    #[test]
    fn odd_rates_and_upsampling_keep_the_length_right() {
        assert_eq!(resample(&tone(440.0, 44_100, 2.0), 44_100).len(), 32_000);
        assert_eq!(resample(&tone(440.0, 8_000, 1.0), 8_000).len(), 16_000);
        let same = tone(440.0, 16_000, 0.5);
        assert_eq!(resample(&same, 16_000), same);
    }

    #[test]
    fn a_stream_in_small_blocks_matches_converting_all_at_once() {
        let input = tone(700.0, 44_100, 1.3);
        let whole = resample(&input, 44_100);
        let mut r = Resampler::new(44_100);
        let mut streamed = Vec::new();
        for block in input.chunks(441) {
            streamed.extend(r.push(block));
        }
        streamed.extend(r.finish());
        assert_eq!(streamed.len(), whole.len());
        let worst = streamed
            .iter()
            .zip(&whole)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 1e-6, "differs by {worst}");
        assert!(r.buf.is_empty());
    }

    #[test]
    fn stereo_is_averaged_to_mono() {
        assert_eq!(downmix(&[1.0, 0.0, 0.5, 0.5], 2), vec![0.5, 0.5]);
        assert_eq!(downmix(&[0.25, 0.75], 1), vec![0.25, 0.75]);
    }

    #[test]
    fn a_buffer_never_prints_its_samples() {
        let p = Pcm::new(resample(&downmix(&[0.1; 96_000], 2), 48_000));
        assert_eq!(format!("{p:?}"), "Pcm(1000 ms)");
        assert_eq!(p.len(), 16_000);
    }
}
