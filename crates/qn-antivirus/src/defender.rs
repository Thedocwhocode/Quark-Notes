//! Microsoft Defender, asked through its command-line scanner,
//! `MpCmdRun.exe`, on a private copy of the file.
//!
//! The code is built on every system, so its parts are tested everywhere,
//! but [`Defender::find`] finds it only on Windows.
//!
//! The copy is written in the folder the app gives (its own, not the
//! shared temporary folder) and removed once scanned. A copy left behind
//! by a crash is removed by [`sweep`] before the next scan.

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

/// How long what a finished program printed is waited for: a program it
/// started may still hold the pipe open.
const OUTPUT_WAIT: Duration = Duration::from_secs(2);

/// How old a copy must be for [`sweep`] to take it as left behind: older
/// than any scan may run.
const LEFT_BEHIND: Duration = Duration::from_secs(10 * 60);

/// The start of every copy's name, so [`sweep`] knows its own files.
const COPY_PREFIX: &str = "qn-antivirus-";

/// Reads whether Defender is the antivirus at work (`AntivirusEnabled`,
/// false when another antivirus has put it in passive mode or it is off),
/// then the two settings that decide whether it may send a file to
/// Microsoft: cloud protection (`MAPSReporting`) and sample submission
/// (`SubmitSamplesConsent`), one per line.
const READ_SETTINGS: &str = "$s = Get-MpComputerStatus; $p = Get-MpPreference; \
     Write-Output $s.AntivirusEnabled $p.MAPSReporting $p.SubmitSamplesConsent";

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

/// What a program that ran said: its exit code (none if a signal or the
/// timeout ended it) and what it printed.
struct Ran {
    /// The exit code.
    code: Option<i32>,
    /// What it printed on its standard output.
    stdout: String,
}

impl Defender {
    /// Defender's scanner on Windows, with whether it may send files away;
    /// nothing on other systems, where it is not installed, or where it is
    /// not the antivirus at work (another one has put it in passive mode).
    pub fn find() -> Option<Self> {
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
        // Settings that cannot be read count as "at work" and "may send":
        // the person is then asked, which is the careful side.
        let printed = powershell
            .and_then(|ps| {
                let mut cmd = Command::new(ps);
                cmd.args(["-NoProfile", "-NonInteractive", "-Command", READ_SETTINGS]);
                run(cmd, ASK_WAIT)
            })
            .map(|ran| ran.stdout)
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
    /// and removed afterwards; copies a crash left there are swept first. `-DisableRemediation` keeps Defender from acting on
    /// what it finds: the app shows the verdict and the person decides.
    pub fn scan(&self, bytes: &[u8], scratch: &Path) -> Verdict {
        sweep(scratch);
        let Ok(copy) = PrivateCopy::write(bytes, scratch) else {
            return Verdict::Unchecked(Unchecked::Failed);
        };
        let mut cmd = Command::new(&self.mpcmdrun);
        cmd.args(["-Scan", "-ScanType", "3", "-File"])
            .arg(&copy.path)
            .arg("-DisableRemediation");
        exit_verdict(run(cmd, SCAN_WAIT).and_then(|ran| ran.code))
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

/// Defender's settings as [`READ_SETTINGS`] prints them: whether it is at
/// work ("True" or "False"), then `MAPSReporting` and
/// `SubmitSamplesConsent`. Only cloud protection off (0) or samples never
/// sent (2) keep the file here. Anything that does not read as those three
/// counts as at work and may send, so the person is asked.
fn settings(printed: &str) -> Settings {
    let careful = Settings {
        active: true,
        may_send: true,
    };
    let words: Vec<&str> = printed.split_whitespace().collect();
    let [enabled, maps, consent] = words[..] else {
        return careful;
    };
    let (Ok(maps), Ok(consent)) = (maps.parse::<u8>(), consent.parse::<u8>()) else {
        return careful;
    };
    Settings {
        active: !enabled.eq_ignore_ascii_case("false"),
        may_send: maps != 0 && consent != 2,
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

/// Runs `cmd` with no input and no window, keeping what it prints; one
/// still running after `wait` is stopped and gives nothing.
fn run(mut cmd: Command, wait: Duration) -> Option<Ran> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    // Read on another thread, so a full pipe never holds the program up.
    let Some(mut out) = child.stdout.take() else {
        stop(&mut child);
        return None;
    };
    let (said, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = out.read_to_string(&mut text);
        let _ = said.send(text);
    });
    let deadline = Instant::now() + wait;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL),
            _ => {
                stop(&mut child);
                break None;
            }
        }
    }?;
    // A program it started may keep the pipe open after it ends: what it
    // printed is waited for a little, never for that one.
    let stdout = heard.recv_timeout(OUTPUT_WAIT).unwrap_or_default();
    Some(Ran {
        code: status.code(),
        stdout,
    })
}

/// Stops `child` and waits for it, so no finished program is left behind.
fn stop(child: &mut std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// A copy of the file for the scanner, removed when dropped. On Unix only
/// this user can read it; on Windows it takes the folder's permissions,
/// which is why the app gives a folder of its own.
struct PrivateCopy {
    /// Where it was written.
    path: PathBuf,
}

impl PrivateCopy {
    /// Writes `bytes` to a new file in `dir`, under a name no other file
    /// has (a name taken is never overwritten).
    fn write(bytes: &[u8], dir: &Path) -> std::io::Result<Self> {
        use std::io::Write;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let mut last = std::io::Error::other("no name free");
        for n in 0..16 {
            let path = dir.join(format!(
                "{COPY_PREFIX}{}-{stamp}-{n}.pdf",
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
                Ok(mut f) => {
                    let copy = Self { path };
                    f.write_all(bytes)?;
                    return Ok(copy);
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

impl Drop for PrivateCopy {
    /// Removes the copy (Defender may already have moved it away).
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Removes copies a crash or a forced stop left in `dir`: files whose name
/// starts with the copies' own prefix and that are older than any scan.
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
        assert!(kept("True\r\n0\r\n1\r\n"));
        assert!(kept("True\n2\n2\n"));
        for may in [
            "True\n2\n1\n",
            "True\n1\n3\n",
            "1\n0\n",
            "",
            "garbage",
            "True 1",
        ] {
            assert!(settings(may).may_send, "{may:?}");
        }
    }

    #[test]
    fn defender_in_passive_mode_is_not_used_and_unreadable_counts_as_at_work() {
        assert!(!settings("False\r\n0\r\n2\r\n").active);
        assert!(settings("True\n0\n2\n").active);
        for unreadable in ["", "False", "False x y", "garbage"] {
            assert!(settings(unreadable).active, "{unreadable:?}");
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
        let root = std::env::temp_dir().join(format!("qn-av-defender-{}", std::process::id()));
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
        let _ = std::fs::remove_dir_all(&root);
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
        let mut slow = Command::new("/bin/sh");
        slow.args(["-c", "sleep 5"]);
        let started = Instant::now();
        assert!(run(slow, Duration::from_millis(200)).is_none());
        assert!(started.elapsed() < Duration::from_secs(4));
        let mut quick = Command::new("/bin/sh");
        quick.args(["-c", "echo 1; echo 3; exit 2"]);
        let ran = run(quick, Duration::from_secs(10)).expect("ran");
        assert_eq!(ran.code, Some(2));
        assert_eq!(ran.stdout, "1\n3\n");
        // A program that leaves a child holding the pipe is not waited on
        // for that child.
        let mut parent = Command::new("/bin/sh");
        parent.args(["-c", "sleep 30 & echo ok"]);
        let started = Instant::now();
        let ran = run(parent, Duration::from_secs(10)).expect("ran");
        assert_eq!(ran.code, Some(0));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn only_old_copies_of_our_own_are_swept() {
        let dir = std::env::temp_dir().join(format!("qn-av-sweep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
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
        sweep(&dir);
        assert!(!old.exists());
        assert!(fresh.exists() && other.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_private_copy_is_gone_once_dropped() {
        let dir = std::env::temp_dir();
        let copy = PrivateCopy::write(b"%PDF-1.5", &dir).expect("copy");
        let path = copy.path.clone();
        assert_eq!(std::fs::read(&path).expect("read"), b"%PDF-1.5");
        drop(copy);
        assert!(!path.exists());
    }
}
