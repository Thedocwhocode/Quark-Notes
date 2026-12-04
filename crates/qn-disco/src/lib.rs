//! The encrypted scratch disk: the one place where Quark Notes may put a
//! file it needs on disk for a while (a large export being assembled, a
//! rendered page), so nothing the vault protects lands there in clear.
//! A copy you choose to save outside the vault (a PDF in Downloads) is
//! not scratch: it leaves without encryption, after a warning.
//!
//! How it holds up:
//! - Every file is sealed with XChaCha20-Poly1305 under a key made fresh
//!   each time the disk opens and kept only in memory (wiped on drop). When
//!   the app quits or crashes, the key is gone, and whatever was left on
//!   disk is noise. This is what really erases a file: on SSDs and
//!   copy-on-write file systems an overwrite may land elsewhere, so the
//!   zeros written before deleting are a courtesy, not the guarantee.
//! - A file is cut into pieces of [`PIECE`] bytes; each piece is bound to
//!   the file's random id, its place and the number of pieces, so a piece
//!   cannot be swapped, moved to another file, reordered, dropped or
//!   replayed without the read failing. A file always has at least one
//!   piece, so an empty claim is refused too.
//! - Names are random and say nothing about what is inside.
//! - Each open disk is a session: a folder of its own inside the scratch
//!   folder, with a lock held for as long as the disk lives. Two disks on
//!   the same folder (two windows on one vault) never touch each other's
//!   files; opening wipes only sessions whose lock nobody holds any more
//!   (a crash), and only those of the same vault: each lock names its
//!   vault, so a scratch folder reached through a redirected path never
//!   costs another vault anything.
//! - The folder is found once, by its real path, and from then on every
//!   file is reached through the open folder itself (`openat` and family
//!   on Unix), never by name from the top: a link swapped in anywhere
//!   along the way later changes nothing. The scratch folder and every
//!   session folder must be real folders, never links; files are opened
//!   without following links, and a file with a second name elsewhere (a
//!   planted hard link) is unlinked without the zeros, so nothing outside
//!   the folder is ever overwritten. Where the number of names cannot be
//!   checked (off Unix), files are unlinked without the zeros too; off
//!   Unix the folder is also reached by path, without the descriptor
//!   guarantees above.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use qn_crypto::{CryptoError, Key32, open, random_bytes, seal};
use zeroize::Zeroizing;

/// Bytes of clear text per sealed piece.
pub const PIECE: usize = 1 << 20;

const MAGIC: &[u8; 4] = b"QND1";
const DOMAIN: &[u8] = b"quark-notes/disco/v1";
const ID_LEN: usize = 16;
const TMP: &str = ".tmp";
/// A session folder in use, and one still being set up.
const LIVE: char = 's';
const STAGING: char = 't';
const LOCK: &str = "lock";

#[derive(Debug, thiserror::Error)]
pub enum DiscoError {
    #[error("scratch disk: {0}")]
    Io(#[from] io::Error),
    /// Wrong session, tampered, truncated or swapped. Deliberately one case.
    #[error("scratch file could not be read: it belongs to another session or was changed")]
    Adulterado,
    #[error("the scratch folder is a link; refusing to use it")]
    Link,
    #[error("the scratch folder belongs to another user; refusing to use it")]
    NotOurs,
    #[error("the system random number generator failed")]
    Rng,
}

impl From<CryptoError> for DiscoError {
    fn from(e: CryptoError) -> Self {
        match e {
            CryptoError::Rng => Self::Rng,
            _ => Self::Adulterado,
        }
    }
}

pub type Result<T> = std::result::Result<T, DiscoError>;

/// A file on the scratch disk. Only the disk that wrote it can read it.
#[derive(Debug, PartialEq, Eq)]
pub struct Rascunho {
    id: [u8; ID_LEN],
}

impl Rascunho {
    /// The file's name on disk: random, the same for no two files.
    pub fn nome(&self) -> String {
        hex(&self.id)
    }
}

/// The scratch disk of one session.
pub struct Disco {
    /// The scratch folder, opened.
    root: at::Handle,
    /// This session's folder: its name in `root`, opened, and its path
    /// (only for showing; nothing is reached through it).
    name: String,
    sess: at::Handle,
    path: PathBuf,
    /// Held for the disk's whole life: a session whose lock is free is a
    /// leftover any other opening may wipe.
    _lock: File,
    key: Key32,
}

impl Disco {
    /// Opens the scratch disk in `dir` (created if missing, private to this
    /// user) for the vault `dono` names, and wipes what earlier sessions of
    /// that vault left there, if nobody holds them any more.
    pub fn abrir(dir: &Path, dono: &[u8; ID_LEN]) -> Result<Self> {
        abrir_com(dir, dono, &mut |_, _| {})
    }

    /// This session's folder, where its files are.
    pub fn dir(&self) -> &Path {
        &self.path
    }

    /// Writes `bytes` sealed and returns the handle to read it back.
    pub fn gravar(&self, bytes: &[u8]) -> Result<Rascunho> {
        let id: [u8; ID_LEN] = random_bytes()?;
        let total = u32::try_from(bytes.len().div_ceil(PIECE).max(1))
            .map_err(|_| DiscoError::Io(io::Error::other("file too large")))?;
        let name = hex(&id);
        let tmp = format!("{name}{TMP}");
        let written = (|| -> Result<()> {
            let mut f = at::create(&self.sess, &tmp)?;
            f.write_all(MAGIC)?;
            f.write_all(&total.to_le_bytes())?;
            let mut pieces = bytes.chunks(PIECE);
            for i in 0..total {
                let clear = pieces.next().unwrap_or(&[]);
                let sealed = seal(&self.key, &aad(&id, i, total), clear)?;
                let len = u32::try_from(sealed.len()).expect("a piece fits in u32");
                f.write_all(&len.to_le_bytes())?;
                f.write_all(&sealed)?;
            }
            f.sync_all()?;
            at::rename(&self.sess, &tmp, &name)?;
            Ok(())
        })();
        if written.is_err() {
            let _ = triturar(&self.sess, &tmp);
        }
        written.map(|()| Rascunho { id })
    }

    /// Reads a file back. Fails if it was changed in any way or belongs to
    /// another session.
    pub fn ler(&self, r: &Rascunho) -> Result<Zeroizing<Vec<u8>>> {
        let mut raw = Vec::new();
        at::open_read(&self.sess, &r.nome())?.read_to_end(&mut raw)?;
        let mut rest = raw.as_slice();
        if take(&mut rest, MAGIC.len())? != MAGIC {
            return Err(DiscoError::Adulterado);
        }
        let total = u32_at(&mut rest)?;
        // Every file has at least one sealed piece; a count of zero would
        // let an empty file through unchecked.
        if total == 0 {
            return Err(DiscoError::Adulterado);
        }
        // The clear text is shorter than what is on disk, so this buffer
        // never grows: a move would leave clear text behind in freed
        // memory, out of reach of the wipe.
        let mut out = Zeroizing::new(Vec::with_capacity(raw.len()));
        for i in 0..total {
            let len = u32_at(&mut rest)? as usize;
            let sealed = take(&mut rest, len)?;
            let clear = Zeroizing::new(open(&self.key, &aad(&r.id, i, total), sealed)?);
            debug_assert!(out.len() + clear.len() <= out.capacity());
            out.extend_from_slice(&clear);
        }
        if !rest.is_empty() {
            return Err(DiscoError::Adulterado);
        }
        Ok(out)
    }

    /// Deletes a file: zeros over it first, then removes it.
    pub fn apagar(&self, r: Rascunho) -> Result<()> {
        triturar(&self.sess, &r.nome())?;
        Ok(())
    }

    /// How many files are on the disk now.
    pub fn quantos(&self) -> Result<usize> {
        Ok(at::list(&self.sess)?.iter().filter(|n| ours(n)).count())
    }
}

impl Drop for Disco {
    fn drop(&mut self) {
        // Files first, then the lock's name, then the folder; the lock
        // itself is let go only after, when the fields drop. A file that
        // would not go keeps the lock's name, with this vault in it, so a
        // later sweep finds the session again and retries.
        if let Ok(true) = limpar(&self.sess) {
            let _ = at::unlink(&self.sess, LOCK);
            let _ = at::rmdir(&self.root, &self.name);
        }
    }
}

/// [`Disco::abrir`], with `antes_de_travar` run between creating a new
/// session's lock and taking it (where a test puts a rival sweep).
fn abrir_com(
    dir: &Path,
    dono: &[u8; ID_LEN],
    antes_de_travar: &mut dyn FnMut(&at::Handle, &str),
) -> Result<Disco> {
    let root = abrir_raiz(dir)?;
    varrer(&root, dono);
    let key = Key32::random()?;
    // A sweep from another opening can take a lock in the moment between
    // its creation and ours; that session is dropped and a new one made.
    let mut tries = 0;
    let (name, sess, lock) = loop {
        tries += 1;
        match nova_sessao(&root, dono, antes_de_travar) {
            Ok(Some(made)) => break made,
            Ok(None) if tries < 4 => {} // Another try, at the top of the loop.
            Ok(None) => {
                return Err(DiscoError::Io(io::Error::other(
                    "could not hold a new session folder",
                )));
            }
            Err(e) => return Err(e),
        }
    };
    Ok(Disco {
        path: dir.join(&name),
        root,
        name,
        sess,
        _lock: lock,
        key,
    })
}

/// Makes one session folder: created under its staging name, locked, the
/// lock checked to still be its own, and only then given its live name.
/// `None` when a sweep got to the lock first.
fn nova_sessao(
    root: &at::Handle,
    dono: &[u8; ID_LEN],
    antes_de_travar: &mut dyn FnMut(&at::Handle, &str),
) -> Result<Option<(String, at::Handle, File)>> {
    let id: [u8; ID_LEN] = random_bytes()?;
    let staging = format!("{STAGING}{}", hex(&id));
    let name = format!("{LIVE}{}", hex(&id));
    at::mkdir(root, &staging)?;
    // The lock is taken before the folder gets its live name, so no sweep
    // ever finds a live session without it.
    let made = (|| -> Result<Option<(at::Handle, File)>> {
        let sess = at::open_dir(root, &staging)?;
        let mut lock = at::create(&sess, LOCK)?;
        lock.write_all(dono)?;
        antes_de_travar(root, &staging);
        match lock.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Ok(None),
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
        // A sweep that took the lock first and let it go has already
        // removed its name: holding it would guard nothing.
        if !at::still_named(&sess, LOCK, &lock)? {
            return Ok(None);
        }
        // The handle that comes back reaches the session under its live
        // name: the same open folder on Unix, the new path elsewhere.
        let sess = at::publish(root, sess, &staging, &name)?;
        Ok(Some((sess, lock)))
    })();
    match made {
        Ok(Some((sess, lock))) => Ok(Some((name, sess, lock))),
        other => {
            if let Ok(sess) = at::open_dir(root, &staging) {
                let _ = at::unlink(&sess, LOCK);
            }
            let _ = at::rmdir(root, &staging);
            other.map(|_| None)
        }
    }
}

/// Opens the scratch folder: its parent by real path, then the folder
/// itself inside it, never through a link, private and ours.
fn abrir_raiz(dir: &Path) -> Result<at::Handle> {
    let name = match dir.file_name().and_then(|n| n.to_str()) {
        Some(n) => n,
        None => {
            return Err(DiscoError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the scratch folder needs a name",
            )));
        }
    };
    let parent = match dir.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)?;
    // Links along the way are resolved here, once; from now on nothing is
    // reached by path again.
    let parent = at::open_dir_path(&fs::canonicalize(parent)?)?;
    match at::mkdir(&parent, name) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    let root = at::open_dir(&parent, name).map_err(|e| {
        if at::is_link(&parent, name) {
            DiscoError::Link
        } else {
            DiscoError::Io(e)
        }
    })?;
    at::make_private(&root)?;
    Ok(root)
}

/// Wipes the sessions of vault `dono` that nobody holds any more. Best
/// effort: what cannot be wiped now is noise under a key that is gone, and
/// the next opening tries again. A session whose lock names another vault
/// is left alone; one with no lock at all (closed half way: its files were
/// wiped before the lock went) only loses its folder, if it is empty.
fn varrer(root: &at::Handle, dono: &[u8; ID_LEN]) {
    let Ok(names) = at::list(root) else { return };
    for name in names {
        let Some(kind) = session_kind(&name) else {
            continue;
        };
        // A link or anything that is not a folder is never entered.
        let Ok(sess) = at::open_dir(root, &name) else {
            continue;
        };
        let mut lock = match at::open_read(&sess, LOCK) {
            Ok(l) => l,
            // A folder still being set up gets its lock in a moment; one
            // already live without it was being closed, and its files are
            // gone: an empty folder is all there is to remove.
            Err(_) => {
                if kind == LIVE {
                    let _ = at::rmdir(root, &name);
                }
                continue;
            }
        };
        let mut owner = Vec::with_capacity(ID_LEN + 1);
        if (&mut lock)
            .take(ID_LEN as u64 + 1)
            .read_to_end(&mut owner)
            .is_err()
            || owner.as_slice() != dono.as_slice()
            || lock.try_lock().is_err()
        {
            continue;
        }
        // Only a session left empty loses its marker; one with a file that
        // would not go keeps it, so the next sweep tries that file again.
        if let Ok(true) = limpar(&sess) {
            let _ = at::unlink(&sess, LOCK);
            drop(lock);
            let _ = at::rmdir(root, &name);
        }
    }
}

/// `s` or `t` followed by a session id, or nothing.
fn session_kind(name: &str) -> Option<char> {
    let mut chars = name.chars();
    let kind = chars.next()?;
    let id = chars.as_str();
    ((kind == LIVE || kind == STAGING)
        && id.len() == ID_LEN * 2
        && id.bytes().all(|c| c.is_ascii_hexdigit()))
    .then_some(kind)
}

/// Binds a sealed block to this disk's domain, its file id, its position
/// and the file's block count, so blocks cannot be swapped or dropped.
fn aad(id: &[u8; ID_LEN], index: u32, total: u32) -> Vec<u8> {
    let mut a = Vec::with_capacity(DOMAIN.len() + ID_LEN + 8);
    a.extend_from_slice(DOMAIN);
    a.extend_from_slice(id);
    a.extend_from_slice(&index.to_le_bytes());
    a.extend_from_slice(&total.to_le_bytes());
    a
}

/// Takes the next `n` bytes off the front of `rest`; too few bytes means
/// the file was cut or changed.
fn take<'a>(rest: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    if rest.len() < n {
        return Err(DiscoError::Adulterado);
    }
    let (head, tail) = rest.split_at(n);
    *rest = tail;
    Ok(head)
}

/// Reads the next little-endian `u32` off the front of `rest`.
fn u32_at(rest: &mut &[u8]) -> Result<u32> {
    let b = take(rest, 4)?;
    Ok(u32::from_le_bytes(b.try_into().expect("4 bytes")))
}

/// Lower-case hex of the bytes, used for this disk's file names.
fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(char::from(HEX[usize::from(b >> 4)]));
        s.push(char::from(HEX[usize::from(b & 15)]));
    }
    s
}

/// A name this disk could have written: 32 hex digits, maybe with `.tmp`.
fn ours(name: &str) -> bool {
    let stem = name.strip_suffix(TMP).unwrap_or(name);
    stem.len() == ID_LEN * 2 && stem.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Wipes every file of ours in a session folder. A link is removed, never
/// followed.
///
/// One file that cannot be wiped does not stop the rest: it is removed
/// without the zeros, and if even that fails it is left where it is.
/// Whatever stays behind was sealed under the key of a session that is
/// gone, so it is noise. `Ok(false)` says something of ours was left, so
/// the caller keeps the session's marker and the next opening tries again.
fn limpar(sess: &at::Handle) -> io::Result<bool> {
    limpar_com(sess, triturar)
}

/// The body of [`limpar`], with the wipe passed in so tests can make it fail.
fn limpar_com(
    sess: &at::Handle,
    triturar: impl Fn(&at::Handle, &str) -> io::Result<()>,
) -> io::Result<bool> {
    let mut all_gone = true;
    for name in at::list(sess)? {
        if !ours(&name) {
            continue;
        }
        if triturar(sess, &name).is_err() {
            match at::unlink(sess, &name) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => all_gone = false,
            }
        }
    }
    Ok(all_gone)
}

/// Zeros over a file of ours, then removes it. Never follows a link, and a
/// file that also has a name elsewhere only loses this one: writing over
/// it would write over the other.
fn triturar(dir: &at::Handle, name: &str) -> io::Result<()> {
    let f = match at::open_write(dir, name) {
        Ok(f) => Some(f),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        // A link, a pipe or a folder planted under our name: its own name
        // goes (a folder stays, and the caller moves on).
        Err(_) => None,
    };
    if let Some(mut f) = f
        && at::only_name(&f)?
    {
        let zeros = [0u8; 64 * 1024];
        let mut left = f.metadata()?.len();
        while left > 0 {
            let n = usize::try_from(left.min(zeros.len() as u64)).expect("bounded");
            f.write_all(&zeros[..n])?;
            left -= n as u64;
        }
        f.sync_all()?;
    }
    at::unlink(dir, name)
}

/// File operations relative to an open folder.
#[cfg(unix)]
mod at {
    use std::fs::File;
    use std::io;
    use std::os::fd::OwnedFd;
    use std::path::Path;

    use rustix::fs::{self as rfs, AtFlags, FileType, Mode, OFlags};

    pub type Handle = OwnedFd;

    const DIR: OFlags = OFlags::DIRECTORY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC)
        .union(OFlags::RDONLY);
    /// Opening a planted pipe must not hang: non-blocking, and a pipe is
    /// never read or written as a file anyway.
    const FILE: OFlags = OFlags::NOFOLLOW
        .union(OFlags::CLOEXEC)
        .union(OFlags::NONBLOCK);

    /// Opens a folder by path, refusing a link at the last step.
    pub fn open_dir_path(path: &Path) -> io::Result<Handle> {
        Ok(rfs::open(path, DIR, Mode::empty())?)
    }

    /// Opens a folder inside `dir`, refusing a link.
    pub fn open_dir(dir: &Handle, name: &str) -> io::Result<Handle> {
        Ok(rfs::openat(dir, name, DIR, Mode::empty())?)
    }

    /// Whether `name` inside `dir` is a symbolic link (not followed).
    pub fn is_link(dir: &Handle, name: &str) -> bool {
        rfs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)
            .is_ok_and(|st| FileType::from_raw_mode(st.st_mode) == FileType::Symlink)
    }

    /// A new folder inside `dir` that only this user can open.
    pub fn mkdir(dir: &Handle, name: &str) -> io::Result<()> {
        Ok(rfs::mkdirat(dir, name, Mode::from_raw_mode(0o700))?)
    }

    /// A new file, only ours to read; fails if the name is taken.
    pub fn create(dir: &Handle, name: &str) -> io::Result<File> {
        let fd = rfs::openat(
            dir,
            name,
            FILE | OFlags::RDWR | OFlags::CREATE | OFlags::EXCL,
            Mode::from_raw_mode(0o600),
        )?;
        Ok(File::from(fd))
    }

    /// An existing regular file, for reading.
    pub fn open_read(dir: &Handle, name: &str) -> io::Result<File> {
        regular(rfs::openat(
            dir,
            name,
            FILE | OFlags::RDONLY,
            Mode::empty(),
        )?)
    }

    /// An existing regular file, for writing over.
    pub fn open_write(dir: &Handle, name: &str) -> io::Result<File> {
        regular(rfs::openat(
            dir,
            name,
            FILE | OFlags::WRONLY,
            Mode::empty(),
        )?)
    }

    /// Keeps the opened file only if it is a regular file.
    fn regular(fd: OwnedFd) -> io::Result<File> {
        let st = rfs::fstat(&fd)?;
        if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
            return Err(io::Error::other("not a regular file"));
        }
        Ok(File::from(fd))
    }

    /// Whether this is the file's only name.
    pub fn only_name(f: &File) -> io::Result<bool> {
        Ok(rfs::fstat(f)?.st_nlink == 1)
    }

    /// Whether `name` in `dir` is still this very file.
    pub fn still_named(dir: &Handle, name: &str, f: &File) -> io::Result<bool> {
        let held = rfs::fstat(f)?;
        match rfs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => Ok(held.st_nlink > 0 && st.st_dev == held.st_dev && st.st_ino == held.st_ino),
            Err(rustix::io::Errno::NOENT) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    /// Renames `from` to `to` inside the same folder.
    pub fn rename(dir: &Handle, from: &str, to: &str) -> io::Result<()> {
        Ok(rfs::renameat(dir, from, dir, to)?)
    }

    /// Renames the session `from` to `to` inside `dir`; the open folder
    /// still reaches it, so it is handed back as it was.
    pub fn publish(dir: &Handle, sess: Handle, from: &str, to: &str) -> io::Result<Handle> {
        rfs::renameat(dir, from, dir, to)?;
        Ok(sess)
    }

    /// Removes a file's name from `dir`.
    pub fn unlink(dir: &Handle, name: &str) -> io::Result<()> {
        Ok(rfs::unlinkat(dir, name, AtFlags::empty())?)
    }

    /// Removes an empty folder from `dir`.
    pub fn rmdir(dir: &Handle, name: &str) -> io::Result<()> {
        Ok(rfs::unlinkat(dir, name, AtFlags::REMOVEDIR)?)
    }

    /// The names in a folder. A name that is not UTF-8 is never one of
    /// ours and is left out; any error reading the folder is returned.
    pub fn list(dir: &Handle) -> io::Result<Vec<String>> {
        let mut out = Vec::new();
        for entry in rfs::Dir::read_from(dir)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if name != "." && name != ".." {
                out.push(name.to_owned());
            }
        }
        Ok(out)
    }

    /// Private to this user, and refused if another user owns it.
    pub fn make_private(dir: &Handle) -> super::Result<()> {
        let st = rfs::fstat(dir).map_err(io::Error::from)?;
        if st.st_uid != rustix::process::geteuid().as_raw() {
            return Err(super::DiscoError::NotOurs);
        }
        rfs::fchmod(dir, Mode::from_raw_mode(0o700)).map_err(io::Error::from)?;
        Ok(())
    }
}

/// The same by path, where there is no `openat`. Windows makes links only
/// with special rights; the checks for links still apply.
#[cfg(not(unix))]
mod at {
    use std::fs::{self, File, OpenOptions};
    use std::io;
    use std::path::{Path, PathBuf};

    pub type Handle = PathBuf;

    /// Checks the path is a folder and not a link, and keeps the path.
    pub fn open_dir_path(path: &Path) -> io::Result<Handle> {
        dir_at(path.to_owned())
    }

    /// Checks `name` inside `dir` is a folder and not a link.
    pub fn open_dir(dir: &Handle, name: &str) -> io::Result<Handle> {
        dir_at(dir.join(name))
    }

    /// Accepts the path only if it is a folder and not a link.
    fn dir_at(p: PathBuf) -> io::Result<Handle> {
        let m = fs::symlink_metadata(&p)?;
        if m.file_type().is_symlink() || !m.is_dir() {
            return Err(io::Error::other("not a folder"));
        }
        Ok(p)
    }

    /// Whether `name` inside `dir` is a symbolic link (not followed).
    pub fn is_link(dir: &Handle, name: &str) -> bool {
        fs::symlink_metadata(dir.join(name)).is_ok_and(|m| m.file_type().is_symlink())
    }

    /// A new folder inside `dir`.
    pub fn mkdir(dir: &Handle, name: &str) -> io::Result<()> {
        fs::create_dir(dir.join(name))
    }

    /// A new file; fails if the name is taken.
    pub fn create(dir: &Handle, name: &str) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(dir.join(name))
    }

    /// Opens an existing regular file for reading. The name is checked
    /// with `regular` first, so a link found then is refused, but the check
    /// and the open are two steps: a name swapped for a link in between is
    /// followed.
    pub fn open_read(dir: &Handle, name: &str) -> io::Result<File> {
        regular(dir.join(name))?;
        File::open(dir.join(name))
    }

    /// Opens an existing regular file for writing. As in `open_read`, the
    /// link check comes before the open and is not atomic.
    pub fn open_write(dir: &Handle, name: &str) -> io::Result<File> {
        regular(dir.join(name))?;
        OpenOptions::new().write(true).open(dir.join(name))
    }

    /// Refuses anything at the path but a regular file (a link included).
    fn regular(p: PathBuf) -> io::Result<()> {
        if !fs::symlink_metadata(p)?.file_type().is_file() {
            return Err(io::Error::other("not a regular file"));
        }
        Ok(())
    }

    /// Off Unix the number of names is not checked, so no file counts as
    /// having only one: it is unlinked without the zeros.
    pub fn only_name(_f: &File) -> io::Result<bool> {
        Ok(false)
    }

    /// Whether `name` in `dir` still exists (off Unix the file itself
    /// cannot be compared).
    pub fn still_named(dir: &Handle, name: &str, _f: &File) -> io::Result<bool> {
        match fs::symlink_metadata(dir.join(name)) {
            Ok(m) => Ok(m.file_type().is_file()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Renames `from` to `to` inside the same folder.
    pub fn rename(dir: &Handle, from: &str, to: &str) -> io::Result<()> {
        fs::rename(dir.join(from), dir.join(to))
    }

    /// Renames the session `from` to `to` inside `dir`, and hands back
    /// its new path: by path, the old one no longer leads anywhere.
    pub fn publish(dir: &Handle, _sess: Handle, from: &str, to: &str) -> io::Result<Handle> {
        fs::rename(dir.join(from), dir.join(to))?;
        Ok(dir.join(to))
    }

    /// Removes a file from `dir`.
    pub fn unlink(dir: &Handle, name: &str) -> io::Result<()> {
        fs::remove_file(dir.join(name))
    }

    /// Removes an empty folder from `dir`.
    pub fn rmdir(dir: &Handle, name: &str) -> io::Result<()> {
        fs::remove_dir(dir.join(name))
    }

    /// The names in a folder; a name that is not UTF-8 is left out.
    pub fn list(dir: &Handle) -> io::Result<Vec<String>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(dir)? {
            if let Ok(name) = entry?.file_name().into_string() {
                out.push(name);
            }
        }
        Ok(out)
    }

    /// Off Unix, folder permissions are left as the system sets them.
    pub fn make_private(_dir: &Handle) -> super::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kody on PR 53: a leftover file that cannot be wiped must not keep
    /// the disk from opening, nor the other leftovers from going.
    #[test]
    fn a_leftover_that_cannot_be_wiped_is_removed_and_the_rest_still_go() {
        let dir = tempfile::tempdir().unwrap();
        let stuck = "0".repeat(32);
        let other = format!("{}.tmp", "f".repeat(32));
        fs::write(dir.path().join(&stuck), b"old session").unwrap();
        fs::write(dir.path().join(&other), b"old session").unwrap();
        let h = at::open_dir_path(dir.path()).unwrap();
        let left = limpar_com(&h, |d, n| {
            if n == stuck {
                Err(io::Error::other("cannot write here"))
            } else {
                triturar(d, n)
            }
        });
        assert!(matches!(left, Ok(true)), "nothing of ours was left");
        assert!(
            !dir.path().join(&stuck).exists(),
            "removed without the zeros"
        );
        assert!(!dir.path().join(&other).exists());
    }

    #[test]
    fn a_leftover_that_cannot_even_be_removed_does_not_stop_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        // A folder with one of our names: neither wiped nor removed as a
        // file, and the sweep goes on past it.
        let folder = dir.path().join("a".repeat(32));
        fs::create_dir(&folder).unwrap();
        let other = "b".repeat(32);
        fs::write(dir.path().join(&other), b"old session").unwrap();
        let h = at::open_dir_path(dir.path()).unwrap();
        let left = limpar_com(&h, |d, n| {
            if n == other {
                triturar(d, n)
            } else {
                Err(io::Error::other("cannot write here"))
            }
        });
        assert!(matches!(left, Ok(false)), "the folder was left");
        assert!(folder.exists());
        assert!(!dir.path().join(&other).exists());
    }

    /// CodeRabbit on PR 53: a session whose cleanup left a file keeps its
    /// marker, so the next sweep, once the file can go, finishes the job.
    #[test]
    fn a_session_with_a_file_that_would_not_go_is_swept_again_later() {
        let d = tempfile::tempdir().unwrap();
        let dono = [4u8; ID_LEN];
        let root_path = d.path().join("rascunho");
        fs::create_dir(&root_path).unwrap();
        let sess = root_path.join(format!("{LIVE}{}", "c".repeat(32)));
        fs::create_dir(&sess).unwrap();
        fs::write(sess.join(LOCK), dono).unwrap();
        // Named like one of ours, but a folder: it will not go as a file.
        let stuck = sess.join("d".repeat(32));
        fs::create_dir(&stuck).unwrap();
        fs::write(sess.join("e".repeat(32)), b"old session").unwrap();
        let root = at::open_dir_path(&root_path).unwrap();
        varrer(&root, &dono);
        assert!(sess.join(LOCK).exists(), "the marker went with a file left");
        assert!(!sess.join("e".repeat(32)).exists());
        // Whatever kept it there clears up; the next sweep retries.
        fs::remove_dir(&stuck).unwrap();
        varrer(&root, &dono);
        assert!(!sess.exists(), "the session was not swept again");
    }

    /// The same when the session's own handle closes it.
    #[test]
    fn closing_with_a_file_that_would_not_go_keeps_the_marker() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("rascunho");
        let dono = [5u8; ID_LEN];
        let disco = Disco::abrir(&dir, &dono).unwrap();
        let sess = disco.dir().to_owned();
        let stuck = sess.join("d".repeat(32));
        fs::create_dir(&stuck).unwrap();
        drop(disco);
        assert!(sess.join(LOCK).exists(), "the marker went with a file left");
        fs::remove_dir(&stuck).unwrap();
        drop(Disco::abrir(&dir, &dono).unwrap());
        assert!(!sess.exists(), "the next opening did not finish the job");
    }

    /// CodeRabbit on PR 53: a sweep from another opening can take a new
    /// session's lock in the moment before its maker does, remove its name
    /// and let go. The maker must not then go live holding a lock with no
    /// name, which the next sweep would read as a session being closed.
    #[test]
    fn a_sweep_between_making_the_lock_and_taking_it_does_not_leave_a_session_unguarded() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("rascunho");
        let dono = [3u8; ID_LEN];
        let mut raced = 0;
        let a = abrir_com(&dir, &dono, &mut |root, staging| {
            raced += 1;
            if raced > 1 {
                return;
            }
            // The rival: takes the lock, removes its name, lets go, and has
            // not removed the folder yet.
            let sess = at::open_dir(root, staging).unwrap();
            let l = at::open_read(&sess, LOCK).unwrap();
            l.try_lock().unwrap();
            at::unlink(&sess, LOCK).unwrap();
            drop(l);
        })
        .unwrap();
        assert_eq!(raced, 2, "the session was made again");
        assert!(a.dir().join(LOCK).exists(), "the live session has no lock");
        let staging: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.starts_with(STAGING))
            .collect();
        assert!(staging.is_empty(), "{staging:?}");
        let r = a.gravar(b"vivo").unwrap();
        let b = Disco::abrir(&dir, &dono).unwrap();
        assert_eq!(a.ler(&r).unwrap().as_slice(), b"vivo");
        drop(b);
        assert_eq!(a.ler(&r).unwrap().as_slice(), b"vivo");
    }

    #[test]
    fn only_session_names_are_swept() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(session_kind(&format!("s{id}")), Some('s'));
        assert_eq!(session_kind(&format!("t{id}")), Some('t'));
        for not in [
            id.to_owned(),
            format!("x{id}"),
            format!("s{id}0"),
            format!("s{}", &id[1..]),
            format!("s{}g", &id[1..]),
            "lock".into(),
            String::new(),
        ] {
            assert_eq!(session_kind(&not), None, "{not}");
        }
    }
}
