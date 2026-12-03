//! The encrypted scratch disk: the one place where Quark Notes may put a
//! file it needs on disk for a while (a large export being assembled, a
//! rendered page, a copy handed to another process), so nothing the vault
//! protects ever lands on disk in clear.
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
//!   replayed without the read failing.
//! - Names are random and say nothing about what is inside.
//! - Opening the disk wipes what an earlier session left behind (a crash),
//!   touching only files with its own naming and never following a
//!   symbolic link, so a planted link cannot make it delete anything else.
//!   A scratch folder that is itself a link is refused.

use std::fs::{self, File, OpenOptions};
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

#[derive(Debug, thiserror::Error)]
pub enum DiscoError {
    #[error("scratch disk: {0}")]
    Io(#[from] io::Error),
    /// Wrong session, tampered, truncated or swapped. Deliberately one case.
    #[error("scratch file could not be read: it belongs to another session or was changed")]
    Adulterado,
    #[error("the scratch folder is a link; refusing to use it")]
    Link,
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
    dir: PathBuf,
    key: Key32,
}

impl Disco {
    /// Opens the scratch disk in `dir` (created if missing, private to this
    /// user) and wipes what an earlier session left there.
    pub fn abrir(dir: &Path) -> Result<Self> {
        if fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(DiscoError::Link);
        }
        fs::create_dir_all(dir)?;
        if fs::symlink_metadata(dir)?.file_type().is_symlink() {
            return Err(DiscoError::Link);
        }
        private_dir(dir)?;
        limpar(dir)?;
        Ok(Self {
            dir: dir.to_owned(),
            key: Key32::random()?,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Writes `bytes` sealed and returns the handle to read it back.
    pub fn gravar(&self, bytes: &[u8]) -> Result<Rascunho> {
        let id: [u8; ID_LEN] = random_bytes()?;
        let total = u32::try_from(bytes.len().div_ceil(PIECE).max(1))
            .map_err(|_| DiscoError::Io(io::Error::other("file too large")))?;
        let name = hex(&id);
        let tmp = self.dir.join(format!("{name}{TMP}"));
        let written = (|| -> Result<()> {
            let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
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
            fs::rename(&tmp, self.dir.join(&name))?;
            Ok(())
        })();
        if written.is_err() {
            let _ = triturar(&tmp);
        }
        written.map(|()| Rascunho { id })
    }

    /// Reads a file back. Fails if it was changed in any way or belongs to
    /// another session.
    pub fn ler(&self, r: &Rascunho) -> Result<Zeroizing<Vec<u8>>> {
        let mut raw = Vec::new();
        File::open(self.dir.join(r.nome()))?.read_to_end(&mut raw)?;
        let mut rest = raw.as_slice();
        if take(&mut rest, MAGIC.len())? != MAGIC {
            return Err(DiscoError::Adulterado);
        }
        let total = u32_at(&mut rest)?;
        let mut out = Zeroizing::new(Vec::new());
        for i in 0..total {
            let len = u32_at(&mut rest)? as usize;
            let sealed = take(&mut rest, len)?;
            let clear = Zeroizing::new(open(&self.key, &aad(&r.id, i, total), sealed)?);
            out.extend_from_slice(&clear);
        }
        if !rest.is_empty() {
            return Err(DiscoError::Adulterado);
        }
        Ok(out)
    }

    /// Deletes a file: zeros over it first, then removes it.
    pub fn apagar(&self, r: Rascunho) -> Result<()> {
        triturar(&self.dir.join(r.nome()))?;
        Ok(())
    }

    /// How many files are on the disk now.
    pub fn quantos(&self) -> Result<usize> {
        Ok(fs::read_dir(&self.dir)?
            .filter_map(|e| e.ok())
            .filter(|e| ours(&e.file_name().to_string_lossy()))
            .count())
    }
}

impl Drop for Disco {
    fn drop(&mut self) {
        let _ = limpar(&self.dir);
    }
}

fn aad(id: &[u8; ID_LEN], index: u32, total: u32) -> Vec<u8> {
    let mut a = Vec::with_capacity(DOMAIN.len() + ID_LEN + 8);
    a.extend_from_slice(DOMAIN);
    a.extend_from_slice(id);
    a.extend_from_slice(&index.to_le_bytes());
    a.extend_from_slice(&total.to_le_bytes());
    a
}

fn take<'a>(rest: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    if rest.len() < n {
        return Err(DiscoError::Adulterado);
    }
    let (head, tail) = rest.split_at(n);
    *rest = tail;
    Ok(head)
}

fn u32_at(rest: &mut &[u8]) -> Result<u32> {
    let b = take(rest, 4)?;
    Ok(u32::from_le_bytes(b.try_into().expect("4 bytes")))
}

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

/// Wipes every file of ours in `dir`. A link is removed, never followed.
///
/// One file that cannot be wiped does not stop the rest, nor the vault from
/// opening: it is removed without the zeros, and if even that fails it is
/// left where it is. Whatever stays behind was sealed under the key of a
/// session that is gone, so it is noise; the next opening tries again.
fn limpar(dir: &Path) -> io::Result<()> {
    limpar_com(dir, triturar)
}

fn limpar_com(dir: &Path, triturar: impl Fn(&Path) -> io::Result<()>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        if !ours(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let kind = meta.file_type();
        // A link goes without being followed; a file is wiped, or removed
        // without the zeros when wiping fails.
        let wiped = kind.is_file() && triturar(&path).is_ok();
        if kind.is_symlink() || (kind.is_file() && !wiped) {
            let _ = fs::remove_file(&path);
        }
    }
    Ok(())
}

/// Zeros over a regular file, then removes it. Never follows a link.
fn triturar(path: &Path) -> io::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if meta.file_type().is_file() {
        let mut f = open_no_follow(path)?;
        let zeros = [0u8; 64 * 1024];
        let mut left = meta.len();
        while left > 0 {
            let n = usize::try_from(left.min(zeros.len() as u64)).expect("bounded");
            f.write_all(&zeros[..n])?;
            left -= n as u64;
        }
        f.sync_all()?;
    }
    fs::remove_file(path)
}

#[cfg(unix)]
fn open_no_follow(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    // O_NOFOLLOW: a link swapped in after the check is refused, not followed.
    OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
}

#[cfg(not(unix))]
fn open_no_follow(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).open(path)
}

#[cfg(unix)]
fn private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn private_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kody on PR 53: a leftover file that cannot be wiped must not keep
    /// the vault from opening, nor the other leftovers from going.
    #[test]
    fn a_leftover_that_cannot_be_wiped_is_removed_and_the_rest_still_go() {
        let dir = tempfile::tempdir().unwrap();
        let stuck = dir.path().join("0".repeat(32));
        let other = dir.path().join(format!("{}.tmp", "f".repeat(32)));
        fs::write(&stuck, b"old session").unwrap();
        fs::write(&other, b"old session").unwrap();
        limpar_com(dir.path(), |p| {
            if p == stuck {
                Err(io::Error::other("cannot write here"))
            } else {
                triturar(p)
            }
        })
        .unwrap();
        assert!(!stuck.exists(), "removed without the zeros");
        assert!(!other.exists());
    }

    #[test]
    fn a_leftover_that_cannot_even_be_removed_does_not_stop_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        // A folder with one of our names: neither wiped nor removed as a
        // file, and the sweep goes on past it.
        let folder = dir.path().join("a".repeat(32));
        fs::create_dir(&folder).unwrap();
        let other = dir.path().join("b".repeat(32));
        fs::write(&other, b"old session").unwrap();
        limpar_com(dir.path(), |p| {
            if p == other {
                triturar(p)
            } else {
                Err(io::Error::other("cannot write here"))
            }
        })
        .unwrap();
        assert!(folder.exists());
        assert!(!other.exists());
        assert!(Disco::abrir(dir.path()).is_ok());
    }
}
