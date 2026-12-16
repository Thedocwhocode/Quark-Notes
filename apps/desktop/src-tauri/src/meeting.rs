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
//! Ideas from Meetily (Zackriya Solutions, MIT) and OpenWhispr (MIT); no
//! code from either.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use qn_core::{
    MAX_KEEP_DAYS, MAX_MEETING_SECONDS, MEETING_RATE, MICROPHONE, Meeting, SYSTEM_SOUND,
};
use qn_voice::audio::Resampler;
use serde::Serialize;
use zeroize::{Zeroize, Zeroizing};

use crate::backend::{Backend, CmdResult};
use crate::msg::Msg;
use crate::voice::{Capture, Microphone, VoiceState};

/// Samples in each piece written to the vault: 5 seconds.
const PIECE: usize = 5 * MEETING_RATE as usize;

/// How often kept sound whose time ran out is looked for while the app
/// runs: once a minute, so it is gone within a minute of its deadline even
/// when nobody opens the meetings window.
const TIDY_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// Writes piece `seq` of `source`'s sound to the vault; false when the
/// meeting is gone or its sound is not kept.
type Keeper = Arc<dyn Fn(u8, u32, &[f32]) -> CmdResult<bool> + Send + Sync>;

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
    pub max_seconds: u64,
    pub max_keep_days: u32,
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
            max_seconds: MAX_MEETING_SECONDS,
            max_keep_days: MAX_KEEP_DAYS,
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
        let consent = serde_json::to_string(&Consent {
            explained: true,
            microphone: true,
            system_sound: how.system_sound,
            system_confirmed: how.system_sound && how.system_confirmed,
            keep_days: how.keep_days,
            app: env!("CARGO_PKG_VERSION"),
        })
        .map_err(Msg::internal)?;
        // Written down first, under the dictation lock, so the meeting and
        // what was agreed exist before any sound does.
        let now = qn_core::now_ms();
        let id = self.with(|ws| {
            ws.meetings_tidy(now, None)?;
            ws.meeting_begin(now, how.system_sound, &consent, how.keep_days)
        })?;
        let keeper: Option<Keeper> = how.keep_days.map(|_| {
            let b = Arc::clone(self);
            let id = id.clone();
            Arc::new(move |source: u8, seq: u32, pcm: &[f32]| {
                b.with(|ws| ws.meeting_sound_put(&id, source, seq, pcm))
            }) as Keeper
        });
        let trouble = Arc::new(Mutex::new(None));
        let mut recording = Recording {
            id: id.clone(),
            started_at: now,
            system_sound: how.system_sound,
            keep_days: how.keep_days,
            captures: Vec::new(),
            workers: Vec::new(),
            trouble: Arc::clone(&trouble),
        };
        let sources = std::iter::once((MICROPHONE, mic)).chain(system.map(|s| (SYSTEM_SOUND, s)));
        for (source, device) in sources {
            if let Err(e) = recording.add(source, device.as_ref(), keeper.clone()) {
                // Nothing half-started stays behind: what opened stops, and
                // the meeting is erased with what it kept.
                recording.finish();
                let _ = self.with(|ws| ws.meeting_delete(&id));
                let failed = if source == MICROPHONE {
                    Msg::new("mic_open_failed")
                } else {
                    Msg::new("system_sound_open_failed")
                };
                return Err(failed.because(e));
            }
        }
        let now = recording.now();
        st.meeting = Some(recording);
        Ok(now)
    }

    /// Stops the meeting being recorded and returns it as the list shows
    /// it; none when no meeting was recording.
    pub fn meeting_stop(&self) -> CmdResult<Option<Meeting>> {
        let mut st = self.voice_state();
        self.meeting_end_under(&mut st)
    }

    /// Stops the meeting in `st`, if any, and writes its end. The dictation
    /// lock (`st`) stays held until the last piece and the end are written,
    /// so the meeting never looks stopped while its workers still write:
    /// locking the vault, which takes the same lock first, waits for them,
    /// and no new meeting or dictation starts in between. The workers only
    /// need the vault's lock, which is free meanwhile.
    pub(crate) fn meeting_end_under(&self, st: &mut VoiceState) -> CmdResult<Option<Meeting>> {
        let Some(recording) = st.meeting.take() else {
            return Ok(None);
        };
        let (id, trouble) = recording.finish();
        let now = qn_core::now_ms();
        let meeting = self.with(|ws| {
            ws.meeting_end(&id, now)?;
            ws.meeting(&id)
        })?;
        match trouble {
            Some(t) => Err(Msg::new("meeting_sound_not_all_kept").because(t)),
            None => Ok(meeting),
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

    /// Erases meeting `id` and its sound. The meeting being recorded is
    /// stopped first.
    pub fn meeting_delete(&self, id: &str) -> CmdResult<()> {
        let recording = self.voice_state().meeting.as_ref().map(|r| r.id.clone());
        if recording.as_deref() == Some(id) {
            // Its sound is being erased anyway: a write that failed on the
            // way out changes nothing.
            let _ = self.meeting_stop();
        }
        self.with(|ws| ws.meeting_delete(id).map(|_| ()))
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
    ) -> Result<(), Msg> {
        let (belt, from) = channel();
        let capture = device.open(belt)?;
        let rate = capture.rate();
        let trouble = Arc::clone(&self.trouble);
        let worker = std::thread::Builder::new()
            .name(
                if source == MICROPHONE {
                    "reuniao-microfone"
                } else {
                    "reuniao-sistema"
                }
                .into(),
            )
            .spawn(move || record(from, rate, source, keeper, &trouble))
            .map_err(Msg::internal)?;
        self.captures.push(capture);
        self.workers.push(worker);
        Ok(())
    }

    /// The meeting as the notice shows it.
    fn now(&self) -> MeetingNow {
        MeetingNow {
            id: self.id.clone(),
            started_at: self.started_at,
            system_sound: self.system_sound,
            keep_days: self.keep_days,
            trouble: self.trouble(),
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

    /// Stops the devices and waits for the workers to write what is left.
    /// Returns the meeting's id and what went wrong, if anything did.
    fn finish(mut self) -> (String, Option<Msg>) {
        // A device's error is read before the device is closed.
        let device = self.captures.iter().find_map(|c| c.trouble());
        self.captures.clear();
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
        (std::mem::take(&mut self.id), trouble)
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
    from: Receiver<Vec<f32>>,
    rate: u32,
    source: u8,
    keeper: Option<Keeper>,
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
    while let Ok(mut block) = from.recv() {
        let mut pcm = resampler.push(&block);
        block.zeroize();
        piece.take(&pcm);
        pcm.zeroize();
    }
    let mut tail = resampler.finish();
    piece.take(&tail);
    tail.zeroize();
    piece.flush();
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
    fn sound_whose_day_passed_while_locked_is_erased_on_unlock() {
        const PW: &str = "pão de queijo às três da tarde";
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::backend_at(&tmp);
        b.create(PW).unwrap();
        b.lock();
        // A meeting kept for one day, three days ago, written while the app
        // was closed: its day passed with nobody to clean.
        let three_days_ago = qn_core::now_ms() - 3 * 86_400_000;
        let id = {
            let mut ws = qn_core::Workspace::unlock(b.dir(), PW).unwrap();
            let id = ws
                .meeting_begin(three_days_ago, false, "{}", Some(1))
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
}
