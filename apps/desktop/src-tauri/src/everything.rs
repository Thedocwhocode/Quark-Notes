//! "Exportar tudo" (phase 20, deliverable 8d): the whole vault written to a
//! new folder in Downloads, in open formats the person can take to any
//! other program, as the data protection laws call portability. Like
//! emptying a filing cabinet into labelled boxes: each note in a JSON file
//! that holds all of it (and a text file for the kinds people read as
//! text), its files beside it, the references as CSL-JSON, and a list of
//! what went where.
//!
//! A guarded note stays out unless the person said to put the sensitive
//! notes in, which needs the drawer open; each one that goes out writes its
//! line in the access diary first. The vault is held one note at a time,
//! so the window stays usable during a long export, and each note's mark
//! is read again just before it goes.

use std::path::{Path, PathBuf};

use qn_core::{AccessAction, Workspace};
use serde::Serialize;

use crate::backend::{
    Backend, CmdResult, MAX_STEM, ending_for, locked, sanitized, save_attachment, save_export,
    user_error, windows_device,
};
use crate::msg::Msg;
use crate::sensitive::Access;

/// The name of the folder an export goes in (with " (2)" and so on when
/// it is taken).
const EXPORT_FOLDER: &str = "exportacao-quark-notes";
/// The notes' folder inside it.
const NOTES_DIR: &str = "notas";
/// The files' folder inside it.
const FILES_DIR: &str = "anexos";
/// The format named in the list of what went where.
const EXPORT_FORMAT: &str = "quark-notes/exportacao/v1";
/// What the diary names an export of everything.
const DETAIL: &str = "everything";

/// What "Exportar tudo" did.
#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportedAll {
    /// The new folder.
    pub path: String,
    /// The notes written out.
    pub notes: usize,
    /// Their files written out.
    pub files: usize,
    /// Guarded notes left out, as the person did not say to put them in.
    pub left_out: usize,
    /// Notes or files that could not be read here (a note whose key or
    /// content has not arrived yet); each is named in the list.
    pub unread: usize,
}

/// One note's entry in the list of what went where.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    id: String,
    kind: &'static str,
    title: String,
    json: String,
    text: Option<String>,
    files: Vec<String>,
}

/// Something that could not be read, in the list.
#[derive(Serialize)]
struct Unread {
    id: String,
    what: &'static str,
}

/// The list of what went where, written as `manifesto.json`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: &'static str,
    app: &'static str,
    exported_at: i64,
    notes: Vec<Listed>,
    left_out: usize,
    unread: Vec<Unread>,
}

/// What became of one note listed for the export.
enum Took {
    /// Read, to be written once the vault is let go.
    Note(Taken),
    /// Guarded now, and the person did not say to put the sensitive notes in.
    LeftOut,
    /// Its content cannot be read here (it has not arrived yet).
    Unread,
    /// Deleted for good since it was listed: nothing to write or to name.
    Gone,
}

/// One note as read from the vault, to be written once the vault is let go.
struct Taken {
    note: qn_core::PortableNote,
    /// Each file's details and clean bytes, or its id when it could not be read.
    files: Vec<Result<(qn_core::AttachmentInfo, Vec<u8>), String>>,
}

impl Backend {
    /// Writes every note of the vault, of any kind, in the trash or not,
    /// to a new folder in `dir`, and says what went. Guarded notes go in
    /// only with `guarded`, the person's yes, which needs the drawer open;
    /// each one writes its line in the access diary before it is read. A
    /// folder left half written by a failure is taken away again.
    pub fn export_everything(&self, dir: &Path, guarded: bool) -> CmdResult<ExportedAll> {
        let ids = self.with(|ws| ws.portable_ids())?;
        if guarded && ids.iter().any(|(_, g)| *g) {
            // Asked up front, so a closed drawer is said before anything is
            // written; each note asks again as it goes.
            self.sensitive_pass(true)?;
        }
        let folder = crate::site::new_folder_named(dir, EXPORT_FOLDER)?;
        match self.export_into(&folder, &ids, guarded) {
            Ok(mut done) => {
                done.path = folder.display().to_string();
                Ok(done)
            }
            Err(e) => {
                // The folder was made by this call, empty, a moment ago:
                // only what it wrote goes.
                let _ = std::fs::remove_dir_all(&folder);
                Err(e)
            }
        }
    }

    /// Writes the notes `ids` and the rest into `folder`.
    fn export_into(
        &self,
        folder: &Path,
        ids: &[(String, bool)],
        guarded: bool,
    ) -> CmdResult<ExportedAll> {
        let notes_dir = sub_folder(folder, NOTES_DIR)?;
        let files_dir = sub_folder(folder, FILES_DIR)?;
        let mut manifest = Manifest {
            format: EXPORT_FORMAT,
            app: env!("CARGO_PKG_VERSION"),
            exported_at: qn_core::now_ms(),
            notes: Vec::with_capacity(ids.len()),
            left_out: 0,
            unread: Vec::new(),
        };
        let mut logged = std::collections::HashSet::new();
        let mut files = 0;
        for (id, _) in ids {
            let taken = match self.take(id, guarded, &mut logged)? {
                Took::Note(t) => t,
                Took::Unread => {
                    manifest.unread.push(Unread {
                        id: id.clone(),
                        what: "note",
                    });
                    continue;
                }
                Took::LeftOut => {
                    manifest.left_out += 1;
                    continue;
                }
                Took::Gone => continue,
            };
            let listed = write_note(folder, &notes_dir, &files_dir, taken, &mut manifest.unread)?;
            files += listed.files.len();
            manifest.notes.push(listed);
        }
        self.write_references(folder, guarded, &mut logged)?;
        let list = serde_json::to_string_pretty(&manifest).map_err(Msg::internal)?;
        save_export(folder, "manifesto.json", &list)?;
        Ok(ExportedAll {
            path: String::new(),
            notes: manifest.notes.len(),
            files,
            left_out: manifest.left_out,
            unread: manifest.unread.len(),
        })
    }

    /// Note `id` read under one hold of the vault, its mark read again in
    /// the same hold. A guarded note writes its diary line first (once,
    /// kept in `logged`).
    fn take(
        &self,
        id: &str,
        guarded: bool,
        logged: &mut std::collections::HashSet<String>,
    ) -> CmdResult<Took> {
        let mut vault = self.lock_ws();
        let ws = vault.as_mut().ok_or_else(locked)?;
        match ws.portable_guarded(id).map_err(user_error)? {
            None => return Ok(Took::Gone),
            Some(true) if !guarded => return Ok(Took::LeftOut),
            Some(true) => self.log_export(ws, id, logged)?,
            Some(false) => {}
        }
        let Ok(note) = ws.portable_note(id) else {
            return Ok(Took::Unread);
        };
        let files = note
            .attachments
            .iter()
            .map(|a| ws.attachment_copy(&a.id, true).map_err(|_| a.id.clone()))
            .collect();
        Ok(Took::Note(Taken { note, files }))
    }

    /// Note `id`'s line in the access diary, once per export: the drawer
    /// must still be open, and with no line the note does not go.
    fn log_export(
        &self,
        ws: &mut Workspace,
        id: &str,
        logged: &mut std::collections::HashSet<String>,
    ) -> CmdResult<()> {
        if logged.contains(id) {
            return Ok(());
        }
        self.pass_and_log(ws, false, Access::on(AccessAction::Export, id, DETAIL))?;
        logged.insert(id.to_owned());
        Ok(())
    }

    /// The library's references as CSL-JSON, guarded records only with
    /// `guarded`; one marked since its note went out still writes its line
    /// first.
    fn write_references(
        &self,
        folder: &Path,
        guarded: bool,
        logged: &mut std::collections::HashSet<String>,
    ) -> CmdResult<()> {
        let text = {
            let mut vault = self.lock_ws();
            let ws = vault.as_mut().ok_or_else(locked)?;
            let out = ws
                .export_references(None, "csl-json", guarded)
                .map_err(user_error)?;
            for id in &out.guarded_in {
                self.log_export(ws, id, logged)?;
            }
            out.text
        };
        save_export(folder, "referencias.json", &text)?;
        Ok(())
    }
}

/// Writes one note taken from the vault: its JSON file and its text file
/// in its folder's place under `notes_dir`, its files in a folder of their
/// own under `files_dir`. Says where each went, relative to `root`; a file
/// that could not be read goes to `unread`.
fn write_note(
    root: &Path,
    notes_dir: &Path,
    files_dir: &Path,
    taken: Taken,
    unread: &mut Vec<Unread>,
) -> CmdResult<Listed> {
    let Taken { note, files } = taken;
    let mut dir = notes_dir.to_path_buf();
    for name in &note.folder {
        dir = sub_folder(&dir, name)?;
    }
    // The id's start keeps two notes of one title apart, in every folder
    // and in the list.
    let base = format!("{} [{}]", short(&note.title, "nota"), id_start(&note.id));
    let json = save_export(&dir, &format!("{base}.json"), &note.json)?;
    let text = match &note.text {
        Some((ext, body)) => Some(save_export(&dir, &format!("{base}.{ext}"), body)?),
        None => None,
    };
    let mut saved = Vec::new();
    if !files.is_empty() {
        let own = sub_folder(files_dir, &base)?;
        for file in files {
            match file {
                Ok((info, bytes)) => {
                    saved.push(save_attachment(
                        &own,
                        &info.name,
                        ending_for(&info.mime),
                        &bytes,
                    )?);
                }
                Err(id) => unread.push(Unread { id, what: "file" }),
            }
        }
    }
    Ok(Listed {
        id: note.id,
        kind: note.kind,
        title: note.title,
        json: relative(root, &json),
        text: text.as_deref().map(|p| relative(root, p)),
        files: saved.iter().map(|p| relative(root, p)).collect(),
    })
}

/// A folder named `name` (cleaned as a file name is) in `parent`, made
/// readable by this user only, or the one already there: two vault folders
/// of one name share it, their notes kept apart by their ids.
fn sub_folder(parent: &Path, name: &str) -> CmdResult<PathBuf> {
    let path = parent.join(short(name, "pasta"));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(&path) {
        Ok(()) => Ok(path),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && path.is_dir() => Ok(path),
        Err(e) => Err(Msg::new("export_save_failed").with("detail", e)),
    }
}

/// `name` cleaned for a file or folder name and cut to a length every
/// system takes; `fallback` when nothing is left, and a name Windows keeps
/// for a device gets a "_" in front.
fn short(name: &str, fallback: &str) -> String {
    let clean = sanitized(name);
    let mut cut = clean.len().min(MAX_STEM / 2);
    while !clean.is_char_boundary(cut) {
        cut -= 1;
    }
    let stem = clean[..cut].trim_end_matches(['.', ' ']);
    if !stem.chars().any(char::is_alphanumeric) {
        fallback.to_owned()
    } else if windows_device(stem) {
        format!("_{stem}")
    } else {
        stem.to_owned()
    }
}

/// The first eight characters of a note's id.
fn id_start(id: &str) -> &str {
    id.char_indices().nth(8).map_or(id, |(at, _)| &id[..at])
}

/// `path` relative to `root`, with "/" between its parts on every system.
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned_cut_and_never_a_device() {
        assert_eq!(short("a/b:c", "x"), "abc");
        assert_eq!(short("...", "pasta"), "pasta");
        assert_eq!(short("CON", "x"), "_CON");
        let long = "á".repeat(200);
        let cut = short(&long, "x");
        assert!(cut.len() <= MAX_STEM / 2 && cut.chars().all(|c| c == 'á'));
        assert_eq!(id_start("0123456789"), "01234567");
        assert_eq!(id_start("abc"), "abc");
    }

    #[test]
    fn a_folder_of_the_same_name_is_shared() {
        let dir = tempfile::tempdir().unwrap();
        let a = sub_folder(dir.path(), "Pesquisa").unwrap();
        let b = sub_folder(dir.path(), "Pesquisa").unwrap();
        assert_eq!(a, b);
        assert_eq!(relative(dir.path(), &a.join("x.json")), "Pesquisa/x.json");
    }
}
