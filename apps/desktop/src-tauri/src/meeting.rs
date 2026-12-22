//! Meeting recording for the window (phase 20, deliverable 5): the
//! microphone and, when the person confirms it for that meeting, the sound
//! the computer plays, each on its own channel.
//!
//! Before the first meeting the window explains that recording other people
//! needs their consent; the backend refuses to start until that was shown.
//! Each meeting asks again before it records the computer's sound. While a
//! meeting records, the window keeps a notice on screen. The sound is
//! discarded by default; kept, it goes into the encrypted vault in pieces
//! of a few seconds and erases itself the chosen number of days after the
//! meeting. Like a court recorder whose tape is either never kept or goes
//! into the safe with a shred-by date on it.
//!
//! Each source has a worker of its own, like dictation's: the device drops
//! blocks of sound on a belt; the worker converts them to 16 kHz and, when
//! the sound is kept, writes a piece to the vault every few seconds. A
//! meeting and dictation never use the microphone at the same time.
//!
//! When the person asks for a transcript (deliverable 6), each worker also
//! cuts its sound at the pauses and hands the pieces to one scribe, a
//! thread that reads them with Whisper one at a time and writes each line
//! to the vault with its channel and its time, then shows it in the window.
//! The channel tells who spoke: the microphone is the person, the
//! computer's sound is the others; their names are the person's to give.
//! Like a stenographer with one headphone per side of the table.
//!
//! The other side of the table can hold several people. When the person
//! downloaded the voice separator in "Voz" (deliverable 6b), the scribe
//! also takes a voiceprint of each line of the computer's sound and sorts
//! the voices as they come ("Outro 1", "Outro 2"…), for the person to
//! name. Voiceprints stay in memory and are never written anywhere.
//! Ideas from Meetily (Zackriya Solutions, MIT) and OpenWhispr (MIT); no
//! code from either.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use qn_core::{
    MAX_KEEP_DAYS, MAX_MEETING_SECONDS, MAX_TRANSCRIPT_DAYS, MAX_VOICES, MEETING_RATE, MICROPHONE,
    Meeting, MeetingLine, MeetingTranscript, SYSTEM_SOUND,
};
use qn_voice::audio::Resampler;
use qn_voice::chunker::{Chunker, Timed};
use qn_voice::speakers::{SAME_VOICE, Speakers, Voiceprinter};
use qn_voice::{Stop, Transcriber};
use serde::Serialize;
use zeroize::{Zeroize, Zeroizing};

use crate::backend::{Backend, CmdResult};
use crate::msg::Msg;
use crate::voice::{Block, Capture, Microphone, VoiceEvent, VoiceNotifier, VoiceState};

/// Samples in each piece written to the vault: 5 seconds.
const PIECE: usize = 5 * MEETING_RATE as usize;

/// How often kept sound whose time ran out is looked for while the app
/// runs: once a minute, so it is gone within a minute of its deadline even
/// when nobody opens the meetings window.
const TIDY_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// Writes piece `seq` of `source`'s sound to the vault; false when the
/// meeting is gone or its sound is not kept.
type Keeper = Arc<dyn Fn(u8, u32, &[f32]) -> CmdResult<bool> + Send + Sync>;

/// Writes lines of the transcript to the vault; false when the meeting is
/// gone.
type Writer = Box<dyn Fn(&[MeetingLine]) -> CmdResult<bool> + Send>;

/// Pieces that may wait for the scribe, from both sources together: six,
/// each between a pause and 20 seconds of sound. When the model is slower
/// than the meeting, newer pieces are left out (and the window says so)
/// instead of the queue growing for hours, like a stenographer who skips a
/// sentence rather than stop the room. Stopping the meeting waits for the
/// pieces already taken; closing the vault does not (see [`Ending`]).
const BACKLOG: usize = 6;

/// How a meeting ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ending {
    /// The person stopped it: the scribe writes every piece it took.
    Drain,
    /// The vault closes or the meeting is erased: the model is told to stop
    /// at once and the pieces still waiting are left out, so closing never
    /// waits for a slow model. The transcript is marked incomplete.
    Cut,
}

/// What [`Recording::finish`] hands back.
struct Finished {
    id: String,
    /// When the devices closed, before the scribe wrote its last lines.
    ended_at: i64,
    /// What went wrong with the sound.
    trouble: Option<Msg>,
    /// What went wrong with the transcript.
    missed: Option<Msg>,
}

/// What the person is told when a meeting ends with sound or lines lost:
/// each cause that happened, both in one sentence when both did, so the
/// last word on the meeting leaves neither out. None when nothing was lost.
fn ending_trouble(trouble: Option<Msg>, missed: Option<Msg>) -> Option<Msg> {
    match (trouble, missed) {
        (Some(t), Some(m)) => Some(
            Msg::new("meeting_sound_and_lines_not_all_kept")
                .because(t)
                .and_because(m),
        ),
        (Some(t), None) => Some(Msg::new("meeting_sound_not_all_kept").because(t)),
        (None, Some(m)) => Some(Msg::new("meeting_transcript_incomplete").because(m)),
        (None, None) => None,
    }
}

/// Samples at 16 kHz in `d`: where a source's timeline starts on the
/// meeting's clock.
fn samples_in(d: std::time::Duration) -> u64 {
    u64::try_from(d.as_micros() * u128::from(MEETING_RATE) / 1_000_000).unwrap_or(u64::MAX)
}

/// A piece of one source's sound, cut at a pause, on its way to the scribe.
struct Heard {
    source: u8,
    piece: Timed,
}

/// A meeting being recorded. Dropping its captures closes the belts, and
/// the workers then write what is left and stop.
pub(crate) struct Recording {
    id: String,
    started_at: i64,
    system_sound: bool,
    keep_days: Option<u32>,
    captures: Vec<Box<dyn Capture>>,
    workers: Vec<JoinHandle<()>>,
    /// The first thing that went wrong while recording, for the notice.
    trouble: Arc<Mutex<Option<Msg>>>,
    /// The thread that writes the transcript, when one was asked for. It
    /// ends once every worker has handed over its last piece.
    scribe: Option<JoinHandle<()>>,
    /// The first thing that went wrong with the transcript.
    missed: Arc<Mutex<Option<Msg>>>,
    /// Why the voices of the computer's sound are not told apart, when
    /// the separator failed. Neither sound nor lines are lost then, so it
    /// is only shown, never the meeting's last word.
    voices_trouble: Arc<Mutex<Option<Msg>>>,
    /// Tells the scribe and its model to stop now, when the meeting is cut.
    stop: Stop,
    /// When the recording began: every source's lines are timed from it,
    /// so the two channels share one clock.
    clock: std::time::Instant,
}

/// The meeting being recorded, as the notice shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingNow {
    pub id: String,
    pub started_at: i64,
    pub system_sound: bool,
    /// The sound is kept for this many days; none when it is discarded.
    pub keep_days: Option<u32>,
    /// What went wrong while recording, if anything did: the sound may not
    /// all be kept.
    pub trouble: Option<Msg>,
    /// What is said is being written down.
    pub transcribing: bool,
    /// What went wrong with the transcript, if anything did: some lines
    /// may be missing.
    pub transcript_trouble: Option<Msg>,
    /// Why the voices of the computer's sound are not told apart, if the
    /// separator failed: its lines then all go to the channel as a whole.
    pub voices_trouble: Option<Msg>,
}

/// What the meetings panel and the notice show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingStatus {
    /// The meeting being recorded, if any.
    pub recording: Option<MeetingNow>,
    /// The first-use explanation about consent was shown.
    pub explained: bool,
    /// This build can use a microphone.
    pub microphone: bool,
    /// This build can record the computer's sound.
    pub system_sound: bool,
    /// A dictation is using the microphone.
    pub dictating: bool,
    /// A Whisper model is ready, so a meeting can be transcribed.
    pub transcriber: bool,
    /// The voice separator is downloaded: the voices of the computer's
    /// sound are told apart in the transcript.
    pub voices: bool,
    pub max_seconds: u64,
    pub max_keep_days: u32,
    /// The longest deadline a transcript may be given, in days.
    pub max_transcript_days: u32,
}

/// How a meeting is to be recorded, as the window's start dialog asks.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingStart {
    /// Record the computer's sound as well as the microphone.
    pub system_sound: bool,
    /// The person confirmed, for this meeting, that the computer's sound
    /// may be recorded (the others were told).
    pub system_confirmed: bool,
    /// Keep the sound for this many days; none discards it.
    pub keep_days: Option<u32>,
    /// Write down what is said while it is said.
    pub transcribe: bool,
    /// Erase the transcript and the speakers' names this many days after
    /// the meeting ends; none keeps them until the person deletes the
    /// meeting. Ignored without a transcript.
    pub transcript_days: Option<u32>,
}

/// The record of what was agreed, kept with the meeting.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Consent<'a> {
    /// The first-use explanation about others' consent was shown.
    explained: bool,
    microphone: bool,
    system_sound: bool,
    /// The computer's sound was confirmed for this meeting.
    system_confirmed: bool,
    keep_days: Option<u32>,
    /// What was said is written down.
    transcribe: bool,
    /// The transcript erases itself this many days after the end.
    transcript_days: Option<u32>,
    /// The voices of the computer's sound are told apart (voiceprints in
    /// memory only).
    voices: bool,
    app: &'a str,
}

impl Backend {
    /// The computer's sound for meetings. Set once at start; the tests give a recorded one.
    pub fn set_system_sound(&self, s: Arc<dyn Microphone>) {
        self.voice_state().system_sound = Some(s);
    }

    /// Where meeting recording stands.
    pub fn meeting_status(&self) -> MeetingStatus {
        let st = self.voice_state();
        MeetingStatus {
            recording: st.meeting.as_ref().map(Recording::now),
            explained: st.settings.meetings_explained,
            microphone: st.microphone.is_some(),
            system_sound: st.system_sound.is_some(),
            dictating: st.dictation.is_some(),
            transcriber: Self::transcriber_in(&st).is_ok(),
            voices: self.voiceprints_in(&st).is_some(),
            max_seconds: MAX_MEETING_SECONDS,
            max_keep_days: MAX_KEEP_DAYS,
            max_transcript_days: MAX_TRANSCRIPT_DAYS,
        }
    }

    /// Records that the first-use explanation about consent was shown, so
    /// meetings may start. Saved beside the models, like the voice choices.
    pub fn meeting_explained(&self) -> CmdResult<()> {
        let mut st = self.voice_state();
        st.settings.meetings_explained = true;
        self.save_voice_settings(&st.settings)
    }

    /// Starts recording a meeting as `how` says. Refused before the
    /// first-use explanation, while a dictation or another meeting uses the
    /// microphone, with the vault locked, and for the computer's sound when
    /// it was not confirmed for this meeting.
    pub fn meeting_start(self: &Arc<Self>, how: &MeetingStart) -> CmdResult<MeetingNow> {
        let mut st = self.voice_state();
        if !st.settings.meetings_explained {
            return Err(Msg::new("meeting_not_explained"));
        }
        if st.meeting.is_some() {
            return Err(Msg::new("meeting_in_use"));
        }
        if st.dictation.is_some() {
            return Err(Msg::new("meeting_dictating"));
        }
        if how.system_sound && !how.system_confirmed {
            return Err(Msg::new("meeting_system_not_confirmed"));
        }
        let mic = st
            .microphone
            .clone()
            .ok_or_else(|| Msg::new("mic_unavailable"))?;
        let system = if how.system_sound {
            Some(
                st.system_sound
                    .clone()
                    .ok_or_else(|| Msg::new("system_sound_unavailable"))?,
            )
        } else {
            None
        };
        // The model is taken under the same lock as the checks: one being
        // removed meanwhile is either here for the whole meeting or refused.
        let scribe = if how.transcribe {
            Some(Self::transcriber_in(&st)?)
        } else {
            None
        };
        // Voices are told apart on the computer's sound only, and only in
        // a transcript.
        let voices = if how.transcribe && how.system_sound {
            self.voiceprints_in(&st)
        } else {
            None
        };
        // A deadline means something only for a transcript.
        let transcript_days = how.transcript_days.filter(|_| how.transcribe);
        let consent = serde_json::to_string(&Consent {
            explained: true,
            microphone: true,
            system_sound: how.system_sound,
            system_confirmed: how.system_sound && how.system_confirmed,
            keep_days: how.keep_days,
            transcribe: how.transcribe,
            transcript_days,
            voices: voices.is_some(),
            app: env!("CARGO_PKG_VERSION"),
        })
        .map_err(Msg::internal)?;
        // Written down first, under the dictation lock, so the meeting and
        // what was agreed exist before any sound does.
        let now = qn_core::now_ms();
        let id = self.with(|ws| {
            ws.meetings_tidy(now, None)?;
            let id = ws.meeting_begin(
                now,
                how.system_sound,
                &consent,
                how.keep_days,
                transcript_days,
            )?;
            // Pending until it ends, so an app that stops mid-meeting
            // leaves it marked incomplete, not quietly short.
            if how.transcribe {
                ws.meeting_transcript_begin(&id)?;
            }
            Ok(id)
        })?;
        let keeper: Option<Keeper> = how.keep_days.map(|_| {
            let b = Arc::clone(self);
            let id = id.clone();
            Arc::new(move |source: u8, seq: u32, pcm: &[f32]| {
                b.with(|ws| ws.meeting_sound_put(&id, source, seq, pcm))
            }) as Keeper
        });
        let mut recording = Recording {
            id: id.clone(),
            started_at: now,
            system_sound: how.system_sound,
            keep_days: how.keep_days,
            captures: Vec::new(),
            workers: Vec::new(),
            trouble: Arc::new(Mutex::new(None)),
            scribe: None,
            missed: Arc::new(Mutex::new(None)),
            voices_trouble: Arc::new(Mutex::new(None)),
            stop: Stop::default(),
            clock: std::time::Instant::now(),
        };
        let mut ears = match scribe {
            Some((t, language)) => {
                let b = Arc::clone(self);
                let at = id.clone();
                let write: Writer =
                    Box::new(move |lines| b.with(|ws| ws.meeting_lines_put(&at, lines)));
                match recording.listen(t, language, voices, write, st.notifier.clone()) {
                    Ok(to) => Some(to),
                    Err(e) => {
                        // No scribe, no meeting: nothing of it stays behind.
                        let _ = self.with(|ws| ws.meeting_delete(&id));
                        return Err(e);
                    }
                }
            }
            None => None,
        };
        let sources = std::iter::once((MICROPHONE, mic)).chain(system.map(|s| (SYSTEM_SOUND, s)));
        for (source, device) in sources {
            if let Err(e) = recording.add(source, device.as_ref(), keeper.clone(), ears.clone()) {
                // Nothing half-started stays behind: what opened stops, and
                // the meeting is erased with what it kept. The scribe's
                // belt is let go first, so it ends with the workers.
                drop(ears.take());
                recording.finish(Ending::Cut);
                let _ = self.with(|ws| ws.meeting_delete(&id));
                let failed = if source == MICROPHONE {
                    Msg::new("mic_open_failed")
                } else {
                    Msg::new("system_sound_open_failed")
                };
                return Err(failed.because(e));
            }
        }
        // Only the workers hold the scribe's belt now: once the last of
        // them stops, the scribe writes what is left and ends.
        drop(ears);
        let now = recording.now();
        self.meeting_cut_publish(id.clone(), recording.stop.clone());
        st.meeting = Some(recording);
        Ok(now)
    }

    /// Stops the meeting being recorded and returns it as the list shows
    /// it; none when no meeting was recording.
    pub fn meeting_stop(&self) -> CmdResult<Option<Meeting>> {
        let mut st = self.voice_state();
        self.meeting_end_under(&mut st, Ending::Drain)
    }

    /// Stops the meeting in `st`, if any, and writes its end. The dictation
    /// lock (`st`) stays held until the last piece and the end are written,
    /// so the meeting never looks stopped while its workers still write:
    /// locking the vault, which takes the same lock first, waits for them,
    /// and no new meeting or dictation starts in between. The workers only
    /// need the vault's lock, which is free meanwhile. The end written is
    /// when the devices closed, not when the scribe finished; a transcript
    /// that lost lines is marked so in the list.
    pub(crate) fn meeting_end_under(
        &self,
        st: &mut VoiceState,
        ending: Ending,
    ) -> CmdResult<Option<Meeting>> {
        let Some(recording) = st.meeting.take() else {
            return Ok(None);
        };
        let Finished {
            id,
            ended_at,
            trouble,
            missed,
        } = recording.finish(ending);
        // Only once it has finished: a stop still writing its last lines
        // can be cut until then.
        self.meeting_cut_slot().on = None;
        // The lines lost are marked before the end, which settles the
        // pending transcript: an app that stops in between still leaves the
        // mark.
        let meeting = self.with(|ws| {
            if missed.is_some() {
                ws.meeting_transcript_incomplete(&id)?;
            }
            ws.meeting_end(&id, ended_at)?;
            ws.meeting(&id)
        })?;
        match ending_trouble(trouble, missed) {
            Some(m) => Err(m),
            None => Ok(meeting),
        }
    }

    /// The switch that cuts the meeting's transcript, with that meeting's
    /// id and the locks of the vault under way, behind its own lock.
    fn meeting_cut_slot(&self) -> std::sync::MutexGuard<'_, MeetingCut> {
        self.meeting_cut
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Puts the switch of the meeting `id`, now on, where a lock or a
    /// delete can reach it. If the vault is being locked meanwhile, the
    /// switch is turned at once: that lock looked before the meeting was
    /// on and found nothing to cut, and a "Stop" that gets the dictation
    /// lock before it must not make it wait for the model.
    fn meeting_cut_publish(&self, id: String, stop: Stop) {
        let mut slot = self.meeting_cut_slot();
        if slot.locking > 0 {
            stop.set();
        }
        slot.on = Some((id, stop));
    }

    /// Marks a lock of the vault as under way until the returned guard is
    /// dropped, and tells the transcript of the meeting being recorded, or
    /// being stopped, to stop now: the model stops mid-piece and the pieces
    /// still waiting are left out (`meeting_transcript_cut`), so the stop
    /// that holds the dictation lock finishes at once. A meeting that comes
    /// on while the guard lives is cut as it comes on. Does not take the
    /// dictation lock.
    pub(crate) fn meeting_locking(&self) -> Locking<'_> {
        let mut slot = self.meeting_cut_slot();
        slot.locking += 1;
        if let Some((_, stop)) = slot.on.as_ref() {
            stop.set();
        }
        Locking(self)
    }

    /// Cuts like [`Backend::meeting_locking`], only when the meeting on is `id`: a
    /// delete of another meeting leaves a stop to write all its lines.
    fn meeting_cut_if(&self, id: &str) {
        if let Some((on, stop)) = self.meeting_cut_slot().on.as_ref()
            && on == id
        {
            stop.set();
        }
    }

    /// Erases the kept sound whose time ran out by the time `clock` reads
    /// and closes the meetings an app that stopped mid-recording left open,
    /// then runs `f` on the vault in the same step. The dictation lock is
    /// held throughout, so a meeting that starts meanwhile is never taken
    /// for one left open. The clock is read only once both locks are held:
    /// a call that waited behind a long save still sees the deadline that
    /// passed while it waited.
    fn meetings_tidied<T>(
        &self,
        clock: impl FnOnce() -> i64,
        f: impl FnOnce(&mut qn_core::Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        let st = self.voice_state();
        let recording = st.meeting.as_ref().map(|r| r.id.as_str());
        self.with(|ws| {
            ws.meetings_tidy(clock(), recording)?;
            f(ws)
        })
    }

    /// One round of the clean-up that keeps the promise of erasing the
    /// sound on its day, as if the clock `now` were the time. Fails with
    /// `vault_locked` while the vault is closed (nothing to clean then).
    #[doc(hidden)]
    pub fn meetings_tidy_round(&self, now: i64) -> CmdResult<()> {
        self.meetings_tidied(|| now, |_| Ok(()))
    }

    /// Starts the thread that runs [`Backend::meetings_tidy_round`] every
    /// minute for the life of the app, like a cleaner who checks the
    /// shred-by dates on every pass and not only when someone asks. Runs
    /// at the app's start and at each unlock; once running, it is not
    /// started twice, and if it could not start the next call tries again.
    pub fn start_meetings_tidy(self: &Arc<Self>) {
        self.start_meetings_tidy_with(|round| {
            std::thread::Builder::new()
                .name("reunioes-limpeza".into())
                .spawn(round)
                .map(drop)
        });
    }

    /// [`Backend::start_meetings_tidy`] with `spawn` starting the thread,
    /// so a thread that cannot start can be tried in the tests.
    fn start_meetings_tidy_with(
        self: &Arc<Self>,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<()>,
    ) {
        use std::sync::atomic::Ordering;
        if self.meetings_tidy_on.swap(true, Ordering::SeqCst) {
            return;
        }
        let b = Arc::clone(self);
        let started = spawn(Box::new(move || {
            loop {
                // The unlock that starts this has just cleaned, so the first
                // round waits a minute like the others.
                std::thread::sleep(TIDY_EVERY);
                // Locked: nothing to clean; the next round looks again.
                let _ = b.meetings_tidied(qn_core::now_ms, |_| Ok(()));
            }
        }));
        if let Err(e) = started {
            // Without the thread the list, the start, the saving and the
            // unlock still clean before they read, so nothing expired is
            // ever shown; the next unlock tries to start it again.
            self.meetings_tidy_on.store(false, Ordering::SeqCst);
            eprintln!("reunioes-limpeza: {e}");
        }
    }

    /// Every meeting on this device, newest first, after erasing the sound
    /// whose time ran out.
    pub fn meetings(&self) -> CmdResult<Vec<Meeting>> {
        self.meetings_tidied(qn_core::now_ms, |ws| ws.meetings())
    }

    /// Erases meeting `id` and its sound. The meeting being recorded, or
    /// being stopped, is cut first, without waiting for the model: its
    /// lines are erased anyway, so a stop still writing them is told to
    /// stop before the dictation lock it holds is asked for.
    pub fn meeting_delete(&self, id: &str) -> CmdResult<()> {
        self.meeting_cut_if(id);
        let mut st = self.voice_state();
        if st.meeting.as_ref().is_some_and(|r| r.id == id) {
            // Its sound and lines are being erased anyway: a write that
            // failed on the way out changes nothing.
            let _ = self.meeting_end_under(&mut st, Ending::Cut);
        }
        drop(st);
        self.with(|ws| ws.meeting_delete(id).map(|_| ()))
    }

    /// Meeting `id`'s transcript so far, with the names given to its
    /// speakers.
    pub fn meeting_transcript(&self, id: &str) -> CmdResult<MeetingTranscript> {
        // Cleaned first, in the same step: a transcript past its day is
        // never read, even when the clean-up's last round was before it.
        self.meetings_tidied(qn_core::now_ms, |ws| ws.meeting_transcript(id))
    }

    /// Names voice `speaker` of `source` in meeting `id` as the person
    /// calls them (0 is the channel as a whole, 1 and up the voices told
    /// apart on the computer's sound); a blank name takes it away.
    pub fn meeting_speaker_name(
        &self,
        id: &str,
        source: u8,
        speaker: u8,
        name: &str,
    ) -> CmdResult<()> {
        self.with(
            |ws| match ws.meeting_speaker_name(id, source, speaker, name)? {
                true => Ok(()),
                false => Err(qn_core::CoreError::NotFound(id.to_owned())),
            },
        )
    }

    /// Saves meeting `id`'s kept sound as a WAV file named `name` in
    /// `dir`, under a name not taken there, and says where.
    pub fn meeting_save_wav(&self, dir: &Path, id: &str, name: &str) -> CmdResult<PathBuf> {
        // Cleaned first, in the same step: sound past its day is never
        // saved, even when the clean-up's last round was before the day.
        self.meetings_tidied(qn_core::now_ms, |ws| match ws.meeting(id)? {
            None => Err(qn_core::CoreError::NotFound(id.to_owned())),
            Some(m) if m.seconds == 0 => Ok(Err(Msg::new("meeting_no_sound"))),
            Some(_) => Ok(crate::backend::save_titled_with(
                dir,
                name,
                "reuniao",
                "wav",
                |f| {
                    use std::io::Write;
                    let mut w = std::io::BufWriter::new(f);
                    ws.meeting_wav_into(id, &mut w)
                        .map_err(|e| std::io::Error::other(e.to_string()))?;
                    w.flush()
                },
            )),
        })?
    }
}

impl Recording {
    /// Opens `device` and starts the worker that keeps its sound as
    /// `source`.
    fn add(
        &mut self,
        source: u8,
        device: &dyn Microphone,
        keeper: Option<Keeper>,
        ears: Option<SyncSender<Heard>>,
    ) -> Result<(), Msg> {
        let (belt, from) = channel();
        let capture = device.open(belt)?;
        let rate = capture.rate();
        let trouble = Arc::clone(&self.trouble);
        let ears = ears.map(|to| Ears {
            to,
            missed: Arc::clone(&self.missed),
            source,
            chunker: Chunker::default(),
            room: MAX_MEETING_SECONDS * u64::from(MEETING_RATE),
            clock: self.clock,
            origin: None,
        });
        let worker = std::thread::Builder::new()
            .name(
                if source == MICROPHONE {
                    "reuniao-microfone"
                } else {
                    "reuniao-sistema"
                }
                .into(),
            )
            .spawn(move || record(from, rate, source, keeper, ears, &trouble))
            .map_err(Msg::internal)?;
        self.captures.push(capture);
        self.workers.push(worker);
        Ok(())
    }

    /// Starts the scribe that writes the transcript with `t` in
    /// `language` through `write` and shows each line through `notify`.
    /// With `voices`, it first loads the voice separator and tells apart
    /// the voices of the computer's sound; one that fails to load is
    /// reported and the computer's sound then speaks as a whole. Returns
    /// its belt, for the workers to hand it their pieces.
    fn listen(
        &mut self,
        t: Arc<dyn Transcriber>,
        language: String,
        voices: Option<VoiceprintLoader>,
        write: Writer,
        notify: Option<VoiceNotifier>,
    ) -> Result<SyncSender<Heard>, Msg> {
        let (to, from) = sync_channel(BACKLOG);
        let missed = Arc::clone(&self.missed);
        let trouble = Arc::clone(&self.voices_trouble);
        let stop = self.stop.clone();
        let id = self.id.clone();
        let scribe = std::thread::Builder::new()
            .name("reuniao-transcricao".into())
            .spawn(move || {
                // Loaded here, so the meeting starts without waiting for it;
                // pieces wait in the belt meanwhile. A cut meeting does not
                // wait for the load, see `load_voices`.
                let mut voices = voices.and_then(|load| load_voices(load, &stop, &trouble));
                let hearing = Hearing {
                    model: t.as_ref(),
                    language: &language,
                    voices: voices.as_mut().map(|v| (v, trouble.as_ref())),
                };
                transcribe(
                    from,
                    hearing,
                    &write,
                    |lines| {
                        if let Some(n) = &notify {
                            n(VoiceEvent::MeetingLines {
                                meeting: id.clone(),
                                lines,
                            });
                        }
                    },
                    &missed,
                    &stop,
                );
            })
            .map_err(Msg::internal)?;
        self.scribe = Some(scribe);
        Ok(to)
    }

    /// The meeting as the notice shows it.
    fn now(&self) -> MeetingNow {
        MeetingNow {
            id: self.id.clone(),
            started_at: self.started_at,
            system_sound: self.system_sound,
            keep_days: self.keep_days,
            trouble: self.trouble(),
            transcribing: self.scribe.is_some(),
            transcript_trouble: self
                .missed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone(),
            voices_trouble: self
                .voices_trouble
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone(),
        }
    }

    /// What went wrong so far: in a worker, or as a device reported it.
    fn trouble(&self) -> Option<Msg> {
        self.trouble
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .or_else(|| self.captures.iter().find_map(|c| c.trouble()))
    }

    /// Stops the devices and waits for the workers to write what is left,
    /// then for the scribe: it writes the last lines, or on a cut stops its
    /// model and leaves the waiting pieces out.
    fn finish(mut self, ending: Ending) -> Finished {
        if ending == Ending::Cut {
            // Before the devices close, so the last pieces are not read.
            self.stop.set();
        }
        // A device's error is read before the device is closed.
        let device = self.captures.iter().find_map(|c| c.trouble());
        self.captures.clear();
        let ended_at = qn_core::now_ms();
        let mut crashed = false;
        for w in self.workers.drain(..) {
            crashed |= w.join().is_err();
        }
        let mut trouble = self
            .trouble
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .or(device);
        if crashed {
            trouble.get_or_insert_with(|| Msg::new("meeting_crashed"));
        }
        // The scribe ends once the workers let go of its queue: joined
        // after them, so it writes their last pieces first.
        let scribe_crashed = self.scribe.take().is_some_and(|s| s.join().is_err());
        let missed = self
            .missed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .or_else(|| scribe_crashed.then(|| Msg::new("meeting_crashed")));
        Finished {
            id: std::mem::take(&mut self.id),
            ended_at,
            trouble,
            missed,
        }
    }
}

/// Keeps the first thing that went wrong while recording, at once, so the
/// notice on screen shows it during the meeting and not only at the end.
fn report(trouble: &Mutex<Option<Msg>>, e: Msg) {
    trouble
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert(e);
}

/// The worker for one source: from blocks of sound to 16 kHz pieces in the
/// vault (when kept), until the belt closes. Beyond the longest a meeting
/// may last, the sound is no longer kept and `meeting_too_long` is reported.
/// Every buffer is wiped.
fn record(
    from: Receiver<Block>,
    rate: u32,
    source: u8,
    keeper: Option<Keeper>,
    mut ears: Option<Ears>,
    trouble: &Mutex<Option<Msg>>,
) {
    let mut resampler = Resampler::new(rate);
    let mut piece = Piece {
        keeper,
        source,
        seq: 0,
        buf: Zeroizing::new(Vec::with_capacity(PIECE)),
        room: MAX_MEETING_SECONDS * u64::from(MEETING_RATE),
        trouble,
    };
    for mut block in from.iter() {
        // The first block pins where this source starts, from the stamp the
        // device put on it: however long it waited on the belt, that wait
        // is never counted as time in the meeting.
        if let Some(e) = ears.as_mut() {
            e.heard_from(block.at, block.sound.len(), rate);
        }
        let mut pcm = resampler.push(&block.sound);
        block.sound.zeroize();
        piece.take(&pcm);
        if let Some(e) = ears.as_mut() {
            e.take(&pcm);
        }
        pcm.zeroize();
    }
    let mut tail = resampler.finish();
    piece.take(&tail);
    if let Some(mut e) = ears {
        e.take(&tail);
        e.finish();
    }
    tail.zeroize();
    piece.flush();
}

/// Where a lock of the vault, or the delete of a meeting, reaches the
/// transcript of the meeting on without waiting for the dictation lock.
#[derive(Default)]
pub(crate) struct MeetingCut {
    /// The meeting being recorded or stopped, with its switch.
    on: Option<(String, Stop)>,
    /// How many locks of the vault are under way: a meeting that comes on
    /// meanwhile has its switch turned at once.
    locking: usize,
}

/// A lock of the vault under way (see [`Backend::meeting_locking`]); once
/// dropped, meetings that come on are no longer cut for it.
pub(crate) struct Locking<'a>(&'a Backend);

impl Drop for Locking<'_> {
    fn drop(&mut self) {
        let mut slot = self.0.meeting_cut_slot();
        slot.locking = slot.locking.saturating_sub(1);
    }
}

/// What a worker hands the scribe: its sound cut at the pauses, up to the
/// longest a meeting may last.
struct Ears {
    to: SyncSender<Heard>,
    /// Where a piece left out is reported.
    missed: Arc<Mutex<Option<Msg>>>,
    source: u8,
    chunker: Chunker,
    /// Samples that may still be transcribed.
    room: u64,
    /// The meeting's clock, shared by every source.
    clock: std::time::Instant,
    /// Where this source's first sample sits on the meeting's clock, once
    /// its first block came in.
    origin: Option<u64>,
}

impl Ears {
    /// Pins where this source's sound starts on the meeting's clock from
    /// its first block (`len` samples at `rate`, handed over by the device
    /// `at`): that moment, less how long the block lasts. A device that
    /// took long to open is timed from when it began hearing, not from
    /// when it was asked to open, and a worker that reads the block late
    /// changes nothing, so the lines never sit earlier or later than what
    /// was said. Later blocks change nothing either.
    fn heard_from(&mut self, at: std::time::Instant, len: usize, rate: u32) {
        if self.origin.is_none() {
            let came = samples_in(at.saturating_duration_since(self.clock));
            let lasts =
                (len as u64).saturating_mul(u64::from(MEETING_RATE)) / u64::from(rate.max(1));
            self.origin = Some(came.saturating_sub(lasts));
        }
    }

    /// Adds `pcm` (16 kHz) and hands over the pieces that are ready. Past
    /// the longest a meeting may last nothing more is transcribed and
    /// `meeting_transcript_too_long` is reported. A scribe that is gone
    /// takes nothing: its pieces wipe themselves.
    fn take(&mut self, pcm: &[f32]) {
        let n = pcm
            .len()
            .min(usize::try_from(self.room).unwrap_or(usize::MAX));
        self.room -= n as u64;
        if n < pcm.len() {
            report(&self.missed, Msg::new("meeting_transcript_too_long"));
        }
        for piece in self.chunker.push_timed(&pcm[..n]) {
            self.hand(piece);
        }
    }

    /// Hands over the last piece, when the recording stops.
    fn finish(mut self) {
        if let Some(piece) = self.chunker.finish_timed() {
            self.hand(piece);
        }
    }

    /// Puts `piece` in the scribe's queue without waiting: the recording
    /// never stops for the model. A full queue leaves it out, wiped, and
    /// says lines are missing; a scribe that is gone takes nothing.
    fn hand(&self, mut piece: Timed) {
        // A piece only comes from sound, so the origin is pinned by now;
        // the clock as it stands is the fallback that never runs early.
        let origin = self
            .origin
            .unwrap_or_else(|| samples_in(self.clock.elapsed()));
        piece.at += origin;
        let heard = Heard {
            source: self.source,
            piece,
        };
        if let Err(TrySendError::Full(_)) = self.to.try_send(heard) {
            report(&self.missed, Msg::new("meeting_transcript_behind"));
        }
    }
}

/// How the scribe hears: the speech model, the spoken language, and, when
/// the voices of the computer's sound are told apart, the separator with
/// the slot where its failures are shown.
struct Hearing<'a> {
    model: &'a dyn Transcriber,
    language: &'a str,
    voices: Option<(&'a mut Voices, &'a Mutex<Option<Msg>>)>,
}

/// The scribe: reads each piece with the model of `hearing`, one at a time and in the order
/// they came, and writes its lines through `write`, then hands them to
/// `show`. Each source keeps its own last words as the prompt, so one
/// side's spelling does not bleed into the other's. A piece that fails
/// does not stop the rest; the first failure is kept in `missed`. Once
/// `stop` is set the model stops mid-piece and the pieces still waiting
/// are left out, reported as `meeting_transcript_cut`. Every piece and
/// every line read is wiped; a line longer than the vault keeps is cut
/// here, so the line shown is the line kept. With its `voices`, each line of
/// the computer's sound gets the voice that said it (its stretch of the
/// piece, by the line's times); the microphone is always one voice.
fn transcribe(
    from: Receiver<Heard>,
    hearing: Hearing<'_>,
    write: &Writer,
    show: impl Fn(Vec<MeetingLine>),
    missed: &Mutex<Option<Msg>>,
    stop: &Stop,
) {
    let Hearing {
        model: t,
        language,
        mut voices,
    } = hearing;
    let mut said = [Zeroizing::new(String::new()), Zeroizing::new(String::new())];
    while let Ok(h) = from.recv() {
        if stop.is_set() {
            report(missed, Msg::new("meeting_transcript_cut"));
            continue;
        }
        let at_ms = h.piece.at * 1000 / u64::from(MEETING_RATE);
        let side = &mut said[usize::from(h.source == SYSTEM_SOUND)];
        let heard = crate::voice::hear(t, language, side, &h.piece.pcm, Some(stop));
        let (mut segments, mut words) = match heard {
            Ok(heard) => heard,
            Err(e) => {
                // A model told to stop fails its piece: that is the cut,
                // not a fault.
                report(
                    missed,
                    if stop.is_set() {
                        Msg::new("meeting_transcript_cut")
                    } else {
                        e
                    },
                );
                continue;
            }
        };
        words.zeroize();
        let mut lines: Vec<MeetingLine> = segments
            .iter()
            .filter_map(|s| {
                qn_voice::text::clean(&s.text).map(|mut text| {
                    // `clean` trims, so the kept part is a prefix.
                    text.truncate(qn_core::fit_line(&text).len());
                    let speaker = match &mut voices {
                        // Once the meeting is cut, no more voices are told
                        // apart: the lines left are the computer's as a whole.
                        Some((v, trouble)) if h.source == SYSTEM_SOUND && !stop.is_set() => {
                            v.who(stretch(&h.piece.pcm, s.start_ms, s.end_ms), trouble)
                        }
                        _ => 0,
                    };
                    MeetingLine {
                        source: h.source,
                        speaker,
                        start_ms: s.start_ms + at_ms,
                        end_ms: s.end_ms.max(s.start_ms) + at_ms,
                        text,
                    }
                })
            })
            .collect();
        for s in &mut segments {
            s.text.zeroize();
        }
        if lines.is_empty() {
            continue;
        }
        match write(&lines) {
            Ok(true) => show(std::mem::take(&mut lines)),
            // The meeting was deleted meanwhile: its lines go with it.
            Ok(false) => {}
            Err(e) => report(missed, e),
        }
        for l in &mut lines {
            l.text.zeroize();
        }
    }
}

/// Makes the voice separator for a meeting (about a second to load), which
/// gives up a voiceprint under way once the meeting's stop is set; the
/// tests give a stand-in.
pub(crate) type VoiceprintLoader =
    Arc<dyn Fn(&Stop) -> Result<Box<dyn Voiceprinter>, Msg> + Send + Sync>;

/// How often the scribe looks at the meeting's stop while the separator
/// loads.
const LOAD_LOOK: std::time::Duration = std::time::Duration::from_millis(50);

/// Loads the voice separator for a meeting on a thread of its own, so a
/// cut meeting does not wait for it: the scribe looks at `stop` every
/// [`LOAD_LOOK`] and, once it is set, goes on without voices, leaving the
/// load to end by itself (the real one is killed by the same stop; it reads
/// only the model, no sound, and its result is dropped). A load that fails
/// is reported in `trouble`, unless the meeting was cut meanwhile.
fn load_voices(
    load: VoiceprintLoader,
    stop: &Stop,
    trouble: &Mutex<Option<Msg>>,
) -> Option<Voices> {
    if stop.is_set() {
        return None;
    }
    let (to, from) = std::sync::mpsc::channel();
    let for_load = stop.clone();
    let started = std::thread::Builder::new()
        .name("reuniao-vozes".into())
        .spawn(move || {
            // The scribe may have gone on already: then nobody listens.
            let _ = to.send(load(&for_load));
        });
    if let Err(e) = started {
        report(
            trouble,
            Msg::new("meeting_voices_failed").because(Msg::internal(e)),
        );
        return None;
    }
    loop {
        match from.recv_timeout(LOAD_LOOK) {
            Ok(Ok(print)) => return Some(Voices::new(print)),
            // A cut meeting goes on without voices, and a load the cut
            // itself ended (its process killed) is no fault.
            Ok(Err(_)) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) if stop.is_set() => {
                return None;
            }
            Ok(Err(e)) => {
                report(trouble, Msg::new("meeting_voices_failed").because(e));
                return None;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            // The load ended without an answer (it panicked).
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                report(
                    trouble,
                    Msg::new("meeting_voices_failed").because(Msg::internal(
                        "the separator's load ended without an answer",
                    )),
                );
                return None;
            }
        }
    }
}

/// The voices heard on the computer's sound in one meeting: the separator
/// and the voices it sorted so far. Like a host who has never been told
/// anyone's name but knows a voice heard a minute ago.
pub(crate) struct Voices {
    print: Box<dyn Voiceprinter>,
    speakers: Speakers,
}

impl Voices {
    /// No voice heard yet.
    fn new(print: Box<dyn Voiceprinter>) -> Self {
        Self {
            print,
            speakers: Speakers::new(SAME_VOICE, MAX_VOICES),
        }
    }

    /// Who said `pcm`: a voice from 1, or 0 (the computer's sound as a
    /// whole) when it is too short to tell a voice by, the meeting was cut
    /// or the separator failed, which is reported in `trouble`.
    fn who(&mut self, pcm: &[f32], trouble: &Mutex<Option<Msg>>) -> u8 {
        match self.print.voiceprint(pcm) {
            Ok(Some(print)) => self.speakers.who(&print),
            // Too short, or given up because the meeting was cut.
            Ok(None) | Err(qn_voice::VoiceError::Stopped) => 0,
            Err(e) => {
                report(
                    trouble,
                    Msg::new("meeting_voices_failed").because(Msg::internal(e)),
                );
                0
            }
        }
    }
}

/// The samples of `pcm` (16 kHz) from `start_ms` to `end_ms`, as a line's
/// times in its piece say, kept inside the piece.
fn stretch(pcm: &[f32], start_ms: u64, end_ms: u64) -> &[f32] {
    let at = |ms: u64| {
        usize::try_from(ms.saturating_mul(u64::from(MEETING_RATE)) / 1000)
            .unwrap_or(usize::MAX)
            .min(pcm.len())
    };
    let (from, to) = (at(start_ms), at(end_ms));
    &pcm[from..to.max(from)]
}

/// The piece of sound a worker is filling before it goes to the vault.
struct Piece<'a> {
    /// None when the sound is not (or no longer) kept.
    keeper: Option<Keeper>,
    source: u8,
    seq: u32,
    /// Never grows past its first size, so no unwiped copy is left behind.
    buf: Zeroizing<Vec<f32>>,
    /// Samples the meeting may still keep.
    room: u64,
    /// Where a failure, or the end of the room, is reported.
    trouble: &'a Mutex<Option<Msg>>,
}

impl Piece<'_> {
    /// Adds `pcm` (16 kHz), writing a piece each time one fills up.
    fn take(&mut self, mut pcm: &[f32]) {
        if self.keeper.is_none() {
            return;
        }
        while !pcm.is_empty() && self.room > 0 {
            let n = (PIECE - self.buf.len())
                .min(pcm.len())
                .min(usize::try_from(self.room).unwrap_or(usize::MAX));
            self.buf.extend_from_slice(&pcm[..n]);
            self.room -= n as u64;
            pcm = &pcm[n..];
            if self.buf.len() == PIECE {
                self.flush();
            }
        }
        if self.room == 0 && !pcm.is_empty() {
            // Past the longest meeting: what is in the buffer is kept, the
            // rest is not, and the person is told.
            self.flush();
            self.keeper = None;
            report(self.trouble, Msg::new("meeting_too_long"));
        }
    }

    /// Writes what is in the buffer as the next piece. A meeting that is
    /// gone or no longer keeps its sound, or a write that fails, stops the
    /// keeping; the failure is kept to tell the person.
    fn flush(&mut self) {
        if self.buf.is_empty() {
            return;
        }
        if let Some(keep) = &self.keeper {
            match keep(self.source, self.seq, &self.buf) {
                Ok(true) => self.seq += 1,
                Ok(false) => self.keeper = None,
                Err(e) => {
                    report(self.trouble, e);
                    self.keeper = None;
                }
            }
        }
        // Wiped, and emptied with its room kept.
        self.buf.zeroize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cleanup_reads_the_clock_only_once_it_holds_both_locks() {
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::backend_at(&tmp);
        b.create("pão de queijo às três da tarde").unwrap();
        let read_under_locks = std::cell::Cell::new(false);
        b.meetings_tidied(
            || {
                // Taken by this very call: another can't have them now.
                read_under_locks.set(b.voice.try_lock().is_err() && b.ws.try_lock().is_err());
                qn_core::now_ms()
            },
            |_| Ok(()),
        )
        .unwrap();
        assert!(read_under_locks.get());
    }

    #[test]
    fn a_meeting_that_comes_on_while_the_vault_is_being_locked_is_cut_at_once() {
        // The lock looked while the meeting was still opening its devices
        // and found nothing to cut; the meeting's switch is turned as it
        // comes on, so a "Stop" that gets in first cannot hold the lock.
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::backend_at(&tmp);
        let locking = b.meeting_locking();
        let stop = Stop::default();
        b.meeting_cut_publish("a-que-abria".into(), stop.clone());
        assert!(stop.is_set(), "the lock under way did not cut it");
        drop(locking);
        b.meeting_cut_slot().on = None;
        let later = Stop::default();
        b.meeting_cut_publish("a-seguinte".into(), later.clone());
        assert!(!later.is_set(), "a lock already done cut a new meeting");
    }

    #[test]
    fn deleting_another_meeting_leaves_the_stop_to_write_all_its_lines() {
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::backend_at(&tmp);
        let stop = Stop::default();
        b.meeting_cut_publish("a-que-para".into(), stop.clone());
        b.meeting_cut_if("outra");
        assert!(!stop.is_set(), "another meeting's delete cut the stop");
        b.meeting_cut_if("a-que-para");
        assert!(stop.is_set(), "its own delete did not cut it");
    }

    #[test]
    fn sound_whose_day_passed_while_locked_is_erased_on_unlock() {
        use crate::backend::TEST_PW as PW;
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::made_backend_at(&tmp);
        b.lock();
        // A meeting kept for one day, three days ago, written while the app
        // was closed: its day passed with nobody to clean.
        let three_days_ago = qn_core::now_ms() - 3 * 86_400_000;
        let id = {
            let mut ws = qn_core::Workspace::unlock(b.dir(), PW).unwrap();
            let id = ws
                .meeting_begin(three_days_ago, false, "{}", Some(1), None)
                .unwrap();
            assert!(ws.meeting_sound_put(&id, 0, 0, &[0.3; 1600]).unwrap());
            assert!(ws.meeting_end(&id, three_days_ago + 1_000).unwrap());
            assert!(ws.meeting(&id).unwrap().expect("the meeting").kept);
            id
        };
        // Counted as running, so no clean-up thread can do the work here:
        // only the unlock itself erases it.
        b.meetings_tidy_on
            .store(true, std::sync::atomic::Ordering::SeqCst);
        b.unlock(PW).unwrap();
        b.lock();
        let ws = qn_core::Workspace::unlock(b.dir(), PW).unwrap();
        let m = ws.meeting(&id).unwrap().expect("the record stays");
        assert!(!m.kept, "the sound is erased on unlock");
    }

    #[test]
    fn the_cleanup_thread_starts_once_and_is_tried_again_after_it_could_not() {
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::backend_at(&tmp);
        let tries = std::cell::Cell::new(0);
        // The system refuses the thread: the next start tries again.
        b.start_meetings_tidy_with(|_| {
            tries.set(tries.get() + 1);
            Err(std::io::Error::other("no threads left"))
        });
        // Started; the round itself is not run here.
        b.start_meetings_tidy_with(|_| {
            tries.set(tries.get() + 1);
            Ok(())
        });
        // Already running: a later unlock starts no second thread.
        b.start_meetings_tidy_with(|_| {
            tries.set(tries.get() + 1);
            Ok(())
        });
        assert_eq!(tries.get(), 2);
    }

    /// A piece that writes into `kept` and may keep `room` samples.
    fn piece<'a>(
        kept: &Arc<Mutex<Vec<(u32, usize)>>>,
        room: u64,
        trouble: &'a Mutex<Option<Msg>>,
        fail: bool,
    ) -> Piece<'a> {
        let kept = Arc::clone(kept);
        let keeper: Keeper = Arc::new(move |_, seq, pcm: &[f32]| {
            if fail {
                return Err(Msg::new("internal"));
            }
            kept.lock().unwrap().push((seq, pcm.len()));
            Ok(true)
        });
        Piece {
            keeper: Some(keeper),
            source: MICROPHONE,
            seq: 0,
            buf: Zeroizing::new(Vec::with_capacity(PIECE)),
            room,
            trouble,
        }
    }

    #[test]
    fn past_the_longest_meeting_the_rest_is_not_kept_and_the_person_is_told() {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let trouble = Mutex::new(None);
        let mut p = piece(&kept, PIECE as u64 + 10, &trouble, false);
        p.take(&vec![0.1; PIECE]);
        assert!(trouble.lock().unwrap().is_none(), "within the room");
        p.take(&[0.2; 30]);
        // The last 10 samples that fit are kept; the other 20 are not.
        assert_eq!(*kept.lock().unwrap(), vec![(0, PIECE), (1, 10)]);
        assert_eq!(
            trouble.lock().unwrap().as_ref().map(|m| m.code),
            Some("meeting_too_long")
        );
        p.take(&[0.3; 30]);
        p.flush();
        assert_eq!(kept.lock().unwrap().len(), 2, "nothing more is kept");
    }

    #[test]
    fn a_failed_write_is_reported_at_once_and_stops_the_keeping() {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let trouble = Mutex::new(None);
        let mut p = piece(&kept, u64::MAX, &trouble, true);
        p.take(&vec![0.1; PIECE]);
        // Shown while the meeting is still recording, not only at the end.
        assert_eq!(
            trouble.lock().unwrap().as_ref().map(|m| m.code),
            Some("internal")
        );
        assert!(p.keeper.is_none());
        assert!(p.buf.is_empty(), "the buffer is wiped and emptied");
    }

    /// Ears for the microphone that hand pieces to `to`, may transcribe
    /// `room` samples and start at `origin` on the meeting's clock (not
    /// yet pinned when none).
    fn ears(
        to: SyncSender<Heard>,
        missed: &Arc<Mutex<Option<Msg>>>,
        room: u64,
        origin: Option<u64>,
    ) -> Ears {
        Ears {
            to,
            missed: Arc::clone(missed),
            source: MICROPHONE,
            chunker: Chunker::default(),
            room,
            clock: std::time::Instant::now(),
            origin,
        }
    }

    #[test]
    fn a_source_that_opened_later_is_timed_on_the_meetings_clock() {
        assert_eq!(samples_in(std::time::Duration::ZERO), 0);
        assert_eq!(samples_in(std::time::Duration::from_millis(250)), 4_000);
        assert_eq!(
            samples_in(std::time::Duration::from_micros(62)),
            0,
            "under one sample"
        );
        let (to, from) = sync_channel(BACKLOG);
        let missed = Arc::new(Mutex::new(None));
        let mut e = ears(to, &missed, u64::MAX, Some(4_000));
        e.take(&vec![0.5; 16_000]);
        e.finish();
        let h = from.try_recv().expect("the piece");
        assert_eq!(
            h.piece.at, 4_000,
            "starts where the clock stood when it began hearing"
        );
    }

    #[test]
    fn a_device_slow_to_open_is_timed_from_its_first_sound() {
        // The meeting's clock started 500 ms before this source's first
        // block (100 ms at 48 kHz) came in, as when the computer's sound
        // took that long to open: its sound began at 400 ms, not at 0 and
        // not at the moment it was asked to open.
        let (to, from) = sync_channel(BACKLOG);
        let missed = Arc::new(Mutex::new(None));
        let mut e = ears(to, &missed, u64::MAX, None);
        let Some(earlier) =
            std::time::Instant::now().checked_sub(std::time::Duration::from_millis(500))
        else {
            panic!("this machine's clock cannot go back 500 ms");
        };
        e.clock = earlier;
        e.heard_from(std::time::Instant::now(), 4_800, 48_000);
        let first = e.origin.expect("pinned by the first block");
        assert!(first >= 6_400, "never earlier than the sound: {first}");
        assert!(first < 6_400 + 16_000, "not a second late either: {first}");
        // The next blocks change nothing.
        e.heard_from(std::time::Instant::now(), 4_800, 48_000);
        assert_eq!(e.origin, Some(first));
        e.take(&vec![0.5; 16_000]);
        e.finish();
        let h = from.try_recv().expect("the piece");
        assert_eq!(h.piece.at, first, "the lines start where its sound did");
    }

    #[test]
    fn blocks_that_waited_in_the_queue_are_timed_from_when_they_were_heard() {
        // Half a second of sound (five 100 ms blocks at 48 kHz) was heard
        // from the moment the meeting's clock began, and the worker only
        // read it a whole second later, long after the last block came
        // in, as on a machine too busy to run it. The stamps the device
        // put on the blocks place the source at 0, not where the worker
        // happened to read them (about 500 ms).
        let (to, scribe) = sync_channel(BACKLOG);
        let missed = Arc::new(Mutex::new(None));
        let mut e = ears(to, &missed, u64::MAX, None);
        let Some(earlier) =
            std::time::Instant::now().checked_sub(std::time::Duration::from_secs(1))
        else {
            panic!("this machine's clock cannot go back a second");
        };
        e.clock = earlier;
        let (belt, from) = channel();
        for i in 1..=5 {
            let at = earlier + std::time::Duration::from_millis(100 * i);
            belt.send(Block {
                sound: vec![0.5; 4_800],
                at,
            })
            .unwrap();
        }
        drop(belt);
        let trouble = Mutex::new(None);
        record(from, 48_000, MICROPHONE, None, Some(e), &trouble);
        let h = scribe.try_recv().expect("the piece");
        assert_eq!(h.piece.at, 0, "the wait on the belt was counted");
    }

    #[test]
    fn past_the_longest_meeting_nothing_more_is_transcribed_and_the_person_is_told() {
        let (to, from) = sync_channel(BACKLOG);
        let missed = Arc::new(Mutex::new(None));
        let mut e = ears(to, &missed, 40_000, Some(0));
        e.take(&vec![0.5; 30_000]);
        assert!(missed.lock().unwrap().is_none(), "within the room");
        e.take(&vec![0.5; 30_000]);
        assert_eq!(
            missed.lock().unwrap().as_ref().map(|m| m.code),
            Some("meeting_transcript_too_long")
        );
        e.finish();
        let heard: usize = from.try_iter().map(|h| h.piece.pcm.len()).sum();
        assert_eq!(heard, 40_000, "only what fits is handed over");
    }

    /// One second of microphone sound, already cut into a piece and waiting
    /// for the scribe, with the slot where a missed-lines warning lands.
    fn one_second_heard() -> (Receiver<Heard>, Arc<Mutex<Option<Msg>>>) {
        let (to, from) = sync_channel(BACKLOG);
        let missed = Arc::new(Mutex::new(None));
        let mut e = ears(to, &missed, u64::MAX, Some(0));
        e.take(&vec![0.5; 16_000]);
        e.finish();
        (from, missed)
    }

    /// A stand-in separator: the first sample says who spoke (above a half
    /// is one voice, below another), and under a tenth of a second is too
    /// short to tell.
    struct ByFirstSample;

    impl Voiceprinter for ByFirstSample {
        fn voiceprint(&mut self, pcm: &[f32]) -> qn_voice::Result<Option<Zeroizing<Vec<f32>>>> {
            let print = (pcm.len() >= 1_600).then(|| {
                let mut axes = Zeroizing::new(vec![0.0; 2]);
                axes[usize::from(pcm[0] > 0.5)] = 1.0;
                axes
            });
            Ok(print)
        }
    }

    /// A separator that fails on every stretch.
    struct Broken;

    impl Voiceprinter for Broken {
        fn voiceprint(&mut self, _: &[f32]) -> qn_voice::Result<Option<Zeroizing<Vec<f32>>>> {
            Err(qn_voice::VoiceError::Model("sem modelo".into()))
        }
    }

    #[test]
    fn voices_are_numbered_as_they_come_and_short_or_failed_stretches_are_the_channel() {
        let trouble = Mutex::new(None);
        let mut v = Voices::new(Box::new(ByFirstSample));
        assert_eq!(v.who(&[0.9; 8_000], &trouble), 1);
        assert_eq!(v.who(&[0.1; 8_000], &trouble), 2);
        assert_eq!(v.who(&[0.8; 8_000], &trouble), 1, "the first voice again");
        assert_eq!(v.who(&[0.9; 100], &trouble), 0, "too short to tell");
        assert!(trouble.lock().unwrap().is_none());
        let mut broken = Voices::new(Box::new(Broken));
        assert_eq!(broken.who(&[0.5; 8_000], &trouble), 0);
        let seen = trouble
            .lock()
            .unwrap()
            .clone()
            .expect("the failure is shown");
        assert_eq!(seen.code, "meeting_voices_failed");
        let cause = seen.cause.as_ref().expect("why");
        assert!(
            cause
                .param("detail")
                .is_some_and(|d| d.contains("sem modelo"))
        );
    }

    #[test]
    fn a_lines_stretch_is_cut_from_its_piece_by_its_times_and_stays_inside() {
        let pcm: Vec<f32> = (0..16_000u16).map(f32::from).collect();
        let half = stretch(&pcm, 0, 500);
        assert_eq!((half.len(), half[0]), (8_000, 0.0));
        let tail = stretch(&pcm, 900, 5_000);
        assert_eq!((tail.len(), tail[0]), (1_600, 14_400.0));
        assert!(stretch(&pcm, 2_000, 3_000).is_empty(), "past the end");
        assert!(stretch(&pcm, 600, 100).is_empty(), "end before start");
    }

    #[test]
    fn a_meeting_that_lost_sound_and_lines_says_both_and_why() {
        let both = ending_trouble(
            Some(Msg::internal("disco cheio")),
            Some(Msg::new("meeting_transcript_cut")),
        )
        .unwrap();
        assert_eq!(both.code, "meeting_sound_and_lines_not_all_kept");
        assert_eq!(
            both.cause.as_ref().unwrap().param("detail"),
            Some("disco cheio")
        );
        assert_eq!(both.also.as_ref().unwrap().code, "meeting_transcript_cut");
        let sound = ending_trouble(Some(Msg::internal("x")), None).unwrap();
        assert_eq!(sound.code, "meeting_sound_not_all_kept");
        let lines = ending_trouble(None, Some(Msg::new("meeting_transcript_cut"))).unwrap();
        assert_eq!(lines.code, "meeting_transcript_incomplete");
        assert!(ending_trouble(None, None).is_none());
    }

    #[test]
    fn a_cut_scribe_leaves_the_waiting_pieces_out_and_says_so() {
        let (from, missed) = one_second_heard();
        let stop = Stop::default();
        stop.set();
        let writes = Arc::new(Mutex::new(0_usize));
        let counted = Arc::clone(&writes);
        let write: Writer = Box::new(move |_| {
            *counted.lock().unwrap() += 1;
            Ok(true)
        });
        transcribe(
            from,
            Hearing {
                model: &qn_voice::CountingTranscriber,
                language: "pt",
                voices: None,
            },
            &write,
            |_| panic!("nothing is shown"),
            &missed,
            &stop,
        );
        assert_eq!(*writes.lock().unwrap(), 0, "nothing is written");
        assert_eq!(
            missed.lock().unwrap().as_ref().map(|m| m.code),
            Some("meeting_transcript_cut")
        );
    }

    /// A separator that counts how many stretches it was asked about and
    /// says every one is the same voice.
    struct Counted(Arc<std::sync::atomic::AtomicUsize>);

    impl Voiceprinter for Counted {
        fn voiceprint(&mut self, _: &[f32]) -> qn_voice::Result<Option<Zeroizing<Vec<f32>>>> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Some(Zeroizing::new(vec![1.0, 0.0])))
        }
    }

    /// A "model" that hears one sentence and, if given a stop, sets it
    /// while it works, as when the person ends the meeting mid-piece.
    struct StoppedMidPiece(Option<Stop>);

    impl Transcriber for StoppedMidPiece {
        fn model_id(&self) -> &str {
            "teste-parado"
        }

        fn transcribe(
            &self,
            _: &[f32],
            _: &qn_voice::Options,
        ) -> qn_voice::Result<Vec<qn_voice::text::Segment>> {
            if let Some(stop) = &self.0 {
                stop.set();
            }
            Ok(vec![qn_voice::text::Segment {
                start_ms: 0,
                end_ms: 1000,
                text: "bom dia".into(),
            }])
        }
    }

    /// Transcribes one second of the computer's sound with a counting
    /// separator, and gives back the speakers written and the stretches
    /// the separator was asked about.
    fn system_piece_with(model: &StoppedMidPiece, stop: &Stop) -> (Vec<u8>, usize) {
        let (to, from) = sync_channel(BACKLOG);
        let missed = Arc::new(Mutex::new(None));
        let mut e = ears(to, &missed, u64::MAX, Some(0));
        e.source = SYSTEM_SOUND;
        e.take(&vec![0.5; 16_000]);
        e.finish();
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut voices = Voices::new(Box::new(Counted(Arc::clone(&asked))));
        let trouble = Mutex::new(None);
        let written = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&written);
        let write: Writer = Box::new(move |lines: &[MeetingLine]| {
            kept.lock().unwrap().extend(lines.iter().map(|l| l.speaker));
            Ok(true)
        });
        transcribe(
            from,
            Hearing {
                model,
                language: "pt",
                voices: Some((&mut voices, &trouble)),
            },
            &write,
            |_| {},
            &missed,
            stop,
        );
        let speakers = written.lock().unwrap().clone();
        (speakers, asked.load(std::sync::atomic::Ordering::SeqCst))
    }

    #[test]
    fn once_the_meeting_is_cut_no_more_voices_are_told_apart() {
        // Without a stop the separator is asked and the line gets voice 1,
        // so the check below is not passing by accident.
        let (speakers, asked) = system_piece_with(&StoppedMidPiece(None), &Stop::default());
        assert_eq!((speakers, asked), (vec![1], 1));
        // The stop set while the piece was being heard: its line is kept
        // as the computer's as a whole, and the separator is never called.
        let stop = Stop::default();
        let (speakers, asked) = system_piece_with(&StoppedMidPiece(Some(stop.clone())), &stop);
        assert_eq!((speakers, asked), (vec![0], 0));
    }

    /// A separator given up because the meeting was cut.
    struct Cut;

    impl Voiceprinter for Cut {
        fn voiceprint(&mut self, _: &[f32]) -> qn_voice::Result<Option<Zeroizing<Vec<f32>>>> {
            Err(qn_voice::VoiceError::Stopped)
        }
    }

    #[test]
    fn a_voiceprint_given_up_on_a_cut_is_the_channel_and_no_fault() {
        let trouble = Mutex::new(None);
        let mut v = Voices::new(Box::new(Cut));
        assert_eq!(v.who(&[0.5; 8_000], &trouble), 0);
        assert!(trouble.lock().unwrap().is_none(), "a cut is not a failure");
    }

    #[test]
    fn a_cut_meeting_does_not_wait_for_the_separator_to_load() {
        // A load that only ends when the test lets it (or after a minute,
        // when it hands over a separator, so a scribe that waited for it
        // fails the check below rather than hanging).
        let (started_to, started) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let released = Mutex::new(released);
        let load: VoiceprintLoader = Arc::new(move |_: &Stop| {
            // Only the first load is watched for.
            let _ = started_to.send(());
            let _ = released
                .lock()
                .unwrap()
                .recv_timeout(std::time::Duration::from_secs(60));
            Ok(Box::new(ByFirstSample) as Box<dyn Voiceprinter>)
        });
        let stop = Stop::default();
        let cutter = {
            let stop = stop.clone();
            std::thread::spawn(move || {
                started.recv().unwrap();
                stop.set();
            })
        };
        let trouble = Mutex::new(None);
        assert!(load_voices(Arc::clone(&load), &stop, &trouble).is_none());
        assert!(trouble.lock().unwrap().is_none(), "a cut is not a failure");
        cutter.join().unwrap();
        release.send(()).unwrap();
        // Without a cut the same load (no longer held back) gives the
        // separator.
        drop(release);
        let fresh = Stop::default();
        assert!(load_voices(load, &fresh, &trouble).is_some());
        // Already cut: nothing is loaded at all.
        let never: VoiceprintLoader = Arc::new(|_: &Stop| panic!("not loaded once cut"));
        assert!(load_voices(never, &stop, &trouble).is_none());
    }

    #[test]
    fn a_separator_that_fails_or_dies_while_loading_is_reported() {
        let fails: VoiceprintLoader = Arc::new(|_: &Stop| Err(Msg::internal("arquivo ruim")));
        let dies: VoiceprintLoader = Arc::new(|_: &Stop| panic!("o carregamento caiu"));
        for load in [fails, dies] {
            let trouble = Mutex::new(None);
            assert!(load_voices(load, &Stop::default(), &trouble).is_none());
            assert_eq!(
                trouble.lock().unwrap().take().map(|m| m.code),
                Some("meeting_voices_failed")
            );
        }
    }

    #[test]
    fn a_load_ended_by_the_cut_itself_is_no_fault() {
        // As the real separator does: the cut kills its process, and the
        // load fails for that reason alone.
        let killed: VoiceprintLoader = Arc::new(|stop: &Stop| {
            stop.set();
            Err(Msg::internal("o processo foi encerrado"))
        });
        let trouble = Mutex::new(None);
        assert!(load_voices(killed, &Stop::default(), &trouble).is_none());
        assert!(trouble.lock().unwrap().is_none());
    }

    /// A "model" that hears one very long sentence in every piece.
    struct Talker;

    impl Transcriber for Talker {
        fn model_id(&self) -> &str {
            "teste-falante"
        }

        fn transcribe(
            &self,
            _: &[f32],
            _: &qn_voice::Options,
        ) -> qn_voice::Result<Vec<qn_voice::text::Segment>> {
            Ok(vec![qn_voice::text::Segment {
                start_ms: 0,
                end_ms: 1000,
                text: "ação ".repeat(1000),
            }])
        }
    }

    #[test]
    fn a_line_longer_than_the_vault_keeps_is_cut_before_it_is_shown() {
        let (from, missed) = one_second_heard();
        let written = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&written);
        let write: Writer = Box::new(move |lines: &[MeetingLine]| {
            kept.lock()
                .unwrap()
                .extend(lines.iter().map(|l| l.text.clone()));
            Ok(true)
        });
        let shown = Mutex::new(Vec::new());
        transcribe(
            from,
            Hearing {
                model: &Talker,
                language: "pt",
                voices: None,
            },
            &write,
            |lines| {
                shown
                    .lock()
                    .unwrap()
                    .extend(lines.iter().map(|l| l.text.clone()))
            },
            &missed,
            &Stop::default(),
        );
        let written = written.lock().unwrap().clone();
        assert_eq!(written.len(), 1);
        assert!(
            written[0].len() <= qn_core::MAX_LINE_BYTES,
            "{}",
            written[0].len()
        );
        assert!(
            written[0].len() > qn_core::MAX_LINE_BYTES - 8,
            "cut, not dropped"
        );
        assert_eq!(
            *shown.lock().unwrap(),
            written,
            "the line shown is the line kept"
        );
        assert!(missed.lock().unwrap().is_none());
    }
}
