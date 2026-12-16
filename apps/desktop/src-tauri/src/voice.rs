//! Voice for the window: the Whisper model's download and loading,
//! dictation from the microphone and the transcription of audio files.
//! Like the rest of the backend it has no Tauri types; the microphone and
//! the window's event channel are handed in from outside.
//!
//! Dictation is an assembly line with three stations. The microphone drops
//! blocks of sound on a belt; a worker converts them to 16 kHz, lets the
//! chunker cut them at the pauses and gives each piece to Whisper; the
//! text of each piece goes to the window as soon as it exists. Sound never
//! leaves memory, and each buffer is wiped when it is done with.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use qn_voice::audio::Resampler;
use qn_voice::chunker::Chunker;
use qn_voice::model::{self, MODELS, VAD, VOICES, WhisperModel};
use qn_voice::{Options, Transcriber, text};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::backend::{Backend, CmdResult};
use crate::msg::Msg;

const SETTINGS_FILE: &str = "voz.json";
/// The languages the dialog offers; "auto" lets Whisper detect it.
pub const LANGUAGES: &[&str] = &["pt", "en", "es", "zh", "auto"];
const DEFAULT_LANGUAGE: &str = "pt";
/// How much of the dictated text is shown to Whisper before each piece,
/// so names and punctuation stay consistent.
const PROMPT_CHARS: usize = 200;

/// A running capture. Dropping it stops the microphone and closes the
/// belt, which tells the worker the recording is over.
pub trait Capture: Send {
    /// Samples per second of the blocks it sends.
    fn rate(&self) -> u32;

    /// The first error the device reported while capturing, if any: the
    /// sound may have stopped coming. None by default.
    fn trouble(&self) -> Option<Msg> {
        None
    }
}

/// One block off a device: its mono samples and the moment the device
/// handed them over. Like a parcel stamped at the post office, a worker
/// that opens it late still knows when it was sent, so a busy machine
/// never shifts where a meeting's lines sit in time.
pub struct Block {
    /// The samples; whoever is done with them wipes them.
    pub sound: Vec<f32>,
    /// When the device handed the block over, its last sample just heard.
    pub at: std::time::Instant,
}

impl Block {
    /// `sound`, handed over at this moment.
    pub fn now(sound: Vec<f32>) -> Self {
        Self {
            sound,
            at: std::time::Instant::now(),
        }
    }
}

/// Where sound comes from: the real microphone, or a recording in tests.
pub trait Microphone: Send + Sync {
    /// Starts capturing; each block goes down `belt`, stamped as it leaves
    /// the device.
    fn open(&self, belt: Sender<Block>) -> Result<Box<dyn Capture>, Msg>;
}

/// What the window hears about while dictating.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VoiceEvent {
    /// Text for a piece the user has just said.
    Text { text: String },
    /// Something went wrong while transcribing; dictation goes on.
    Error { message: Msg },
    /// What the shortcut heard while the app was in focus went to this new
    /// note; the window lists it and opens it.
    Saved { note: String },
    /// New lines of the transcript of the meeting being recorded, already
    /// in the vault, for the window to show as they come.
    MeetingLines {
        meeting: String,
        lines: Vec<qn_core::MeetingLine>,
    },
}

pub(crate) type VoiceNotifier = Arc<dyn Fn(VoiceEvent) + Send + Sync>;

/// What `voz.json` keeps. A file from before the shortcut existed reads
/// with the shortcut off.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    model: Option<String>,
    language: Option<String>,
    /// The dictation shortcut is on (phase 20, deliverable 4). Off until
    /// the person turns it on in "Voz".
    pub(crate) shortcut: bool,
    /// The keys of the shortcut as the person chose them, such as
    /// "CommandOrControl+Shift+Space"; none means the default.
    pub(crate) shortcut_keys: Option<String>,
    /// The explanation about recording other people's voices was shown
    /// before the first meeting (phase 20, deliverable 5).
    pub(crate) meetings_explained: bool,
}

/// Who started a dictation, and so who may stop it: the microphone button
/// of a note, or the system-wide shortcut. Neither stops the other's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    Window,
    Shortcut,
}

pub(crate) struct Dictation {
    capture: Box<dyn Capture>,
    worker: JoinHandle<Result<String, Msg>>,
    pub(crate) origin: Origin,
}

#[derive(Default)]
pub struct VoiceState {
    pub(crate) settings: Settings,
    transcriber: Option<Arc<dyn Transcriber>>,
    loading: bool,
    downloading: Option<(String, u64, u64)>,
    error: Option<Msg>,
    /// Bumped whenever the model changes or is removed, so a load that
    /// finishes late is thrown away instead of bringing an old model back.
    generation: u64,
    pub(crate) dictation: Option<Dictation>,
    pub(crate) notifier: Option<VoiceNotifier>,
    pub(crate) microphone: Option<Arc<dyn Microphone>>,
    /// The shortcut's own part (see `shortcut.rs`).
    pub(crate) shortcut: crate::shortcut::ShortcutState,
    /// The meeting being recorded (see `meeting.rs`). It takes the
    /// microphone, so it and dictation refuse each other.
    pub(crate) meeting: Option<crate::meeting::Recording>,
    /// The computer's sound, for meetings.
    pub(crate) system_sound: Option<Arc<dyn Microphone>>,
    /// For tests: a voice separator that needs no files. Without it the
    /// separator is the downloaded model, when there is one.
    voiceprinter: Option<crate::meeting::VoiceprintLoader>,
}

/// The voice separator of meetings (phase 20, deliverable 6b): how much
/// it downloads and whether it is on disk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VoicesInfo {
    pub bytes: u64,
    pub installed: bool,
}

/// The id the download progress carries while the voice separator, not a
/// Whisper model, is downloading.
pub const VOICES_ID: &str = "vozes";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModelInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    pub bytes: u64,
    pub installed: bool,
}

/// What the "Voz" dialog and the microphone button show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VoiceStatus {
    pub models: Vec<ModelInfo>,
    /// The model in use, when one is chosen.
    pub chosen: Option<String>,
    pub language: String,
    /// A model is loaded and answering.
    pub ready: bool,
    pub loading: bool,
    /// (model, bytes done, bytes total) while downloading.
    pub downloading: Option<(String, u64, u64)>,
    pub recording: bool,
    /// This build can use a microphone.
    pub microphone: bool,
    pub error: Option<Msg>,
    /// The dictation shortcut: whether it is on, its keys, whether it is
    /// listening now and why it could not be set up, if it could not.
    pub shortcut: crate::shortcut::ShortcutStatus,
    /// The voice separator of meetings.
    pub voices: VoicesInfo,
}

/// The Whisper model with this id, or `voice_model_unknown`.
fn find(id: &str) -> CmdResult<&'static WhisperModel> {
    model::find(id).ok_or_else(|| Msg::new("voice_model_unknown").with("id", id))
}

impl Backend {
    /// The dictation state, behind its lock; a panic elsewhere never poisons it for good.
    pub(crate) fn voice_state(&self) -> std::sync::MutexGuard<'_, VoiceState> {
        self.voice
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Whisper files sit beside the search model, outside the vault.
    fn voice_dir(&self) -> PathBuf {
        self.models_root().join("whisper")
    }

    /// Writes the dictation choice (model and language) beside the models.
    pub(crate) fn save_voice_settings(&self, s: &Settings) -> CmdResult<()> {
        let root = self.models_root();
        let bytes = serde_json::to_vec(s).map_err(Msg::internal)?;
        std::fs::create_dir_all(&root)
            .and_then(|()| std::fs::write(root.join(SETTINGS_FILE), bytes))
            .map_err(|e| Msg::new("voice_settings_save_failed").with("detail", e))
    }

    /// The microphone dictation listens to. Set once at start; the tests give a recorded one.
    pub fn set_microphone(&self, m: Arc<dyn Microphone>) {
        self.voice_state().microphone = Some(m);
    }

    /// Where dictation events go (the window). Set once at start.
    pub fn set_voice_notifier(&self, f: impl Fn(VoiceEvent) + Send + Sync + 'static) {
        self.voice_state().notifier = Some(Arc::new(f));
    }

    /// For tests: a transcriber that needs no files.
    pub fn use_transcriber(&self, t: Arc<dyn Transcriber>) {
        self.voice_state().transcriber = Some(t);
    }

    /// For tests: a voice separator that needs no files; each meeting
    /// calls `make` once for a fresh one (with the meeting's stop).
    pub fn use_voiceprinter(
        &self,
        make: impl Fn() -> Result<Box<dyn qn_voice::speakers::Voiceprinter>, Msg>
        + Send
        + Sync
        + 'static,
    ) {
        self.voice_state().voiceprinter = Some(Arc::new(move |_: &qn_voice::Stop| make()));
    }

    /// How a meeting gets its voice separator, for a caller that holds the
    /// voice lock: the tests' stand-in, or the downloaded model (loaded
    /// when the meeting starts listening). None when neither is there.
    pub(crate) fn voiceprints_in(
        &self,
        st: &VoiceState,
    ) -> Option<crate::meeting::VoiceprintLoader> {
        if let Some(make) = &st.voiceprinter {
            return Some(Arc::clone(make));
        }
        let dir = self.voice_dir();
        VOICES.is_installed(&dir).then(|| {
            Arc::new(move |stop: &qn_voice::Stop| {
                // The separator runs in a copy of this program that lives as
                // long as the meeting (see `qn_voice::separador`): the path
                // only names this program again, as for the PDF reader.
                // nosemgrep: rust.lang.security.current-exe.current-exe
                let program = std::env::current_exe()
                    .map_err(|e| voices_load_cause(qn_voice::VoiceError::Io(e)))?;
                // A cut meeting kills it, also while it loads.
                qn_voice::separador::SeparatorProcess::start(&program, &dir, stop.clone())
                    .map(|p| Box::new(p) as Box<dyn qn_voice::speakers::Voiceprinter>)
                    .map_err(voices_load_cause)
            }) as crate::meeting::VoiceprintLoader
        })
    }

    /// The language dictation listens for, the default when none was chosen.
    fn language(st: &VoiceState) -> String {
        st.settings
            .language
            .clone()
            .unwrap_or_else(|| DEFAULT_LANGUAGE.to_owned())
    }

    /// Whisper's options for `language` ("auto" lets Whisper tell), with `prompt` as the text
    /// said just before, which dictation passes so each piece carries on from it.
    fn options(language: &str, prompt: Option<String>) -> Options {
        Options {
            language: (language != "auto").then(|| language.to_owned()),
            prompt,
            stop: None,
        }
    }

    /// Reads the saved choice and loads that model if it is on disk.
    /// Called once when the app starts.
    pub fn start_voice(self: &Arc<Self>) {
        let settings: Settings = std::fs::read(self.models_root().join(SETTINGS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let chosen = settings
            .model
            .as_deref()
            .and_then(model::find)
            .filter(|m| m.is_installed(&self.voice_dir()));
        let generation = {
            let mut st = self.voice_state();
            st.settings = settings;
            chosen.map(|_| Self::reserve_load(&mut st))
        };
        if let (Some(m), Some(generation)) = (chosen, generation) {
            self.load_voice(m, generation);
        }
    }

    /// Marks a new load as the current one. Called under the same lock
    /// that changes the chosen model, so the newest load always matches
    /// the choice the status reports.
    fn reserve_load(st: &mut VoiceState) -> u64 {
        st.generation += 1;
        st.transcriber = None;
        st.loading = true;
        st.error = None;
        st.generation
    }

    /// Loads Whisper model `m` on a thread of its own; the result is dropped if the choice
    /// changed meanwhile (see [`Backend::finish_voice_load`]).
    fn load_voice(self: &Arc<Self>, m: &'static WhisperModel, generation: u64) {
        let b = Arc::clone(self);
        std::thread::spawn(move || {
            let dir = b.voice_dir();
            let loaded = load_whisper(m, &dir);
            b.finish_voice_load(generation, loaded);
        });
    }

    /// Which change the current load belongs to (see `finish_voice_load`).
    #[doc(hidden)]
    pub fn voice_generation(&self) -> u64 {
        self.voice_state().generation
    }

    /// Publishes a finished load, unless the model changed or was removed
    /// while it was loading: then the result is dropped.
    #[doc(hidden)]
    pub fn finish_voice_load(&self, generation: u64, loaded: Result<Arc<dyn Transcriber>, Msg>) {
        let mut st = self.voice_state();
        if st.generation != generation {
            return;
        }
        st.loading = false;
        match loaded {
            Ok(t) => st.transcriber = Some(t),
            Err(e) => st.error = Some(e),
        }
    }

    /// Where dictation stands: each model and whether it is on disk, the choice, the
    /// language, and whether it is ready, loading, downloading or recording.
    pub fn voice_status(&self) -> CmdResult<VoiceStatus> {
        let dir = self.voice_dir();
        let models = MODELS
            .iter()
            .map(|m| ModelInfo {
                id: m.id,
                label: m.label,
                note: m.note,
                bytes: m.bytes(),
                installed: m.is_installed(&dir),
            })
            .collect();
        let st = self.voice_state();
        Ok(VoiceStatus {
            models,
            chosen: st.settings.model.clone(),
            language: Self::language(&st),
            ready: st.transcriber.is_some(),
            loading: st.loading,
            downloading: st.downloading.clone(),
            recording: st.dictation.is_some(),
            microphone: st.microphone.is_some(),
            error: st.error.clone(),
            shortcut: crate::shortcut::status(&st),
            voices: VoicesInfo {
                bytes: VOICES.bytes,
                installed: VOICES.is_installed(&dir),
            },
        })
    }

    /// Downloads a model and the voice detector in the background, checks
    /// them against their pinned SHA-256s, then switches to that model.
    pub fn voice_download(self: &Arc<Self>, id: &str) -> CmdResult<()> {
        let m = find(id)?;
        {
            let mut st = self.voice_state();
            if st.downloading.is_some() {
                return Err(Msg::new("voice_model_already_downloading"));
            }
            st.downloading = Some((m.id.to_owned(), 0, m.bytes()));
            st.error = None;
        }
        let b = Arc::clone(self);
        std::thread::spawn(move || {
            let result = download(m, &b.voice_dir(), |done, total| {
                b.voice_state().downloading = Some((m.id.to_owned(), done, total));
            });
            b.voice_state().downloading = None;
            match result {
                Ok(()) => {
                    if let Err(e) = b.voice_choose(m.id) {
                        b.voice_state().error = Some(e);
                    }
                }
                Err(e) => b.voice_state().error = Some(Msg::new("download_failed").because(e)),
            }
        });
        Ok(())
    }

    /// Switches to a model that is already on disk.
    pub fn voice_choose(self: &Arc<Self>, id: &str) -> CmdResult<()> {
        let m = find(id)?;
        if !m.is_installed(&self.voice_dir()) {
            return Err(Msg::new("voice_model_not_downloaded"));
        }
        let (saved, generation) = {
            let mut st = self.voice_state();
            st.settings.model = Some(m.id.to_owned());
            // Written under the lock, so the file never ends up older
            // than the choice. It holds for this session even if the
            // write fails.
            let saved = self.save_voice_settings(&st.settings);
            (saved, Self::reserve_load(&mut st))
        };
        self.load_voice(m, generation);
        saved
    }

    /// Sets and saves the language dictation listens for; one outside the list is refused.
    pub fn voice_language(&self, language: &str) -> CmdResult<()> {
        if !LANGUAGES.contains(&language) {
            return Err(Msg::new("voice_language_unsupported").with("language", language));
        }
        let mut st = self.voice_state();
        st.settings.language = Some(language.to_owned());
        self.save_voice_settings(&st.settings)
    }

    /// Deletes a model. The voice detector goes too when no model is left.
    pub fn voice_remove(&self, id: &str) -> CmdResult<()> {
        let m = find(id)?;
        let settings = {
            let mut st = self.voice_state();
            if st.dictation.is_some() {
                return Err(Msg::new("voice_stop_dictation_first"));
            }
            if st.settings.model.as_deref() == Some(m.id) {
                st.settings.model = None;
                st.transcriber = None;
                st.loading = false;
                st.generation += 1;
            }
            st.settings.clone()
        };
        let saved = self.save_voice_settings(&settings);
        let dir = self.voice_dir();
        remove_file(&dir.join(m.file.name))?;
        if !MODELS.iter().any(|o| o.file.is_installed(&dir)) {
            remove_file(&dir.join(VAD.name))?;
        }
        saved
    }

    /// Downloads the voice separator of meetings in the background and
    /// checks it against its pinned SHA-256. Shares the one download slot
    /// with the Whisper models, under the id [`VOICES_ID`].
    pub fn voices_download(self: &Arc<Self>) -> CmdResult<()> {
        {
            let mut st = self.voice_state();
            if st.downloading.is_some() {
                return Err(Msg::new("voice_model_already_downloading"));
            }
            st.downloading = Some((VOICES_ID.to_owned(), 0, VOICES.bytes));
            st.error = None;
        }
        let b = Arc::clone(self);
        std::thread::spawn(move || {
            let result = model::download(&[&VOICES], &b.voice_dir(), |done, total| {
                b.voice_state().downloading = Some((VOICES_ID.to_owned(), done, total));
            })
            .map_err(download_cause);
            let mut st = b.voice_state();
            st.downloading = None;
            if let Err(e) = result {
                st.error = Some(Msg::new("download_failed").because(e));
            }
        });
        Ok(())
    }

    /// Deletes the voice separator. Refused while a meeting records, which
    /// may still be loading it. The voice lock is held until the file is
    /// gone, so no meeting starts in between and picks it up half deleted.
    pub fn voices_remove(&self) -> CmdResult<()> {
        let st = self.voice_state();
        if st.meeting.is_some() {
            return Err(Msg::new("voices_stop_meeting_first"));
        }
        let removed = remove_file(&self.voice_dir().join(VOICES.name));
        drop(st);
        removed
    }

    /// Hands `e` to the window, when it listens.
    pub(crate) fn notify_voice(&self, e: VoiceEvent) {
        let notifier = self.voice_state().notifier.clone();
        if let Some(n) = notifier {
            n(e);
        }
    }

    /// The loaded Whisper model and the language to use, or why there is none yet
    /// (still loading, or no model).
    pub(crate) fn transcriber(&self) -> CmdResult<(Arc<dyn Transcriber>, String)> {
        Self::transcriber_in(&self.voice_state())
    }

    /// [`Backend::transcriber`] for a caller that already holds the voice
    /// lock, so a check, the model and the start of a dictation are one step.
    pub(crate) fn transcriber_in(st: &VoiceState) -> CmdResult<(Arc<dyn Transcriber>, String)> {
        let t = st.transcriber.clone().ok_or_else(|| {
            if st.loading {
                Msg::new("voice_model_loading")
            } else {
                Msg::new("voice_model_missing")
            }
        })?;
        Ok((t, Self::language(st)))
    }

    /// Turns an audio file into text with a time on every line. The file
    /// comes as bytes and is decoded in memory; nothing is written.
    pub fn voice_transcribe(&self, bytes: Vec<u8>, extension: Option<&str>) -> CmdResult<String> {
        let (t, language) = self.transcriber()?;
        let pcm = qn_voice::decode::decode(bytes, extension)
            .map_err(|e| Msg::new("audio_read_failed").with("detail", e))?;
        let segments = t
            .transcribe(&pcm, &Self::options(&language, None))
            .map_err(|e| Msg::new("transcription_failed").with("detail", e))?;
        let out = text::timestamped(&segments);
        if out.is_empty() {
            return Err(Msg::new("audio_no_speech"));
        }
        Ok(out)
    }

    /// Starts listening from a note. Text arrives as [`VoiceEvent::Text`]
    /// while the user talks; [`Backend::dictation_stop`] returns the last
    /// piece. While the shortcut is listening the microphone is taken, and
    /// this says so instead of pretending to record.
    pub fn dictation_start(&self) -> CmdResult<()> {
        let mut st = self.voice_state();
        match st.dictation.as_ref().map(|d| d.origin) {
            Some(Origin::Window) => return Ok(()),
            Some(Origin::Shortcut) => return Err(Msg::new("dictation_in_use")),
            None => {}
        }
        // One lock from the check to the start: a second call cannot slip in
        // between and see the microphone taken by the first.
        let (t, language) = Self::transcriber_in(&st)?;
        let notifier = st.notifier.clone();
        Self::listen(&mut st, Origin::Window, t, language, notifier)
    }

    /// Opens the microphone and starts the worker for a dictation started
    /// by `origin`, which hears the text through `notifier`. Called under
    /// the dictation lock; a dictation already running is left alone.
    pub(crate) fn listen(
        st: &mut VoiceState,
        origin: Origin,
        t: Arc<dyn Transcriber>,
        language: String,
        notifier: Option<VoiceNotifier>,
    ) -> CmdResult<()> {
        if st.dictation.is_some() {
            return Err(Msg::new("dictation_in_use"));
        }
        if st.meeting.is_some() {
            return Err(Msg::new("meeting_in_use"));
        }
        // A press that came just before the shortcut was turned off opens
        // nothing: checked here, under the same lock the switch takes.
        if origin == Origin::Shortcut && !st.settings.shortcut {
            return Err(Msg::new("shortcut_off"));
        }
        let mic = st
            .microphone
            .clone()
            .ok_or_else(|| Msg::new("mic_unavailable"))?;
        let (belt, from_mic) = channel();
        let capture = mic
            .open(belt)
            .map_err(|e| Msg::new("mic_open_failed").because(e))?;
        let rate = capture.rate();
        let worker = std::thread::Builder::new()
            .name("ditado".into())
            .spawn(move || dictate(from_mic, rate, t.as_ref(), &language, notifier))
            .map_err(Msg::internal)?;
        st.dictation = Some(Dictation {
            capture,
            worker,
            origin,
        });
        st.error = None;
        Ok(())
    }

    /// Stops the dictation of a note and returns the text of what was said
    /// last. A dictation the shortcut started is not the window's to stop.
    pub fn dictation_stop(&self) -> CmdResult<String> {
        let taken = {
            let mut st = self.voice_state();
            match st.dictation.as_ref().map(|d| d.origin) {
                Some(Origin::Window) => st.dictation.take(),
                _ => None,
            }
        };
        match taken {
            Some(d) => d.finish(),
            None => Ok(String::new()),
        }
    }
}

impl Dictation {
    /// Stops the microphone and waits for the worker: closing the capture
    /// closes the belt, and the worker then transcribes the last piece and
    /// returns it.
    pub(crate) fn finish(self) -> Result<String, Msg> {
        drop(self.capture);
        self.worker
            .join()
            .map_err(|_| Msg::new("dictation_crashed"))?
    }
}

/// Transcribes one piece of `pcm` with the last words of `said` as the
/// prompt, so names and punctuation stay consistent from piece to piece,
/// and adds what was heard to `said`. Returns Whisper's segments (whose
/// text the caller wipes) and their words joined, as dictation puts them.
/// Shared by dictation and the meetings' transcript; `stop`, when given,
/// lets the model be given up midway.
pub(crate) fn hear(
    t: &dyn Transcriber,
    language: &str,
    said: &mut Zeroizing<String>,
    pcm: &[f32],
    stop: Option<&qn_voice::Stop>,
) -> Result<(Vec<qn_voice::text::Segment>, String), Msg> {
    use zeroize::Zeroize;
    // The last words said, cut where a character starts, with no second
    // copy of the whole text on the way.
    let from = said
        .char_indices()
        .rev()
        .nth(PROMPT_CHARS.saturating_sub(1))
        .map_or(0, |(i, _)| i);
    let mut options = Backend::options(language, Some(said[from..].to_owned()));
    options.stop = stop.cloned();
    let segments = t.transcribe(pcm, &options);
    if let Some(prompt) = options.prompt.as_mut() {
        prompt.zeroize();
    }
    let segments = segments.map_err(|e| Msg::new("transcription_failed").with("detail", e))?;
    let piece = text::plain(&segments);
    if !piece.is_empty() {
        qn_voice::text::join_wiped(said, &piece);
    }
    Ok((segments, piece))
}

/// The worker: from blocks of sound to text, until the belt closes.
fn dictate(
    from_mic: Receiver<Block>,
    rate: u32,
    t: &dyn Transcriber,
    language: &str,
    notifier: Option<VoiceNotifier>,
) -> Result<String, Msg> {
    use zeroize::Zeroize;
    let mut resampler = Resampler::new(rate);
    let mut chunker = Chunker::default();
    let mut said = Zeroizing::new(String::new());
    let transcribe = |pcm: &[f32], said: &mut Zeroizing<String>| -> Result<String, Msg> {
        let (mut segments, piece) = hear(t, language, said, pcm, None)?;
        for s in &mut segments {
            s.text.zeroize();
        }
        Ok(piece)
    };
    while let Ok(mut block) = from_mic.recv() {
        let mut pcm = resampler.push(&block.sound);
        block.sound.zeroize();
        let pieces = chunker.push(&pcm);
        // The resampled copy is wiped too; each piece wipes itself.
        pcm.zeroize();
        for piece in pieces {
            match transcribe(&piece, &mut said) {
                Ok(text) if !text.is_empty() => {
                    if let Some(n) = &notifier {
                        n(VoiceEvent::Text { text });
                    }
                }
                Ok(_) => {}
                Err(message) => {
                    if let Some(n) = &notifier {
                        n(VoiceEvent::Error { message });
                    }
                }
            }
        }
    }
    let mut tail = resampler.finish();
    let mut last = chunker.push(&tail);
    tail.zeroize();
    last.extend(chunker.finish());
    // A piece that fails does not take the ones before it down with it.
    let mut out = Vec::new();
    let mut failed = None;
    for piece in last {
        match transcribe(&piece, &mut said) {
            Ok(text) if !text.is_empty() => out.push(text),
            Ok(_) => {}
            Err(message) => failed = Some(message),
        }
    }
    drop(said);
    // The pieces are wiped once joined; only the joined text leaves.
    let joined = out.join(" ");
    out.iter_mut().for_each(Zeroize::zeroize);
    match failed {
        Some(message) if out.is_empty() => Err(message),
        Some(message) => {
            if let Some(n) = &notifier {
                n(VoiceEvent::Error { message });
            }
            Ok(joined)
        }
        None => Ok(joined),
    }
}

/// Deletes a model file; one already gone counts as deleted.
fn remove_file(path: &std::path::Path) -> CmdResult<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Msg::new("voice_model_delete_failed").with("detail", e)),
    }
}

/// Downloads Whisper model `m`'s files into `dir`, checked against their pinned
/// SHA-256s, reporting progress.
fn download(
    m: &'static WhisperModel,
    dir: &std::path::Path,
    progress: impl FnMut(u64, u64),
) -> Result<(), Msg> {
    model::download(&m.files(), dir, progress).map_err(download_cause)
}

/// Why a model download stopped: a file that does not match its pinned
/// checksum, or the connection or the disk (with the library's words).
fn download_cause(e: qn_voice::VoiceError) -> Msg {
    match e {
        qn_voice::VoiceError::Checksum { .. } => Msg::new("model_checksum"),
        other => Msg::new("download_interrupted").with("detail", other),
    }
}

/// Why the separator did not load: a file changed on disk since its
/// download (so the person deletes and downloads it again), or the engine.
fn voices_load_cause(e: qn_voice::VoiceError) -> Msg {
    match e {
        qn_voice::VoiceError::Checksum { .. } => Msg::new("model_checksum"),
        other => Msg::new("voices_load_failed").with("detail", other),
    }
}

/// Loads Whisper model `m` from `dir`, with the voice detector beside it.
fn load_whisper(
    m: &'static WhisperModel,
    dir: &std::path::Path,
) -> Result<Arc<dyn Transcriber>, Msg> {
    qn_voice::WhisperTranscriber::load(m.id, &dir.join(m.file.name), Some(&dir.join(VAD.name)))
        .map(|w| Arc::new(w) as Arc<dyn Transcriber>)
        .map_err(|e| Msg::new("voice_model_load_failed").with("detail", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_download_says_why_in_words_the_window_translates() {
        let bad = download_cause(qn_voice::VoiceError::Checksum {
            file: "ggml-base.bin".into(),
            got: "00".into(),
        });
        assert_eq!(bad.code, "model_checksum");
        let net = download_cause(qn_voice::VoiceError::Download("timed out".into()));
        assert_eq!(net.code, "download_interrupted");
        assert!(net.param("detail").is_some_and(|d| d.contains("timed out")));
    }

    #[test]
    fn a_separator_changed_on_disk_asks_for_a_new_download() {
        let changed = voices_load_cause(qn_voice::VoiceError::Checksum {
            file: VOICES.name.into(),
            got: "00".into(),
        });
        assert_eq!(changed.code, "model_checksum");
        let engine = voices_load_cause(qn_voice::VoiceError::Model("bad graph".into()));
        assert_eq!(engine.code, "voices_load_failed");
        assert!(
            engine
                .param("detail")
                .is_some_and(|d| d.contains("bad graph"))
        );
    }
}
