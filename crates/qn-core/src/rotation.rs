//! Changing the vault's whole key tree (finding 8 in
//! `docs/MODELO-DE-AMEACAS.md`): a new Master Key, and with it a new
//! identity, a new database key, every note and file key wrapped again,
//! and a new recovery phrase. The password stays.
//!
//! It runs in two steps, so the new phrase is written down before anything
//! depends on it. [`Workspace::begin_master_rotation`] checks the password,
//! makes the new header and keeps it beside the vault as
//! `vault.json.next`, and returns the new phrase to show once. Nothing
//! else changes yet. [`Workspace::confirm_master_rotation`] takes the
//! phrase typed back, which proves it was written down and is the only
//! thing that opens that header besides the password, and moves the vault
//! over.
//!
//! The move is built so that a power cut at any moment leaves a vault that
//! opens. The database is copied to `notes.db.next` under the new key and
//! every wrap is redone inside the copy; the original is not touched. The
//! copy then takes the original's place in one rename, which is the moment
//! the change is made, and the new header takes the old one's place right
//! after. A vault found between the two renames is finished at the next
//! unlock: the old header still opens with the password, the database no
//! longer opens with its key, and `vault.json.next` does (see
//! [`settle`]). A vault found before the first rename opens as it was, and
//! the change that was under way is dropped: its phrase opens nothing.
//!
//! A vault that has synced is refused for now: its account on the server
//! is derived from the old identity, and moving it to a new account comes
//! with the next part of this change.

use std::path::Path;

use qn_crypto::{
    CryptoError, Identity, MasterKey, RecoveryPhrase, Vault, VaultHeader, WrappedAssetKey,
    WrappedNoteKey,
};
use qn_store::{Store, StoreError};

use crate::workspace::{DB_FILE, Written, read_header, stored_manifest, sync_folder, write_header};
use crate::{CoreError, Result, Workspace};

/// The new header while a change of keys waits for its phrase.
pub(crate) const HEADER_NEXT: &str = "vault.json.next";
/// The database copy under the new key, until it takes the original's place.
pub(crate) const DB_NEXT: &str = "notes.db.next";

/// What [`settle`] found beside the vault.
pub(crate) struct Settled {
    pub header: VaultHeader,
    pub mk: MasterKey,
}

impl Workspace {
    /// Starts changing the vault's whole key tree: checks the password,
    /// makes the new header and keeps it beside the vault, and returns the
    /// new recovery phrase. Show it once; nothing has changed yet, and
    /// [`Workspace::confirm_master_rotation`] with the phrase typed back
    /// makes the change. Starting again replaces a change not yet
    /// confirmed, whose phrase then opens nothing.
    ///
    /// Asks for the password even though the vault is open, like changing
    /// it (ASVS 2.1.6); wrong answers count toward the same wait as at the
    /// door.
    pub fn begin_master_rotation(&mut self, password: &str) -> Result<RecoveryPhrase> {
        self.refuse_synced_vault()?;
        let _turn = crate::guard::turn();
        crate::guard::check(&self.dir)?;
        let base = self.current_header()?;
        let (next, _mk, phrase) = match Vault::rotate_master(&base, &self.mk, password) {
            Ok(made) => {
                crate::guard::succeeded(&self.dir);
                made
            }
            Err(CryptoError::Decrypt) => {
                crate::guard::failed(&self.dir);
                return Err(CoreError::WrongPassword);
            }
            Err(other) => return Err(other.into()),
        };
        remove_if_there(&self.dir.join(DB_NEXT))?;
        write_file(&self.dir, HEADER_NEXT, &serde_json::to_vec_pretty(&next)?)?;
        Ok(phrase)
    }

    /// Whether a change of keys waits for its phrase.
    pub fn master_rotation_pending(&self) -> bool {
        self.dir.join(HEADER_NEXT).is_file()
    }

    /// Drops a change of keys not yet confirmed: its phrase opens nothing.
    pub fn cancel_master_rotation(&mut self) -> Result<()> {
        remove_if_there(&self.dir.join(HEADER_NEXT))?;
        remove_if_there(&self.dir.join(DB_NEXT))?;
        let _ = sync_folder(&self.dir);
        Ok(())
    }

    /// Makes the change of keys started by
    /// [`Workspace::begin_master_rotation`], given its phrase typed back.
    /// A phrase that does not open the new header is refused (and counts
    /// toward the wait, like any phrase at the door) and nothing changes.
    ///
    /// Once this returns, the vault opens with the same password and the
    /// new phrase, the old phrase opens nothing here, and every key below
    /// the Master Key is new. If it fails before the database copy takes
    /// the original's place, the vault is as it was and the change can be
    /// confirmed again; after that point, the next unlock finishes it.
    pub fn confirm_master_rotation(&mut self, phrase: &str) -> Result<()> {
        self.refuse_synced_vault()?;
        let next_path = self.dir.join(HEADER_NEXT);
        if !next_path.is_file() {
            return Err(CoreError::Invalid(
                "no change of keys is waiting; start it again".into(),
            ));
        }
        let next: VaultHeader = serde_json::from_slice(&std::fs::read(&next_path)?)?;
        let phrase = RecoveryPhrase::parse(phrase).map_err(|_| CoreError::WrongRecoveryPhrase)?;
        let new_mk = {
            let _turn = crate::guard::turn();
            crate::guard::check(&self.dir)?;
            match Vault::recover(&next, &phrase, 0) {
                Ok(mk) => {
                    crate::guard::succeeded(&self.dir);
                    mk
                }
                Err(CryptoError::Decrypt) => {
                    crate::guard::failed(&self.dir);
                    return Err(CoreError::WrongRecoveryPhrase);
                }
                Err(other) => return Err(other.into()),
            }
        };
        // The new header was built on the one in use when the change began.
        // If the password changed since, it carries the old one: start over.
        let base = self.current_header()?;
        if next.vault_id != base.vault_id || next.generation != base.generation + 1 {
            self.cancel_master_rotation()?;
            return Err(CoreError::Invalid(
                "the vault changed after the change of keys began; start it again".into(),
            ));
        }
        self.build_rekeyed_copy(&next, &new_mk)?;
        self.swap_in(next, new_mk)
    }

    /// A vault that has ever synced keeps an account on the server derived
    /// from the old identity; moving it comes with the next part.
    fn refuse_synced_vault(&self) -> Result<()> {
        if self.store.meta("device_key")?.is_some() {
            return Err(CoreError::Invalid(
                "this vault has synced: changing its keys also moves it to a new account on the server, which this version cannot do yet"
                    .into(),
            ));
        }
        Ok(())
    }

    /// Copies the database to `notes.db.next` under the new key and redoes
    /// every wrap inside the copy: the note keys, the file keys, and the
    /// manifest's copies of both with the files' keyed names. The original
    /// database is not touched; a failure removes the copy.
    fn build_rekeyed_copy(&mut self, next: &VaultHeader, new_mk: &MasterKey) -> Result<()> {
        let copy_path = self.dir.join(DB_NEXT);
        remove_if_there(&copy_path)?;
        let built = (|| -> Result<()> {
            self.store
                .export_rekeyed(&copy_path, &new_mk.database_key())?;
            let mut copy = Store::open(&copy_path, &new_mk.database_key())?;
            let old_mk = &self.mk;
            copy.transaction(|st| {
                for (note_id, version, raw) in st.all_note_keys()? {
                    let wrapped: WrappedNoteKey = serde_json::from_slice(&raw)
                        .map_err(|e| StoreError::Invalid(format!("note key: {e}")))?;
                    let key = wrapped
                        .unwrap(old_mk)
                        .map_err(|e| StoreError::Invalid(format!("note key: {e}")))?;
                    let again = key
                        .wrap(new_mk, &note_id)
                        .map_err(|e| StoreError::Invalid(format!("note key: {e}")))?;
                    let bytes = serde_json::to_vec(&again)
                        .map_err(|e| StoreError::Invalid(format!("note key: {e}")))?;
                    st.put_note_key(&note_id, version, &bytes)?;
                }
                for row in st.all_attachments()? {
                    let wrapped: WrappedAssetKey = serde_json::from_slice(&row.key)
                        .map_err(|e| StoreError::Invalid(format!("file key: {e}")))?;
                    let key = wrapped
                        .unwrap(old_mk)
                        .map_err(|e| StoreError::Invalid(format!("file key: {e}")))?;
                    let again = key
                        .wrap(new_mk, &row.id)
                        .map_err(|e| StoreError::Invalid(format!("file key: {e}")))?;
                    let bytes = serde_json::to_vec(&again)
                        .map_err(|e| StoreError::Invalid(format!("file key: {e}")))?;
                    st.set_attachment_key(&row.id, &bytes)?;
                }
                st.set_meta("seen_generation", &next.generation.to_be_bytes())
            })?;
            // The manifest lists each note's and file's key and the file's
            // keyed name: written again from the copy, under the new key.
            // For this the handle works on the copy for a moment, and goes
            // back to the original whatever happens.
            let copy_manifest = stored_manifest(&copy, self.peer)?;
            let original = std::mem::replace(&mut self.store, copy);
            let old_mk = std::mem::replace(&mut self.mk, new_mk.clone());
            let manifest = std::mem::replace(&mut self.manifest, copy_manifest);
            let stale = self.manifest_stale;
            let rewritten = self.rewrite_manifest_keys();
            let copy = std::mem::replace(&mut self.store, original);
            self.mk = old_mk;
            self.manifest = manifest;
            self.manifest_stale = stale;
            drop(copy);
            rewritten?;
            std::fs::File::open(&copy_path)?.sync_all()?;
            Ok(())
        })();
        if built.is_err() {
            let _ = std::fs::remove_file(&copy_path);
            self.manifest_stale = true;
            let _ = self.reload_manifest();
        }
        built
    }

    /// Puts each stored note and file into the manifest again, so its key
    /// and keyed name are the ones the store holds now.
    fn rewrite_manifest_keys(&mut self) -> Result<()> {
        self.manifest_stale = false;
        let notes = self.store.all_note_ids()?;
        let files = self.store.all_attachments()?;
        self.write_manifest(|ws, m| {
            for id in &notes {
                m.put_note(&ws.manifest_note(id)?)?;
            }
            for row in &files {
                m.put_attachment(&ws.manifest_attachment(row)?)?;
            }
            Ok(())
        })
    }

    /// The copy takes the original's place, then the new header the old
    /// one's, and the handle carries on with the new keys.
    fn swap_in(&mut self, next: VaultHeader, new_mk: MasterKey) -> Result<()> {
        let db_path = self.dir.join(DB_FILE);
        let copy_path = self.dir.join(DB_NEXT);
        // The original closes first: nothing may write to it once the copy
        // is made, and its journal must not outlive it beside the copy.
        // Until a real database is open again the handle holds a stand-in
        // that refuses every write, so nothing can be written and lost.
        let original = std::mem::replace(&mut self.store, Store::closed()?);
        drop(original);
        // The moment of the change is the rename: from there on the
        // database opens only with the new key, and the next unlock
        // finishes what is left. Any failure before it leaves the vault as
        // it was, and the handle goes back to the original.
        let moved = (|| -> Result<()> {
            for side in ["-wal", "-shm"] {
                remove_if_there(&self.dir.join(format!("{DB_FILE}{side}")))?;
            }
            std::fs::rename(&copy_path, &db_path)?;
            Ok(())
        })();
        if let Err(e) = moved {
            return match Store::open(&db_path, &self.mk.database_key()) {
                Ok(store) => {
                    self.store = store;
                    Err(e)
                }
                Err(_) => Err(lock_and_open_again()),
            };
        }
        let _ = sync_folder(&self.dir);
        // The handle carries on with the new keys before the header moves:
        // the header in memory is the new one, so a password change made
        // before the header on disk caught up is refused (`current_header`
        // sees an older generation), never built on the old header.
        self.store = match Store::open(&db_path, &new_mk.database_key()) {
            Ok(store) => store,
            Err(_) => return Err(lock_and_open_again()),
        };
        self.identity = Identity::from_master(&new_mk);
        self.mk = new_mk;
        self.header = next.clone();
        self.docs.clear();
        self.manifest = stored_manifest(&self.store, self.peer)?;
        self.manifest_stale = false;
        // The change is made. A header that could not move yet is moved by
        // the next unlock, which finds the new one still beside it.
        let written = match finish(&self.dir, &next) {
            Ok(w) => w,
            Err(e) => {
                eprintln!(
                    "Quark Notes: the vault's keys changed, but its new header could not be put in place yet ({e}); the next unlock does it"
                );
                Written::Unconfirmed
            }
        };
        self.remember_generation(written);
        Ok(())
    }
}

/// Settles a change of keys found beside the vault at unlock. `header` and
/// `mk` are what the person's password or phrase opened; `open_next` opens
/// the new header with the same answer, if it can.
///
/// - Nothing beside the vault: as it is.
/// - The database still opens with `mk`: the change never got past its
///   first rename. What it left is removed and the vault opens as before.
/// - The database opens only with the new header's key: the change was
///   made and only the header was left to move. It moves now.
pub(crate) fn settle(
    dir: &Path,
    header: VaultHeader,
    mk: MasterKey,
    open_next: impl FnOnce(&VaultHeader) -> std::result::Result<MasterKey, CryptoError>,
) -> Result<Settled> {
    let next_path = dir.join(HEADER_NEXT);
    if !next_path.is_file() {
        remove_if_there(&dir.join(DB_NEXT))?;
        return Ok(Settled { header, mk });
    }
    let db_path = dir.join(DB_FILE);
    match Store::open(&db_path, &mk.database_key()) {
        Ok(store) => {
            drop(store);
            remove_if_there(&dir.join(DB_NEXT))?;
            remove_if_there(&next_path)?;
            let _ = sync_folder(dir);
            Ok(Settled { header, mk })
        }
        Err(StoreError::WrongKey) => {
            let next: VaultHeader = serde_json::from_slice(&std::fs::read(&next_path)?)?;
            if next.vault_id != header.vault_id {
                return Err(CoreError::StaleVault);
            }
            let new_mk = open_next(&next).map_err(|e| match e {
                CryptoError::Decrypt => CoreError::Invalid(
                    "the vault's change of keys stopped half way; open it with your password or the new recovery phrase to finish it"
                        .into(),
                ),
                other => other.into(),
            })?;
            drop(Store::open(&db_path, &new_mk.database_key())?);
            finish(dir, &next)?;
            Ok(Settled {
                header: next,
                mk: new_mk,
            })
        }
        Err(other) => Err(other.into()),
    }
}

/// Settles a change of keys when only the new header opened (the person
/// answered with the phrase that came with the change). The database must
/// open with its key: if it still opens with the old one, the change never
/// got past its first rename and the old phrase is the one that opens the
/// vault.
pub(crate) fn settle_from_next(
    dir: &Path,
    next: VaultHeader,
    new_mk: MasterKey,
) -> Result<Settled> {
    match Store::open(&dir.join(DB_FILE), &new_mk.database_key()) {
        Ok(store) => {
            drop(store);
            finish(dir, &next)?;
            Ok(Settled {
                header: next,
                mk: new_mk,
            })
        }
        Err(StoreError::WrongKey) => Err(CoreError::Invalid(
            "the change of keys did not finish, so the new recovery phrase opens nothing yet; use your password or the phrase you had before"
                .into(),
        )),
        Err(other) => Err(other.into()),
    }
}

/// What the handle says when it can no longer open its own database (a
/// disk that failed half way through the change): it must not be used
/// again. The vault itself opens at the next unlock.
fn lock_and_open_again() -> CoreError {
    CoreError::Invalid(
        "the vault's database could not be opened again after its keys changed; lock the vault and open it again"
            .into(),
    )
}

/// Puts the new header in place and removes what the change left beside
/// the vault.
fn finish(dir: &Path, next: &VaultHeader) -> Result<Written> {
    let written = write_header(dir, next)?;
    remove_if_there(&dir.join(HEADER_NEXT))?;
    remove_if_there(&dir.join(DB_NEXT))?;
    let _ = sync_folder(dir);
    Ok(written)
}

/// The header, or the new one a change of keys left beside it, whichever
/// `try_open` opens first: the person may answer with the phrase that
/// came with the change.
pub(crate) fn header_and_next(dir: &Path) -> Result<(VaultHeader, Option<VaultHeader>)> {
    let header = read_header(dir)?;
    let next_path = dir.join(HEADER_NEXT);
    let next = if next_path.is_file() {
        Some(serde_json::from_slice(&std::fs::read(next_path)?)?)
    } else {
        None
    };
    Ok((header, next))
}

fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let tmp = dir.join(format!("{name}.tmp"));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(tmp, dir.join(name))?;
    let _ = sync_folder(dir);
    Ok(())
}

fn remove_if_there(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::{DB_NEXT, HEADER_NEXT};
    use crate::attachment::tests::pdf;
    use crate::{CoreError, NoteKind, PdfAdded, Workspace};
    use qn_crypto::{KdfParams, Vault, VaultHeader, WrappedNoteKey};
    use qn_store::{Store, StoreError};

    const PW: &str = "correct horse battery staple 42";
    const PW2: &str = "another long passphrase here 99";
    const FAST: KdfParams = KdfParams::insecure_fast();

    struct Made {
        note: String,
        file: String,
        bytes: Vec<u8>,
        old_phrase: String,
    }

    fn vault(dir: &std::path::Path) -> (Workspace, Made) {
        let (mut ws, phrase) = Workspace::create(dir, PW, FAST).unwrap();
        let note = ws.create_note(None, NoteKind::Doc).unwrap().id;
        ws.set_note_text(&note, "# Segredo\nTexto que precisa sobreviver")
            .unwrap();
        let bytes = pdf("A title long enough to keep", Some("10.1000/rot"), "r");
        let PdfAdded::Kept { attachment, .. } = ws.add_pdf(None, "a.pdf", &bytes).unwrap() else {
            panic!("the PDF was not kept")
        };
        let made = Made {
            note,
            file: attachment.id,
            bytes,
            old_phrase: phrase.expose().to_owned(),
        };
        (ws, made)
    }

    fn header(dir: &std::path::Path) -> VaultHeader {
        serde_json::from_slice(&std::fs::read(dir.join("vault.json")).unwrap()).unwrap()
    }

    fn assert_reads(ws: &mut Workspace, m: &Made) {
        assert!(ws.read_note(&m.note).unwrap().body.contains("sobreviver"));
        assert_eq!(ws.attachment_file(&m.file).unwrap().1, m.bytes);
    }

    #[test]
    fn the_whole_key_tree_changes_and_everything_still_opens() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        let old_header = header(d.path());
        let old_identity = ws.public_identity();
        let old_db_key = ws.mk.database_key();
        let old_mk = ws.mk.clone();

        assert!(matches!(
            ws.begin_master_rotation(PW2),
            Err(CoreError::WrongPassword)
        ));
        assert!(!ws.master_rotation_pending());
        let phrase = ws.begin_master_rotation(PW).unwrap();
        assert!(ws.master_rotation_pending());
        // Nothing changed yet: the header in use is the old one.
        assert_eq!(header(d.path()), old_header);
        // A phrase that is not the new one changes nothing.
        assert!(matches!(
            ws.confirm_master_rotation(&m.old_phrase),
            Err(CoreError::WrongRecoveryPhrase)
        ));
        assert_eq!(ws.public_identity(), old_identity);
        assert_reads(&mut ws, &m);

        ws.confirm_master_rotation(phrase.expose()).unwrap();
        assert!(!ws.master_rotation_pending());
        assert!(!d.path().join(HEADER_NEXT).exists());
        assert!(!d.path().join(DB_NEXT).exists());
        let new_header = header(d.path());
        assert_eq!(new_header.generation, old_header.generation + 1);
        assert_eq!(new_header.vault_id, old_header.vault_id);
        assert_ne!(ws.public_identity(), old_identity);
        assert_ne!(ws.mk, old_mk);
        assert_reads(&mut ws, &m);
        // Every stored key is wrapped under the new Master Key, none under
        // the old one, and the manifest says the same.
        for (note, _, raw) in ws.store.all_note_keys().unwrap() {
            let w: WrappedNoteKey = serde_json::from_slice(&raw).unwrap();
            assert!(w.unwrap(&ws.mk).is_ok(), "note {note}");
            assert!(w.unwrap(&old_mk).is_err(), "note {note}");
        }
        for n in ws.manifest.notes() {
            let w: WrappedNoteKey = serde_json::from_str(&n.key).unwrap();
            assert!(w.unwrap(&ws.mk).is_ok());
        }
        let listed = ws.manifest.attachments();
        assert_eq!(listed.len(), 1);
        let row = ws.store.all_attachments().unwrap().remove(0);
        assert_eq!(
            listed[0].fingerprint,
            ws.mk.asset_index().fingerprint(&row.sha256)
        );
        assert_ne!(
            listed[0].fingerprint,
            old_mk.asset_index().fingerprint(&row.sha256)
        );
        drop(ws);

        // The database opens only with the new key.
        assert!(matches!(
            Store::open(&d.path().join("notes.db"), &old_db_key),
            Err(StoreError::WrongKey)
        ));
        // Same password; the new phrase opens the vault, the old one no
        // longer does.
        let mut ws = Workspace::unlock(d.path(), PW).unwrap();
        assert_reads(&mut ws, &m);
        drop(ws);
        assert!(matches!(
            Workspace::recover(d.path(), &m.old_phrase, PW2, FAST),
            Err(CoreError::WrongRecoveryPhrase)
        ));
        let mut ws = Workspace::recover(d.path(), phrase.expose(), PW2, FAST).unwrap();
        assert_reads(&mut ws, &m);
        // The old header, put back by someone who kept a copy, is refused.
        drop(ws);
        std::fs::write(
            d.path().join("vault.json"),
            serde_json::to_vec(&old_header).unwrap(),
        )
        .unwrap();
        assert!(Workspace::unlock(d.path(), PW).is_err());
    }

    /// A power cut after the database copy took the original's place and
    /// before the header moved: the next unlock, with the password or the
    /// new phrase, finishes the change. The old phrase cannot.
    #[test]
    fn a_change_cut_after_the_database_moved_is_finished_at_unlock() {
        for answer in ["password", "new phrase", "old phrase"] {
            let d = tempfile::tempdir().unwrap();
            let (mut ws, m) = vault(d.path());
            let old_identity = ws.public_identity();
            let phrase = ws.begin_master_rotation(PW).unwrap();
            let next: VaultHeader =
                serde_json::from_slice(&std::fs::read(d.path().join(HEADER_NEXT)).unwrap())
                    .unwrap();
            let new_mk = Vault::recover(
                &next,
                &qn_crypto::RecoveryPhrase::parse(phrase.expose()).unwrap(),
                0,
            )
            .unwrap();
            ws.build_rekeyed_copy(&next, &new_mk).unwrap();
            drop(ws);
            std::fs::rename(d.path().join(DB_NEXT), d.path().join("notes.db")).unwrap();

            let opened = match answer {
                "password" => Workspace::unlock(d.path(), PW),
                "new phrase" => Workspace::recover(d.path(), phrase.expose(), PW, FAST),
                _ => Workspace::recover(d.path(), &m.old_phrase, PW, FAST),
            };
            if answer == "old phrase" {
                assert!(matches!(opened, Err(CoreError::Invalid(_))), "{opened:?}");
                // Nothing was lost: the password still finishes it.
                let mut ws = Workspace::unlock(d.path(), PW).unwrap();
                assert_reads(&mut ws, &m);
                continue;
            }
            let mut ws = opened.unwrap();
            assert_ne!(ws.public_identity(), old_identity, "{answer}");
            // Recovering also sets the password again, one generation on.
            let now = header(d.path());
            assert!(now.generation >= next.generation);
            assert_eq!(now.recovery_wrap, next.recovery_wrap);
            assert!(!d.path().join(HEADER_NEXT).exists());
            assert_reads(&mut ws, &m);
        }
    }

    /// A power cut before the database copy took the original's place: the
    /// vault opens as it was, what the change left is removed, and its
    /// phrase opens nothing.
    #[test]
    fn a_change_cut_before_the_database_moved_is_dropped() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        let old_identity = ws.public_identity();
        let old_header = header(d.path());
        let phrase = ws.begin_master_rotation(PW).unwrap();
        let next: VaultHeader =
            serde_json::from_slice(&std::fs::read(d.path().join(HEADER_NEXT)).unwrap()).unwrap();
        let new_mk = Vault::recover(
            &next,
            &qn_crypto::RecoveryPhrase::parse(phrase.expose()).unwrap(),
            0,
        )
        .unwrap();
        ws.build_rekeyed_copy(&next, &new_mk).unwrap();
        drop(ws);
        assert!(d.path().join(DB_NEXT).exists());
        // The new phrase cannot open a vault whose change never happened.
        assert!(matches!(
            Workspace::recover(d.path(), phrase.expose(), PW, FAST),
            Err(CoreError::Invalid(_))
        ));
        let mut ws = Workspace::unlock(d.path(), PW).unwrap();
        assert_eq!(ws.public_identity(), old_identity);
        assert_eq!(header(d.path()), old_header);
        assert!(!d.path().join(HEADER_NEXT).exists());
        assert!(!d.path().join(DB_NEXT).exists());
        assert_reads(&mut ws, &m);
        drop(ws);
        assert!(matches!(
            Workspace::recover(d.path(), phrase.expose(), PW, FAST),
            Err(CoreError::WrongRecoveryPhrase)
        ));
        Workspace::recover(d.path(), &m.old_phrase, PW, FAST).unwrap();
    }

    #[test]
    fn a_cancelled_or_restarted_change_leaves_its_phrase_useless() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        let first = ws.begin_master_rotation(PW).unwrap();
        ws.cancel_master_rotation().unwrap();
        assert!(!ws.master_rotation_pending());
        assert!(matches!(
            ws.confirm_master_rotation(first.expose()),
            Err(CoreError::Invalid(_))
        ));
        let second = ws.begin_master_rotation(PW).unwrap();
        let third = ws.begin_master_rotation(PW).unwrap();
        assert!(matches!(
            ws.confirm_master_rotation(second.expose()),
            Err(CoreError::WrongRecoveryPhrase)
        ));
        ws.confirm_master_rotation(third.expose()).unwrap();
        assert_reads(&mut ws, &m);
    }

    /// A password changed after the change began: the new header carries
    /// the old password, so the change is dropped and must start again.
    #[test]
    fn a_password_changed_meanwhile_drops_the_change() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        let phrase = ws.begin_master_rotation(PW).unwrap();
        ws.change_password(PW, PW2, FAST).unwrap();
        assert!(matches!(
            ws.confirm_master_rotation(phrase.expose()),
            Err(CoreError::Invalid(_))
        ));
        assert!(!ws.master_rotation_pending());
        let phrase = ws.begin_master_rotation(PW2).unwrap();
        ws.confirm_master_rotation(phrase.expose()).unwrap();
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), PW2).unwrap();
        assert_reads(&mut ws, &m);
    }

    /// A failure before the copy takes the original's place (here, the
    /// copy is gone) leaves the handle on the original database, which
    /// still takes writes, and the vault as it was.
    #[test]
    fn a_failure_before_the_database_moves_keeps_the_original_in_use() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        let old_identity = ws.public_identity();
        let phrase = ws.begin_master_rotation(PW).unwrap();
        let next: VaultHeader =
            serde_json::from_slice(&std::fs::read(d.path().join(HEADER_NEXT)).unwrap()).unwrap();
        let new_mk = Vault::recover(
            &next,
            &qn_crypto::RecoveryPhrase::parse(phrase.expose()).unwrap(),
            0,
        )
        .unwrap();
        ws.build_rekeyed_copy(&next, &new_mk).unwrap();
        std::fs::remove_file(d.path().join(DB_NEXT)).unwrap();
        assert!(ws.swap_in(next, new_mk).is_err());
        // Still the original, and still writable: nothing goes to a stand-in.
        assert_eq!(ws.public_identity(), old_identity);
        assert_reads(&mut ws, &m);
        ws.set_note_text(&m.note, "# Segredo\nescrito depois da falha")
            .unwrap();
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), PW).unwrap();
        assert_eq!(ws.public_identity(), old_identity);
        assert!(
            ws.read_note(&m.note)
                .unwrap()
                .body
                .contains("escrito depois da falha")
        );
        assert_eq!(ws.attachment_file(&m.file).unwrap().1, m.bytes);
    }

    /// A vault that has synced keeps an account derived from the old
    /// identity; this version refuses to change its keys.
    #[test]
    fn a_vault_that_has_synced_is_refused_for_now() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, _) = vault(d.path());
        ws.store.set_meta("device_key", &[7u8; 32]).unwrap();
        assert!(matches!(
            ws.begin_master_rotation(PW),
            Err(CoreError::Invalid(_))
        ));
        assert!(!ws.master_rotation_pending());
    }
}
