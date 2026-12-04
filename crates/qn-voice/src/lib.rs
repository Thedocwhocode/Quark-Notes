//! Voice for Quark Notes: dictation, audio files turned into text, and
//! spoken questions, with every sound processed on this computer.
//!
//! The pipeline has four stops, and each one is its own module:
//!
//! 1. [`audio`] turns whatever the microphone or a file gives (any sample
//!    rate, any number of channels) into what Whisper eats: 16 kHz mono.
//! 2. [`chunker`] cuts a live recording into pieces at the pauses, so
//!    dictated text appears while you are still talking.
//! 3. A [`Transcriber`] turns a piece into timed [`Segment`]s. The real one
//!    is whisper.cpp (feature `whisper`); tests use a stand-in.
//! 4. [`text`] drops the phrases Whisper invents in silence and lays the
//!    segments out as plain text or with timestamps.
//!
//! Audio never touches the disk here: samples live in a [`Pcm`] buffer
//! that wipes itself from memory when it is dropped.

pub mod audio;
pub mod chunker;
pub mod model;
pub mod text;

#[cfg(feature = "arquivos")]
pub mod decode;
#[cfg(feature = "whisper")]
mod whisper;

pub use audio::Pcm;
pub use text::Segment;
#[cfg(feature = "whisper")]
pub use whisper::WhisperTranscriber;

#[derive(Debug, thiserror::Error)]
pub enum VoiceError {
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("model: {0}")]
    Model(String),
    #[error("audio: {0}")]
    Audio(String),
    #[error("download: {0}")]
    Download(String),
    #[error("{file} does not match its pinned checksum (got {got})")]
    Checksum { file: String, got: String },
    #[error("the model is not installed")]
    NotInstalled,
}

pub type Result<T> = std::result::Result<T, VoiceError>;

/// How to transcribe.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// A Whisper language code ("pt", "en", "es", "zh"), or `None` to let
    /// the model detect it.
    pub language: Option<String>,
    /// Text that came just before, so a dictation keeps its spelling and
    /// punctuation from one piece to the next.
    pub prompt: Option<String>,
}

/// Something that turns 16 kHz mono samples into timed text.
pub trait Transcriber: Send + Sync {
    /// Names the model, for the status line.
    fn model_id(&self) -> &str;
    /// Turns 16 kHz mono samples into timed segments of text.
    fn transcribe(&self, pcm: &[f32], opts: &Options) -> Result<Vec<Segment>>;
}

/// A stand-in for tests: it "hears" one word per second of sound above a
/// whisper of loudness, and nothing in silence. It needs no model files.
#[derive(Clone, Debug, Default)]
pub struct CountingTranscriber;

impl Transcriber for CountingTranscriber {
    fn model_id(&self) -> &str {
        "teste-contagem"
    }

    fn transcribe(&self, pcm: &[f32], _opts: &Options) -> Result<Vec<Segment>> {
        let second = audio::RATE as usize;
        Ok(pcm
            .chunks(second)
            .enumerate()
            .filter(|(_, c)| audio::rms(c) >= chunker::QUIET)
            .map(|(i, _)| Segment {
                start_ms: i as u64 * 1000,
                end_ms: (i as u64 + 1) * 1000,
                text: format!("palavra{}", i + 1),
            })
            .collect())
    }
}
