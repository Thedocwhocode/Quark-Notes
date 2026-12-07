//! ClamAV's daemon, `clamd`, asked through its local socket with the
//! `INSTREAM` command: the file goes in chunks, each led by its length in
//! four bytes, big-endian, and a zero-length chunk ends it. With the `z`
//! framing every reply ends in a NUL byte.

use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::{Unchecked, Verdict};

/// Where the usual packages write clamd's configuration, whose
/// `LocalSocket` line names the socket.
const CONFIGS: &[&str] = &[
    "/etc/clamav/clamd.conf",
    "/etc/clamd.d/scan.conf",
    "/etc/clamd.conf",
    "/usr/local/etc/clamav/clamd.conf",
    "/opt/homebrew/etc/clamav/clamd.conf",
];

/// The sockets the usual packages open when the configuration names none
/// the app can read (Debian and Ubuntu, then Fedora and RHEL).
const SOCKETS: &[&str] = &[
    "/run/clamav/clamd.ctl",
    "/var/run/clamav/clamd.ctl",
    "/run/clamd.scan/clamd.sock",
    "/var/run/clamd.scan/clamd.sock",
    "/opt/homebrew/var/run/clamav/clamd.sock",
    "/usr/local/var/run/clamav/clamd.sock",
];

/// The longest signature name kept from a reply, in characters.
const MAX_NAME: usize = 120;

/// Bytes sent per chunk.
const CHUNK: usize = 64 * 1024;

/// The longest reply read, in bytes: a verdict is one short line.
const MAX_REPLY: usize = 4096;

/// How long a quick question (`PING`) may take.
const PING_WAIT: Duration = Duration::from_secs(5);

/// How long a whole scan may take, sending and answer together.
const SCAN_WAIT: Duration = Duration::from_secs(120);

/// A running `clamd` the app trusts.
#[derive(Debug)]
pub struct Clamd {
    /// Its local socket.
    socket: PathBuf,
}

impl Clamd {
    /// The first trusted socket where a `clamd` answers, from the
    /// configuration files, then the usual places.
    pub fn find() -> Option<Self> {
        let named = CONFIGS
            .iter()
            .filter_map(|c| std::fs::read_to_string(c).ok())
            .filter_map(|text| local_socket(&text));
        let usual = SOCKETS.iter().map(PathBuf::from);
        named.chain(usual).find_map(Self::at)
    }

    /// The `clamd` at `socket`, if the socket is trusted (see [`trusted`])
    /// and the daemon answers a `PING`.
    pub fn at(socket: PathBuf) -> Option<Self> {
        (trusted(&socket) && ping(&socket)).then_some(Self { socket })
    }

    /// Asks the daemon about `bytes`.
    pub fn scan(&self, bytes: &[u8]) -> Verdict {
        match instream(&self.socket, bytes) {
            Ok(reply) => verdict(&reply),
            Err(_) => Verdict::Unchecked(Unchecked::Failed),
        }
    }
}

/// The socket a `clamd.conf` names on its `LocalSocket` line, if any.
/// The key must be exactly `LocalSocket` (not `LocalSocketGroup` or
/// `LocalSocketMode`, which may come first); `#` starts a comment.
fn local_socket(conf: &str) -> Option<PathBuf> {
    conf.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| {
            let (key, value) = l.split_once(char::is_whitespace)?;
            (key == "LocalSocket").then(|| value.trim())
        })
        .filter(|p| p.starts_with('/'))
        .map(PathBuf::from)
}

/// Whether `socket` may be trusted with a file: it is a socket, and no
/// folder on its way, links followed, is writable by every user. In a
/// folder anyone can write to (such as `/tmp`), any program could have
/// put its own socket there to receive the file and answer "clean".
fn trusted(socket: &Path) -> bool {
    let Ok(real) = std::fs::canonicalize(socket) else {
        return false;
    };
    let is_socket = std::fs::metadata(&real).is_ok_and(|m| m.file_type().is_socket());
    is_socket
        && real
            .ancestors()
            .skip(1)
            .all(|dir| std::fs::metadata(dir).is_ok_and(|m| m.permissions().mode() & 0o002 == 0))
}

/// Connects to `socket`, waiting at most `wait` for each read or write.
fn connect(socket: &Path, wait: Duration) -> std::io::Result<UnixStream> {
    let s = UnixStream::connect(socket)?;
    s.set_read_timeout(Some(wait))?;
    s.set_write_timeout(Some(wait))?;
    Ok(s)
}

/// Reads one NUL-ended reply, at most [`MAX_REPLY`] bytes; the daemon may
/// also close the connection right after it.
fn reply(s: &mut UnixStream) -> std::io::Result<String> {
    let mut out = Vec::new();
    let mut buf = [0u8; 512];
    while !out.contains(&0) && out.len() < MAX_REPLY {
        match s.read(&mut buf)? {
            0 => break,
            n => out.extend_from_slice(&buf[..n]),
        }
    }
    if let Some(end) = out.iter().position(|&b| b == 0) {
        out.truncate(end);
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Whether the daemon at `socket` answers `PING` with `PONG`.
fn ping(socket: &Path) -> bool {
    let talk = || -> std::io::Result<String> {
        let mut s = connect(socket, PING_WAIT)?;
        s.write_all(b"zPING\0")?;
        reply(&mut s)
    };
    talk().is_ok_and(|r| r.trim() == "PONG")
}

/// Sends `bytes` with `INSTREAM` and returns the daemon's reply, all
/// within [`SCAN_WAIT`]: each step may only use the time left, so a daemon
/// that reads slowly cannot stretch the wait chunk by chunk. A daemon
/// that stops reading (the file is over its limit) says why before it
/// closes, so a write that fails still leads to reading that reply.
fn instream(socket: &Path, bytes: &[u8]) -> std::io::Result<String> {
    let deadline = Instant::now() + SCAN_WAIT;
    let mut s = connect(socket, SCAN_WAIT)?;
    s.write_all(b"zINSTREAM\0")?;
    let sent = bytes.chunks(CHUNK).try_for_each(|chunk| {
        s.set_write_timeout(Some(time_left(deadline)?))?;
        // A chunk is at most CHUNK bytes, far under u32::MAX.
        let len = u32::try_from(chunk.len()).unwrap_or(u32::MAX);
        s.write_all(&len.to_be_bytes())?;
        s.write_all(chunk)
    });
    match sent.and_then(|()| s.write_all(&0u32.to_be_bytes())) {
        Ok(()) => {}
        Err(e) if is_closed(&e) => {}
        Err(e) => return Err(e),
    }
    s.set_read_timeout(Some(time_left(deadline)?))?;
    reply(&mut s)
}

/// The time left until `deadline`, or a timeout error once it has passed
/// (a zero timeout would mean "wait forever" to the socket).
fn time_left(deadline: Instant) -> std::io::Result<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(std::io::ErrorKind::TimedOut.into());
    }
    Ok(left)
}

/// Whether `e` means the other side closed the connection.
fn is_closed(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset
    )
}

/// The verdict in a reply: `stream: OK`, `stream: <name> FOUND`, or an
/// error (`INSTREAM size limit exceeded` when the file is too large).
fn verdict(reply: &str) -> Verdict {
    let reply = reply.trim();
    if reply.contains("size limit exceeded") {
        return Verdict::Unchecked(Unchecked::TooBig);
    }
    let Some(said) = reply.strip_prefix("stream:").map(str::trim) else {
        return Verdict::Unchecked(Unchecked::Failed);
    };
    if said == "OK" {
        return Verdict::Clean;
    }
    match said.strip_suffix("FOUND").map(printable) {
        Some(name) if !name.is_empty() => Verdict::Flagged(Some(name)),
        Some(_) => Verdict::Flagged(None),
        None => Verdict::Unchecked(Unchecked::Failed),
    }
}

/// A daemon's text made safe to show: control characters dropped (no
/// line breaks or terminal codes), cut to [`MAX_NAME`] characters.
fn printable(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configuration_names_the_socket_unless_commented_out() {
        let conf = "# LocalSocket /tmp/old.sock\nLogFile /x\nLocalSocket /run/clamav/clamd.ctl\n";
        assert_eq!(
            local_socket(conf),
            Some(PathBuf::from("/run/clamav/clamd.ctl"))
        );
        assert_eq!(local_socket("#LocalSocket /a\nTCPSocket 3310\n"), None);
        assert_eq!(local_socket("LocalSocket relative.sock\n"), None);
        // Keys that only start with "LocalSocket" are other settings.
        let ordered = "LocalSocketGroup clamav\nLocalSocketMode 660\nLocalSocket /run/c.sock\n";
        assert_eq!(local_socket(ordered), Some(PathBuf::from("/run/c.sock")));
    }

    #[test]
    fn a_daemons_text_loses_control_characters_and_is_cut() {
        assert_eq!(printable(" Eicar\n\u{1b}[31m-Sig "), "Eicar[31m-Sig");
        assert_eq!(printable(&"a".repeat(500)).len(), MAX_NAME);
    }

    #[test]
    fn a_deadline_that_has_passed_leaves_no_time() {
        assert!(time_left(Instant::now()).is_err());
        assert!(time_left(Instant::now() + Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn each_reply_reads_as_its_verdict() {
        assert_eq!(verdict("stream: OK"), Verdict::Clean);
        assert_eq!(
            verdict("stream: Eicar-Test-Signature FOUND"),
            Verdict::Flagged(Some("Eicar-Test-Signature".into()))
        );
        assert_eq!(verdict("stream: FOUND"), Verdict::Flagged(None));
        assert_eq!(
            verdict("INSTREAM size limit exceeded. ERROR"),
            Verdict::Unchecked(Unchecked::TooBig)
        );
        for other in ["", "stream: lstat() failed ERROR", "PONG", "OK"] {
            assert_eq!(
                verdict(other),
                Verdict::Unchecked(Unchecked::Failed),
                "{other}"
            );
        }
    }

    #[test]
    fn a_socket_in_a_folder_anyone_can_write_to_is_not_trusted() {
        // The folder is made writable by every user here, whatever TMPDIR
        // points at, so the rule is tested on every machine.
        let dir = std::env::temp_dir().join(format!("qn-av-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).expect("chmod");
        let path = dir.join("clamd.sock");
        let _ = std::fs::remove_file(&path);
        let _listener = std::os::unix::net::UnixListener::bind(&path).expect("bind");
        assert!(!trusted(&path));
        assert!(!trusted(&dir.join("missing.sock")));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }
}
