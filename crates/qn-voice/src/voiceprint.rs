//! Voiceprints with CAM++ on tract (phase 20, deliverable 6b).
//!
//! [`CamPlus`] reads the CAM++ model (3D-Speaker, Apache-2.0) with tract,
//! an ONNX engine written in Rust, so nothing but this app's own code runs.
//! The model is built once for a fixed stretch of three seconds, which is
//! what lets tract plan it ahead and run it quickly: shorter lines are
//! repeated to fill the stretch, longer ones are read in overlapping
//! stretches whose voiceprints are averaged. Like measuring a long table
//! with a one-metre ruler, laid end to end with a little overlap.

use std::path::Path;
use std::sync::Arc;

use tract_onnx::prelude::*;
use tract_onnx::tract_core::plan::{SimpleState, eval};
use zeroize::{Zeroize, Zeroizing};

use crate::fbank::{BANKS, Fbank};
use crate::model::VOICES;
use crate::speakers::{Voiceprinter, unit};
use crate::{Result, Stop, VoiceError};

/// Frames in the stretch the model is built for: 3 seconds.
const WINDOW: usize = 300;
/// Frames between two stretches of a long line: half a stretch.
const HOP: usize = WINDOW / 2;
/// Frames below which a line is too short to tell a voice by: those of a
/// second and a half of sound (whole 25 ms frames every 10 ms fit 148
/// times). On a real four-voice recording a one-second line came out as
/// close to a stranger as to its own speaker, so a shorter line is left
/// to the channel as a whole rather than guessed.
const MIN_FRAMES: usize = 148;

/// The CAM++ model, ready to run, with the filter banks it reads.
pub struct CamPlus {
    plan: Arc<TypedRunnableModel>,
    fbank: Fbank,
    /// When set, a voiceprint under way is given up before the model's
    /// next layer, see [`CamPlus::stop_on`].
    stop: Option<Stop>,
}

/// The engine's error, in this crate's words.
fn model_error(e: impl std::fmt::Display) -> VoiceError {
    VoiceError::Model(e.to_string())
}

impl CamPlus {
    /// Loads the downloaded separator from `dir`: its file is checked byte
    /// by byte against the pinned SHA-256 first (a file changed on disk is
    /// refused with `Checksum`, a missing one with `NotInstalled`), then
    /// planned (about a second).
    pub fn load(dir: &Path) -> Result<Self> {
        VOICES.verify(dir)?;
        Self::plan(&dir.join(VOICES.name))
    }

    /// Plans the model in `path`, already checked, for the engine.
    fn plan(path: &Path) -> Result<Self> {
        let plan = tract_onnx::onnx()
            .model_for_path(path)
            .and_then(|m| m.with_input_fact(0, f32::fact([1, WINDOW, BANKS]).into()))
            .and_then(InferenceModelExt::into_optimized)
            .and_then(IntoRunnable::into_runnable)
            .map_err(model_error)?;
        Ok(Self {
            plan,
            fbank: Fbank::new(),
            stop: None,
        })
    }

    /// Gives up every voiceprint once `stop` is set: before the line is
    /// read, between its stretches and before each layer of the model (a
    /// layer takes well under a millisecond), with [`VoiceError::Stopped`].
    /// A closing vault then does not wait for the separator.
    pub fn stop_on(&mut self, stop: Stop) {
        self.stop = Some(stop);
    }

    /// Whether the voiceprint under way is to be given up.
    fn stopped(&self) -> bool {
        self.stop.as_ref().is_some_and(Stop::is_set)
    }

    /// The voiceprint of one stretch of [`WINDOW`] frames, at length 1.
    /// Every tensor of the run (the features handed in, each layer's
    /// result and the voiceprint) is held until the run ends and then
    /// wiped, see [`Held`].
    fn window(&self, rows: &[f32]) -> Result<Option<Zeroizing<Vec<f32>>>> {
        let mut held = Held::default();
        let input: TValue = Tensor::from_shape(&[1, WINDOW, BANKS], rows)
            .map_err(model_error)?
            .into();
        held.0.push(input.clone());
        let mut state = SimpleState::new(&self.plan).map_err(model_error)?;
        let out = state
            .run_plan_with_eval(tvec!(input), |ctx, op, node, inputs| {
                if self.stopped() {
                    return Err(TractError::msg("stopped"));
                }
                let made = eval(ctx, op, node, inputs)?;
                held.0.extend(made.iter().cloned());
                TractResult::Ok(made)
            })
            .map_err(|e| {
                if self.stopped() {
                    VoiceError::Stopped
                } else {
                    model_error(e)
                }
            })?;
        let print = out
            .first()
            .ok_or_else(|| model_error("the model gave no voiceprint"))?
            .to_plain_array_view::<f32>()
            .map_err(model_error)?
            .iter()
            .copied()
            .collect::<Vec<f32>>();
        Ok(unit(Zeroizing::new(print)))
    }
}

/// The tensors one run of the model made from the sound. The engine frees
/// each one as soon as no later layer needs it, without erasing it, so they
/// are kept here until the run ends (also when it fails) and wiped then.
/// Those still shared are the model's own weights, which hold no sound.
/// The engine's reusable working space per thread is outside its reach
/// (see the threat model, finding 11).
#[derive(Default)]
struct Held(Vec<TValue>);

impl Drop for Held {
    fn drop(&mut self) {
        // One layer can hand on the very tensor it got, so a value may be
        // here twice: the last copy dropped is the one that gets wiped.
        while let Some(v) = self.0.pop() {
            if v.is_exclusive() {
                wipe(&mut v.into_tensor());
            }
        }
    }
}

/// Zeros the numbers of `t` in place. Numbers only: zero bytes are a valid
/// number, while a tensor of text holds pointers that must stay whole.
fn wipe(t: &mut Tensor) {
    if t.datum_type().is_copy()
        && let Some(plain) = t.as_plain_ram_storage_mut()
    {
        plain.as_bytes_mut().zeroize();
    }
}

/// Where each stretch of [`WINDOW`] frames starts in a line of `frames`
/// frames (at least one stretch long): every [`HOP`] frames, plus one that
/// ends with the line, so its last words count too.
fn starts(frames: usize) -> Vec<usize> {
    let last = frames - WINDOW;
    let mut at: Vec<usize> = (0..=last).step_by(HOP).collect();
    if at.last() != Some(&last) {
        at.push(last);
    }
    at
}

/// `rows` (whole frames of [`BANKS`]) repeated from the start until they
/// fill one stretch, for a line shorter than it.
fn repeated(rows: &[f32]) -> Zeroizing<Vec<f32>> {
    Zeroizing::new(rows.iter().copied().cycle().take(WINDOW * BANKS).collect())
}

impl Voiceprinter for CamPlus {
    fn voiceprint(&mut self, pcm: &[f32]) -> Result<Option<Zeroizing<Vec<f32>>>> {
        if self.stopped() {
            return Err(VoiceError::Stopped);
        }
        let rows = self.fbank.compute(pcm);
        let frames = rows.len() / BANKS;
        if frames < MIN_FRAMES {
            return Ok(None);
        }
        if frames < WINDOW {
            return self.window(&repeated(&rows));
        }
        let mut sum: Option<Zeroizing<Vec<f32>>> = None;
        for start in starts(frames) {
            if self.stopped() {
                return Err(VoiceError::Stopped);
            }
            let Some(print) = self.window(&rows[start * BANKS..(start + WINDOW) * BANKS])? else {
                continue;
            };
            match &mut sum {
                Some(s) => s.iter_mut().zip(print.iter()).for_each(|(a, b)| *a += b),
                None => sum = Some(print),
            }
        }
        Ok(sum.and_then(unit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_are_read_in_overlapping_stretches_up_to_their_end() {
        assert_eq!(starts(WINDOW), vec![0]);
        assert_eq!(starts(WINDOW + 1), vec![0, 1]);
        assert_eq!(starts(WINDOW + HOP), vec![0, HOP]);
        assert_eq!(starts(2 * WINDOW + 10), vec![0, HOP, 2 * HOP, WINDOW + 10]);
    }

    #[test]
    fn a_short_line_is_repeated_to_fill_a_stretch() {
        let rows: Vec<f32> = (0..2 * BANKS).map(|i| i as f32).collect();
        let r = repeated(&rows);
        assert_eq!(r.len(), WINDOW * BANKS);
        assert_eq!(r[0], 0.0);
        assert_eq!(r[2 * BANKS - 1], (2 * BANKS - 1) as f32);
        // The third frame is the first again.
        assert_eq!(r[2 * BANKS], 0.0);
        assert_eq!(r[3 * BANKS - 1], (BANKS - 1) as f32);
    }

    #[test]
    fn a_file_that_is_not_a_model_fails_to_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.onnx");
        std::fs::write(&path, b"not a model").unwrap();
        assert!(matches!(CamPlus::plan(&path), Err(VoiceError::Model(_))));
        assert!(CamPlus::plan(&dir.path().join("missing.onnx")).is_err());
    }

    #[test]
    fn a_wiped_tensor_keeps_its_shape_and_holds_only_zeros() {
        let mut sound = Tensor::from_shape(&[2, 2], &[0.5f32, -1.0, 2.0, 3.0]).unwrap();
        wipe(&mut sound);
        assert_eq!(sound.shape(), &[2, 2]);
        assert!(
            sound
                .to_plain_array_view::<f32>()
                .unwrap()
                .iter()
                .all(|x| *x == 0.0)
        );
        let mut words = tensor1(&["oi".to_owned()]);
        wipe(&mut words);
        assert_eq!(words.to_plain_array_view::<String>().unwrap()[[0]], "oi");
    }

    #[test]
    fn a_separator_that_differs_from_its_checksum_is_refused_before_loading() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            CamPlus::load(dir.path()),
            Err(VoiceError::NotInstalled)
        ));
        std::fs::write(dir.path().join(VOICES.name), b"changed on disk").unwrap();
        assert!(matches!(
            CamPlus::load(dir.path()),
            Err(VoiceError::Checksum { .. })
        ));
    }
}
