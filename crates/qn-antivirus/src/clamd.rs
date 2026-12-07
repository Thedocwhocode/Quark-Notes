//! ClamAV's daemon, `clamd`, asked through its local socket with the
//! `INSTREAM` command: the file goes in chunks, each led by its length in
//! four bytes, big-endian, and a zero-length chunk ends it. With the `z`
//! framing every reply ends in a NUL byte.

use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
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
    /// Its local socket, as checked: the real path, links already
    /// followed, so no link can be pointed elsewhere between the check
    /// and a scan.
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
        named.chain(usual).find_map(|p| Self::at(&p))
    }

    /// The `clamd` at `socket`, if the socket is trusted (see [`trusted`])
    /// and the daemon answers a `PING`. What is kept, and later asked, is
    /// the real path that was checked, never the name given.
    pub fn at(socket: &Path) -> Option<Self> {
        let real = trusted(socket)?;
        ping(&real).then_some(Self { socket: real })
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

/// The real path of `socket`, links followed, if it may be trusted with a
/// file: it is a socket, and every folder on its way passes
/// [`safe_folder`]. Like a mailbox, a socket is only as safe as the hall it
/// stands in: if someone else may write in that folder, they could swap in
/// a socket of their own, receive the file and answer "clean".
fn trusted(socket: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(socket).ok()?;
    let meta = std::fs::metadata(&real).ok()?;
    let safe_path = real.ancestors().skip(1).all(|dir| {
        std::fs::metadata(dir).is_ok_and(|m| safe_folder(m.mode(), m.uid(), m.gid(), meta.uid()))
    });
    (meta.file_type().is_socket() && safe_path).then_some(real)
}

/// Whether a folder with these permission bits, owner and group can hold a
/// trusted socket owned by `socket_owner`: it belongs to the system
/// (`root`) or to the daemon's own user, no other user may write in it,
/// and its group may write only when that group is `root`'s.
fn safe_folder(mode: u32, owner: u32, group: u32, socket_owner: u32) -> bool {
    let owner_ok = owner == 0 || owner == socket_owner;
    let others_write = mode & 0o002 != 0;
    let group_write = mode & 0o020 != 0;
    owner_ok && !others_write && (!group_write || group == 0)
}

/// Connects to `socket` by `deadline`. The standard library has no time
/// limit for connecting to a local socket, and a daemon whose queue is full
/// can leave a connect waiting for good, so the connect runs on a thread
/// of its own and the caller stops waiting at the deadline. Such a thread
/// stays blocked until the kernel answers it, and then ends by itself,
/// dropping the connection: the app does not wait for it.
fn connect(socket: &Path, deadline: Instant) -> std::io::Result<UnixStream> {
    let (tell, heard) = mpsc::channel();
    let path = socket.to_path_buf();
    std::thread::spawn(move || {
        // The caller may have gone already; nothing to do then.
        let _ = tell.send(UnixStream::connect(path));
    });
    match heard.recv_timeout(time_left(deadline)?) {
        Ok(connected) => connected,
        Err(_) => Err(std::io::ErrorKind::TimedOut.into()),
    }
}

/// Writes all of `buf` by `deadline`: before each write the socket may only
/// wait the time left, so a daemon that reads slowly cannot stretch the
/// wait one partial write at a time.
fn send(s: &mut UnixStream, mut buf: &[u8], deadline: Instant) -> std::io::Result<()> {
    while !buf.is_empty() {
        s.set_write_timeout(Some(time_left(deadline)?))?;
        match s.write(buf) {
            Ok(0) => return Err(std::io::ErrorKind::WriteZero.into()),
            Ok(n) => buf = &buf[n..],
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Reads one NUL-ended reply, at most [`MAX_REPLY`] bytes, by `deadline`
/// (each read may only wait the time left); the daemon may also close the
/// connection right after it.
fn reply(s: &mut UnixStream, deadline: Instant) -> std::io::Result<String> {
    let mut out = Vec::new();
    let mut buf = [0u8; 512];
    while !out.contains(&0) && out.len() < MAX_REPLY {
        s.set_read_timeout(Some(time_left(deadline)?))?;
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    if let Some(end) = out.iter().position(|&b| b == 0) {
        out.truncate(end);
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Whether the daemon at `socket` answers `PING` with `PONG`, all within
/// [`PING_WAIT`].
fn ping(socket: &Path) -> bool {
    let deadline = Instant::now() + PING_WAIT;
    let talk = || -> std::io::Result<String> {
        let mut s = connect(socket, deadline)?;
        send(&mut s, b"zPING\0", deadline)?;
        reply(&mut s, deadline)
    };
    talk().is_ok_and(|r| r.trim() == "PONG")
}

/// Sends `bytes` with `INSTREAM` and returns the daemon's reply, all
/// within [`SCAN_WAIT`], connecting included: every step may only use the
/// time left. A daemon that stops reading (the file is over its limit)
/// says why before it closes, so a write that fails still leads to reading
/// that reply.
fn instream(socket: &Path, bytes: &[u8]) -> std::io::Result<String> {
    let deadline = Instant::now() + SCAN_WAIT;
    let mut s = connect(socket, deadline)?;
    send(&mut s, b"zINSTREAM\0", deadline)?;
    let sent = bytes.chunks(CHUNK).try_for_each(|chunk| {
        // A chunk is at most CHUNK bytes, far under u32::MAX.
        let len = u32::try_from(chunk.len()).unwrap_or(u32::MAX);
        send(&mut s, &len.to_be_bytes(), deadline)?;
        send(&mut s, chunk, deadline)
    });
    match sent.and_then(|()| send(&mut s, &0u32.to_be_bytes(), deadline)) {
        Ok(()) => {}
        Err(e) if is_closed(&e) => {}
        Err(e) => return Err(e),
    }
    reply(&mut s, deadline)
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
    fn only_folders_no_stranger_can_write_to_hold_a_trusted_socket() {
        const DAEMON: u32 = 105;
        const STRANGER: u32 = 1001;
        // The system's own folders, and the daemon's own.
        assert!(safe_folder(0o755, 0, 0, DAEMON));
        assert!(safe_folder(0o750, DAEMON, DAEMON, DAEMON));
        // root's group may write: only root is in it.
        assert!(safe_folder(0o775, 0, 0, DAEMON));
        // Anyone may write (/tmp, even with its sticky bit).
        assert!(!safe_folder(0o1777, 0, 0, DAEMON));
        assert!(!safe_folder(0o757, DAEMON, DAEMON, DAEMON));
        // Another group may write.
        assert!(!safe_folder(0o775, DAEMON, 50, DAEMON));
        assert!(!safe_folder(0o775, 0, 50, DAEMON));
        // Owned by someone else: they could open it up at any time.
        assert!(!safe_folder(0o755, STRANGER, STRANGER, DAEMON));
    }

    #[test]
    fn a_socket_in_a_folder_anyone_can_write_to_is_not_trusted() {
        // The folder is made writable by every user here, whatever TMPDIR
        // points at, so the rule is tested on every machine.
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().expect("dir");
        let dir = tmp.path().join("open");
        std::fs::create_dir(&dir).expect("dir");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).expect("chmod");
        let path = dir.join("clamd.sock");
        let _listener = std::os::unix::net::UnixListener::bind(&path).expect("bind");
        assert!(trusted(&path).is_none());
        assert!(trusted(&dir.join("missing.sock")).is_none());
    }

    /// A pretend `clamd` on a real local socket: the app's side of the
    /// conversation, start to end, without ClamAV installed. Built straight
    /// into a [`Clamd`], past the trust check, so these tests work wherever
    /// the temporary folder is (the check has tests of its own above).
    mod pretend {
        use std::io::{Read, Write};
        use std::os::unix::net::{UnixListener, UnixStream};
        use std::path::PathBuf;

        /// The text the pretend daemon treats as a virus (ClamAV's own test
        /// file starts like this).
        pub const MARK: &[u8] = b"EICAR-STANDARD-ANTIVIRUS-TEST-FILE";

        /// The most the pretend daemon takes, in bytes, like
        /// `StreamMaxLength`.
        pub const LIMIT: usize = 256 * 1024;

        /// Reads a `z` command up to its NUL.
        fn command(s: &mut UnixStream) -> Vec<u8> {
            let mut out = Vec::new();
            let mut byte = [0u8];
            while s.read_exact(&mut byte).is_ok() && byte[0] != 0 {
                out.push(byte[0]);
            }
            out
        }

        /// Reads `INSTREAM` chunks and says what clamd would: `OK`,
        /// `<name> FOUND`, or that the size limit was exceeded (and stops
        /// reading, as clamd does). `None` when the connection broke.
        fn instream(s: &mut UnixStream) -> Option<&'static [u8]> {
            let mut got = Vec::new();
            loop {
                let mut len = [0u8; 4];
                s.read_exact(&mut len).ok()?;
                let len = u32::from_be_bytes(len) as usize;
                if len == 0 {
                    break;
                }
                if got.len() + len > LIMIT {
                    return Some(b"INSTREAM size limit exceeded. ERROR\0");
                }
                let mut chunk = vec![0u8; len];
                s.read_exact(&mut chunk).ok()?;
                got.extend_from_slice(&chunk);
            }
            Some(if got.windows(MARK.len()).any(|w| w == MARK) {
                b"stream: Eicar-Test-Signature FOUND\0"
            } else {
                b"stream: OK\0"
            })
        }

        /// Answers one connection: `PONG` to `PING`, a verdict to
        /// `INSTREAM`.
        fn answer(mut s: UnixStream) {
            let reply: &[u8] = match command(&mut s).as_slice() {
                b"zPING" => b"PONG\0",
                b"zINSTREAM" => match instream(&mut s) {
                    Some(r) => r,
                    None => return,
                },
                _ => b"UNKNOWN COMMAND\0",
            };
            let _ = s.write_all(reply);
        }

        /// Starts the pretend daemon on a new socket in `dir`, one thread
        /// per connection, and returns the socket's path.
        pub fn start(dir: &std::path::Path) -> PathBuf {
            let path = dir.join("clamd.sock");
            let listener = UnixListener::bind(&path).expect("bind");
            std::thread::spawn(move || {
                for s in listener.incoming().flatten() {
                    std::thread::spawn(move || answer(s));
                }
            });
            path
        }
    }

    #[test]
    fn a_clean_file_a_marked_one_and_one_too_big_each_get_their_verdict() {
        let tmp = tempfile::tempdir().expect("dir");
        let socket = pretend::start(tmp.path());
        assert!(ping(&socket));
        let clamd = Clamd { socket };
        assert_eq!(clamd.scan(b"%PDF-1.5 an article"), Verdict::Clean);
        // The mark split across two chunks is still found: the whole file
        // goes.
        let mut marked = vec![b'x'; CHUNK - 10];
        marked.extend_from_slice(pretend::MARK);
        assert_eq!(
            clamd.scan(&marked),
            Verdict::Flagged(Some("Eicar-Test-Signature".into()))
        );
        assert_eq!(clamd.scan(&[]), Verdict::Clean);
        assert_eq!(
            clamd.scan(&vec![b'x'; 4 * pretend::LIMIT]),
            Verdict::Unchecked(Unchecked::TooBig)
        );
    }

    #[test]
    fn a_socket_with_no_daemon_or_one_that_is_no_clamd_is_not_used() {
        let tmp = tempfile::tempdir().expect("dir");
        assert!(!ping(&tmp.path().join("missing.sock")));
        // Something listens, but never says PONG.
        let path = tmp.path().join("mute.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).expect("bind");
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                let _ = s.write_all(b"hello\0");
            }
        });
        assert!(!ping(&path));
    }

    #[test]
    fn a_daemon_that_goes_away_leaves_the_file_unchecked() {
        let tmp = tempfile::tempdir().expect("dir");
        let socket = pretend::start(tmp.path());
        let clamd = Clamd {
            socket: socket.clone(),
        };
        std::fs::remove_file(&socket).expect("remove socket");
        assert_eq!(clamd.scan(b"%PDF"), Verdict::Unchecked(Unchecked::Failed));
    }

    #[test]
    fn a_deadline_bounds_connecting_and_a_silent_daemon() {
        let tmp = tempfile::tempdir().expect("dir");
        // Listens and accepts, but never answers.
        let path = tmp.path().join("silent.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).expect("bind");
        let _keep = std::thread::spawn(move || {
            let held: Vec<_> = listener.incoming().take(1).flatten().collect();
            std::thread::sleep(Duration::from_secs(5));
            drop(held);
        });
        let started = Instant::now();
        let deadline = started + Duration::from_millis(300);
        let mut s = connect(&path, deadline).expect("connects");
        assert!(reply(&mut s, deadline).is_err());
        assert!(started.elapsed() < Duration::from_secs(3));
        // A deadline already gone does not even try to connect.
        assert!(connect(&path, Instant::now()).is_err());
    }
}
