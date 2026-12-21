//! Erasing a vault from this device for good (phase 20, deliverable 8d2b).
//!
//! The vault's notes, attachments, access diary, meetings and settings all
//! live inside its encrypted database (`notes.db`), whose key is sealed in
//! the header (`vault.json`) under the password. Erasing removes both, the
//! scratch disk (`rascunho`) and what a change of keys may have left beside
//! them, and the folder itself once nothing else is in it. A file the vault
//! does not know is never touched: the folder may be one the person chose
//! (`QUARK_NOTES_DIR`), with other things in it.
//!
//! The header is overwritten with zeros before it goes: without it the
//! database is unreadable even to someone who has the password, whatever
//! copies of its blocks the disk still keeps. A solid-state disk may still
//! keep an old copy of the header itself, so this is the best a program
//! can do, not a promise about the hardware.
//!
//! > Analogy: shredding the safe's combination card before throwing the
//! > safe away: the safe may sit in a scrapyard for years, but nobody opens
//! > it again.

use std::io::Write as _;
use std::path::Path;

use serde::Serialize;

use crate::Workspace;
use crate::rotation::{DB_NEXT, HEADER_NEXT};
use crate::workspace::{DB_FILE, HEADER_FILE, SCRATCH_DIR};

/// The files a vault keeps its key in: wiped before they are removed,
/// with the temporary copy each is written through (`<name>.tmp`, left
/// behind when the app stops mid-write) wiped too.
const KEY_FILES: [&str; 2] = [HEADER_FILE, HEADER_NEXT];

/// The database files (with SQLite's journal beside each), removed.
const DB_FILES: [&str; 8] = [
    DB_FILE,
    "notes.db-wal",
    "notes.db-shm",
    "notes.db-journal",
    DB_NEXT,
    "notes.db.next-wal",
    "notes.db.next-shm",
    "notes.db.next-journal",
];

/// What [`Workspace::erase_vault`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ErasedVault {
    /// The vault's files and folders that were removed, by name.
    pub removed: Vec<String>,
    /// The vault's own files that could not be removed, each with why:
    /// while one is here the vault is not fully erased (its header may
    /// still open it with the password).
    pub kept: Vec<String>,
    /// Files in the folder that the vault does not know, left as they
    /// are; also a folder that could not be read whole, with why.
    pub left: Vec<String>,
    /// Whether the folder itself was removed (nothing else was in it).
    pub folder_removed: bool,
}

impl Workspace {
    /// Erases the vault in `dir` for good: its key files (overwritten with
    /// zeros first), its database, its scratch disk, the files `also`
    /// names (the app's own files kept beside the vault), and then the
    /// folder, if nothing else is in it. The vault must be closed. A file
    /// that cannot be removed is reported in [`ErasedVault::left`]; the
    /// rest still goes.
    pub fn erase_vault(dir: &Path, also: &[&str]) -> ErasedVault {
        let mut out = ErasedVault::default();
        // Every name tried, so the listing below never counts one of the
        // vault's own files as unknown.
        let mut tried: Vec<String> = Vec::new();
        for name in KEY_FILES {
            for file in [name.to_owned(), format!("{name}.tmp")] {
                gone(&mut out, &file, wipe_and_remove(&dir.join(&file)));
                tried.push(file);
            }
        }
        for name in DB_FILES.iter().chain(also) {
            gone(&mut out, name, remove_file(&dir.join(name)));
            tried.push((*name).to_owned());
        }
        tried.push(SCRATCH_DIR.to_owned());
        // `remove_dir_all` removes a link inside without following it.
        let scratch = dir.join(SCRATCH_DIR);
        let removed = match scratch.symlink_metadata() {
            Ok(m) if m.is_dir() => std::fs::remove_dir_all(&scratch).map(|()| true),
            Ok(_) => std::fs::remove_file(&scratch).map(|()| true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            // Not even looked at: said, never taken for gone.
            Err(e) => Err(e),
        };
        gone(&mut out, SCRATCH_DIR, removed);
        match std::fs::read_dir(dir) {
            Ok(entries) => {
                for e in entries {
                    match e {
                        Ok(e) => {
                            let name = e.file_name().to_string_lossy().into_owned();
                            if !tried.contains(&name) {
                                out.left.push(name);
                            }
                        }
                        // A listing cut short is said, never read as empty.
                        Err(e) => out.left.push(format!("{} ({e})", dir.display())),
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return out,
            Err(e) => out.left.push(format!("{} ({e})", dir.display())),
        }
        out.left.sort();
        if out.left.is_empty() && out.kept.is_empty() {
            out.folder_removed = std::fs::remove_dir(dir).is_ok();
        }
        out
    }
}

/// Records what happened to `name`: removed (`Ok(true)`), not there
/// (`Ok(false)`), or kept by an error, said in [`ErasedVault::kept`].
fn gone(out: &mut ErasedVault, name: &str, result: std::io::Result<bool>) {
    match result {
        Ok(true) => out.removed.push(name.to_owned()),
        Ok(false) => {}
        Err(e) => out.kept.push(format!("{name} ({e})")),
    }
}

/// Removes the file at `path`; `Ok(false)` when there was none. A link is
/// removed, never followed.
fn remove_file(path: &Path) -> std::io::Result<bool> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Overwrites the regular file at `path` with zeros, makes sure the disk
/// has them, then removes it. A link is removed without writing through
/// it, and so is a file that also has a name elsewhere (a hard link, such
/// as a backup): writing over it would write over the other.
fn wipe_and_remove(path: &Path) -> std::io::Result<bool> {
    let meta = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if meta.is_file() {
        let mut f = std::fs::OpenOptions::new().write(true).open(path)?;
        if only_name(&meta, &f.metadata()?) {
            let zeros = vec![0u8; usize::try_from(meta.len()).unwrap_or(0)];
            f.write_all(&zeros)?;
            f.sync_all()?;
        }
    }
    remove_file(path)
}

/// Whether the file opened (`opened`) is the one looked at (`seen`, read
/// without following links) and has no other name: a link swapped in
/// between the two, or a second hard link, says no.
#[cfg(unix)]
fn only_name(seen: &std::fs::Metadata, opened: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    opened.is_file()
        && opened.dev() == seen.dev()
        && opened.ino() == seen.ino()
        && opened.nlink() == 1
}

/// [`only_name`] where stable Rust gives no file identity or link count
/// (Windows): a second hard link cannot be ruled out, so the header is
/// never written over there, only removed. Its key is still sealed by the
/// password, as it was all along.
#[cfg(not(unix))]
fn only_name(_seen: &std::fs::Metadata, _opened: &std::fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KdfParams;

    const PASSWORD: &str = "correct horse battery staple 1";

    /// A vault with a note, closed, in its own folder inside a temporary one.
    fn closed_vault(root: &tempfile::TempDir) -> std::path::PathBuf {
        let dir = root.path().join("vault");
        let (mut ws, _) = Workspace::create(&dir, PASSWORD, KdfParams::insecure_fast()).unwrap();
        ws.create_note(None, qn_store::NoteKind::Doc).unwrap();
        drop(ws);
        dir
    }

    #[test]
    fn erasing_removes_the_vault_and_its_folder() {
        let root = tempfile::tempdir().unwrap();
        let dir = closed_vault(&root);
        std::fs::write(dir.join("idioma.json"), b"{}").unwrap();
        std::fs::write(dir.join(HEADER_NEXT), b"next").unwrap();
        // Headers a stopped write left behind, under the writers' own names.
        let tmp = format!("{HEADER_FILE}.tmp");
        let next_tmp = format!("{HEADER_NEXT}.tmp");
        std::fs::write(dir.join(&tmp), b"key").unwrap();
        std::fs::write(dir.join(&next_tmp), b"key").unwrap();
        assert!(Workspace::exists(&dir));
        let out = Workspace::erase_vault(&dir, &["idioma.json"]);
        assert!(out.left.is_empty(), "{out:?}");
        assert!(out.folder_removed);
        for name in [
            HEADER_FILE,
            HEADER_NEXT,
            &tmp,
            &next_tmp,
            DB_FILE,
            "idioma.json",
        ] {
            assert!(out.removed.iter().any(|r| r == name), "{name}: {out:?}");
        }
        assert!(!dir.exists());
        assert!(!Workspace::exists(&dir));
        assert!(Workspace::unlock(&dir, PASSWORD).is_err());
        // Nothing there: erasing again does nothing and says so.
        assert_eq!(Workspace::erase_vault(&dir, &[]), ErasedVault::default());
    }

    #[test]
    fn what_the_vault_does_not_know_stays() {
        let root = tempfile::tempdir().unwrap();
        let dir = closed_vault(&root);
        std::fs::write(dir.join("minhas-coisas.txt"), b"mine").unwrap();
        // A name that starts another one is still listed on its own.
        std::fs::write(dir.join("minhas"), b"mine too").unwrap();
        let out = Workspace::erase_vault(&dir, &[]);
        assert_eq!(
            out.left,
            vec!["minhas".to_owned(), "minhas-coisas.txt".to_owned()]
        );
        assert!(out.kept.is_empty(), "{out:?}");
        assert!(!out.folder_removed);
        assert_eq!(
            std::fs::read(dir.join("minhas-coisas.txt")).unwrap(),
            b"mine"
        );
        assert!(!Workspace::exists(&dir));
        assert!(!dir.join(DB_FILE).exists());
        assert!(!dir.join(SCRATCH_DIR).exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_the_header_is_removed_not_written_through() {
        let root = tempfile::tempdir().unwrap();
        let dir = closed_vault(&root);
        let outside = root.path().join("outside.json");
        std::fs::write(&outside, b"keep me").unwrap();
        std::fs::remove_file(dir.join(HEADER_FILE)).unwrap();
        std::os::unix::fs::symlink(&outside, dir.join(HEADER_FILE)).unwrap();
        let out = Workspace::erase_vault(&dir, &[]);
        assert!(out.removed.iter().any(|r| r == HEADER_FILE), "{out:?}");
        assert_eq!(std::fs::read(&outside).unwrap(), b"keep me");
    }

    #[cfg(unix)]
    #[test]
    fn a_header_with_a_second_name_loses_only_its_own() {
        let root = tempfile::tempdir().unwrap();
        let dir = closed_vault(&root);
        let backup = root.path().join("backup.json");
        let before = std::fs::read(dir.join(HEADER_FILE)).unwrap();
        std::fs::hard_link(dir.join(HEADER_FILE), &backup).unwrap();
        let out = Workspace::erase_vault(&dir, &[]);
        assert!(out.removed.iter().any(|r| r == HEADER_FILE), "{out:?}");
        assert!(!dir.join(HEADER_FILE).exists());
        assert_eq!(std::fs::read(&backup).unwrap(), before);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_go_keeps_the_vault_from_reading_as_erased() {
        let root = tempfile::tempdir().unwrap();
        let dir = closed_vault(&root);
        // A folder under the database's name cannot be removed as a file.
        std::fs::create_dir(dir.join("notes.db-journal")).unwrap();
        let out = Workspace::erase_vault(&dir, &[]);
        assert_eq!(out.kept.len(), 1, "{out:?}");
        assert!(out.kept[0].starts_with("notes.db-journal ("), "{out:?}");
        assert!(out.left.is_empty(), "{out:?}");
        assert!(!out.folder_removed);
        assert!(dir.exists());
    }
}
