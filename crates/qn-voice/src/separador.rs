//! The voice separator in a process of its own (phase 20, deliverable 6b).
//!
//! Telling voices apart means doing sums on the meeting's system sound, and
//! the engine that does them (tract) lets go of some of its working memory
//! without erasing it. Inside the app that memory would outlive the meeting.
//! So the separator runs in a child process that lives exactly as long as
//! one meeting, like a disposable glove: the sound goes in through its
//! stdin, only the voiceprints come back on its stdout, and when the
//! meeting ends (or the vault is locked) the glove is thrown away whole.
//! The system hands a dead process's memory to nobody before clearing it,
//! so what the engine left behind goes with it.
//!
//! - The app calls [`serve_if_asked`] first thing in `main`: started with
//!   [`HELPER_FLAG`] and the model's folder, the same program becomes the
//!   separator, loads the model (checked against its SHA-256), says whether
//!   it is ready and then answers voiceprint requests until its stdin
//!   closes.
//! - [`SeparatorProcess::start`] starts one for a meeting and is a
//!   [`Voiceprinter`] like [`crate::CamPlus`]. Once the meeting's [`Stop`]
//!   is set, a watcher kills the child at once, so a load or a voiceprint
//!   under way ends with [`VoiceError::Stopped`]; dropping it kills the
//!   child too and waits for its end.
//! - The watcher also keeps the time: a child that does not say it is ready
//!   within [`READY_WITHIN`], or does not answer a voiceprint within
//!   [`ANSWER_WITHIN`], is killed like one the stop ended, and the meeting
//!   goes on with the computer's sound as a whole. A stuck separator must
//!   not hold up the transcript of both sources.
//! - The child takes no sound unless the system closed its memory to other
//!   programs where the app promises it (Linux): `harden` says so, and when
//!   it did not, the child answers that it is not ready and ends.

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use crate::speakers::{Voiceprinter, unit};
use crate::{CamPlus, Result, Stop, VoiceError};

/// The first argument that turns the program into the separator; the
/// second is the folder of the model.
pub const HELPER_FLAG: &str = "--qn-voz-separador";

/// What the separator's first answer starts with, so a program that is not
/// one (or one of another version) is not believed.
const HELLO: &[u8; 4] = b"QNV1";
/// What each request starts with.
const ASK: &[u8; 4] = b"QNV?";
/// What each answer starts with.
const ANSWER: &[u8; 4] = b"QNV!";
/// The most samples one request carries: a minute at 16 kHz, far above
/// the five-second pieces of a meeting.
const MAX_SAMPLES: u64 = 60 * 16_000;
/// The most numbers a voiceprint may come back with (CAM++ gives 512).
const MAX_PRINT: u32 = 4096;
/// The longest message a failure may come back with.
const MAX_TEXT: u32 = 4096;
/// How often the watcher looks at the meeting's stop and at the time.
const LOOK: Duration = Duration::from_millis(20);
/// How long the separator may take to say it is ready: checking the
/// model's SHA-256 and preparing it takes about a second on a laptop. The
/// meeting's pieces wait for it in a queue of six (both sources, about half
/// a minute of talk), so a longer wait would leave pieces out.
pub const READY_WITHIN: Duration = Duration::from_secs(10);
/// How long one voiceprint may take: a line (at most 20 seconds of sound
/// in a meeting) takes well under a second; kept short for the same queue.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(5);
/// What the separator says, instead of loading the model, when the system
/// would not close its memory to other programs.
const NOT_CLOSED: &str = "the system would not close the voice separator's memory to other programs, so it takes no sound";

/// How the separator's first answer says it is ready, or why not.
const READY: u8 = 0;
const NOT_INSTALLED: u8 = 1;
const CHECKSUM: u8 = 2;
const FAILED: u8 = 3;

/// How an answer to a request starts after [`ANSWER`].
const NO_PRINT: u8 = 0;
const PRINT: u8 = 1;

/// Becomes the separator when the program was started with [`HELPER_FLAG`]
/// and a folder: calls `harden`, which closes the process's memory to other
/// programs and says whether the system did so where the app promises it
/// (always true where there is nothing to close); serves until its stdin
/// closes and exits. A separator whose memory stayed open says it is not
/// ready and takes no sound. Returns at once otherwise. Call it first thing
/// in `main`, before any window opens.
pub fn serve_if_asked(harden: impl FnOnce() -> bool) {
    // The flag only chooses to answer requests on stdin with the model in
    // the folder named: whoever can start the program with it could already
    // read anything the program can, so it grants nothing.
    // nosemgrep: rust.lang.security.args-os.args-os
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(OsStr::new(HELPER_FLAG)) {
        return;
    }
    let closed = harden();
    let code = match args.next() {
        Some(dir) => serve(
            &PathBuf::from(dir),
            closed,
            std::io::stdin().lock(),
            std::io::stdout().lock(),
        ),
        None => 2,
    };
    std::process::exit(code);
}

/// The separator's side: loads the model in `dir` (only when its memory is
/// `closed`, see [`serve_if_asked`]), says whether it is ready, then
/// answers each request until `input` ends. The exit code is 0 when the
/// input ended, 1 when the model would not load or the memory stayed open,
/// 2 when a request was not one or the answer could not be written.
fn serve(dir: &Path, closed: bool, mut input: impl Read, mut output: impl Write) -> i32 {
    let loaded = match closed {
        true => CamPlus::load(dir),
        false => Err(VoiceError::Model(NOT_CLOSED.into())),
    };
    let (mut cam, hello) = match loaded {
        Ok(cam) => (Some(cam), hello(&Ok(()))),
        Err(e) => (None, hello(&Err(e))),
    };
    if output
        .write_all(&hello)
        .and_then(|()| output.flush())
        .is_err()
    {
        return 2;
    }
    let Some(cam) = cam.as_mut() else {
        return 1;
    };
    loop {
        let pcm = match read_request(&mut input) {
            Ok(Some(pcm)) => pcm,
            Ok(None) => return 0,
            Err(()) => return 2,
        };
        let answer = answer(&cam.voiceprint(&pcm));
        if output
            .write_all(&answer)
            .and_then(|()| output.flush())
            .is_err()
        {
            return 2;
        }
    }
}

/// The separator's first answer: [`HELLO`], then [`READY`] or why the
/// model would not load.
fn hello(loaded: &Result<()>) -> Vec<u8> {
    let mut out = HELLO.to_vec();
    match loaded {
        Ok(()) => out.push(READY),
        Err(VoiceError::NotInstalled) => out.push(NOT_INSTALLED),
        Err(VoiceError::Checksum { file, got }) => {
            out.push(CHECKSUM);
            put_text(&mut out, file);
            put_text(&mut out, got);
        }
        Err(e) => {
            out.push(FAILED);
            put_text(&mut out, &failure(e));
        }
    }
    out
}

/// What a failure is sent as: the engine's own words for a model error
/// (this side wraps them again), the whole error otherwise.
fn failure(e: &VoiceError) -> String {
    match e {
        VoiceError::Model(m) => m.clone(),
        e => e.to_string(),
    }
}

/// Appends `text` with its length before it, cut to [`MAX_TEXT`] bytes at
/// a character boundary.
fn put_text(out: &mut Vec<u8>, text: &str) {
    let mut end = text.len().min(MAX_TEXT as usize);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    out.extend_from_slice(&(end as u32).to_le_bytes());
    out.extend_from_slice(&text.as_bytes()[..end]);
}

/// A request: [`ASK`], the number of samples, then the samples. The bytes
/// are the meeting's sound, so they live in memory wiped on drop.
fn request(pcm: &[f32]) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(Vec::with_capacity(12 + pcm.len() * 4));
    out.extend_from_slice(ASK);
    out.extend_from_slice(&(pcm.len() as u64).to_le_bytes());
    for x in pcm {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

/// Reads one request: `Ok(None)` when the input ended cleanly before it,
/// `Err` when what came is not a request or is too long.
fn read_request(input: &mut impl Read) -> std::result::Result<Option<Zeroizing<Vec<f32>>>, ()> {
    let mut head = [0u8; 12];
    loop {
        match input.read(&mut head[..1]) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            // A signal arrived before any byte: read again, as
            // `read_exact` does below.
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(()),
        }
    }
    input.read_exact(&mut head[1..]).map_err(|_| ())?;
    if &head[..4] != ASK {
        return Err(());
    }
    let mut n = [0u8; 8];
    n.copy_from_slice(&head[4..]);
    let n = u64::from_le_bytes(n);
    if n > MAX_SAMPLES {
        return Err(());
    }
    let mut bytes = Zeroizing::new(vec![0u8; n as usize * 4]);
    input.read_exact(&mut bytes).map_err(|_| ())?;
    Ok(Some(floats(&bytes)))
}

/// The little-endian `f32`s in `bytes` (a whole number of them).
fn floats(bytes: &[u8]) -> Zeroizing<Vec<f32>> {
    Zeroizing::new(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect(),
    )
}

/// The answer to one request: [`ANSWER`], then [`NO_PRINT`], [`PRINT`]
/// with the voiceprint, or [`FAILED`] with why.
fn answer(print: &Result<Option<Zeroizing<Vec<f32>>>>) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(ANSWER.to_vec());
    match print {
        Ok(None) => out.push(NO_PRINT),
        Ok(Some(p)) => {
            out.push(PRINT);
            out.extend_from_slice(&(p.len() as u32).to_le_bytes());
            for x in p.iter() {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        Err(e) => {
            out.push(FAILED);
            put_text(&mut out, &failure(e));
        }
    }
    out
}

/// Reads `n` bytes from `from`, wiped on drop.
fn take(from: &mut impl Read, n: usize) -> std::io::Result<Zeroizing<Vec<u8>>> {
    let mut out = Zeroizing::new(vec![0u8; n]);
    from.read_exact(&mut out)?;
    Ok(out)
}

/// Reads one byte.
fn byte(from: &mut impl Read) -> std::io::Result<u8> {
    let mut b = [0u8; 1];
    from.read_exact(&mut b)?;
    Ok(b[0])
}

/// Reads a little-endian `u32`.
fn u32_from(from: &mut impl Read) -> std::io::Result<u32> {
    let mut b = [0u8; 4];
    from.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

/// Reads a text put by [`put_text`].
fn text(from: &mut impl Read) -> std::io::Result<String> {
    let n = u32_from(from)?;
    if n > MAX_TEXT {
        return Err(bad("a text too long"));
    }
    Ok(String::from_utf8_lossy(&take(from, n as usize)?).into_owned())
}

/// An answer that is not one.
fn bad(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, what)
}

/// Reads the separator's first answer: `Ok` when it is ready, else why
/// the model would not load, in the same words as loading it here would.
fn read_hello(from: &mut impl Read) -> std::io::Result<Result<()>> {
    let mut magic = [0u8; 4];
    from.read_exact(&mut magic)?;
    if &magic != HELLO {
        return Err(bad("not a voice separator"));
    }
    Ok(match byte(from)? {
        READY => Ok(()),
        NOT_INSTALLED => Err(VoiceError::NotInstalled),
        CHECKSUM => {
            let file = text(from)?;
            let got = text(from)?;
            Err(VoiceError::Checksum { file, got })
        }
        FAILED => Err(VoiceError::Model(text(from)?)),
        _ => return Err(bad("an unknown greeting")),
    })
}

/// Reads one answer: the voiceprint (at length 1), none, or the
/// separator's own failure.
fn read_answer(from: &mut impl Read) -> std::io::Result<Result<Option<Zeroizing<Vec<f32>>>>> {
    let mut magic = [0u8; 4];
    from.read_exact(&mut magic)?;
    if &magic != ANSWER {
        return Err(bad("not an answer"));
    }
    Ok(match byte(from)? {
        NO_PRINT => Ok(None),
        PRINT => {
            let n = u32_from(from)?;
            if n == 0 || n > MAX_PRINT {
                return Err(bad("a voiceprint of the wrong size"));
            }
            // Believed only once it is a proper direction: nothing else is
            // compared.
            Ok(unit(floats(&take(from, n as usize * 4)?)))
        }
        FAILED => Err(VoiceError::Model(text(from)?)),
        _ => return Err(bad("an unknown answer")),
    })
}

/// The voice separator of one meeting, running in a process of its own
/// (see the module's notes).
pub struct SeparatorProcess {
    child: Arc<Mutex<Child>>,
    to: ChildStdin,
    from: ChildStdout,
    stop: Stop,
    /// What this side and the watcher share.
    watched: Arc<Watched>,
    /// How long an answer may take.
    answer_within: Duration,
    watcher: Option<JoinHandle<()>>,
}

/// What a separator and its watcher share.
#[derive(Default)]
struct Watched {
    /// Tells the watcher to end, once the separator goes.
    gone: AtomicBool,
    /// When the answer awaited now is due; none between answers.
    due: Mutex<Option<Instant>>,
    /// The watcher killed the child because an answer was late.
    late: AtomicBool,
}

impl Watched {
    /// From now on an answer is awaited, due `within` from now.
    fn expect(&self, within: Duration) {
        *self.due.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + within);
    }

    /// The answer came: nothing is awaited.
    fn answered(&self) {
        *self.due.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Whether an answer awaited is past due.
    fn overdue(&self) -> bool {
        self.due
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|due| Instant::now() >= due)
    }
}

impl SeparatorProcess {
    /// Starts `program` as the separator for the model in `dir` and waits
    /// until it has loaded it (about a second): its file is checked against
    /// the pinned SHA-256 in there, with the same errors as
    /// [`CamPlus::load`]. Once `stop` is set the child is killed, also
    /// during this wait, which then ends with [`VoiceError::Stopped`]. A
    /// child not ready within [`READY_WITHIN`], or that takes longer than
    /// [`ANSWER_WITHIN`] over a voiceprint, is killed too.
    pub fn start(program: &Path, dir: &Path, stop: Stop) -> Result<Self> {
        Self::start_within(program, dir, stop, READY_WITHIN, ANSWER_WITHIN)
    }

    /// [`SeparatorProcess::start`] with other times: the child must say it
    /// is ready within `ready` and answer each voiceprint within `answer`.
    /// The tests give a stuck separator a fraction of a second.
    pub fn start_within(
        program: &Path,
        dir: &Path,
        stop: Stop,
        ready: Duration,
        answer: Duration,
    ) -> Result<Self> {
        if stop.is_set() {
            return Err(VoiceError::Stopped);
        }
        let mut child = command(program, dir)?.spawn()?;
        let (Some(to), Some(from)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(VoiceError::Model("the separator has no pipes".into()));
        };
        let child = Arc::new(Mutex::new(child));
        let watched = Arc::new(Watched::default());
        // The wait for the greeting is timed from the start.
        watched.expect(ready);
        let watcher = match watch(Arc::clone(&child), stop.clone(), Arc::clone(&watched)) {
            Ok(w) => w,
            Err(e) => {
                // No `SeparatorProcess` exists yet to end the child in its
                // drop, so it is ended (and reaped) here.
                let mut child = child.lock().unwrap_or_else(PoisonError::into_inner);
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        };
        // From here on dropping `me` kills the child and ends the watcher,
        // also when it never says it is ready.
        let mut me = Self {
            child,
            to,
            from,
            stop,
            watched,
            answer_within: answer,
            watcher: Some(watcher),
        };
        let hello = read_hello(&mut me.from);
        me.greeting(hello)?;
        me.watched.answered();
        Ok(me)
    }

    /// The child's process id, for tests that look after it.
    pub fn id(&self) -> u32 {
        self.child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .id()
    }

    /// A failure talking to the child: [`VoiceError::Stopped`] when the
    /// stop killed it, the pipe's own error otherwise. The child is killed
    /// either way: after a broken or garbled answer the two sides no longer
    /// agree on where the next one starts, so every later call fails at
    /// once instead of reading half an answer as a voiceprint.
    fn lost(&self, e: std::io::Error) -> VoiceError {
        let _ = self
            .child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .kill();
        if self.stop.is_set() {
            VoiceError::Stopped
        } else if self.watched.late.load(Ordering::SeqCst) {
            VoiceError::Model(format!(
                "the voice separator took longer than {} s to answer and was ended",
                self.answer_within.as_secs_f32()
            ))
        } else {
            VoiceError::Model(format!("the voice separator stopped answering: {e}"))
        }
    }

    /// Turns the separator's greeting into this side's answer.
    fn greeting(&self, hello: std::io::Result<Result<()>>) -> Result<()> {
        match hello {
            Ok(loaded) => loaded,
            Err(_) if self.stop.is_set() => Err(VoiceError::Stopped),
            Err(_) if self.watched.late.load(Ordering::SeqCst) => Err(VoiceError::Model(
                "the voice separator was not ready in time and was ended".into(),
            )),
            Err(e) => Err(VoiceError::Model(format!(
                "the voice separator ended without saying it was ready: {e}"
            ))),
        }
    }
}

/// The command that starts `program` as the separator for `dir`, apart from
/// the app (see [`qn_processo::helper_command`]). The folder goes as an
/// absolute path: the child works from another folder (`/`, or the system
/// one on Windows), where a relative one (a vault set with
/// `QUARK_NOTES_DIR=./cofre`) would name another place.
fn command(program: &Path, dir: &Path) -> Result<Command> {
    let mut command = qn_processo::helper_command(program, HELPER_FLAG);
    command.arg(std::path::absolute(dir)?);
    Ok(command)
}

/// Starts the watcher of a separator: it kills `child` as soon as `stop`
/// is set or an answer awaited is past due (marking it late), and ends
/// once the separator is gone.
fn watch(child: Arc<Mutex<Child>>, stop: Stop, watched: Arc<Watched>) -> Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("reuniao-vozes-vigia".into())
        .spawn(move || {
            while !watched.gone.load(Ordering::SeqCst) {
                let late = watched.overdue();
                if stop.is_set() || late {
                    watched.late.store(late, Ordering::SeqCst);
                    let _ = child.lock().unwrap_or_else(PoisonError::into_inner).kill();
                    return;
                }
                std::thread::sleep(LOOK);
            }
        })
        .map_err(VoiceError::Io)
}

impl Voiceprinter for SeparatorProcess {
    fn voiceprint(&mut self, pcm: &[f32]) -> Result<Option<Zeroizing<Vec<f32>>>> {
        if self.stop.is_set() {
            return Err(VoiceError::Stopped);
        }
        let ask = request(pcm);
        // Timed from the request: a child that stops reading blocks the
        // write as much as one that never answers blocks the read.
        self.watched.expect(self.answer_within);
        self.to
            .write_all(&ask)
            .and_then(|()| self.to.flush())
            .map_err(|e| self.lost(e))?;
        let answer = read_answer(&mut self.from).map_err(|e| self.lost(e))?;
        self.watched.answered();
        answer
    }
}

impl Drop for SeparatorProcess {
    /// Kills the child and waits for its end, so its memory is the
    /// system's again before the meeting is over; then ends the watcher.
    /// The child's own `CamPlus` is not dropped (no run on silence there):
    /// the whole process goes, with every area the engine used.
    fn drop(&mut self) {
        {
            let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = child.kill();
            let _ = child.wait();
        }
        self.watched.gone.store(true, Ordering::SeqCst);
        if let Some(w) = self.watcher.take() {
            let _ = w.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_model_folder_reaches_the_child_from_here_not_from_its_folder() {
        let command = command(Path::new("quark-notes"), Path::new("cofre/modelos")).unwrap();
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args[0], OsStr::new(HELPER_FLAG));
        let dir = Path::new(args[1]);
        assert!(dir.is_absolute(), "{dir:?}");
        assert_eq!(dir, std::env::current_dir().unwrap().join("cofre/modelos"));
    }

    #[test]
    fn a_request_carries_the_sound_and_is_read_back_whole() {
        let pcm = [0.5f32, -0.25, 1.0];
        let bytes = request(&pcm);
        let mut input = &bytes[..];
        let back = read_request(&mut input).unwrap().unwrap();
        assert_eq!(&back[..], &pcm);
        // Then the input ends cleanly.
        assert!(read_request(&mut input).unwrap().is_none());
    }

    #[test]
    fn what_is_not_a_request_or_is_too_long_is_refused() {
        assert!(read_request(&mut &b"QNX?00000000"[..]).is_err());
        let mut long = ASK.to_vec();
        long.extend_from_slice(&(MAX_SAMPLES + 1).to_le_bytes());
        assert!(read_request(&mut &long[..]).is_err());
        // Cut short in the middle of the samples.
        let mut cut = request(&[1.0, 2.0]).to_vec();
        cut.truncate(cut.len() - 1);
        assert!(read_request(&mut &cut[..]).is_err());
    }

    #[test]
    fn every_greeting_says_the_same_as_loading_here() {
        let read = |loaded: Result<()>| read_hello(&mut &hello(&loaded)[..]).unwrap();
        assert!(read(Ok(())).is_ok());
        assert!(matches!(
            read(Err(VoiceError::NotInstalled)),
            Err(VoiceError::NotInstalled)
        ));
        let checksum = read(Err(VoiceError::Checksum {
            file: "f.onnx".into(),
            got: "abc".into(),
        }));
        assert!(
            matches!(checksum, Err(VoiceError::Checksum { file, got }) if file == "f.onnx" && got == "abc")
        );
        assert!(
            matches!(read(Err(VoiceError::Model("bad".into()))), Err(VoiceError::Model(m)) if m == "bad")
        );
        assert!(read_hello(&mut &b"QNV2\0"[..]).is_err());
        assert!(read_hello(&mut &b"QNV1\x09"[..]).is_err());
    }

    #[test]
    fn an_answer_gives_back_a_unit_voiceprint_none_or_the_failure() {
        let read =
            |a: Result<Option<Zeroizing<Vec<f32>>>>| read_answer(&mut &answer(&a)[..]).unwrap();
        let print = read(Ok(Some(Zeroizing::new(vec![3.0, 4.0]))))
            .unwrap()
            .unwrap();
        assert_eq!(&print[..], &[0.6, 0.8]);
        assert!(read(Ok(None)).unwrap().is_none());
        assert!(matches!(
            read(Err(VoiceError::Model("x".into()))),
            Err(VoiceError::Model(_))
        ));
        // A voiceprint of zeros is no direction: none.
        assert!(
            read(Ok(Some(Zeroizing::new(vec![0.0; 4]))))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn an_answer_of_the_wrong_size_is_not_believed() {
        for n in [0u32, MAX_PRINT + 1] {
            let mut a = ANSWER.to_vec();
            a.push(PRINT);
            a.extend_from_slice(&n.to_le_bytes());
            assert!(read_answer(&mut &a[..]).is_err());
        }
        assert!(read_answer(&mut &b"QNV!\x07"[..]).is_err());
    }

    #[test]
    fn a_long_failure_is_cut_at_a_character_boundary() {
        let mut out = Vec::new();
        put_text(&mut out, &"é".repeat(MAX_TEXT as usize));
        let back = text(&mut &out[..]).unwrap();
        assert_eq!(back.len(), MAX_TEXT as usize);
        assert!(back.chars().all(|c| c == 'é'));
    }

    #[test]
    fn a_separator_whose_model_is_missing_answers_so_and_ends() {
        let dir = tempfile::tempdir().unwrap();
        let mut out = Vec::new();
        assert_eq!(serve(dir.path(), true, &b""[..], &mut out), 1);
        assert!(matches!(
            read_hello(&mut &out[..]).unwrap(),
            Err(VoiceError::NotInstalled)
        ));
    }

    /// A separator whose memory the system left open says it is not ready
    /// and reads no request, even with the model in place (here, none).
    #[test]
    fn a_separator_whose_memory_stayed_open_takes_no_sound() {
        let dir = tempfile::tempdir().unwrap();
        let mut out = Vec::new();
        let request = request(&[0.0; 16]);
        let mut input = &request[..];
        assert_eq!(serve(dir.path(), false, &mut input, &mut out), 1);
        assert!(matches!(
            read_hello(&mut &out[..]).unwrap(),
            Err(VoiceError::Model(m)) if m == NOT_CLOSED
        ));
        assert_eq!(input.len(), request.len());
    }
}
