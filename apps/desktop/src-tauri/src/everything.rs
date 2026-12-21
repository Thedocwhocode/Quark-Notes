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
//! is read again just before it goes. A conversation, manuscript or matrix
//! that keeps words of a guarded note counts as guarded too.
//!
//! The folder carries a notice that it is not finished from its first file
//! until its list is written, so a folder left behind by a crash says so;
//! one left by a failure is taken away, and if that fails too the person
//! is told where it is.

use std::path::{Path, PathBuf};

use qn_core::{AccessAction, Workspace};
use serde::Serialize;

use zeroize::Zeroizing;

use crate::backend::{
    Backend, CmdResult, MAX_STEM, ending_for, locked, sanitized, save_attachment, save_export,
    windows_device,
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
/// The notice an export not finished yet carries, written first and taken
/// away last, like the "em obras" sign on a door.
const UNFINISHED: &str = "exportacao-incompleta.txt";
/// What the notice says, in the languages the app speaks.
const UNFINISHED_TEXT: &str = "Esta exportação do Quark Notes não terminou: falta o que não chegou a ser escrito. Apague esta pasta e exporte de novo.\n\
This Quark Notes export did not finish: what was not written yet is missing. Delete this folder and export again.\n\
Esta exportación de Quark Notes no terminó: falta lo que no llegó a escribirse. Borre esta carpeta y exporte de nuevo.\n\
此 Quark Notes 导出未完成：尚未写入的内容缺失。请删除此文件夹并重新导出。\n";
/// What the list names the references by when they could not be read.
const REFERENCES: &str = "referencias";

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
    /// Notes written with what is here, part of whose content may still be
    /// on its way; each is marked in the list.
    pub incomplete: usize,
}

/// One note's entry in the list of what went where.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
struct Listed {
    id: String,
    kind: &'static str,
    title: String,
    json: String,
    text: Option<String>,
    files: Vec<String>,
    /// Part of its content may not be here yet: it went with what is here.
    incomplete: bool,
    /// It counted as guarded: the list names it (its title, its folders),
    /// so the list asks for the drawer too. Not written in the list.
    #[serde(skip)]
    guarded: bool,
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
    Note(Box<Taken>),
    /// Guarded now, and the person did not say to put the sensitive notes in.
    LeftOut,
    /// Its content cannot be read here (it has not arrived yet).
    Unread,
    /// Deleted for good since it was listed: nothing to write or to name.
    Gone,
}

/// One note as read from the vault, to be written once the vault is let go.
/// Its words and its files' bytes are wiped from memory when it goes.
struct Taken {
    note: qn_core::PortableNote,
    /// Each file's details and clean bytes, or its id when it could not be read.
    files: Vec<Result<(qn_core::AttachmentInfo, Vec<u8>), String>>,
    /// Whether it counted as guarded when read: the drawer is asked again
    /// before it is written.
    guarded: bool,
}

impl Drop for Taken {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.note.json.zeroize();
        if let Some((_, text)) = &mut self.note.text {
            text.zeroize();
        }
        for (_, bytes) in self.files.iter_mut().flatten() {
            bytes.zeroize();
        }
    }
}

impl Backend {
    /// Writes every note of the vault, of any kind, in the trash or not,
    /// to a new folder in `dir`, and says what went. Guarded notes go in
    /// only with `guarded`, the person's yes, which needs the drawer open;
    /// each one writes its line in the access diary before it is read. A
    /// folder left half written by a failure is taken away again; when it
    /// cannot be, the error names it.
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
            // The folder was made by this call, empty, a moment ago: only
            // what it wrote goes. Left behind, it keeps its notice.
            Err(e) => match take_away(&folder) {
                Ok(()) => Err(e),
                Err(notice) => {
                    // Named whole, so the check of translations finds each.
                    let left = if notice {
                        Msg::new("export_left_partial")
                    } else {
                        Msg::new("export_left_folder")
                    };
                    Err(left.with("path", folder.display()).because(e))
                }
            },
        }
    }

    /// Writes the notes `ids` and the rest into `folder`.
    fn export_into(
        &self,
        folder: &Path,
        ids: &[(String, bool)],
        guarded: bool,
    ) -> CmdResult<ExportedAll> {
        let notice = save_export(folder, UNFINISHED, UNFINISHED_TEXT)?;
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
            let listed =
                self.write_taken(folder, &notes_dir, &files_dir, &taken, &mut manifest.unread)?;
            files += listed.files.len();
            manifest.notes.push(listed);
        }
        if !self.write_references(folder, guarded, &mut logged)? {
            manifest.unread.push(Unread {
                id: REFERENCES.to_owned(),
                what: "references",
            });
        }
        self.write_manifest(folder, &manifest)?;
        std::fs::remove_file(&notice)
            .map_err(|e| Msg::new("export_save_failed").with("detail", e))?;
        Ok(ExportedAll {
            path: String::new(),
            notes: manifest.notes.len(),
            files,
            left_out: manifest.left_out,
            unread: manifest.unread.len(),
            incomplete: manifest.notes.iter().filter(|n| n.incomplete).count(),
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
        let marked = match ws.portable_guarded(id) {
            Ok(None) => return Ok(Took::Gone),
            Ok(Some(marked)) => marked,
            // Whether it is guarded cannot be read: nothing of it goes,
            // and the list names it.
            Err(_) => return Ok(Took::Unread),
        };
        if marked {
            if !guarded {
                return Ok(Took::LeftOut);
            }
            self.log_export(ws, id, logged)?;
        }
        let Ok(note) = ws.portable_note(id) else {
            return Ok(Took::Unread);
        };
        let files = note
            .attachments
            .iter()
            .map(|a| ws.attachment_copy(&a.id, true).map_err(|_| a.id.clone()))
            .collect();
        Ok(Took::Note(Box::new(Taken {
            note,
            files,
            guarded: marked,
        })))
    }

    /// [`write_note`], with the drawer asked again for a note that counted
    /// as guarded before each of its files: closed since it was read,
    /// nothing of it is written; closed while one of its files is being
    /// written, that file finishes and the next is not written.
    fn write_taken(
        &self,
        root: &Path,
        notes_dir: &Path,
        files_dir: &Path,
        taken: &Taken,
        unread: &mut Vec<Unread>,
    ) -> CmdResult<Listed> {
        let pass = || self.sensitive_pass(taken.guarded);
        let mut listed = write_note(root, notes_dir, files_dir, taken, unread, &pass)?;
        listed.guarded = taken.guarded;
        Ok(listed)
    }

    /// The list of what went where, as `manifesto.json`. It names each
    /// note by its title and folders, so a list naming a guarded note asks
    /// for the drawer once more before it is written, like the notes did.
    fn write_manifest(&self, folder: &Path, manifest: &Manifest) -> CmdResult<()> {
        let list = Zeroizing::new(serde_json::to_string_pretty(manifest).map_err(Msg::internal)?);
        self.sensitive_pass(manifest.notes.iter().any(|n| n.guarded))?;
        save_export(folder, "manifesto.json", &list)?;
        Ok(())
    }

    /// Note `id`'s line in the access diary, once per export: the drawer
    /// must still be open, and with no line the note does not go. A note
    /// already written down still needs the drawer open each time
    /// something of it goes.
    fn log_export(
        &self,
        ws: &mut Workspace,
        id: &str,
        logged: &mut std::collections::HashSet<String>,
    ) -> CmdResult<()> {
        if logged.contains(id) {
            return self.sensitive_pass(true);
        }
        self.pass_and_log(ws, false, Access::on(AccessAction::Export, id, DETAIL))?;
        logged.insert(id.to_owned());
        Ok(())
    }

    /// The library's references as CSL-JSON, guarded records only with
    /// `guarded`; each guarded one needs the drawer open, and one whose note
    /// did not go out writes its line first. False when the references
    /// could not be read: the rest of the export still goes, and the list
    /// says so.
    fn write_references(
        &self,
        folder: &Path,
        guarded: bool,
        logged: &mut std::collections::HashSet<String>,
    ) -> CmdResult<bool> {
        let (text, any_guarded) = {
            let mut vault = self.lock_ws();
            let ws = vault.as_mut().ok_or_else(locked)?;
            let Ok(out) = ws.export_references(None, "csl-json", guarded) else {
                return Ok(false);
            };
            for id in &out.guarded_in {
                self.log_export(ws, id, logged)?;
            }
            (Zeroizing::new(out.text), !out.guarded_in.is_empty())
        };
        // Asked again for what is about to be written, as for a note.
        self.sensitive_pass(any_guarded)?;
        save_export(folder, "referencias.json", &text)?;
        Ok(true)
    }
}

/// Writes one note taken from the vault: its JSON file and its text file
/// in its folder's place under `notes_dir`, its files in a folder of their
/// own under `files_dir`. Says where each went, relative to `root`; a file
/// that could not be read goes to `unread`. `pass` is asked before anything
/// is written and again before each file after the first: its refusal
/// stops the note there, like a guard who checks the badge at every door,
/// not only at the gate.
fn write_note(
    root: &Path,
    notes_dir: &Path,
    files_dir: &Path,
    taken: &Taken,
    unread: &mut Vec<Unread>,
    pass: &dyn Fn() -> CmdResult<()>,
) -> CmdResult<Listed> {
    pass()?;
    let Taken { note, files, .. } = taken;
    // A file still on its way here is named as not read, like one that
    // could not be read.
    unread.extend(note.incoming.iter().map(|id| Unread {
        id: id.clone(),
        what: "file",
    }));
    let mut dir = notes_dir.to_path_buf();
    for name in &note.folder {
        dir = sub_folder(&dir, name)?;
    }
    // The id's start keeps two notes of one title apart, in every folder
    // and in the list.
    let base = format!("{} [{}]", short(&note.title, "nota"), id_start(&note.id));
    let json = save_export(&dir, &format!("{base}.json"), &note.json)?;
    let text = match &note.text {
        Some((ext, body)) => {
            pass()?;
            Some(save_export(&dir, &format!("{base}.{ext}"), body)?)
        }
        None => None,
    };
    let mut saved = Vec::new();
    if !files.is_empty() {
        let own = sub_folder(files_dir, &base)?;
        for file in files {
            match file {
                Ok((info, bytes)) => {
                    pass()?;
                    saved.push(save_attachment(
                        &own,
                        &info.name,
                        ending_for(&info.mime),
                        bytes,
                    )?);
                }
                Err(id) => unread.push(Unread {
                    id: id.clone(),
                    what: "file",
                }),
            }
        }
    }
    Ok(Listed {
        id: note.id.clone(),
        kind: note.kind,
        title: note.title.clone(),
        json: relative(root, &json),
        text: text.as_deref().map(|p| relative(root, p)),
        files: saved.iter().map(|p| relative(root, p)).collect(),
        incomplete: note.incomplete,
        guarded: false,
    })
}

/// Takes away a folder this export made, its notice last: when something
/// in it cannot go, the notice stays with what is left and says it is not
/// finished, like the "em obras" sign that is the last thing taken down.
/// When only the empty folder stays, the notice is put back in it. The
/// error says whether the notice is there.
fn take_away(folder: &Path) -> Result<(), bool> {
    take_away_with(folder, |step, path| match step {
        Step::Entry => match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_dir() => std::fs::remove_dir_all(path),
            _ => std::fs::remove_file(path),
        },
        Step::Notice => std::fs::remove_file(path),
        Step::Folder => std::fs::remove_dir(path),
        Step::Restore => std::fs::write(path, UNFINISHED_TEXT),
    })
}

/// One thing [`take_away`] does to the disk, named so a test can make any
/// of them fail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// Take away one thing in the folder, the notice aside.
    Entry,
    /// Take away the notice.
    Notice,
    /// Take away the folder, empty by then.
    Folder,
    /// Put the notice back in a folder that stayed.
    Restore,
}

/// [`take_away`], each step done by `fs`.
fn take_away_with(
    folder: &Path,
    mut fs: impl FnMut(Step, &Path) -> std::io::Result<()>,
) -> Result<(), bool> {
    let notice = folder.join(UNFINISHED);
    let mut failed = false;
    match std::fs::read_dir(folder) {
        Ok(entries) => {
            for entry in entries {
                match entry {
                    Ok(e) if e.path() == notice => {}
                    Ok(e) => failed |= fs(Step::Entry, &e.path()).is_err(),
                    Err(_) => failed = true,
                }
            }
        }
        Err(_) => failed = true,
    }
    let gone = |r: std::io::Result<()>| {
        r.or_else(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(e),
        })
    };
    if failed || gone(fs(Step::Notice, &notice)).is_err() {
        return Err(notice.exists());
    }
    if fs(Step::Folder, folder).is_err() {
        // Best effort: the error says whether it worked.
        let _ = fs(Step::Restore, &notice);
        return Err(notice.exists());
    }
    Ok(())
}

/// A folder named `name` (cleaned as a file name is) in `parent`, or the
/// one this export already made there: two vault folders of one name share
/// it, their notes kept apart by their ids. A file of that name (a note's,
/// say) is passed over for "name (2)" and so on.
fn sub_folder(parent: &Path, name: &str) -> CmdResult<PathBuf> {
    crate::site::folder_named(parent, &short(name, "pasta"), true)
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

    /// Everything in `b` exported to a "baixados" folder in `tmp` (made the
    /// first time), with the list it wrote; a finished export never keeps
    /// its notice.
    fn exported(b: &Backend, tmp: &Path, guarded: bool) -> (ExportedAll, serde_json::Value) {
        let out = tmp.join("baixados");
        if !out.is_dir() {
            std::fs::create_dir(&out).unwrap();
        }
        let done = b.export_everything(&out, guarded).unwrap();
        let folder = Path::new(&done.path);
        assert!(!folder.join(UNFINISHED).exists());
        let list =
            serde_json::from_slice(&std::fs::read(folder.join("manifesto.json")).unwrap()).unwrap();
        (done, list)
    }

    /// A vault made and open, with one guarded text note: its folder (kept
    /// as long as the test), the backend and the note.
    fn with_a_secret() -> (tempfile::TempDir, std::sync::Arc<Backend>, String) {
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::made_backend_at(&tmp);
        let secret = b.create_note(None, "doc").unwrap().id;
        b.note_sensitive_set(&secret, true).unwrap();
        (tmp, b, secret)
    }

    /// Note `id` read for the export with the drawer opened first, as
    /// "Include them anyway" does.
    fn read_open(b: &Backend, id: &str) -> Box<Taken> {
        b.sensitive_unlock(crate::backend::TEST_PW).unwrap();
        let mut logged = std::collections::HashSet::new();
        let Took::Note(taken) = b.take(id, true, &mut logged).unwrap() else {
            panic!("the note was not read");
        };
        taken
    }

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
    fn a_file_still_on_its_way_is_listed_as_not_read() {
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::made_backend_at(&tmp);
        let note = b.create_note(None, "doc").unwrap().id;
        let png = qn_imagem::encode(&qn_imagem::Image::filled(4, 4, [9, 9, 9]).unwrap()).unwrap();
        let att = match b.attach_image(&note, "foto.png", &png).unwrap() {
            qn_core::PdfAdded::Kept { attachment, .. } => attachment.id,
            other => panic!("expected Kept, got {other:?}"),
        };
        // Kept on another device only: this one still waits for it.
        b.lock_ws()
            .as_ref()
            .unwrap()
            .store()
            .delete_attachment(&att)
            .unwrap();
        let (done, list) = exported(&b, tmp.path(), false);
        assert_eq!((done.files, done.unread), (0, 1));
        assert_eq!(
            list["unread"],
            serde_json::json!([{ "id": att, "what": "file" }])
        );
    }

    /// A conversation with an answer drawn from a guarded note stays out
    /// with the guarded notes, and goes, with its own line in the diary,
    /// only when they are put in with the drawer open. No export leaves
    /// its notice of not being finished.
    #[test]
    fn a_conversation_drawing_on_a_guarded_note_goes_only_with_them() {
        let (tmp, b, secret) = with_a_secret();
        let mut answer = qn_core::ChatMessage::assistant("Segundo a nota [1].");
        answer.sources = vec![qn_core::ChatSource {
            n: 1,
            note_id: secret,
            title: "Nota".into(),
            seq: 0,
        }];
        let chat = b
            .lock_ws()
            .as_mut()
            .unwrap()
            .start_chat_with(&[qn_core::ChatMessage::user("Pergunta"), answer])
            .unwrap()
            .0
            .id;
        let (without, _) = exported(&b, tmp.path(), false);
        assert_eq!((without.notes, without.left_out), (0, 2));
        b.sensitive_unlock(crate::backend::TEST_PW).unwrap();
        let (with, _) = exported(&b, tmp.path(), true);
        assert_eq!((with.notes, with.left_out), (2, 0));
        let lines: Vec<(String, String)> = b
            .access_log(None, 10)
            .unwrap()
            .into_iter()
            .filter(|l| l.action == "export")
            .map(|l| (l.target, l.detail))
            .collect();
        assert_eq!(lines.len(), 2);
        assert!(lines.contains(&(chat, DETAIL.to_owned())));
    }

    /// A note part of whose content may still be on its way goes with what
    /// is here, and the list and the count say it may be incomplete.
    #[test]
    fn a_note_still_coming_goes_marked_as_maybe_incomplete() {
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::made_backend_at(&tmp);
        let coming = b.create_note(None, "doc").unwrap().id;
        b.set_note_text(&coming, "# Metade").unwrap();
        let whole = b.create_note(None, "doc").unwrap().id;
        b.lock_ws()
            .as_ref()
            .unwrap()
            .store()
            .set_note_missing(&coming)
            .unwrap();
        let (done, list) = exported(&b, tmp.path(), false);
        assert_eq!((done.notes, done.unread, done.incomplete), (2, 0, 1));
        let marked: Vec<(&str, bool)> = list["notes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| {
                (
                    n["id"].as_str().unwrap(),
                    n["incomplete"].as_bool().unwrap(),
                )
            })
            .collect();
        assert!(marked.contains(&(coming.as_str(), true)));
        assert!(marked.contains(&(whole.as_str(), false)));
    }

    /// A note whose content cannot be read is named as not read, and so
    /// are the references, which read every text note; the rest still
    /// goes, and the folder is finished.
    #[test]
    fn what_cannot_be_read_is_named_and_the_rest_still_goes() {
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::made_backend_at(&tmp);
        let broken = b.create_note(None, "doc").unwrap().id;
        b.set_note_text(&broken, "# Quebrada").unwrap();
        let fine = b.create_note(None, "doc").unwrap().id;
        b.set_note_text(&fine, "# Inteira").unwrap();
        b.lock_ws()
            .as_ref()
            .unwrap()
            .store()
            .run_sql_for_tests(&format!(
                "UPDATE note_updates SET data = x'00' WHERE note_id = '{broken}';
                 UPDATE note_snapshots SET data = x'00' WHERE note_id = '{broken}'"
            ))
            .unwrap();
        // Opened again, so the note is read from the vault and not from
        // the copy kept in memory.
        b.lock();
        b.unlock(crate::backend::TEST_PW).unwrap();
        let (done, list) = exported(&b, tmp.path(), false);
        assert_eq!((done.notes, done.unread), (1, 2));
        assert!(!Path::new(&done.path).join("referencias.json").exists());
        assert_eq!(
            list["unread"],
            serde_json::json!([
                { "id": broken, "what": "note" },
                { "id": REFERENCES, "what": "references" },
            ])
        );
        assert_eq!(list["notes"][0]["id"], fine.as_str());
    }

    /// Something of a guarded note already written down in the diary still
    /// needs the drawer open when it goes again: closed, it is refused.
    #[test]
    fn a_note_already_written_down_still_needs_the_drawer() {
        let (_tmp, b, secret) = with_a_secret();
        b.sensitive_unlock(crate::backend::TEST_PW).unwrap();
        let mut logged = std::collections::HashSet::new();
        let mut vault = b.lock_ws();
        let ws = vault.as_mut().unwrap();
        b.log_export(ws, &secret, &mut logged).unwrap();
        b.log_export(ws, &secret, &mut logged).unwrap();
        b.sensitive_lock();
        let refused = b.log_export(ws, &secret, &mut logged).unwrap_err();
        assert_eq!(refused.code, "sensitive_locked");
    }

    /// A note read while the drawer was open is not written once it has
    /// closed: the drawer is asked again before its files are made.
    #[test]
    fn a_guarded_note_read_is_not_written_once_the_drawer_closes() {
        let (tmp, b, secret) = with_a_secret();
        let taken = read_open(&b, &secret);
        b.sensitive_lock();
        let out = tmp.path().join("baixados");
        std::fs::create_dir(&out).unwrap();
        let mut unread = Vec::new();
        let refused = b
            .write_taken(&out, &out, &out, &taken, &mut unread)
            .unwrap_err();
        assert_eq!(refused.code, "sensitive_locked");
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
    }

    /// The drawer closing while a guarded note is being written stops it at
    /// the next file: what was written stays for the cleanup to take away,
    /// the rest is never written.
    #[test]
    fn a_guarded_note_stops_at_the_next_file_once_the_drawer_closes() {
        let (tmp, b, secret) = with_a_secret();
        // Two different pictures: the same bytes twice would be one file.
        for (name, shade) in [("a.png", 9), ("b.png", 90)] {
            let png = qn_imagem::Image::filled(4, 4, [shade; 3]).unwrap();
            let png = qn_imagem::encode(&png).unwrap();
            b.attach_image(&secret, name, &png).unwrap();
        }
        let taken = read_open(&b, &secret);
        assert!(taken.note.text.is_some());
        assert_eq!(taken.files.len(), 2);
        // Written whole while the drawer is open, it is listed as guarded,
        // so the list asks for the drawer too.
        let whole = tmp.path().join("inteira");
        std::fs::create_dir(&whole).unwrap();
        let listed = b
            .write_taken(&whole, &whole, &whole, &taken, &mut Vec::new())
            .unwrap();
        assert!(listed.guarded);
        let out = tmp.path().join("baixados");
        std::fs::create_dir(&out).unwrap();
        // Open for the JSON, the text and the first picture, closed after.
        let left = std::cell::Cell::new(3);
        let pass = || {
            if left.get() == 0 {
                return Err(crate::sensitive::sensitive_locked());
            }
            left.set(left.get() - 1);
            Ok(())
        };
        let refused = write_note(&out, &out, &out, &taken, &mut Vec::new(), &pass).unwrap_err();
        assert_eq!(refused.code, "sensitive_locked");
        fn count(dir: &Path, ending: &str) -> usize {
            std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .map(|p| match p.is_dir() {
                    true => count(&p, ending),
                    false => usize::from(p.to_string_lossy().ends_with(ending)),
                })
                .sum()
        }
        assert_eq!(count(&out, ".json"), 1);
        assert_eq!(count(&out, ".md"), 1);
        assert_eq!(count(&out, ".png"), 1);
    }

    /// The list names a guarded note by its title: once the drawer closes it
    /// is not written; a list naming no guarded note still is.
    #[test]
    fn a_list_naming_a_guarded_note_needs_the_drawer() {
        let (tmp, b, _) = with_a_secret();
        let entry = |guarded| Listed {
            id: "n".into(),
            kind: "doc",
            title: "Prontuário".into(),
            json: "notas/n.json".into(),
            text: None,
            files: Vec::new(),
            incomplete: false,
            guarded,
        };
        let manifest = |guarded| Manifest {
            format: EXPORT_FORMAT,
            app: "teste",
            exported_at: 0,
            notes: vec![entry(guarded)],
            left_out: 0,
            unread: Vec::new(),
        };
        let out = tmp.path().join("baixados");
        std::fs::create_dir(&out).unwrap();
        let refused = b.write_manifest(&out, &manifest(true)).unwrap_err();
        assert_eq!(refused.code, "sensitive_locked");
        assert!(!out.join("manifesto.json").exists());
        b.write_manifest(&out, &manifest(false)).unwrap();
        let list = std::fs::read_to_string(out.join("manifesto.json")).unwrap();
        assert!(!list.contains("guarded"));
        b.sensitive_unlock(crate::backend::TEST_PW).unwrap();
        b.write_manifest(&out, &manifest(true)).unwrap();
    }

    /// A failed export's folder goes with its notice last: when something
    /// in it stays, the notice stays with it, and the error says so.
    #[test]
    fn the_notice_is_the_last_thing_taken_away() {
        let make = || {
            let dir = tempfile::tempdir().unwrap();
            let folder = dir.path().join("exportacao-quark-notes");
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join(UNFINISHED), UNFINISHED_TEXT).unwrap();
            std::fs::create_dir(folder.join(NOTES_DIR)).unwrap();
            std::fs::write(folder.join(NOTES_DIR).join("a.json"), "{}").unwrap();
            std::fs::write(folder.join("referencias.json"), "[]").unwrap();
            (dir, folder)
        };
        let (_d, folder) = make();
        let stuck = folder.join(NOTES_DIR);
        let left = take_away_with(&folder, |step, p| match step {
            Step::Entry if p == stuck => Err(std::io::Error::other("ocupado")),
            Step::Entry | Step::Notice => std::fs::remove_file(p),
            other => panic!("{other:?} with something left in the folder"),
        });
        assert_eq!(left, Err(true));
        assert!(folder.join(UNFINISHED).is_file());
        assert!(!folder.join("referencias.json").exists());
        // Emptied, the folder itself stays: the notice goes back in, or the
        // error says it could not.
        for restores in [true, false] {
            let (_d, folder) = make();
            let left = take_away_with(&folder, |step, p| match step {
                Step::Entry => match std::fs::symlink_metadata(p) {
                    Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
                    _ => std::fs::remove_file(p),
                },
                Step::Notice => std::fs::remove_file(p),
                Step::Folder => Err(std::io::Error::other("ocupado")),
                Step::Restore if restores => std::fs::write(p, UNFINISHED_TEXT),
                Step::Restore => Err(std::io::Error::other("sem espaço")),
            });
            assert_eq!(left, Err(restores));
            assert_eq!(folder.join(UNFINISHED).is_file(), restores);
        }
        let (_d, folder) = make();
        assert_eq!(take_away(&folder), Ok(()));
        assert!(!folder.exists());
    }

    #[test]
    fn a_folder_of_the_same_name_is_shared() {
        let dir = tempfile::tempdir().unwrap();
        let a = sub_folder(dir.path(), "Pesquisa").unwrap();
        let b = sub_folder(dir.path(), "Pesquisa").unwrap();
        assert_eq!(a, b);
        assert_eq!(relative(dir.path(), &a.join("x.json")), "Pesquisa/x.json");
    }

    /// A vault folder named like a note's file already there goes beside
    /// it as "name (2)" instead of stopping the export.
    #[test]
    fn a_folder_named_like_a_file_goes_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Ata [01234567].json"), "{}").unwrap();
        let f = sub_folder(dir.path(), "Ata [01234567].json").unwrap();
        assert_eq!(relative(dir.path(), &f), "Ata [01234567].json (2)");
        assert!(f.is_dir());
        assert_eq!(sub_folder(dir.path(), "Ata [01234567].json").unwrap(), f);
    }

    /// A link to a folder elsewhere is never written through.
    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_is_passed_over() {
        let dir = tempfile::tempdir().unwrap();
        let away = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(away.path(), dir.path().join("Pesquisa")).unwrap();
        let f = sub_folder(dir.path(), "Pesquisa").unwrap();
        assert_eq!(relative(dir.path(), &f), "Pesquisa (2)");
    }
}
