//! Microsoft Defender, asked through its command-line scanner,
//! `MpCmdRun.exe`, on a private copy of the file.
//!
//! The code is built on every system, so its parts are tested everywhere,
//! but [`Defender::find`] finds it only on Windows.
//!
//! The copy is written in the folder the app gives (its own, not the
//! shared temporary folder, made private to this user if it is new) and
//! removed once scanned. What PowerShell prints about Defender's settings
//! goes to a file there too, read once PowerShell has ended: no thread is
//! left reading a pipe that a program it started could keep open. A file
//! left behind by a crash is removed by [`sweep`] at the next check made
//! once it is older than any check may run.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use crate::{Unchecked, Verdict};

/// How long a scan of one file may take before the scanner is stopped.
const SCAN_WAIT: Duration = Duration::from_secs(120);

/// How long reading Defender's settings may take.
const ASK_WAIT: Duration = Duration::from_secs(20);

/// How often a running program is looked at while the app waits for it.
const POLL: Duration = Duration::from_millis(50);

/// The most read of what PowerShell printed, in bytes: the settings are
/// one short line.
const MAX_PRINTED: u64 = 4096;

/// How old a copy must be for [`sweep`] to take it as left behind: older
/// than any scan may run.
const LEFT_BEHIND: Duration = Duration::from_secs(10 * 60);

/// The start of every scratch file's name, so [`sweep`] knows its own.
const COPY_PREFIX: &str = "qn-antivirus-";

/// Prints, on one line split by `|`: whether Defender is on
/// (`AntivirusEnabled`), how it runs (`AMRunningMode`: "Normal", or
/// "Passive Mode", "SxS Passive Mode" or "EDR Block Mode" when another
/// antivirus is the one at work; empty on an older Defender), then the two
/// settings that decide whether it may send a file to Microsoft: cloud
/// protection (`MAPSReporting`) and sample submission
/// (`SubmitSamplesConsent`).
const READ_SETTINGS: &str = "$s = Get-MpComputerStatus; $p = Get-MpPreference; \
     '{0}|{1}|{2}|{3}' -f $s.AntivirusEnabled, $s.AMRunningMode, \
     $p.MAPSReporting, $p.SubmitSamplesConsent";

/// Windows' flag that starts a console program without a window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Defender's scanner, as found on this computer.
#[derive(Debug)]
pub struct Defender {
    /// `MpCmdRun.exe`, the newest one installed.
    mpcmdrun: PathBuf,
    /// Whether a check may send the file to Microsoft (see
    /// [`sends_samples`]).
    may_send: bool,
}

/// What Defender's settings, as [`READ_SETTINGS`] prints them, say.
#[derive(Debug, PartialEq, Eq)]
struct Settings {
    /// Whether Defender is the antivirus at work.
    active: bool,
    /// Whether a check may send the file to Microsoft.
    may_send: bool,
}

impl Defender {
    /// Defender's scanner on Windows, with whether it may send files away;
    /// nothing on other systems, where it is not installed, or where it is
    /// not the antivirus at work (off, or put in passive mode by another
    /// one). What PowerShell prints goes to a file in `scratch`, the app's
    /// own folder.
    pub fn find(scratch: &Path) -> Option<Self> {
        if !cfg!(windows) {
            return None;
        }
        let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let mpcmdrun = newest_scanner(var("ProgramData"), var("ProgramFiles"))?;
        let powershell = var("SystemRoot").map(|root| {
            root.join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe")
        });
        // Settings that cannot be read leave Defender out: its running mode
        // is then unknown, and it may be in Passive Mode.
        let printed = powershell
            .map(|ps| {
                let mut cmd = Command::new(ps);
                cmd.args(["-NoProfile", "-NonInteractive", "-Command", READ_SETTINGS]);
                printed(cmd, ASK_WAIT, scratch)
            })
            .unwrap_or_default();
        let settings = settings(&printed);
        settings.active.then_some(Self {
            mpcmdrun,
            may_send: settings.may_send,
        })
    }

    /// Whether a check may send the file to Microsoft.
    pub fn may_send_away(&self) -> bool {
        self.may_send
    }

    /// Scans a copy of `bytes`, written in `scratch` (the app's own folder)
    /// and removed afterwards; old files a crash left there are swept
    /// first. `-DisableRemediation` keeps Defender from acting on what it
    /// finds: the app shows the verdict and the person decides. Only the
    /// exit code counts, so nothing it prints is kept.
    pub fn scan(&self, bytes: &[u8], scratch: &Path) -> Verdict {
        let Ok(copy) = ScratchFile::write(bytes, scratch, "pdf") else {
            return Verdict::Unchecked(Unchecked::Failed);
        };
        let mut cmd = Command::new(&self.mpcmdrun);
        cmd.args(["-Scan", "-ScanType", "3", "-File"])
            .arg(&copy.path)
            .arg("-DisableRemediation");
        let code = run(cmd, SCAN_WAIT, Stdio::null()).and_then(|status| status.code());
        exit_verdict(code)
    }
}

/// The newest `MpCmdRun.exe`: Defender keeps its current scanner in a
/// folder per platform version under `ProgramData`, and an older one in
/// `Program Files`.
fn newest_scanner(
    program_data: Option<PathBuf>,
    program_files: Option<PathBuf>,
) -> Option<PathBuf> {
    let platform = program_data.map(|d| {
        d.join("Microsoft")
            .join("Windows Defender")
            .join("Platform")
    });
    let newest = platform
        .and_then(|p| std::fs::read_dir(p).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let version = version_key(&e.file_name().to_string_lossy())?;
            let exe = e.path().join("MpCmdRun.exe");
            exe.is_file().then_some((version, exe))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, exe)| exe);
    newest.or_else(|| {
        program_files
            .map(|d| d.join("Windows Defender").join("MpCmdRun.exe"))
            .filter(|exe| exe.is_file())
    })
}

/// A platform folder's name read as a version to compare: "4.18.24090.11-0"
/// gives `[4, 18, 24090, 11, 0]`. Anything else is no version.
fn version_key(name: &str) -> Option<Vec<u64>> {
    let (numbers, build) = name.split_once('-').unwrap_or((name, "0"));
    let mut key: Vec<u64> = numbers
        .split('.')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    key.push(build.parse().ok()?);
    Some(key)
}

/// Defender's settings as [`READ_SETTINGS`] prints them. It is at work
/// only when it says it is on ("True") and runs in "Normal" mode (an empty
/// mode, beside a status that did read, is an older Defender, which has
/// none but normal). An empty or unknown on/off field means the status
/// could not be read (PowerShell then still prints four parts, as
/// `||0|2`), so Defender is left out: its mode is unknown. Only cloud
/// protection off (0) or samples never sent (2) keep the file here. A line
/// that does not have the four parts counts as not at work, since its
/// running mode is unknown (Defender may then be in Passive Mode), and
/// numbers that do not read count as may send: the person is then asked,
/// which is the careful side.
fn settings(printed: &str) -> Settings {
    let fields: Vec<&str> = printed.trim().split('|').map(str::trim).collect();
    let [enabled, mode, maps, consent] = fields[..] else {
        return Settings {
            active: false,
            may_send: true,
        };
    };
    // "Passive Mode" and "PassiveMode" are the same mode.
    let mode: String = mode.split_whitespace().collect();
    let on = enabled.eq_ignore_ascii_case("true");
    let normal = mode.is_empty() || mode.eq_ignore_ascii_case("normal");
    let may_send = match (maps.parse::<u8>(), consent.parse::<u8>()) {
        (Ok(maps), Ok(consent)) => maps != 0 && consent != 2,
        _ => true,
    };
    Settings {
        active: on && normal,
        may_send,
    }
}

/// `MpCmdRun.exe`'s exit code as a verdict: 0 is "no malware found", and
/// 2 covers both "malware found and not removed" and "scanning errors".
fn exit_verdict(code: Option<i32>) -> Verdict {
    match code {
        Some(0) => Verdict::Clean,
        Some(2) => Verdict::Doubtful,
        _ => Verdict::Unchecked(Unchecked::Failed),
    }
}

/// What `cmd` printed, read from a file in `scratch` once it has ended
/// (at most [`MAX_PRINTED`] bytes); nothing when it could not run, ran
/// past `wait` or the file could not be made. A file is used rather than a
/// pipe because a pipe's reader waits until every program holding it
/// closes it, and a program `cmd` started might never: a file is simply
/// read once `cmd` is done, like a letter left in a box instead of a phone
/// line someone else can keep busy.
fn printed(cmd: Command, wait: Duration, scratch: &Path) -> String {
    let Ok((out, file)) = ScratchFile::create(scratch, "txt") else {
        return String::new();
    };
    if run(cmd, wait, Stdio::from(file)).is_none() {
        return String::new();
    }
    let mut text = String::new();
    let read =
        std::fs::File::open(&out.path).and_then(|f| f.take(MAX_PRINTED).read_to_string(&mut text));
    if read.is_err() {
        return String::new();
    }
    text
}

/// Runs `cmd` with no input, no window and its standard output sent to
/// `stdout`, and returns how it ended; one still running after `wait` is
/// stopped and gives nothing. No thread is started: the app only looks at
/// the program now and then until it ends or its time is up.
fn run(mut cmd: Command, wait: Duration, stdout: Stdio) -> Option<std::process::ExitStatus> {
    cmd.stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + wait;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL),
            _ => {
                stop(&mut child);
                return None;
            }
        }
    }
}

/// Stops `child` and waits for it, so no finished program is left behind.
fn stop(child: &mut std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// A file of the app's own in the scratch folder (a copy for the scanner,
/// or what PowerShell printed), removed when dropped. On Unix only this
/// user can read it; on Windows it takes the folder's permissions, which is
/// why the app gives a folder of its own.
struct ScratchFile {
    /// Where it was made.
    path: PathBuf,
}

impl ScratchFile {
    /// Makes the folder private if it is new, sweeps old files out of it
    /// (see [`sweep`]) and makes a new file there, under a name no other
    /// file has (a name taken is never overwritten), ending in `.{ext}`.
    fn create(dir: &Path, ext: &str) -> std::io::Result<(Self, std::fs::File)> {
        own_folder(dir)?;
        sweep(dir);
        let stamp = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let mut last = std::io::Error::other("no name free");
        for n in 0..16 {
            let path = dir.join(format!(
                "{COPY_PREFIX}{}-{stamp}-{n}.{ext}",
                std::process::id()
            ));
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(f) => return Ok((Self { path }, f)),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// A new file in `dir` holding `bytes`.
    fn write(bytes: &[u8], dir: &Path, ext: &str) -> std::io::Result<Self> {
        use std::io::Write;
        let (file, mut handle) = Self::create(dir, ext)?;
        handle.write_all(bytes)?;
        Ok(file)
    }
}

impl Drop for ScratchFile {
    /// Removes the file (Defender may already have moved a copy away).
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Makes `dir` and any folder missing above it; a folder it makes is this
/// user's only on Unix (on Windows the app's folder already sits in the
/// user's own profile). A folder already there is left as it is.
fn own_folder(dir: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)
}

/// Removes files a crash or a forced stop left in `dir`: files whose name
/// starts with the app's own prefix and that are older than any check.
/// Nothing else in the folder is touched.
pub fn sweep(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.filter_map(Result::ok) {
        let ours = entry.file_name().to_string_lossy().starts_with(COPY_PREFIX);
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > LEFT_BEHIND));
        if ours && old && entry.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_cloud_protection_off_or_samples_never_sent_keep_the_file_here() {
        let kept = |p: &str| !settings(p).may_send;
        assert!(kept("True|Normal|0|1\r\n"));
        assert!(kept("True|Normal|2|2\n"));
        for may in [
            "True|Normal|2|1",
            "True|Normal|1|3",
            "True|Normal|x|2",
            "True|Normal|0",
            "",
            "garbage",
            "True 0 2",
        ] {
            assert!(settings(may).may_send, "{may:?}");
        }
    }

    #[test]
    fn only_defender_on_and_in_normal_mode_is_at_work() {
        let at_work = |p: &str| settings(p).active;
        assert!(at_work("True|Normal|0|2\r\n"));
        assert!(at_work("true|normal|0|2"));
        // An older Defender has no running mode: it runs normally.
        assert!(at_work("True||0|2"));
        for set_aside in [
            "False|Normal|0|2",
            "True|Passive Mode|0|2",
            "True|PassiveMode|0|2",
            "True|SxS Passive Mode|0|2",
            "True|EDR Block Mode|0|2",
        ] {
            assert!(!at_work(set_aside), "{set_aside:?}");
        }
        // A line without its four parts leaves Defender out: its running
        // mode is unknown, and it may be in Passive Mode.
        for unreadable in ["", "True", "True|Normal", "True|Normal|0", "garbage"] {
            assert!(!at_work(unreadable), "{unreadable:?}");
            assert!(settings(unreadable).may_send, "{unreadable:?}");
        }
        // So does a status that did not read: PowerShell still prints the
        // four parts, with the status ones empty.
        for unread_status in ["|||", "||0|2", "|Normal|0|2", "Yes|Normal|0|2"] {
            assert!(!at_work(unread_status), "{unread_status:?}");
        }
    }

    #[test]
    fn exit_codes_read_as_defender_documents_them() {
        assert_eq!(exit_verdict(Some(0)), Verdict::Clean);
        assert_eq!(exit_verdict(Some(2)), Verdict::Doubtful);
        for other in [Some(1), Some(-1), None] {
            assert_eq!(exit_verdict(other), Verdict::Unchecked(Unchecked::Failed));
        }
    }

    #[test]
    fn the_newest_platform_scanner_wins_over_program_files() {
        let tmp = tempfile::tempdir().expect("dir");
        let root = tmp.path();
        let data = root.join("ProgramData");
        let files = root.join("ProgramFiles");
        let platform = data
            .join("Microsoft")
            .join("Windows Defender")
            .join("Platform");
        let old = files.join("Windows Defender");
        for dir in [
            "4.18.2207.7-0",
            "4.18.24090.11-0",
            "4.18.9999.1-0-junk",
            "notes",
        ] {
            std::fs::create_dir_all(platform.join(dir)).expect("dir");
        }
        std::fs::create_dir_all(&old).expect("dir");
        std::fs::write(old.join("MpCmdRun.exe"), b"").expect("exe");
        // No scanner in the platform folders yet: Program Files' one.
        assert_eq!(
            newest_scanner(Some(data.clone()), Some(files.clone())),
            Some(old.join("MpCmdRun.exe"))
        );
        for dir in ["4.18.2207.7-0", "4.18.24090.11-0", "notes"] {
            std::fs::write(platform.join(dir).join("MpCmdRun.exe"), b"").expect("exe");
        }
        assert_eq!(
            newest_scanner(Some(data), Some(files)),
            Some(platform.join("4.18.24090.11-0").join("MpCmdRun.exe"))
        );
        assert_eq!(newest_scanner(None, None), None);
    }

    #[test]
    fn a_platform_folder_name_reads_as_a_version() {
        assert_eq!(
            version_key("4.18.24090.11-0"),
            Some(vec![4, 18, 24090, 11, 0])
        );
        assert_eq!(version_key("4.18.2207.7"), Some(vec![4, 18, 2207, 7, 0]));
        assert!(version_key("4.18.24090.11-0") > version_key("4.18.2207.7-0"));
        assert_eq!(version_key("notes"), None);
        assert_eq!(version_key("4.18.1-0-x"), None);
    }

    #[test]
    fn a_program_that_runs_too_long_is_stopped_and_gives_nothing() {
        if !cfg!(unix) {
            return;
        }
        let tmp = tempfile::tempdir().expect("dir");
        let sh = |script: &str| {
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", script]);
            cmd
        };
        let started = Instant::now();
        assert!(run(sh("sleep 5"), Duration::from_millis(200), Stdio::null()).is_none());
        assert!(
            printed(
                sh("echo late; sleep 5"),
                Duration::from_millis(200),
                tmp.path()
            )
            .is_empty()
        );
        assert!(started.elapsed() < Duration::from_secs(4));
        let status = run(sh("exit 2"), Duration::from_secs(10), Stdio::null()).expect("ran");
        assert_eq!(status.code(), Some(2));
        assert_eq!(
            printed(sh("echo 1; echo 3"), Duration::from_secs(10), tmp.path()),
            "1\n3\n"
        );
        // A program that leaves a child holding its output open is not
        // waited on for that child: what it printed is read at once.
        let started = Instant::now();
        let text = printed(
            sh("sleep 30 & echo ok"),
            Duration::from_secs(10),
            tmp.path(),
        );
        assert_eq!(text, "ok\n");
        assert!(started.elapsed() < Duration::from_secs(10));
        // Only so much is read, and no file is left behind.
        let long = printed(
            sh("yes | head -c 100000"),
            Duration::from_secs(10),
            tmp.path(),
        );
        assert_eq!(long.len() as u64, MAX_PRINTED);
        assert_eq!(std::fs::read_dir(tmp.path()).expect("dir").count(), 0);
    }

    #[test]
    fn only_old_copies_of_our_own_are_swept() {
        let tmp = tempfile::tempdir().expect("dir");
        let dir = tmp.path();
        let old = dir.join(format!("{COPY_PREFIX}1-2-0.pdf"));
        let fresh = dir.join(format!("{COPY_PREFIX}3-4-0.pdf"));
        let other = dir.join("notes.pdf");
        for f in [&old, &fresh, &other] {
            std::fs::write(f, b"x").expect("write");
        }
        let long_ago = SystemTime::now() - LEFT_BEHIND * 2;
        for f in [&old, &other] {
            std::fs::File::options()
                .write(true)
                .open(f)
                .and_then(|h| h.set_modified(long_ago))
                .expect("age");
        }
        sweep(dir);
        assert!(!old.exists());
        assert!(fresh.exists() && other.exists());
    }

    #[test]
    fn the_private_copy_is_gone_once_dropped() {
        let dir = tempfile::tempdir().expect("dir");
        let copy = ScratchFile::write(b"%PDF-1.5", dir.path(), "pdf").expect("copy");
        let path = copy.path.clone();
        assert_eq!(std::fs::read(&path).expect("read"), b"%PDF-1.5");
        drop(copy);
        assert!(!path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_new_scratch_folder_and_its_files_are_this_users_only() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().expect("dir");
        let dir = tmp.path().join("app").join("antivirus");
        let copy = ScratchFile::write(b"%PDF", &dir, "pdf").expect("copy");
        let mode = |p: &Path| std::fs::metadata(p).expect("meta").permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&copy.path), 0o600);
    }
}
