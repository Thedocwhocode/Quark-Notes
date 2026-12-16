//! The real transcriber: whisper.cpp, through whisper-rs.
//!
//! The model is loaded once and kept; each transcription gets its own
//! working state, so dictation and a file can be transcribed at the same
//! time. The voice detector (Silero) runs first and hides the silent
//! stretches from Whisper, which is what keeps it from inventing words.

use crate::{Options, Result, Segment, Transcriber, VoiceError};
use std::path::Path;
use std::sync::Once;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

pub struct WhisperTranscriber {
    id: String,
    ctx: WhisperContext,
    vad: Option<String>,
}

impl WhisperTranscriber {
    /// Loads a ggml model, with the voice detector when one is given.
    pub fn load(id: &str, model: &Path, vad: Option<&Path>) -> Result<Self> {
        // whisper.cpp prints its progress on stderr; keep it quiet.
        static QUIET: Once = Once::new();
        QUIET.call_once(whisper_rs::install_logging_hooks);
        let ctx = WhisperContext::new_with_params(model, WhisperContextParameters::default())
            .map_err(|e| VoiceError::Model(e.to_string()))?;
        let vad = match vad {
            Some(p) => Some(
                p.to_str()
                    .ok_or_else(|| VoiceError::Model("the detector path is not UTF-8".into()))?
                    .to_owned(),
            ),
            None => None,
        };
        Ok(Self {
            id: id.to_owned(),
            ctx,
            vad,
        })
    }
}

/// How many threads Whisper uses: the cores this machine offers, from 1 to 8 (4
/// when it can't tell).
fn threads() -> i32 {
    std::thread::available_parallelism()
        .map_or(4, std::num::NonZero::get)
        .clamp(1, 8) as i32
}

impl Transcriber for WhisperTranscriber {
    fn model_id(&self) -> &str {
        &self.id
    }

    fn transcribe(&self, pcm: &[f32], opts: &Options) -> Result<Vec<Segment>> {
        // A hum or a quiet room: the voice detector sometimes lets it
        // through and Whisper then invents a phrase ("E aí"). Dictation
        // already drops such pieces; a whole file of it is refused here.
        if !crate::chunker::audible(pcm) {
            return Ok(Vec::new());
        }
        let err = |e: whisper_rs::WhisperError| VoiceError::Model(e.to_string());
        let mut state = self.ctx.create_state().map_err(err)?;
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_n_threads(threads());
        p.set_language(Some(opts.language.as_deref().unwrap_or("auto")));
        p.set_print_special(false);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_timestamps(false);
        p.set_suppress_blank(true);
        // No "[Música]", "(risos)" or "♪": tokens for sounds, not words.
        p.set_suppress_nst(true);
        p.set_no_context(true);
        if let Some(prompt) = opts.prompt.as_deref().filter(|s| !s.trim().is_empty()) {
            p.set_initial_prompt(prompt);
        }
        if let Some(stop) = opts.stop.clone() {
            // whisper-rs keeps the boxed check for the life of the process
            // (a few bytes per call); boxed as `dyn` so its trampoline
            // reads the type it was given.
            let check: Box<dyn FnMut() -> bool> = Box::new(move || stop.is_set());
            p.set_abort_callback_safe::<_, Box<dyn FnMut() -> bool>>(Some(check));
        }
        if let Some(vad) = &self.vad {
            p.set_vad_model_path(Some(vad));
            p.enable_vad(true);
        }
        state.full(p, pcm).map_err(err)?;
        let mut out = Vec::new();
        for seg in state.as_iter() {
            let text = seg.to_str_lossy().map_err(err)?.into_owned();
            // Timestamps come in hundredths of a second.
            out.push(Segment {
                start_ms: seg.start_timestamp().max(0) as u64 * 10,
                end_ms: seg.end_timestamp().max(0) as u64 * 10,
                text,
            });
        }
        Ok(out)
    }
}
