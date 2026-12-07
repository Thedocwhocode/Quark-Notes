//! ClamAV's daemon, `clamd`, asked through its local socket with the
//! `INSTREAM` command: the file goes in chunks, each led by its length in
//! four bytes, big-endian, and a zero-length chunk ends it. With the `z`
//! framing every reply ends in a NUL byte.

use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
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
        real.ancestors()
            .all(|d| std::fs::metadata(d).is_ok_and(|m| safe_folder(m.mode(), m.uid(), owner)))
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
/// real id on the `Uid:` line of `/proc/self/status` (not the owner of
/// `/proc/self`, which the kernel makes `root` once the app marks itself
/// not dumpable, as it does at start); elsewhere, the owner of the home
/// folder.
fn own_uid() -> Option<u32> {
    #[cfg(target_os = "linux")]
    {
        status_uid(&std::fs::read_to_string("/proc/self/status").ok()?)
    }
    #[cfg(not(target_os = "linux"))]
    {
        std::fs::metadata(std::env::var_os("HOME")?)
            .ok()
            .map(|m| m.uid())
    }
}

/// The real user id on the `Uid:` line of a `/proc/<pid>/status` text (the
/// first of its four ids: real, effective, saved, file system).
#[cfg(any(target_os = "linux", test))]
fn status_uid(status: &str) -> Option<u32> {
    let ids = status.lines().find_map(|l| l.strip_prefix("Uid:"))?;
    ids.split_whitespace().next()?.parse().ok()
}

/// Whether a folder with these permission bits and owner can hold a
/// trusted socket owned by `socket_owner`: it belongs to the system
/// (`root`) or to the daemon's own user, and neither its group nor anyone
/// else may write in it. No group counts as safe, not even `root`'s: other
/// users can belong to it (on macOS group 0 is `wheel`), and any member
/// could swap the socket between the check and the scan.
fn safe_folder(mode: u32, owner: u32, socket_owner: u32) -> bool {
    let owner_ok = owner == 0 || owner == socket_owner;
    owner_ok && mode & 0o022 == 0
}

/// How many connect threads may exist at once, stuck or not. A connect
/// takes its place before its thread starts and gives it back only when
/// the kernel answers it, so however many checks run side by side, and
/// however many of them a daemon whose queue is full leaves waiting, no
/// more threads than this ever wait on a daemon. A check that finds every
/// place taken by live connects waits for one to end, within its own
/// deadline; one that finds every place held by connects already given up
/// on fails at once, since none of them will end soon.
const MAX_CONNECTS: usize = 4;

/// The places for connect threads (see [`MAX_CONNECTS`]): a count under a
/// lock, and a signal for checks waiting on a place.
struct Places {
    count: Mutex<Count>,
    freed: Condvar,
}

/// How many connect threads run, and how many of those the caller has
/// given up on (always at most `running`).
struct Count {
    running: usize,
    left: usize,
}

impl Places {
    /// No connect running.
    const fn new() -> Self {
        Places {
            count: Mutex::new(Count {
                running: 0,
                left: 0,
            }),
            freed: Condvar::new(),
        }
    }

    /// The count, locked. Nothing panics while it is held, so a poisoned
    /// lock still holds a true count.
    fn lock(&self) -> MutexGuard<'_, Count> {
        self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a place within `wait`: at once when one is free, after a live
    /// connect ends when they are all taken, and never while every place
    /// is held by connects given up on (an error at once).
    fn take(&self, wait: Duration) -> std::io::Result<()> {
        let all_left = |c: &Count| c.left >= MAX_CONNECTS;
        let (mut count, _) = self
            .freed
            .wait_timeout_while(self.lock(), wait, |c| {
                c.running >= MAX_CONNECTS && !all_left(c)
            })
            .unwrap_or_else(PoisonError::into_inner);
        if all_left(&count) {
            return Err(std::io::ErrorKind::WouldBlock.into());
        }
        if count.running >= MAX_CONNECTS {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        count.running += 1;
        Ok(())
    }

    /// Gives a place back (and the given-up mark it held, if any), waking
    /// the checks waiting on one.
    fn give_back(&self, was_left: bool) {
        let mut count = self.lock();
        count.running -= 1;
        if was_left {
            count.left -= 1;
        }
        drop(count);
        self.freed.notify_all();
    }
}

/// The places every real connect shares.
static PLACES: Places = Places::new();

/// A connect thread's state, shared with its caller and changed only under
/// the places' lock: still waiting, done, or given up on by the caller.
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
    connect_with(&PLACES, deadline, move || UnixStream::connect(path))
}

/// Runs `open` on a thread of its own and waits for it until `deadline`.
/// The thread starts only once it has a place in `places` (see
/// [`MAX_CONNECTS`]), and nothing starts once the deadline has passed. A
/// thread given up on ends by itself when `open` returns, dropping the
/// connection and giving its place back.
fn connect_with<F>(
    places: &'static Places,
    deadline: Instant,
    open: F,
) -> std::io::Result<UnixStream>
where
    F: FnOnce() -> std::io::Result<UnixStream> + Send + 'static,
{
    // The time left is taken first, so a deadline already gone starts nothing.
    places.take(time_left(deadline)?)?;
    // Waiting for a place may have used up the time.
    let wait = match time_left(deadline) {
        Ok(wait) => wait,
        Err(e) => {
            places.give_back(false);
            return Err(e);
        }
    };
    let state = Arc::new(AtomicU8::new(WAITING));
    let theirs = Arc::clone(&state);
    let (tell, heard) = mpsc::channel();
    let started = std::thread::Builder::new()
        .name("qn-clamd-connect".into())
        .spawn(move || {
            let connected = open();
            // Under the lock, so the caller cannot mark it as given up on
            // in between: the place, and the mark if it was given up on,
            // come back together.
            let was_left = {
                let _count = places.lock();
                theirs.swap(DONE, Ordering::SeqCst) == LEFT
            };
            places.give_back(was_left);
            // The caller may have gone already; nothing to do then.
            let _ = tell.send(connected);
        });
    if let Err(e) = started {
        places.give_back(false);
        return Err(e);
    }
    if let Ok(connected) = heard.recv_timeout(wait) {
        return connected;
    }
    // Given up on, unless it finished in between (its connection is then
    // dropped with the channel, and its place is already back).
    let mut count = places.lock();
    if state
        .compare_exchange(WAITING, LEFT, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        count.left += 1;
    }
    drop(count);
    // Checks waiting on a place learn whether every place is now held by
    // connects given up on.
    places.freed.notify_all();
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
/// connection right after it. A reply without its NUL (the peer closed
/// first, or sent more than [`MAX_REPLY`]) is an error, never a verdict: a
/// cut-off `stream: OK` must not pass as clean. Each read asks for no more
/// than the bytes still allowed, so a NUL past the limit is never read,
/// however the reply is split.
fn reply(s: &mut UnixStream, deadline: Instant) -> std::io::Result<String> {
    let mut out = Vec::new();
    let mut buf = [0u8; 512];
    while !out.contains(&0) && out.len() < MAX_REPLY {
        s.set_read_timeout(Some(time_left(deadline)?))?;
        let room = buf.len().min(MAX_REPLY - out.len());
        match s.read(&mut buf[..room]) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    let end = out
        .iter()
        .position(|&b| b == 0)
        .ok_or(std::io::ErrorKind::UnexpectedEof)?;
    out.truncate(end);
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
    use std::sync::atomic::{AtomicBool, AtomicUsize};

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
        assert!(safe_folder(0o755, 0, DAEMON));
        assert!(safe_folder(0o750, DAEMON, DAEMON));
        // Anyone may write (/tmp, even with its sticky bit).
        assert!(!safe_folder(0o1777, 0, DAEMON));
        assert!(!safe_folder(0o757, DAEMON, DAEMON));
        // Its group may write, whatever the group, root's (group 0, wheel
        // on macOS) included: any member could swap the socket.
        assert!(!safe_folder(0o775, DAEMON, DAEMON));
        assert!(!safe_folder(0o775, 0, DAEMON));
        assert!(!safe_folder(0o770, 0, DAEMON));
        // Owned by someone else: they could open it up at any time.
        assert!(!safe_folder(0o755, STRANGER, DAEMON));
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
        assert!(safe_folder(0o755, MALLORY, MALLORY));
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

    /// The reply a peer gives by writing `sent` and closing.
    fn reply_to(sent: &[u8]) -> std::io::Result<String> {
        reply_in_pieces(&[sent])
    }

    /// What `reply` makes of `pieces` sent one after another, with a pause
    /// between them so that a read can end at each seam.
    fn reply_in_pieces(pieces: &[&[u8]]) -> std::io::Result<String> {
        let (mut ours, mut theirs) = UnixStream::pair()?;
        let pieces: Vec<Vec<u8>> = pieces.iter().map(|p| p.to_vec()).collect();
        let writer = std::thread::spawn(move || {
            for p in pieces {
                let _ = theirs.write_all(&p);
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let got = reply(&mut ours, Instant::now() + Duration::from_secs(5));
        let _ = writer.join();
        got
    }

    /// Only a reply ended by its NUL counts: a `stream: OK` cut off before
    /// it (the peer closed first), or a flood with no NUL at all, is an
    /// error and never a clean verdict.
    #[test]
    fn a_reply_without_its_nul_is_never_a_verdict() {
        assert_eq!(reply_to(b"stream: OK\0").expect("whole"), "stream: OK");
        let cut = reply_to(b"stream: OK").expect_err("cut off");
        assert_eq!(cut.kind(), std::io::ErrorKind::UnexpectedEof);
        assert!(reply_to(&[b'x'; 2 * MAX_REPLY]).is_err());
    }

    /// The limit holds at its edge however the reply is split: a NUL that
    /// is the last allowed byte counts, one just past it never does, even
    /// after a short first read.
    #[test]
    fn a_nul_past_the_reply_limit_is_never_read() {
        let mut fits = vec![b'x'; MAX_REPLY - 2];
        fits.push(0);
        assert_eq!(
            reply_in_pieces(&[b"x", &fits]).expect("fits").len(),
            MAX_REPLY - 1
        );
        let mut past = vec![b'x'; MAX_REPLY - 1];
        past.push(0);
        assert!(reply_in_pieces(&[b"x", &past]).is_err());
    }

    /// The app's real user id comes from the `Uid:` line, whatever the
    /// effective one, and a text without it gives none.
    #[test]
    fn the_real_user_id_is_read_from_the_status_text() {
        let status =
            "Name:\tquark-notes\nUmask:\t0022\nUid:\t1000\t0\t0\t0\nGid:\t1000\t1000\t1000\t1000\n";
        assert_eq!(status_uid(status), Some(1000));
        assert_eq!(status_uid("Name:\tx\n"), None);
        assert_eq!(status_uid("Uid:\tnot-a-number\n"), None);
        #[cfg(target_os = "linux")]
        assert!(own_uid().is_some());
    }

    /// The error a connect ended with (it must have failed).
    fn failure(got: std::io::Result<UnixStream>) -> std::io::ErrorKind {
        got.map(|_| ()).expect_err("the connect should fail").kind()
    }

    /// Asks [`connect_with`] with a connect that only records that it ran:
    /// the error it ended with, and whether a connect was started at all.
    fn refused_without_trying(
        places: &'static Places,
        deadline: Instant,
    ) -> (std::io::ErrorKind, bool) {
        let tried = Arc::new(AtomicBool::new(false));
        let mark = Arc::clone(&tried);
        let got = connect_with(places, deadline, move || {
            mark.store(true, Ordering::SeqCst);
            Ok(UnixStream::pair()?.0)
        });
        (failure(got), tried.load(Ordering::SeqCst))
    }

    /// Asserts that every place is held by a connect given up on, and that
    /// a new check then fails at once without starting a connect.
    fn every_place_is_left(places: &'static Places) {
        assert_eq!(places.lock().left, MAX_CONNECTS);
        let asked = Instant::now();
        let (why, tried) = refused_without_trying(places, asked + Duration::from_secs(5));
        assert_eq!(why, std::io::ErrorKind::WouldBlock);
        assert!(asked.elapsed() < Duration::from_secs(1));
        assert!(!tried, "a connect was started past the cap");
    }

    /// Whether every place in `places` comes back within five seconds.
    fn places_come_back(places: &Places) -> bool {
        let empty = |c: &Count| c.running == 0 && c.left == 0;
        let freed = Instant::now() + Duration::from_secs(5);
        while !empty(&places.lock()) && Instant::now() < freed {
            std::thread::yield_now();
        }
        empty(&places.lock())
    }

    /// A daemon whose queue is full, as far as connects go: each connect to
    /// it counts itself and waits until [`StuckDaemon::answer`], as the
    /// kernel would answer it once the daemon goes away.
    #[derive(Default)]
    struct StuckDaemon {
        answered: Arc<AtomicBool>,
        started: Arc<AtomicUsize>,
    }

    impl StuckDaemon {
        /// A connect to this daemon, for [`connect_with`].
        fn connect(&self) -> impl FnOnce() -> std::io::Result<UnixStream> + Send + 'static {
            let (answered, started) = (Arc::clone(&self.answered), Arc::clone(&self.started));
            move || {
                started.fetch_add(1, Ordering::SeqCst);
                while !answered.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(std::io::ErrorKind::ConnectionRefused.into())
            }
        }

        /// Lets every waiting connect end.
        fn answer(&self) {
            self.answered.store(true, Ordering::SeqCst);
        }

        /// How many connects were started.
        fn started(&self) -> usize {
            self.started.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn a_deadline_already_gone_starts_no_connect() {
        static PLACES: Places = Places::new();
        let late = Instant::now() - Duration::from_millis(1);
        let (why, tried) = refused_without_trying(&PLACES, late);
        assert_eq!(why, std::io::ErrorKind::TimedOut);
        assert!(!tried, "a connect was started");
        assert!(places_come_back(&PLACES));
    }

    /// Connects stuck one after another never pile up: past the cap a
    /// check fails at once without starting one, and the places come back
    /// once they end.
    #[test]
    fn connects_stuck_on_a_full_queue_do_not_pile_up() {
        static PLACES: Places = Places::new();
        let daemon = StuckDaemon::default();
        for _ in 0..MAX_CONNECTS {
            let deadline = Instant::now() + Duration::from_millis(100);
            let got = connect_with(&PLACES, deadline, daemon.connect());
            assert_eq!(failure(got), std::io::ErrorKind::TimedOut);
        }
        every_place_is_left(&PLACES);
        // The kernel answers the stuck ones: their places come back.
        daemon.answer();
        assert!(places_come_back(&PLACES));
        let deadline = Instant::now() + Duration::from_secs(5);
        assert!(connect_with(&PLACES, deadline, || Ok(UnixStream::pair()?.0)).is_ok());
    }

    /// Many checks started at the same moment against a stuck daemon:
    /// only as many connects as there are places ever start, the other
    /// checks give up within their deadline without starting one, and the
    /// next check fails at once.
    #[test]
    fn stuck_connects_started_side_by_side_stop_at_the_cap() {
        static PLACES: Places = Places::new();
        let daemon = StuckDaemon::default();
        let checks: Vec<_> = (0..3 * MAX_CONNECTS)
            .map(|_| {
                let open = daemon.connect();
                std::thread::spawn(move || {
                    let deadline = Instant::now() + Duration::from_millis(300);
                    failure(connect_with(&PLACES, deadline, open))
                })
            })
            .collect();
        for check in checks {
            let why = check.join().expect("thread");
            assert!(matches!(
                why,
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ));
        }
        assert_eq!(daemon.started(), MAX_CONNECTS);
        every_place_is_left(&PLACES);
        daemon.answer();
        assert!(places_come_back(&PLACES));
        assert_eq!(daemon.started(), MAX_CONNECTS);
    }

    /// Connects that answer in time only wait their turn for a place,
    /// however many run side by side, so ordinary checks made together are
    /// never refused.
    #[test]
    fn connects_that_answer_in_time_are_never_refused() {
        static PLACES: Places = Places::new();
        let side_by_side: Vec<_> = (0..4 * MAX_CONNECTS)
            .map(|_| {
                std::thread::spawn(|| {
                    let deadline = Instant::now() + Duration::from_secs(5);
                    connect_with(&PLACES, deadline, || {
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
        assert!(places_come_back(&PLACES));
    }

    /// A real daemon whose queue is full: it listens but never accepts, so
    /// once its queue fills a connect waits. Those connects are given up on
    /// at the deadline, and past the cap no new one starts. Linux only: on
    /// a full queue Linux makes a connect wait, while macOS and the BSDs
    /// refuse it at once (the cap itself is checked everywhere above).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_daemon_whose_queue_is_full_cannot_pile_up_connects() {
        static PLACES: Places = Places::new();
        let tmp = tempfile::tempdir().expect("dir");
        let path = tmp.path().join("full.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).expect("bind");
        let attempt = |wait: Duration| {
            let to = path.clone();
            connect_with(&PLACES, Instant::now() + wait, move || {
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
        // More are given up on too, until every place is held.
        while PLACES.lock().left < MAX_CONNECTS {
            let again = attempt(Duration::from_millis(200));
            assert_eq!(failure(again), std::io::ErrorKind::TimedOut);
        }
        every_place_is_left(&PLACES);
        // The daemon goes away: the stuck connects end and give their places back.
        drop(queued);
        drop(listener);
        assert!(places_come_back(&PLACES));
    }
}
