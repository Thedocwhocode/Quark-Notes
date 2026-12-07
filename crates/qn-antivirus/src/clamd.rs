//! ClamAV's daemon, `clamd`, asked through its local socket with the
//! `INSTREAM` command: the file goes in chunks, each led by its length in
//! four bytes, big-endian, and a zero-length chunk ends it. With the `z`
//! framing every reply ends in a NUL byte.

use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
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

/// The accounts the usual packages run clamd as (Debian and Ubuntu, Fedora
/// and RHEL, the BSDs and macOS packages).
const DAEMON_USERS: &[&str] = &["clamav", "clamscan", "clamupdate", "_clamav"];

/// The real path of `socket`, links followed, if it may be trusted with a
/// file: it is a socket owned by someone trusted on their own (see
/// [`trusted_owner`]), and every folder that decides where the name leads
/// passes [`safe_folder`]: those above the real socket and those above
/// each step of the name given. Like a mailbox, a socket is only as safe as
/// the hall it stands in: if someone else may write in a folder on the way,
/// they could swap in a socket (or a link to one) of their own, receive the
/// file and answer "clean"; and a socket owned by a stranger is refused
/// even in a folder of that stranger's that nobody else may write to.
fn trusted(socket: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(socket).ok()?;
    let meta = std::fs::metadata(&real).ok()?;
    let owner = meta.uid();
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    if !meta.file_type().is_socket() || !trusted_owner(owner, own_uid(), &passwd) {
        return None;
    }
    let above_real = real.parent().is_some_and(|dir| folders_safe(dir, owner));
    let above_name = socket
        .ancestors()
        .skip(1)
        .filter(|step| !step.as_os_str().is_empty())
        .all(|step| folders_safe(step, owner));
    (above_real && above_name).then_some(real)
}

/// Whether `dir`, links followed, and every folder above it pass
/// [`safe_folder`] for a socket owned by `owner`.
fn folders_safe(dir: &Path, owner: u32) -> bool {
    std::fs::canonicalize(dir).is_ok_and(|real| {
        real.ancestors().all(|d| {
            std::fs::metadata(d).is_ok_and(|m| safe_folder(m.mode(), m.uid(), m.gid(), owner))
        })
    })
}

/// Whether a socket owned by `uid` may be trusted for who owns it, before
/// looking at where it stands: the system (`root`), the person running the
/// app (`own`, as with a clamd they started themselves, like Homebrew's),
/// or one of the [`DAEMON_USERS`] accounts named in `passwd` (the text of
/// `/etc/passwd`). Anyone else could be another user running a look-alike.
fn trusted_owner(uid: u32, own: Option<u32>, passwd: &str) -> bool {
    uid == 0
        || own == Some(uid)
        || passwd.lines().any(|line| {
            let mut fields = line.split(':');
            let name = fields.next().unwrap_or_default();
            let id = fields.nth(1).and_then(|f| f.parse::<u32>().ok());
            DAEMON_USERS.contains(&name) && id == Some(uid)
        })
}

/// The user id the app runs as, read without unsafe code: on Linux, the
/// owner of `/proc/self`; elsewhere, the owner of the home folder.
fn own_uid() -> Option<u32> {
    #[cfg(target_os = "linux")]
    let mine = std::fs::metadata("/proc/self");
    #[cfg(not(target_os = "linux"))]
    let mine = std::fs::metadata(std::env::var_os("HOME")?);
    mine.ok().map(|m| m.uid())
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

/// How many connect threads the app may have given up on while they still
/// wait on a daemon. A thread stuck on a daemon whose queue is full keeps
/// its place until the kernel answers it; while every place is taken no
/// new connect starts and the check counts as failed, so checks repeated
/// against a stuck daemon cannot pile up threads. Connects that answer in
/// time take no place, so checks made side by side never hit this.
const MAX_LEFT_CONNECTS: usize = 2;

/// The connect threads given up on and still waiting, at most
/// [`MAX_LEFT_CONNECTS`].
static LEFT_CONNECTS: AtomicUsize = AtomicUsize::new(0);

/// A connect thread's state, shared with its caller: still waiting, done,
/// or given up on by the caller (it then holds a place in the count).
const WAITING: u8 = 0;
const DONE: u8 = 1;
const LEFT: u8 = 2;

/// Connects to `socket` by `deadline`. The standard library has no time
/// limit for connecting to a local socket, and a daemon whose queue is full
/// can leave a connect waiting for good, so the connect runs on a thread
/// of its own and the caller stops waiting at the deadline (see
/// [`connect_with`]).
fn connect(socket: &Path, deadline: Instant) -> std::io::Result<UnixStream> {
    let path = socket.to_path_buf();
    connect_with(&LEFT_CONNECTS, deadline, move || UnixStream::connect(path))
}

/// Runs `open` on a thread of its own and waits for it until `deadline`.
/// Nothing starts once the deadline has passed, or while `left` already
/// counts [`MAX_LEFT_CONNECTS`] threads given up on (an error, at once).
/// A thread given up on ends by itself when `open` returns, dropping the
/// connection and giving its place back.
fn connect_with<F>(
    left: &'static AtomicUsize,
    deadline: Instant,
    open: F,
) -> std::io::Result<UnixStream>
where
    F: FnOnce() -> std::io::Result<UnixStream> + Send + 'static,
{
    // The time left is taken first, so a deadline already gone starts nothing.
    let wait = time_left(deadline)?;
    if left.load(Ordering::SeqCst) >= MAX_LEFT_CONNECTS {
        return Err(std::io::ErrorKind::WouldBlock.into());
    }
    let state = Arc::new(AtomicU8::new(WAITING));
    let theirs = Arc::clone(&state);
    let (tell, heard) = mpsc::channel();
    std::thread::Builder::new()
        .name("qn-clamd-connect".into())
        .spawn(move || {
            let connected = open();
            // Given up on: the place the caller took for it comes back.
            if theirs.swap(DONE, Ordering::SeqCst) == LEFT {
                left.fetch_sub(1, Ordering::SeqCst);
            }
            // The caller may have gone already; nothing to do then.
            let _ = tell.send(connected);
        })?;
    if let Ok(connected) = heard.recv_timeout(wait) {
        return connected;
    }
    // The place is taken before the thread is marked as given up on, so the
    // thread can never give back a place not yet taken; if it finished in
    // between, the place goes back at once and its connection is dropped.
    left.fetch_add(1, Ordering::SeqCst);
    if state
        .compare_exchange(WAITING, LEFT, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        left.fetch_sub(1, Ordering::SeqCst);
    }
    Err(std::io::ErrorKind::TimedOut.into())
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

    /// A socket owned by a stranger, standing in that stranger's own folder
    /// (which, for the folder check alone, nobody else may write to), is
    /// refused for who owns it: that is how another user would plant a
    /// look-alike behind a link.
    #[test]
    fn only_root_this_user_or_a_clamav_account_may_own_a_trusted_socket() {
        const ME: u32 = 1000;
        const MALLORY: u32 = 1001;
        let passwd = "root:x:0:0:root:/root:/bin/sh\n\
                      clamav:x:110:116::/var/lib/clamav:/usr/sbin/nologin\n\
                      clamav-evil:x:1001:1001::/home/m:/bin/sh\n\
                      mallory:x:1001:1001::/home/mallory:/bin/sh\n\
                      broken line\n\
                      clamscan:x:not-a-number:0::/:/bin/false\n";
        assert!(trusted_owner(0, Some(ME), passwd));
        assert!(trusted_owner(110, Some(ME), passwd));
        assert!(trusted_owner(ME, Some(ME), passwd));
        // The folder check alone would pass (the folder is Mallory's and
        // Mallory owns the socket); the owner check does not.
        assert!(safe_folder(0o755, MALLORY, MALLORY, MALLORY));
        assert!(!trusted_owner(MALLORY, Some(ME), passwd));
        assert!(!trusted_owner(MALLORY, None, passwd));
        // A daemon account must be named exactly, with a readable id.
        assert!(!trusted_owner(
            1002,
            Some(ME),
            "clamscan:x::0::/:/bin/false\n"
        ));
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

    /// The error a connect ended with (it must have failed).
    fn failure(got: std::io::Result<UnixStream>) -> std::io::ErrorKind {
        got.map(|_| ()).expect_err("the connect should fail").kind()
    }

    /// Asks [`connect_with`] with a connect that only records that it ran:
    /// the error it ended with, and whether a connect was started at all.
    fn refused_without_trying(
        left: &'static AtomicUsize,
        deadline: Instant,
    ) -> (std::io::ErrorKind, bool) {
        let tried = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mark = Arc::clone(&tried);
        let got = connect_with(left, deadline, move || {
            mark.store(true, Ordering::SeqCst);
            Ok(UnixStream::pair()?.0)
        });
        (failure(got), tried.load(Ordering::SeqCst))
    }

    /// Whether every place in `left` comes back within five seconds.
    fn places_come_back(left: &AtomicUsize) -> bool {
        let freed = Instant::now() + Duration::from_secs(5);
        while left.load(Ordering::SeqCst) != 0 && Instant::now() < freed {
            std::thread::yield_now();
        }
        left.load(Ordering::SeqCst) == 0
    }

    #[test]
    fn a_deadline_already_gone_starts_no_connect() {
        static LEFT: AtomicUsize = AtomicUsize::new(0);
        let late = Instant::now() - Duration::from_millis(1);
        let (why, tried) = refused_without_trying(&LEFT, late);
        assert_eq!(why, std::io::ErrorKind::TimedOut);
        assert!(!tried, "a connect was started");
        assert_eq!(LEFT.load(Ordering::SeqCst), 0);
    }

    /// Connects stuck as on a daemon whose queue is full (each blocks until
    /// its gate is dropped) never pile up: past the cap a check fails at
    /// once without starting one, and the places come back once they end.
    #[test]
    fn connects_stuck_on_a_full_queue_do_not_pile_up() {
        static LEFT: AtomicUsize = AtomicUsize::new(0);
        let mut gates = Vec::new();
        for _ in 0..MAX_LEFT_CONNECTS {
            let (gate, stuck) = mpsc::channel::<()>();
            gates.push(gate);
            let deadline = Instant::now() + Duration::from_millis(100);
            let got = connect_with(&LEFT, deadline, move || {
                let _ = stuck.recv();
                Err(std::io::ErrorKind::ConnectionRefused.into())
            });
            assert_eq!(failure(got), std::io::ErrorKind::TimedOut);
        }
        assert_eq!(LEFT.load(Ordering::SeqCst), MAX_LEFT_CONNECTS);
        // Every place is taken: no new connect, and no wait for the deadline.
        let asked = Instant::now();
        let (why, tried) = refused_without_trying(&LEFT, asked + Duration::from_secs(5));
        assert_eq!(why, std::io::ErrorKind::WouldBlock);
        assert!(asked.elapsed() < Duration::from_secs(1));
        assert!(!tried, "a connect was started past the cap");
        // The kernel answers the stuck ones: their places come back.
        drop(gates);
        assert!(places_come_back(&LEFT));
        let deadline = Instant::now() + Duration::from_secs(5);
        assert!(connect_with(&LEFT, deadline, || Ok(UnixStream::pair()?.0)).is_ok());
    }

    /// Connects that answer in time take no place, however many run side by
    /// side, so ordinary checks made together are never refused.
    #[test]
    fn connects_that_answer_in_time_are_never_refused() {
        static LEFT: AtomicUsize = AtomicUsize::new(0);
        let side_by_side: Vec<_> = (0..4 * MAX_LEFT_CONNECTS)
            .map(|_| {
                std::thread::spawn(|| {
                    let deadline = Instant::now() + Duration::from_secs(5);
                    connect_with(&LEFT, deadline, || {
                        std::thread::sleep(Duration::from_millis(100));
                        Ok(UnixStream::pair()?.0)
                    })
                    .is_ok()
                })
            })
            .collect();
        for one in side_by_side {
            assert!(one.join().expect("thread"));
        }
        assert_eq!(LEFT.load(Ordering::SeqCst), 0);
    }

    /// A real daemon whose queue is full: it listens but never accepts, so
    /// once its queue fills a connect waits. Those connects are given up on
    /// at the deadline, and past the cap no new one starts.
    #[test]
    fn a_daemon_whose_queue_is_full_cannot_pile_up_connects() {
        static LEFT: AtomicUsize = AtomicUsize::new(0);
        let tmp = tempfile::tempdir().expect("dir");
        let path = tmp.path().join("full.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).expect("bind");
        let attempt = |wait: Duration| {
            let to = path.clone();
            connect_with(&LEFT, Instant::now() + wait, move || {
                UnixStream::connect(to)
            })
        };
        // Fill the queue: connects succeed until it is full.
        let mut queued = Vec::new();
        let full = loop {
            match attempt(Duration::from_millis(200)) {
                Ok(s) => queued.push(s),
                Err(e) => break e,
            }
            assert!(queued.len() < 10_000, "the queue never filled");
        };
        assert_eq!(full.kind(), std::io::ErrorKind::TimedOut);
        // One more is given up on too, and then the cap is reached.
        if LEFT.load(Ordering::SeqCst) < MAX_LEFT_CONNECTS {
            let again = attempt(Duration::from_millis(200));
            assert_eq!(failure(again), std::io::ErrorKind::TimedOut);
        }
        assert_eq!(LEFT.load(Ordering::SeqCst), MAX_LEFT_CONNECTS);
        let asked = Instant::now();
        let refused = attempt(Duration::from_secs(5));
        assert_eq!(failure(refused), std::io::ErrorKind::WouldBlock);
        assert!(asked.elapsed() < Duration::from_secs(1));
        // The daemon goes away: the stuck connects end and give their places back.
        drop(queued);
        drop(listener);
        assert!(places_come_back(&LEFT));
    }
}
