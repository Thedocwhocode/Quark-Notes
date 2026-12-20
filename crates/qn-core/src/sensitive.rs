//! Notes and folders marked sensitive (phase 20, deliverable 8b; HIPAA
//! 164.502(b), the minimum necessary; ISO 27001 A.5.12).
//!
//! The person marks a note, or a folder, as sensitive. A note is *guarded*
//! when it carries the mark itself or sits in a marked folder at any depth,
//! the way a drawer with a lock keeps closed every folder put inside it.
//! The mark is kept in the store and travels in the manifest, so it holds on
//! every device of the account; the guard is worked out each time a note is
//! read (see `qn_store::NoteRow::guarded`), so moving a note or a folder
//! moves its guard with it.
//!
//! What a guard does lives in the app: a guarded note opens only after the
//! password is asked again ([`Workspace::confirm_password`]), and its text
//! never reaches the note list (`NoteSummary::from`). This module only says
//! which notes are guarded and which changes would leave one open. (The
//! app offers no way to move a folder; a future one would need its own
//! check, as [`Workspace::move_opens`] is for a note.)

use std::path::PathBuf;

use qn_crypto::{Vault, VaultHeader};

use crate::workspace::header_since;
use crate::{CoreError, Folder, NoteSummary, Result, Workspace};

/// Store meta key: the marks the manifest held when this vault first opened
/// with migration 24 were copied into the store.
const MARKS_FROM_MANIFEST: &str = "sensitive_from_manifest";

impl Workspace {
    /// Copies into the store, once, the marks the manifest holds. A vault
    /// an older version kept can already hold marks in its manifest, synced
    /// from a newer device and left untouched by a version that did not
    /// know them, while migration 24 starts every row unmarked: without
    /// this, those notes would open freely here until the manifest next
    /// changed. Only adds marks; a row the manifest leaves unmarked stays
    /// as it is.
    pub(crate) fn marks_from_manifest(&mut self) -> Result<()> {
        if self.store.meta(MARKS_FROM_MANIFEST)?.is_some() {
            return Ok(());
        }
        let folders = self.manifest.folders();
        let notes = self.manifest.notes();
        self.store.transaction(|st| {
            let marked: std::collections::HashSet<&str> = folders
                .iter()
                .filter(|f| f.sensitive)
                .map(|f| f.id.as_str())
                .collect();
            for mut row in st.folders()? {
                if !row.sensitive && marked.contains(row.id.as_str()) {
                    row.sensitive = true;
                    st.put_folder(&row)?;
                }
            }
            for n in notes.iter().filter(|n| n.sensitive) {
                // A note the manifest lists but this store lacks has nothing
                // to mark; any other failure stops the copy, so the meta key
                // is not set and the next opening tries again.
                let mut row = match st.note(&n.id) {
                    Ok(row) => row,
                    Err(qn_store::StoreError::NotFound(_)) => continue,
                    Err(e) => return Err(e),
                };
                if !row.sensitive {
                    row.sensitive = true;
                    st.put_note(&row)?;
                }
            }
            Ok(())
        })?;
        Ok(self.store.set_meta(MARKS_FROM_MANIFEST, b"1")?)
    }

    /// Marks note `id` sensitive, or takes its own mark off. A note in a
    /// marked folder stays guarded without its own mark.
    pub fn set_note_sensitive(&mut self, id: &str, on: bool) -> Result<NoteSummary> {
        self.change_note_row(id, |row| row.sensitive = on)
    }

    /// Gives note `made`, a new note holding some of `source`'s text, the
    /// guard `source` has now ([`Workspace::keep_mark`]): without it a copy
    /// of a guarded note would open freely. Also for the app, which makes
    /// such notes from a model's work (a translation, a tool's draft).
    pub fn mark_like(&mut self, source: &str, made: &str) -> Result<()> {
        let row = self.store.note(source)?;
        self.keep_mark(made, source, row.sensitive, row.guarded)
    }

    /// Gives note `made`, made from note `source` when it had a mark of its
    /// own (`own`) or was guarded (`guarded`), a mark of its own (phase 20,
    /// 8b2). A source's own mark always passes on, even to a copy that a
    /// marked folder guards already, so taking the folder's mark off
    /// leaves the copy guarded as the source stays. A source guarded only
    /// by its folders passes nothing to a copy that every one of those
    /// marked folders guards too, since no folder's mark can then come off
    /// and leave the copy open while the source stays guarded; to any other
    /// copy it passes its mark: one made where nothing guards it, or in a
    /// marked folder the source has left for another (moved while a model
    /// translated it), as a letter forwarded to a new address keeps its
    /// "private" stamp.
    pub fn keep_mark(&mut self, made: &str, source: &str, own: bool, guarded: bool) -> Result<()> {
        let copy = self.store.note(made)?;
        if copy.sensitive {
            return Ok(());
        }
        let needed = own || (guarded && !(copy.guarded && self.guarded_alike(source, &copy)?));
        if needed {
            self.set_note_sensitive(made, true)?;
        }
        Ok(())
    }

    /// Whether every marked folder that guards note `source` now guards
    /// `copy` too, at any depth. A source that is gone, one no marked
    /// folder guards any more (its folder's mark came off while a model
    /// read it, so the guard it was read with is in no folder now), or a
    /// folder that cannot be found on either path, answers no: when in
    /// doubt the copy takes a mark of its own.
    fn guarded_alike(&self, source: &str, copy: &qn_store::NoteRow) -> Result<bool> {
        let source = match self.store.note(source) {
            Ok(row) => row,
            Err(qn_store::StoreError::NotFound(_)) => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        let folders = self.store.folders()?;
        let by_id: std::collections::HashMap<&str, &qn_store::Folder> =
            folders.iter().map(|f| (f.id.as_str(), f)).collect();
        // The marked folders on the way from `start` up to the root, or
        // none when the way breaks (or loops, which the store never makes).
        let marks = |start: Option<&str>| {
            let mut marks = Vec::new();
            let mut at = start;
            let mut steps = 0;
            while let Some(id) = at {
                let folder = by_id.get(id)?;
                steps += 1;
                if steps > by_id.len() {
                    return None;
                }
                if folder.sensitive {
                    marks.push(folder.id.as_str());
                }
                at = folder.parent_id.as_deref();
            }
            Some(marks)
        };
        Ok(
            match (
                marks(source.folder_id.as_deref()),
                marks(copy.folder_id.as_deref()),
            ) {
                (Some(theirs), Some(ours)) => {
                    !theirs.is_empty() && theirs.iter().all(|f| ours.contains(f))
                }
                _ => false,
            },
        )
    }

    /// Marks folder `id` sensitive, or takes its mark off: every note in
    /// it, at any depth, is guarded while it holds the mark.
    pub fn set_folder_sensitive(&mut self, id: &str, on: bool) -> Result<Folder> {
        let before = self.require_folder(id)?;
        let mut f = before.clone();
        f.sensitive = on;
        self.save_folder(&f, Some(&before))?;
        Ok(f)
    }

    /// Whether note `id` is guarded: its own mark or a marked folder above
    /// it, at any depth.
    pub fn note_guarded(&self, id: &str) -> Result<bool> {
        Ok(self.store.note(id)?.guarded)
    }

    /// [`Workspace::note_guarded`] for a note that may be gone, deleted for
    /// good since a conversation cited it (phase 20, 8b2). A gone note
    /// counts as guarded: whether it was cannot be read any more, and an
    /// answer still naming it was not rewritten yet (that rewrite can fail
    /// and wait for later), so its words may still be the note's. Like a
    /// letter from someone who moved away: it stays sealed until you know.
    /// Any other failure to read it is an error.
    pub fn note_guarded_or_gone(&self, id: &str) -> Result<bool> {
        match self.store.note(id) {
            Ok(row) => Ok(row.guarded),
            Err(qn_store::StoreError::NotFound(_)) => Ok(true),
            Err(e) => Err(e.into()),
        }
    }

    /// The note that file `id` belongs to.
    pub fn attachment_owner(&self, id: &str) -> Result<String> {
        Ok(self.store.attachment(id)?.note_id)
    }

    /// Whether attachment `id` belongs to a guarded note: a guarded note's
    /// files open under the same guard as its text.
    pub fn attachment_guarded(&self, id: &str) -> Result<bool> {
        self.note_guarded(&self.attachment_owner(id)?)
    }

    /// [`Workspace::attachment_guarded`] for a file that may be gone since
    /// a model read it (phase 20, 8b2): a gone file counts as guarded, as
    /// a gone note does ([`Workspace::note_guarded_or_gone`]).
    pub fn attachment_guarded_or_gone(&self, id: &str) -> Result<bool> {
        match self.store.attachment(id) {
            Ok(row) => self.note_guarded_or_gone(&row.note_id),
            Err(qn_store::StoreError::NotFound(_)) => Ok(true),
            Err(e) => Err(e.into()),
        }
    }

    /// Whether folder `id` guards its notes: its own mark or a marked
    /// folder above it.
    pub fn folder_guarded(&self, id: &str) -> Result<bool> {
        Ok(self.store.guarded_folders()?.contains(id))
    }

    /// Whether moving note `id` into `folder` (`None` for the root) would
    /// leave it open: it is guarded now, has no mark of its own, and the
    /// folder it goes to guards nothing.
    pub fn move_opens(&self, id: &str, folder: Option<&str>) -> Result<bool> {
        let row = self.store.note(id)?;
        if !row.guarded || row.sensitive {
            return Ok(false);
        }
        let to = match folder {
            Some(f) => self.store.guarded_folders()?.contains(f),
            None => false,
        };
        Ok(!to)
    }

    /// Asks the vault's password again, as the door does (see
    /// [`PasswordAsk::confirm`]).
    pub fn confirm_password(&self, password: &str) -> Result<()> {
        self.password_ask().confirm(password)
    }

    /// What asking the password again needs, taken from this open vault,
    /// so the slow part can run after the vault is let go.
    pub fn password_ask(&self) -> PasswordAsk {
        PasswordAsk {
            dir: self.dir.clone(),
            header: self.header.clone(),
        }
    }
}

/// The vault's password asked again, apart from the open vault: deriving
/// a key from a password takes a second or more, and the app must not
/// hold every other command up meanwhile.
pub struct PasswordAsk {
    /// The vault's folder.
    dir: PathBuf,
    /// The header the open vault was unlocked with.
    header: VaultHeader,
}

impl PasswordAsk {
    /// Checks `password`: a wrong one counts toward the same wait as at the
    /// door (see [`crate::wait_after`]) and, while that wait runs, every
    /// try fails with [`CoreError::TooManyAttempts`] without deriving a
    /// key. The key derived to check it is dropped (and wiped) at once.
    pub fn confirm(&self, password: &str) -> Result<()> {
        let _turn = crate::guard::turn();
        crate::guard::check(&self.dir)?;
        // The header on disk, not the open vault's copy: the password may
        // have been changed through another handle on the same folder.
        let header = header_since(&self.dir, &self.header)?;
        crate::guard::guess(
            &self.dir,
            Vault::unlock(&header, password, 0),
            CoreError::WrongPassword,
        )
        .map(drop)
    }

    /// Whether `ws` is the vault this was taken from: the one open may have
    /// changed while the password was checked.
    pub fn is_for(&self, ws: &Workspace) -> bool {
        ws.dir == self.dir && ws.header.vault_id == self.header.vault_id
    }
}

#[cfg(test)]
mod tests {
    use crate::attachment::tests::{PASSWORD, ws};
    use crate::{CoreError, NoteKind, Workspace};

    /// Carries every change of `from`'s manifest to `to`, as a sync does.
    /// Two devices of one vault that both know a folder marked sensitive.
    /// The folders on disk are returned so they live as long as the test.
    fn two_devices_with_a_guarded_folder()
    -> ([tempfile::TempDir; 2], Workspace, Workspace, crate::Folder) {
        let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut a, mut b) = (ws(da.path()), ws(db.path()));
        let top = a.create_folder("Pacientes", None).unwrap();
        a.set_folder_sensitive(&top.id, true).unwrap();
        carry(&a, &mut b);
        ([da, db], a, b, top)
    }

    fn carry(from: &Workspace, to: &mut Workspace) {
        to.manifest
            .import(&from.manifest.export_all().unwrap())
            .unwrap();
        to.project_manifest().unwrap();
    }

    #[test]
    fn a_marked_note_is_guarded_and_its_text_stays_out_of_the_list() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let n = w
            .create_text_note(None, "# Paciente\nexame alterado")
            .unwrap();
        assert!(!n.guarded);
        let open = w.notes(None).unwrap();
        assert!(!open[0].excerpt.is_empty(), "{open:?}");

        let s = w.set_note_sensitive(&n.id, true).unwrap();
        assert!(s.sensitive && s.guarded);
        assert!(s.excerpt.is_empty());
        assert!(w.note_guarded(&n.id).unwrap());
        let listed = w.notes(None).unwrap();
        assert_eq!(listed[0].excerpt, "", "{listed:?}");
        // A change stored afterwards returns a summary without text too.
        let edited = w.set_note_text(&n.id, "# Paciente\nnovo exame").unwrap();
        assert!(edited.guarded && edited.excerpt.is_empty());

        let off = w.set_note_sensitive(&n.id, false).unwrap();
        assert!(!off.sensitive && !off.guarded);
        assert!(!off.excerpt.is_empty());
    }

    #[test]
    fn a_marked_folder_guards_every_note_below_it() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let top = w.create_folder("Pacientes", None).unwrap();
        let mid = w.create_folder("2026", Some(&top.id)).unwrap();
        let low = w.create_folder("Dezembro", Some(&mid.id)).unwrap();
        let deep = w.create_note(Some(&low.id), NoteKind::Doc).unwrap();
        let loose = w.create_note(None, NoteKind::Doc).unwrap();
        assert!(!w.note_guarded(&deep.id).unwrap());

        let f = w.set_folder_sensitive(&mid.id, true).unwrap();
        assert!(f.sensitive);
        assert!(w.note_guarded(&deep.id).unwrap());
        assert!(!w.note_guarded(&loose.id).unwrap());
        assert!(w.folder_guarded(&low.id).unwrap());
        assert!(w.folder_guarded(&mid.id).unwrap());
        assert!(!w.folder_guarded(&top.id).unwrap());
        assert!(
            w.folders()
                .unwrap()
                .iter()
                .any(|x| x.id == mid.id && x.sensitive)
        );

        // Moving the note out takes the folder's guard away; moving it
        // back brings it again.
        w.rename_note_folder(&deep.id, None).unwrap();
        assert!(!w.note_guarded(&deep.id).unwrap());
        let back = w.rename_note_folder(&deep.id, Some(&low.id)).unwrap();
        assert!(back.guarded && back.excerpt.is_empty());

        // Moving the whole folder out of the marked one does the same.
        w.move_folder(&low.id, None).unwrap();
        assert!(!w.note_guarded(&deep.id).unwrap());
        assert!(!w.folder_guarded(&low.id).unwrap());
    }

    #[test]
    fn the_changes_that_would_leave_a_note_open_are_named() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let top = w.create_folder("Pacientes", None).unwrap();
        let sub = w.create_folder("Exames", Some(&top.id)).unwrap();
        let other = w.create_folder("Outra", None).unwrap();
        let inside = w.create_note(Some(&sub.id), NoteKind::Doc).unwrap();
        let own = w.create_note(Some(&sub.id), NoteKind::Doc).unwrap();
        w.set_note_sensitive(&own.id, true).unwrap();

        // Nothing is guarded by a folder yet.
        assert!(!w.move_opens(&inside.id, None).unwrap());
        w.set_folder_sensitive(&top.id, true).unwrap();

        // A note guarded only by its folder opens when it leaves for an
        // unguarded place, and not when it goes to another guarded one.
        assert!(w.move_opens(&inside.id, None).unwrap());
        assert!(w.move_opens(&inside.id, Some(&other.id)).unwrap());
        assert!(!w.move_opens(&inside.id, Some(&top.id)).unwrap());
        // A note with its own mark keeps it wherever it goes.
        assert!(!w.move_opens(&own.id, None).unwrap());

        assert!(w.move_opens("nope", None).is_err());
    }

    #[test]
    fn deleting_a_guarded_folder_keeps_its_notes_guarded_on_every_device() {
        let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut a, mut b) = (ws(da.path()), ws(db.path()));
        let top = a.create_folder("Pacientes", None).unwrap();
        let sub = a.create_folder("Exames", Some(&top.id)).unwrap();
        let direct = a.create_note(Some(&top.id), NoteKind::Doc).unwrap();
        let below = a.create_note(Some(&sub.id), NoteKind::Doc).unwrap();
        a.set_folder_sensitive(&top.id, true).unwrap();
        carry(&a, &mut b);
        assert!(b.note_guarded(&direct.id).unwrap());
        assert!(b.note_guarded(&below.id).unwrap());

        a.delete_folder(&top.id).unwrap();
        // The note that stood in the folder goes to the root with a mark
        // of its own; the sub-folder moves up carrying the mark.
        let moved = a.store.note(&direct.id).unwrap();
        assert_eq!(moved.folder_id, None);
        assert!(moved.sensitive && moved.guarded);
        assert!(a.note_guarded(&below.id).unwrap());
        assert!(
            a.folders()
                .unwrap()
                .iter()
                .any(|f| f.id == sub.id && f.sensitive)
        );

        carry(&a, &mut b);
        assert!(b.note_guarded(&direct.id).unwrap());
        assert!(b.note_guarded(&below.id).unwrap());
        assert!(b.folders().unwrap().iter().all(|f| f.id != top.id));
    }

    #[test]
    fn the_mark_reaches_another_device_and_comes_off_there_too() {
        let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut a, mut b) = (ws(da.path()), ws(db.path()));
        let f = a.create_folder("Pacientes", None).unwrap();
        let n = a.create_note(None, NoteKind::Doc).unwrap();
        a.set_note_sensitive(&n.id, true).unwrap();
        a.set_folder_sensitive(&f.id, true).unwrap();
        carry(&a, &mut b);
        assert!(b.note_guarded(&n.id).unwrap());
        assert!(
            b.folders()
                .unwrap()
                .iter()
                .any(|x| x.id == f.id && x.sensitive)
        );

        // A change of another field on the other device keeps the mark.
        b.set_pinned(&n.id, true).unwrap();
        carry(&b, &mut a);
        assert!(a.note_guarded(&n.id).unwrap());

        a.set_note_sensitive(&n.id, false).unwrap();
        a.set_folder_sensitive(&f.id, false).unwrap();
        carry(&a, &mut b);
        assert!(!b.note_guarded(&n.id).unwrap());
        assert!(
            b.folders()
                .unwrap()
                .iter()
                .any(|x| x.id == f.id && !x.sensitive)
        );
    }

    #[test]
    fn a_guarded_note_s_files_are_guarded_too() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        let png = qn_imagem::encode(&qn_imagem::Image::filled(4, 4, [9, 9, 9]).unwrap()).unwrap();
        let id = match w.attach_image(&n.id, "exame.png", &png).unwrap() {
            crate::PdfAdded::Kept { attachment, .. } => attachment.id,
            other => panic!("expected Kept, got {other:?}"),
        };
        assert!(!w.attachment_guarded(&id).unwrap());
        assert!(!w.attachment_guarded_or_gone(&id).unwrap());
        assert!(!w.note_guarded_or_gone(&n.id).unwrap());
        w.set_note_sensitive(&n.id, true).unwrap();
        assert!(w.attachment_guarded(&id).unwrap());
        assert!(w.attachment_guarded_or_gone(&id).unwrap());
        assert!(w.attachment_guarded("nope").is_err());
        // Gone, they count as guarded: whether they were cannot be read.
        assert!(w.attachment_guarded_or_gone("nope").unwrap());
        assert!(w.note_guarded_or_gone("nope").unwrap());
    }

    #[test]
    fn the_password_is_asked_again_and_a_wrong_one_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let w = ws(d.path());
        w.confirm_password(PASSWORD).unwrap();
        assert!(matches!(
            w.confirm_password("outra-senha-longa"),
            Err(CoreError::WrongPassword)
        ));
    }

    #[test]
    fn a_note_put_in_a_guarded_folder_deleted_elsewhere_stays_guarded() {
        let (_dirs, mut a, mut b, top) = two_devices_with_a_guarded_folder();
        // Device B, offline, puts a note and a folder in it; device A
        // deletes it meanwhile.
        let n = b.create_note(Some(&top.id), NoteKind::Doc).unwrap();
        let sub = b.create_folder("Novos", Some(&top.id)).unwrap();
        let inner = b.create_note(Some(&sub.id), NoteKind::Doc).unwrap();
        a.delete_folder(&top.id).unwrap();

        carry(&a, &mut b);
        carry(&b, &mut a);
        for (side, w) in [("A", &a), ("B", &b)] {
            for id in [&n.id, &inner.id] {
                assert!(w.note_guarded(id).unwrap(), "{side}: {id} opened");
            }
            assert!(w.folder_guarded(&sub.id).unwrap(), "{side}: folder opened");
            assert_eq!(w.store.note(&n.id).unwrap().folder_id, None, "{side}");
        }
    }

    #[test]
    fn a_guarded_folder_deleted_by_an_older_version_keeps_its_notes_guarded() {
        let (_dirs, mut a, mut b, top) = two_devices_with_a_guarded_folder();
        let n = b.create_note(Some(&top.id), NoteKind::Doc).unwrap();
        // Device A deletes it as a version before the mark would: without
        // saying it was guarded.
        a.delete_folder(&top.id).unwrap();
        a.manifest.forget_guarded_gone(&top.id).unwrap();
        assert!(!a.manifest.guarded_gone().contains(&top.id));

        carry(&a, &mut b);
        // B knew the folder was guarded, so its note keeps the guard.
        assert!(b.note_guarded(&n.id).unwrap());
        assert_eq!(b.store.note(&n.id).unwrap().folder_id, None);
        // And keeps it past the next change from A, which projects the
        // manifest again once the folder is gone from B's tables too.
        a.create_folder("Outra", None).unwrap();
        carry(&a, &mut b);
        assert!(b.note_guarded(&n.id).unwrap(), "guard lost on reprojection");
        // B said so in the manifest, so A learns it as well.
        assert!(b.manifest.guarded_gone().contains(&top.id));
        carry(&b, &mut a);
        assert!(a.note_guarded(&n.id).unwrap());
    }

    #[test]
    fn marks_kept_in_the_manifest_by_an_older_version_reach_the_store() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let f = w.create_folder("Pacientes", None).unwrap();
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_sensitive(&n.id, true).unwrap();
        w.set_folder_sensitive(&f.id, true).unwrap();
        // As a vault an older version kept: the manifest holds the marks,
        // the rows migration 24 added start without them.
        let mut row = w.store.note(&n.id).unwrap();
        row.sensitive = false;
        w.store.put_note(&row).unwrap();
        let mut folder = w.store.folders().unwrap().remove(0);
        folder.sensitive = false;
        w.store.put_folder(&folder).unwrap();
        w.store.delete_meta(super::MARKS_FROM_MANIFEST).unwrap();
        assert!(!w.note_guarded(&n.id).unwrap());
        drop(w);

        let w = Workspace::unlock(d.path(), PASSWORD).unwrap();
        assert!(w.note_guarded(&n.id).unwrap());
        assert!(w.folder_guarded(&f.id).unwrap());
    }

    #[test]
    fn a_note_that_cannot_be_read_stops_the_copy_of_the_marks_until_it_can() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_sensitive(&n.id, true).unwrap();
        let mut row = w.store.note(&n.id).unwrap();
        row.sensitive = false;
        w.store.put_note(&row).unwrap();
        w.store.delete_meta(super::MARKS_FROM_MANIFEST).unwrap();
        // The row is there but cannot be read: a failure, not a missing note.
        let pinned = |v: &str| format!("UPDATE notes SET pinned = {v} WHERE id = '{}'", n.id);
        w.store.run_sql_for_tests(&pinned("'x'")).unwrap();
        assert!(w.marks_from_manifest().is_err());
        assert!(
            w.store.meta(super::MARKS_FROM_MANIFEST).unwrap().is_none(),
            "copy taken as done"
        );

        // Readable again, the next try copies the mark.
        w.store.run_sql_for_tests(&pinned("0")).unwrap();
        w.marks_from_manifest().unwrap();
        assert!(w.note_guarded(&n.id).unwrap());
    }

    #[test]
    fn an_outline_made_from_a_marked_map_is_marked() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let map = w.create_note(None, NoteKind::Mindmap).unwrap();
        w.set_note_sensitive(&map.id, true).unwrap();
        let copy = w.mindmap_to_note(&map.id).unwrap();
        assert!(copy.sensitive && copy.guarded, "{copy:?}");
        assert_eq!(copy.excerpt, "");

        // An unmarked map makes an unmarked note, as before.
        let plain = w.create_note(None, NoteKind::Mindmap).unwrap();
        assert!(!w.mindmap_to_note(&plain.id).unwrap().sensitive);
    }

    #[test]
    fn a_copy_left_behind_by_a_note_moved_to_a_marked_folder_is_marked() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let marked = w.create_folder("Pacientes", None).unwrap();
        w.set_folder_sensitive(&marked.id, true).unwrap();

        // Same marked folder: guarded already, no mark of its own.
        let inside = w.create_note(Some(&marked.id), NoteKind::Doc).unwrap();
        let twin = w.create_note(Some(&marked.id), NoteKind::Doc).unwrap();
        w.mark_like(&inside.id, &twin.id).unwrap();
        assert!(w.note_guarded(&twin.id).unwrap());
        assert!(!w.store.note(&twin.id).unwrap().sensitive);

        // The source moved to the marked folder while its copy was made
        // in the open one it left: the copy gets the mark.
        let source = w.create_note(None, NoteKind::Doc).unwrap();
        let copy = w.create_note(None, NoteKind::Doc).unwrap();
        w.rename_note_folder(&source.id, Some(&marked.id)).unwrap();
        w.mark_like(&source.id, &copy.id).unwrap();
        assert!(w.note_guarded(&copy.id).unwrap());

        // An open source makes an open copy, as before.
        let plain = w.create_note(None, NoteKind::Doc).unwrap();
        let plain_copy = w.create_note(None, NoteKind::Doc).unwrap();
        w.mark_like(&plain.id, &plain_copy.id).unwrap();
        assert!(!w.note_guarded(&plain_copy.id).unwrap());

        // A source with a mark of its own passes it on even inside the
        // marked folder: unmarking the folder leaves both guarded.
        let own = w.create_note(Some(&marked.id), NoteKind::Doc).unwrap();
        w.set_note_sensitive(&own.id, true).unwrap();
        let own_copy = w.create_note(Some(&marked.id), NoteKind::Doc).unwrap();
        w.mark_like(&own.id, &own_copy.id).unwrap();
        w.set_folder_sensitive(&marked.id, false).unwrap();
        assert!(w.note_guarded(&own_copy.id).unwrap());
        // The folder-only twin opens with its source, as before.
        assert!(!w.note_guarded(&twin.id).unwrap());
        assert!(!w.note_guarded(&inside.id).unwrap());
    }

    #[test]
    fn a_copy_left_in_one_marked_folder_by_a_note_moved_to_another_is_marked() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let a = w.create_folder("Pacientes", None).unwrap();
        let b = w.create_folder("Pesquisa", None).unwrap();
        w.set_folder_sensitive(&a.id, true).unwrap();
        w.set_folder_sensitive(&b.id, true).unwrap();

        // Read in A, moved to B while the copy was made in A: unmarking A
        // must not open the copy while B still guards the source.
        let source = w.create_note(Some(&a.id), NoteKind::Doc).unwrap();
        let copy = w.create_note(Some(&a.id), NoteKind::Doc).unwrap();
        w.rename_note_folder(&source.id, Some(&b.id)).unwrap();
        w.mark_like(&source.id, &copy.id).unwrap();
        w.set_folder_sensitive(&a.id, false).unwrap();
        assert!(w.note_guarded(&source.id).unwrap());
        assert!(w.note_guarded(&copy.id).unwrap(), "the copy opened");

        // A source guarded by a marked folder inside another passes its
        // mark to a copy only the outer one guards; a copy beside it, under
        // both marks, needs none.
        w.set_folder_sensitive(&a.id, true).unwrap();
        let inner = w.create_folder("Casos", Some(&a.id)).unwrap();
        w.set_folder_sensitive(&inner.id, true).unwrap();
        let deep = w.create_note(Some(&inner.id), NoteKind::Doc).unwrap();
        let outer_copy = w.create_note(Some(&a.id), NoteKind::Doc).unwrap();
        w.mark_like(&deep.id, &outer_copy.id).unwrap();
        assert!(w.store.note(&outer_copy.id).unwrap().sensitive);
        let beside = w.create_note(Some(&inner.id), NoteKind::Doc).unwrap();
        w.mark_like(&deep.id, &beside.id).unwrap();
        assert!(!w.store.note(&beside.id).unwrap().sensitive);
        // And a copy whose source is gone takes a mark when in doubt.
        let gone = w.create_note(Some(&a.id), NoteKind::Doc).unwrap();
        let left = w.create_note(Some(&a.id), NoteKind::Doc).unwrap();
        w.trash_note(&gone.id).unwrap();
        w.purge_note(&gone.id).unwrap();
        w.keep_mark(&left.id, &gone.id, false, true).unwrap();
        assert!(w.store.note(&left.id).unwrap().sensitive);
    }

    /// A source read as guarded by its folder, whose folder's mark came off
    /// while a model read it, gives a copy guarded by an unrelated marked
    /// folder a mark of its own: the copy's folder shares no guard with the
    /// source, so taking its mark off must not open the copy.
    #[test]
    fn a_copy_guarded_elsewhere_keeps_the_guard_its_source_was_read_with() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let f = w.create_folder("Pacientes", None).unwrap();
        let g = w.create_folder("Quadros", None).unwrap();
        w.set_folder_sensitive(&f.id, true).unwrap();
        w.set_folder_sensitive(&g.id, true).unwrap();
        let source = w.create_note(Some(&f.id), NoteKind::Doc).unwrap();
        let copy = w.create_note(Some(&g.id), NoteKind::Doc).unwrap();
        // Read guarded; F's mark comes off before the copy is marked.
        w.set_folder_sensitive(&f.id, false).unwrap();
        w.keep_mark(&copy.id, &source.id, false, true).unwrap();
        assert!(
            w.store.note(&copy.id).unwrap().sensitive,
            "the copy leans on G alone"
        );
        w.set_folder_sensitive(&g.id, false).unwrap();
        assert!(w.note_guarded(&copy.id).unwrap());
    }

    #[test]
    fn the_password_is_checked_apart_from_the_vault() {
        let (d, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let w = ws(d.path());
        let ask = w.password_ask();
        assert!(matches!(
            ask.confirm("outra-senha-longa"),
            Err(CoreError::WrongPassword)
        ));
        ask.confirm(PASSWORD).unwrap();
        assert!(ask.is_for(&w));
        assert!(!ask.is_for(&ws(other.path())), "another vault is not it");
    }
}
