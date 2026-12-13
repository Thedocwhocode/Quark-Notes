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
//! A vault that syncs moves to a new account on the same server, since its
//! account is derived from the identity: the copy also gets a new device
//! key, a new key for each of the person's own notes (the old one may be
//! in the same hands as the old Master Key), and a record that lets the
//! next session log in as the old account one last time and close it. The
//! old account's sync state is then forgotten and everything is queued for
//! the new one (`Workspace::finish_account_move`).
//!
//! The person's own notes shared with others follow: the copy keeps the
//! old identity's handover to the new one (signed by both), the list of
//! people on each note is signed again by the new identity, and the new
//! account invites each of them again with the handover inside, so their
//! app moves the note to the new account (`sync/handover.rs`). The owner
//! of each note shared with the person gets a notice with the same
//! handover; once they accept it, their app takes the old identity off
//! the note and shares it again with the new one. Until then the note
//! stays here as it was, to read. Shares and invites still on their way
//! cannot follow: such a vault is refused for now.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use qn_crypto::{
    CryptoError, DeviceKey, Identity, IdentityHandover, MasterKey, MemberEvent, NoteKey,
    RecoveryPhrase, Vault, VaultHeader, WrappedAssetKey, WrappedNoteKey,
};
use qn_store::{Store, StoreError};
use qn_sync_proto::{Fixed, ItemKind};

use crate::edits::EDITOR_PASS;
use crate::sync::{ACCOUNT_CLOSE, ACCOUNT_MOVING, IDENTITY_HANDOVER};

use crate::manifest::{ManifestAttachment, MemberRecord};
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
        self.refuse_for_now()?;
        let _turn = crate::guard::turn();
        crate::guard::check(&self.dir)?;
        let base = self.current_header()?;
        let (next, _mk, phrase) = crate::guard::guess(
            &self.dir,
            Vault::rotate_master(&base, &self.mk, password),
            CoreError::WrongPassword,
        )?;
        remove_if_there(&self.dir.join(DB_NEXT))?;
        if let Err(e) = write_file(&self.dir, HEADER_NEXT, &serde_json::to_vec_pretty(&next)?) {
            // A header that may not be on disk is not a change in waiting:
            // its phrase was never shown, so nothing should offer to finish it.
            let _ = remove_if_there(&self.dir.join(HEADER_NEXT));
            return Err(e);
        }
        Ok(phrase)
    }

    /// Whether a change of keys waits for its phrase. A new header beside
    /// the vault that is no newer than the one in use is not one: it is the
    /// copy a finished change keeps until its header is known to be on disk
    /// (see `finish`).
    pub fn master_rotation_pending(&self) -> bool {
        let Ok(raw) = std::fs::read(self.dir.join(HEADER_NEXT)) else {
            return false;
        };
        serde_json::from_slice::<VaultHeader>(&raw)
            .map_or(true, |next| next.generation > self.header.generation)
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
        self.refuse_for_now()?;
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
            crate::guard::guess(
                &self.dir,
                Vault::recover(&next, &phrase, 0),
                CoreError::WrongRecoveryPhrase,
            )?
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

    /// What this version cannot change keys for yet: a vault with invites
    /// or notices unanswered, or sharing changes still on their way (see [`Workspace::sharing_holds_rotation`]), a vault
    /// whose previous change has not closed its old account on the server
    /// yet (a second change would lose that close), and a vault with
    /// attached files still only on the server (closing the old account
    /// deletes them there, and the new account could not supply them).
    fn refuse_for_now(&self) -> Result<()> {
        // Another device already changed the keys and closed this account:
        // a change here would make a third identity and split the vault
        // between two accounts. This device joins the new keys first
        // (`Workspace::relink`).
        if self.account_closed_here()? {
            return Err(CoreError::Invalid(
                "another device already changed the vault's keys: join them with the new 24 words first"
                    .into(),
            ));
        }
        if self.store.meta(ACCOUNT_CLOSE)?.is_some() {
            return Err(CoreError::Invalid(
                "the previous change of keys has not reached the sync server yet; connect to it first"
                    .into(),
            ));
        }
        if let Some(why) = self.sharing_holds_rotation()? {
            return Err(CoreError::Invalid(why.into()));
        }
        if self.files_still_on_the_server()? {
            return Err(CoreError::Invalid(
                "some attached files have not finished downloading to this device: sync until they open here, then change the keys"
                    .into(),
            ));
        }
        Ok(())
    }

    /// Whether the manifest lists a file this device does not keep: its
    /// pieces are only on the server (or half in the inbox). A file kept
    /// here under another id (the same file attached twice) counts as
    /// kept: the manifest's keyed name for it matches one kept here.
    fn files_still_on_the_server(&self) -> Result<bool> {
        let listed = self.manifest.attachments();
        if listed.is_empty() {
            return Ok(false);
        }
        let index = self.mk.asset_index();
        let kept: HashSet<String> = self
            .store
            .all_attachments()?
            .iter()
            .map(|row| index.fingerprint(&row.sha256))
            .collect();
        Ok(listed.iter().any(|entry| {
            self.store.attachment(&entry.id).is_err() && !kept.contains(&entry.fingerprint)
        }))
    }

    /// Copies the database to `notes.db.next` under the new key and redoes
    /// every wrap inside the copy: the note keys, the file keys, and the
    /// manifest's copies of both with the files' keyed names. The original
    /// database is not touched; a failure removes the copy.
    fn build_rekeyed_copy(&mut self, next: &VaultHeader, new_mk: &MasterKey) -> Result<()> {
        let copy_path = self.dir.join(DB_NEXT);
        remove_if_there(&copy_path)?;
        // A vault that syncs moves to a new account: what closing the old
        // one takes is made now, while the old identity is at hand.
        let close = match self.store.meta("device_key")? {
            Some(_) => Some(self.account_close_record()?),
            None => None,
        };
        // The new identity, which signs the list of people on our notes
        // again; for a vault that syncs, with the old identity's handover to
        // it, which the new account's invites carry to those people.
        let new_identity = Identity::from_master(new_mk);
        let handover = match &close {
            Some(_) => Some(serde_json::to_vec(&IdentityHandover::create(
                &self.identity,
                &new_identity,
            )?)?),
            None => None,
        };
        // A file listed under another id than the one it is kept under here
        // (added on two devices at once) keeps its listing: its key is
        // wrapped again and its keyed name made anew, and the new account
        // gets its pieces from here (`queue_listed_copies`). One whose key
        // does not open with the vault's could be opened by no device of the
        // account: it is not listed again.
        let mut copies = Vec::new();
        let mut unopenable = Vec::new();
        let new_index = new_mk.asset_index();
        for (entry, kept) in self.listed_copies()? {
            let key = serde_json::from_str::<WrappedAssetKey>(&entry.key)
                .ok()
                .filter(|w| w.asset_id == entry.id)
                .and_then(|w| w.unwrap(&self.mk).ok());
            let Some(key) = key else {
                unopenable.push(entry.id);
                continue;
            };
            let key = serde_json::to_string(&key.wrap(new_mk, &entry.id)?)?;
            copies.push(ManifestAttachment {
                key,
                fingerprint: new_index.fingerprint(&kept.sha256),
                ..entry
            });
        }
        let built = (|| -> Result<()> {
            self.store
                .export_rekeyed(&copy_path, &new_mk.database_key())?;
            let mut copy = Store::open(&copy_path, &new_mk.database_key())?;
            let old_mk = &self.mk;
            copy.transaction(|st| {
                // The newest key of each of the person's own notes, for a
                // vault moving to a new account.
                let mut newest: HashMap<String, NoteKey> = HashMap::new();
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
                    if close.is_some()
                        && st.note_owner(&note_id)?.is_none()
                        && newest.get(&note_id).is_none_or(|k| k.version < version)
                    {
                        newest.insert(note_id, key);
                    }
                }
                // Each of the person's own notes gets a key one version up,
                // which nobody holding the old Master Key has: the new
                // account's copy is sealed under it, and its epoch (made by
                // `restart_on_new_server`) hands it to the new identity only.
                for (note_id, key) in newest {
                    let new = key
                        .rotate()
                        .map_err(|e| StoreError::Invalid(format!("note key: {e}")))?;
                    let wrapped = new
                        .wrap(new_mk, &note_id)
                        .map_err(|e| StoreError::Invalid(format!("note key: {e}")))?;
                    let bytes = serde_json::to_vec(&wrapped)
                        .map_err(|e| StoreError::Invalid(format!("note key: {e}")))?;
                    st.put_note_key(&note_id, wrapped.version, &bytes)?;
                    let mut row = st.note(&note_id)?;
                    row.key_version = wrapped.version;
                    st.put_note(&row)?;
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
                // Files still waiting to be put back by an earlier joining
                // of new keys keep opening under the new Master Key.
                crate::sync::carry::rewrap_carried_files(st, old_mk, new_mk)?;
                // An owner's pass to edit a note shared with us names the
                // old identity: an edit signed by the new one with it would
                // be turned away by everyone, and it would keep out the
                // owner's pass for the new identity under the same key
                // (`keep_editor_pass` takes only a newer one). The owner
                // cuts a new pass when they share the note again.
                for (note_id, _) in st.shared_notes()? {
                    st.delete_meta(&format!("{EDITOR_PASS}{note_id}"))?;
                }
                if let Some(close) = &close {
                    // Key changes queued under the old identity's signature
                    // never go out: the new account's epochs are made anew.
                    for (id, note_id, kind, _) in st.outbox()? {
                        if ItemKind::from_code(kind as i16) == ItemKind::KeyEpoch {
                            st.drop_outbox(&id)?;
                            st.delete_meta(&format!("epoch_reused:{note_id}"))?;
                        }
                    }
                    let device = DeviceKey::generate()
                        .map_err(|e| StoreError::Invalid(format!("device key: {e}")))?;
                    st.set_meta("device_key", device.to_bytes().as_slice())?;
                    st.set_meta(ACCOUNT_CLOSE, close)?;
                    st.set_meta(ACCOUNT_MOVING, b"1")?;
                }
                if let Some(h) = &handover {
                    st.set_meta(IDENTITY_HANDOVER, h)?;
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
            let rewritten = self.rewrite_manifest_keys(&copies, &unopenable, &new_identity);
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
    /// and keyed name are the ones the store holds now, with the listed
    /// copies made for the new keys; files no device could open go. Each
    /// decision about the people on our notes that the old identity signed
    /// is signed again by `new`, which every device checks them against
    /// from now on; one the old identity did not sign decided nothing and
    /// is left as it is.
    fn rewrite_manifest_keys(
        &mut self,
        copies: &[ManifestAttachment],
        unopenable: &[String],
        new: &Identity,
    ) -> Result<()> {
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
            for entry in copies {
                m.put_attachment(entry)?;
            }
            for id in unopenable {
                m.remove_attachment(id)?;
            }
            let old = ws.identity.public();
            m.resign_members(|note, account, record, sig| {
                let account = Fixed::<16>::from_hex(account)?.0;
                let event = match *record {
                    MemberRecord::Added {
                        version,
                        seq,
                        role,
                        code,
                    } => MemberEvent::Added {
                        version,
                        seq,
                        role,
                        code,
                    },
                    MemberRecord::Removed { version } => MemberEvent::Removed { version },
                    MemberRecord::Role { version, seq, role } => {
                        MemberEvent::Role { version, seq, role }
                    }
                };
                let sig = STANDARD.decode(sig).ok()?;
                old.verify_member(note, &account, &event, &sig).ok()?;
                Some(STANDARD.encode(new.sign_member(note, &account, &event)))
            })?;
            Ok(())
        })
    }

    /// Closes the database and renames the copy at `copy_path` over it,
    /// its journal files removed first. The original closes first: nothing
    /// may write to it once the copy is made, and its journal must not
    /// outlive it beside the copy. Until a real database is open again the
    /// handle holds a stand-in that refuses every write, so nothing can be
    /// written and lost. If the rename fails, `undo` runs, the original
    /// opens again with the current key and the error comes back (the vault
    /// locks if even that fails).
    pub(crate) fn rename_copy_in(&mut self, copy_path: &Path, undo: impl FnOnce()) -> Result<()> {
        let db_path = self.dir.join(DB_FILE);
        let original = std::mem::replace(&mut self.store, Store::closed()?);
        drop(original);
        let moved = (|| -> Result<()> {
            for side in ["-wal", "-shm"] {
                remove_if_there(&self.dir.join(format!("{DB_FILE}{side}")))?;
            }
            std::fs::rename(copy_path, &db_path)?;
            Ok(())
        })();
        if let Err(e) = moved {
            undo();
            return match Store::open(&db_path, &self.mk.database_key()) {
                Ok(store) => {
                    self.store = store;
                    Err(e)
                }
                Err(_) => Err(lock_and_open_again()),
            };
        }
        let _ = sync_folder(&self.dir);
        Ok(())
    }

    /// The copy takes the original's place, then the new header the old
    /// one's, and the handle carries on with the new keys.
    fn swap_in(&mut self, next: VaultHeader, new_mk: MasterKey) -> Result<()> {
        let db_path = self.dir.join(DB_FILE);
        // The moment of the change is the rename: from there on the
        // database opens only with the new key, and the next unlock
        // finishes what is left. Any failure before it leaves the vault as
        // it was, and the handle goes back to the original.
        self.rename_copy_in(&self.dir.join(DB_NEXT), || {})?;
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
        // A vault that syncs queues everything for the new account now; if
        // that fails, the mark stays and the next connection does it.
        if let Err(e) = self.finish_account_move() {
            eprintln!(
                "Quark Notes: the move to the new account is finished at the next connection ({e})"
            );
        }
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
            // A new header no newer than the one in place is a change that
            // was made: the header in place is that one (or a later one) and
            // may not be on disk yet, since a header write can stay
            // unconfirmed and this unlock still read it. Until the folder
            // confirms it, the copy beside the vault is the one a power cut
            // cannot take away, so it stays. One that cannot be read now is
            // treated the same way: it may be that copy. Only one known to be
            // newer (a change that never got past its first rename) goes
            // without waiting for the folder.
            let never_applied = std::fs::read(&next_path)
                .ok()
                .and_then(|raw| serde_json::from_slice::<VaultHeader>(&raw).ok())
                .is_some_and(|next| next.generation > header.generation);
            if never_applied || sync_folder(dir) == Written::Durable {
                remove_if_there(&next_path)?;
                let _ = sync_folder(dir);
            }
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
pub(crate) fn lock_and_open_again() -> CoreError {
    CoreError::Invalid(
        "the vault's database could not be opened again after its keys changed; lock the vault and open it again"
            .into(),
    )
}

/// Puts the new header in place and removes what the change left beside
/// the vault. The new header beside it goes only once the header in place
/// is known to be on disk: until then it is the only copy the next unlock
/// can be sure to find, and that unlock finishes again (`settle`).
pub(crate) fn finish(dir: &Path, next: &VaultHeader) -> Result<Written> {
    let written = write_header(dir, next)?;
    remove_if_there(&dir.join(DB_NEXT))?;
    if written == Written::Durable {
        remove_if_there(&dir.join(HEADER_NEXT))?;
    }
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

/// Writes a file in place of any old one so a power cut leaves either
/// the old or the new: a temporary file, synced, renamed, then the folder
/// synced. Fails if the folder cannot be made durable.
pub(crate) fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let tmp = dir.join(format!("{name}.tmp"));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(tmp, dir.join(name))?;
    // The rename itself on disk too: what comes next (the new database
    // taking the old one's place) must never land without this file.
    match sync_folder(dir) {
        Written::Durable => Ok(()),
        Written::Unconfirmed => {
            Err(std::io::Error::other(format!("{name} could not be made durable on disk")).into())
        }
    }
}

/// Removes a file, counting one that is already gone as done.
pub(crate) fn remove_if_there(path: &Path) -> Result<()> {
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
    use crate::sync::{ACCOUNT_CLOSE, ACCOUNT_MOVING, SyncSession};
    use crate::{CoreError, NoteKind, PdfAdded, Workspace};
    use qn_crypto::{KdfParams, Vault, VaultHeader, WrappedNoteKey};
    use qn_store::{Store, StoreError};
    use qn_sync_proto::{ClientMsg, Fixed, ItemKind, PROTOCOL_VERSION, ServerMsg};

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
    fn a_new_header_not_made_durable_starts_no_change() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        let old_header = header(d.path());
        crate::workspace::FAIL_FOLDER_SYNC.with(|f| f.set(true));
        let r = ws.begin_master_rotation(PW);
        crate::workspace::FAIL_FOLDER_SYNC.with(|f| f.set(false));
        assert!(r.is_err(), "a header that may not be on disk is refused");
        assert!(!ws.master_rotation_pending());
        assert_eq!(header(d.path()), old_header);
        assert!(ws.read_note(&m.note).unwrap().body.contains("sobreviver"));
        // And the next try, with the disk answering, works as usual.
        let phrase = ws.begin_master_rotation(PW).unwrap();
        ws.confirm_master_rotation(phrase.expose()).unwrap();
        assert_ne!(header(d.path()), old_header);
    }

    /// The new header beside the vault stays until the header in place is
    /// known to be on disk: a power cut could otherwise lose both. Once it
    /// is no newer than the header in use, it is not a change waiting for
    /// its phrase, and the next unlock clears it.
    #[test]
    fn the_new_header_stays_beside_the_vault_until_it_is_on_disk() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        let phrase = ws.begin_master_rotation(PW).unwrap();
        ws.confirm_master_rotation(phrase.expose()).unwrap();
        let current = header(d.path());
        let leave_beside = || {
            super::write_file(
                d.path(),
                HEADER_NEXT,
                &serde_json::to_vec_pretty(&current).unwrap(),
            )
            .unwrap()
        };

        leave_beside();
        crate::workspace::FAIL_FOLDER_SYNC.with(|f| f.set(true));
        let written = super::finish(d.path(), &current);
        crate::workspace::FAIL_FOLDER_SYNC.with(|f| f.set(false));
        assert_eq!(written.unwrap(), crate::workspace::Written::Unconfirmed);
        assert!(
            d.path().join(HEADER_NEXT).exists(),
            "kept while the header may not be on disk"
        );
        assert!(
            !ws.master_rotation_pending(),
            "no newer than the header in use: nothing waits for a phrase"
        );
        assert_eq!(
            super::finish(d.path(), &current).unwrap(),
            crate::workspace::Written::Durable
        );
        assert!(!d.path().join(HEADER_NEXT).exists());

        // An unlock that reads the header in place while the folder still
        // cannot confirm it keeps the copy beside it: a power cut could yet
        // bring back the header from before the change.
        leave_beside();
        drop(ws);
        crate::workspace::FAIL_FOLDER_SYNC.with(|f| f.set(true));
        let unlocked = Workspace::unlock(d.path(), PW);
        crate::workspace::FAIL_FOLDER_SYNC.with(|f| f.set(false));
        let ws = unlocked.unwrap();
        assert!(
            d.path().join(HEADER_NEXT).exists(),
            "kept by an unlock while the header may not be on disk"
        );
        assert!(!ws.master_rotation_pending());
        drop(ws);
        // One that cannot be read is kept the same way: it may be that copy.
        std::fs::write(d.path().join(HEADER_NEXT), b"{ cortado").unwrap();
        crate::workspace::FAIL_FOLDER_SYNC.with(|f| f.set(true));
        let unlocked = Workspace::unlock(d.path(), PW);
        crate::workspace::FAIL_FOLDER_SYNC.with(|f| f.set(false));
        drop(unlocked.unwrap());
        assert!(
            d.path().join(HEADER_NEXT).exists(),
            "an unreadable copy is kept while the header may not be on disk"
        );
        let mut ws = Workspace::unlock(d.path(), PW).unwrap();
        assert!(!d.path().join(HEADER_NEXT).exists(), "the unlock clears it");
        assert!(!ws.master_rotation_pending());
        assert_reads(&mut ws, &m);
    }

    fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    /// Joining the new keys writes the device's new header beside the
    /// vault before the database moves. Where the folder cannot confirm
    /// that header reached the disk (any system but Unix, for now), the
    /// relink stops there: the database is not replaced, so a power cut
    /// cannot leave a database that only a lost header opens.
    #[test]
    fn a_relink_whose_header_may_not_be_on_disk_changes_nothing() {
        let a_dir = tempfile::tempdir().unwrap();
        let b_dir = tempfile::tempdir().unwrap();
        let (ws, m) = vault(a_dir.path());
        drop(ws);
        copy_tree(a_dir.path(), b_dir.path());
        let mut a = Workspace::unlock(a_dir.path(), PW).unwrap();
        let mut b = Workspace::unlock(b_dir.path(), PW).unwrap();
        b.enable_sync("ws://127.0.0.1:9").unwrap();
        let phrase = a.begin_master_rotation(PW).unwrap();
        a.confirm_master_rotation(phrase.expose()).unwrap();
        let new_header = header(a_dir.path());
        let before = header(b_dir.path());
        let account = b.account();

        crate::workspace::FAIL_FOLDER_SYNC.with(|f| f.set(true));
        let r = b.relink(new_header.clone(), phrase.expose(), PW, FAST);
        crate::workspace::FAIL_FOLDER_SYNC.with(|f| f.set(false));
        assert!(r.is_err(), "a header that may not be on disk is refused");
        assert_eq!(header(b_dir.path()), before);
        assert_eq!(b.account(), account);
        assert!(!b_dir.path().join(HEADER_NEXT).exists());
        assert!(!b_dir.path().join(DB_NEXT).exists());
        assert_reads(&mut b, &m);

        // With the disk answering, the same relink goes through.
        b.relink(new_header, phrase.expose(), PW, FAST).unwrap();
        assert_eq!(b.account(), a.account());
        assert_ne!(header(b_dir.path()), before);
    }

    #[test]
    fn the_whole_key_tree_changes_and_everything_still_opens() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        let old_header = header(d.path());
        let old_identity = ws.public_identity();
        let old_reviewer = ws.reviewer();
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
        // A screening still knows this vault's decisions as its own.
        assert_eq!(ws.reviewer(), old_reviewer);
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

    /// A vault that syncs moves to a new account: what closes the old one
    /// is kept, this device gets a new key, each of the person's notes a
    /// key one version up (announced to the new account only), and the
    /// sync state starts over on the same server.
    #[test]
    fn a_vault_that_syncs_moves_to_a_new_account() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        ws.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        ws.store.set_meta("sync_server_name", b"teste").unwrap();
        let old_identity = ws.public_identity();
        let old_device = ws.store.meta("device_key").unwrap().unwrap();
        let mut notes = ws.store.all_note_ids().unwrap();
        notes.sort();
        assert_eq!(notes.len(), 2, "the note and the PDF's note");
        let old_versions: Vec<u32> = notes
            .iter()
            .map(|n| ws.store.note(n).unwrap().key_version)
            .collect();
        let old_account = ws.account();
        // The record fits the room reserved for it, so writing it never
        // moved the buffer that holds the closing login's key.
        let record = ws.account_close_record().unwrap();
        assert!(record.len() * 2 < record.capacity(), "{}", record.len());
        drop(record);
        // A key change still queued under the old identity's signature.
        let stale = [0xab; 16];
        ws.store
            .put_outbox(
                &stale,
                &m.note,
                ItemKind::KeyEpoch.code() as i64,
                b"velho",
                0,
            )
            .unwrap();
        ws.store
            .set_meta(&format!("epoch_reused:{}", m.note), &stale)
            .unwrap();

        let phrase = ws.begin_master_rotation(PW).unwrap();
        ws.confirm_master_rotation(phrase.expose()).unwrap();

        assert_ne!(ws.account(), old_account);
        assert!(
            ws.store
                .outbox()
                .unwrap()
                .iter()
                .all(|(id, ..)| *id != stale),
            "the old identity's key change never goes"
        );
        assert_ne!(
            ws.store
                .meta(&format!("epoch_reused:{}", m.note))
                .unwrap()
                .as_deref(),
            Some(stale.as_slice())
        );
        assert!(ws.store.meta(ACCOUNT_MOVING).unwrap().is_none());
        let close: serde_json::Value =
            serde_json::from_slice(&ws.store.meta(ACCOUNT_CLOSE).unwrap().unwrap()).unwrap();
        assert_eq!(
            close["identity"],
            serde_json::to_value(old_identity).unwrap()
        );
        let kept: Vec<u8> = serde_json::from_value(close["device"].clone()).unwrap();
        let new_device = ws.store.meta("device_key").unwrap().unwrap();
        assert_ne!(new_device, old_device);
        assert_ne!(
            kept, old_device,
            "the close logs in with a key of its own, never one that may be revoked"
        );
        assert_ne!(kept, new_device);
        assert_eq!(
            ws.store.meta("sync_server").unwrap().as_deref(),
            Some(b"ws://127.0.0.1:1/v1/sync".as_slice())
        );
        assert_eq!(
            ws.store.meta("sync_server_name").unwrap().as_deref(),
            Some(b"teste".as_slice())
        );
        for (n, old) in notes.iter().zip(&old_versions) {
            assert_eq!(ws.store.note(n).unwrap().key_version, old + 1);
        }
        let mut epochs: Vec<String> = ws
            .store
            .outbox()
            .unwrap()
            .into_iter()
            .filter(|(_, _, kind, _)| ItemKind::from_code(*kind as i16) == ItemKind::KeyEpoch)
            .map(|(_, note, _, _)| note)
            .collect();
        epochs.sort();
        assert_eq!(epochs, notes, "each note's newest key is announced");
        assert_reads(&mut ws, &m);

        // The same after opening again.
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), PW).unwrap();
        assert_ne!(ws.public_identity(), old_identity);
        assert!(ws.store.meta(ACCOUNT_CLOSE).unwrap().is_some());
        assert_reads(&mut ws, &m);
    }

    /// A second change before the first one's close reached the server
    /// would lose that close: refused until it has.
    #[test]
    fn a_second_change_waits_for_the_first_close_to_reach_the_server() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, _) = vault(d.path());
        ws.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let phrase = ws.begin_master_rotation(PW).unwrap();
        ws.confirm_master_rotation(phrase.expose()).unwrap();
        let e = ws.begin_master_rotation(PW).unwrap_err();
        assert!(e.to_string().contains("connect to it first"), "{e}");
        assert!(!ws.master_rotation_pending());
        // Another server would get the close meant for this one.
        let e = ws.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap_err();
        assert!(e.to_string().contains("connect to it once"), "{e}");
        assert_eq!(
            ws.store.meta("sync_server").unwrap().as_deref(),
            Some(b"ws://127.0.0.1:1/v1/sync".as_slice())
        );
        ws.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        // A change begun earlier is refused at confirmation too.
        ws.store.delete_meta(ACCOUNT_CLOSE).unwrap();
        let phrase = ws.begin_master_rotation(PW).unwrap();
        ws.store.set_meta(ACCOUNT_CLOSE, b"{}").unwrap();
        assert!(ws.confirm_master_rotation(phrase.expose()).is_err());
    }

    /// A device whose account another device's change of keys closed
    /// joins those keys; changing them again here would split the vault.
    #[test]
    fn a_device_whose_account_was_closed_does_not_change_the_keys_again() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, _) = vault(d.path());
        let phrase = ws.begin_master_rotation(PW).unwrap();
        ws.store.set_meta("account_closed_here", b"1").unwrap();
        let e = ws.confirm_master_rotation(phrase.expose()).unwrap_err();
        assert!(e.to_string().contains("join them"), "{e}");
        let e = ws.begin_master_rotation(PW).unwrap_err();
        assert!(e.to_string().contains("join them"), "{e}");
    }

    /// What the change of keys cannot carry over yet holds it, at both
    /// steps: invites and notices still unanswered, changes to members
    /// still on their way to the server (notices of an earlier change
    /// included), and a shared note whose newest key is not settled here
    /// yet. People on the user's own notes, and notes others shared here,
    /// no longer do.
    #[test]
    fn what_sharing_cannot_carry_yet_holds_the_rotation() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        ws.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let refused = |ws: &mut Workspace, why: &str| {
            let e = ws.begin_master_rotation(PW).unwrap_err();
            assert!(e.to_string().contains(why), "{e}");
            assert!(!ws.master_rotation_pending());
        };
        let old = ws.public_identity();
        // A note someone else shared here holds nothing: its owner is told
        // of the change once the vault is on its new account.
        let theirs = ws.create_note(None, crate::NoteKind::Doc).unwrap();
        ws.store.set_note_owner(&theirs.id, &[9u8; 16]).unwrap();
        // Notices of a change of keys still to send, or a note still to
        // share again after someone else's: made for the account in use.
        for (key, owed) in [
            (
                "identity_notices_owed",
                r#"[{"to":"09090909090909090909090909090909","nonce":1,"tries":0}]"#,
            ),
            (
                "identity_handovers_owed",
                r#"[{"note_id":"n","code":"c","role":"editor","old":"00"}]"#,
            ),
        ] {
            ws.store.set_meta(key, owed.as_bytes()).unwrap();
            refused(&mut ws, "still on their way");
            ws.store.delete_meta(key).unwrap();
        }
        // An invite still unanswered is addressed to the old keys.
        ws.store
            .put_incoming_share(1, &[9u8; 16], b"convite", 0)
            .unwrap();
        refused(&mut ws, "answer the invites");
        ws.store.answer_incoming_share(1, "decline").unwrap();
        // A removal not yet recorded on the server.
        let owed = serde_json::to_vec(&[("n", [1u8; 16], 2u32)]).unwrap();
        ws.store.set_meta("removals_to_record", &owed).unwrap();
        refused(&mut ws, "still on their way");
        ws.store.set_meta("removals_to_record", b"[]").unwrap();
        // A newer key of a shared note that came through the manifest
        // before its epoch was read here: the epoch may have left out
        // someone still listed, who must not get the new key.
        let shared = ws.create_note(None, crate::NoteKind::Doc).unwrap().id;
        ws.store
            .add_member_with_role(&shared, &[7u8; 16], "codigo", "editor")
            .unwrap();
        let newer = ws.note_key(&shared).unwrap().rotate().unwrap();
        ws.store_note_key(&shared, &newer).unwrap();
        refused(&mut ws, "still being settled");
        // Without anyone listed there is nobody to hand the key to.
        ws.store
            .run_sql_for_tests("DELETE FROM note_members")
            .unwrap();
        // The same checks hold at the second step.
        let phrase = ws.begin_master_rotation(PW).unwrap();
        ws.store
            .put_incoming_share(2, &[9u8; 16], b"convite", 0)
            .unwrap();
        let e = ws.confirm_master_rotation(phrase.expose()).unwrap_err();
        assert!(e.to_string().contains("answer the invites"), "{e}");
        assert_eq!(ws.public_identity(), old);
        ws.store.answer_incoming_share(2, "decline").unwrap();
        // People on the user's own notes are invited again by the new
        // account, so they no longer hold it.
        let bia = qn_crypto::Identity::from_master(&qn_crypto::MasterKey::generate().unwrap());
        let bia_code = crate::sync::share_code(&bia.public());
        let bia_account = crate::sync::account_of(&bia.public()).0;
        ws.store
            .add_member_with_role(&m.note, &bia_account, &bia_code, "editor")
            .unwrap();
        ws.confirm_master_rotation(phrase.expose()).unwrap();
        assert_ne!(ws.public_identity(), old);
    }

    /// A power cut after the database moved but before the sync state
    /// started over: unlocking finishes the keys, and the first message
    /// from the server finishes the move before anything is answered.
    #[test]
    fn a_move_cut_short_is_finished_before_the_server_hears_anything() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, _) = vault(d.path());
        ws.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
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
        drop(ws);
        std::fs::rename(d.path().join(DB_NEXT), d.path().join("notes.db")).unwrap();
        let mut ws = Workspace::unlock(d.path(), PW).unwrap();
        assert!(ws.store.meta(ACCOUNT_MOVING).unwrap().is_some());

        let challenge = || ServerMsg::Challenge {
            protocol: PROTOCOL_VERSION,
            server_name: "teste".into(),
            nonce: Fixed([7; 32]),
        };
        let e = ws
            .sync_handle(&mut SyncSession::new(), challenge())
            .unwrap_err();
        assert!(e.to_string().contains("connecting again"), "{e}");
        assert!(ws.store.meta(ACCOUNT_MOVING).unwrap().is_none());
        let out = ws
            .sync_handle(&mut SyncSession::new(), challenge())
            .unwrap();
        let [ClientMsg::Auth(auth)] = out.as_slice() else {
            panic!("{out:?}")
        };
        assert_eq!(auth.identity_ed25519.0, old_identity.ed25519);
    }

    /// A session already logged in when the keys change belongs to the old
    /// account: it refuses to go on, so nothing sealed with the new keys
    /// travels on it and the next connection closes the old account first.
    #[test]
    fn a_session_open_during_the_change_stops_instead_of_speaking_for_the_new_account() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        ws.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let mut s = SyncSession::new();
        let out = ws
            .sync_handle(
                &mut s,
                ServerMsg::Challenge {
                    protocol: PROTOCOL_VERSION,
                    server_name: "teste".into(),
                    nonce: Fixed([7; 32]),
                },
            )
            .unwrap();
        assert!(matches!(out.as_slice(), [ClientMsg::Auth(_)]));
        let old = ws.account();
        ws.sync_handle(
            &mut s,
            ServerMsg::Welcome {
                account: old,
                generation: None,
            },
        )
        .unwrap();
        assert!(s.is_ready());
        ws.sync_poll(&mut s).unwrap();

        let phrase = ws.begin_master_rotation(PW).unwrap();
        ws.confirm_master_rotation(phrase.expose()).unwrap();
        ws.set_note_text(&m.note, "escrito com as chaves novas")
            .unwrap();

        let e = ws.sync_poll(&mut s).unwrap_err();
        assert!(
            e.to_string()
                .contains("connecting again as the new account"),
            "{e}"
        );
        let e = ws.sync_handle(&mut s, ServerMsg::Pong).unwrap_err();
        assert!(e.to_string().contains("keys changed"), "{e}");
        assert!(ws.list_devices(&s).is_err());
        // Nothing was claimed for that connection: the edit and the new
        // keys still wait in the outbox for the new account.
        assert!(!ws.store.outbox().unwrap().is_empty());
        assert!(ws.store.meta(ACCOUNT_CLOSE).unwrap().is_some());
    }

    /// A file the manifest lists that this device does not keep would be
    /// lost when the old account closes: the change waits until it is here.
    #[test]
    fn files_still_on_the_server_hold_the_change_back() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        ws.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        assert!(ws.manifest.attachment(&m.file).is_some());
        // As if it came from another device and its pieces were still on
        // their way: listed, not kept.
        ws.store.delete_attachment(&m.file).unwrap();
        let e = ws.begin_master_rotation(PW).unwrap_err();
        assert!(e.to_string().contains("not finished downloading"), "{e}");
        assert!(!ws.master_rotation_pending());
        // The same file kept here under another id counts as kept.
        let other = match ws.add_pdf(None, "b.pdf", &m.bytes).unwrap() {
            PdfAdded::Kept { attachment, .. } => attachment.id,
            other => panic!("{other:?}"),
        };
        assert_ne!(other, m.file);
        assert!(ws.manifest.attachment(&m.file).is_some(), "still listed");
        let phrase = ws.begin_master_rotation(PW).unwrap();
        // A file that went missing meanwhile is caught at confirmation.
        ws.store.delete_attachment(&other).unwrap();
        let old = ws.public_identity();
        let e = ws.confirm_master_rotation(phrase.expose()).unwrap_err();
        assert!(e.to_string().contains("not finished downloading"), "{e}");
        assert_eq!(ws.public_identity(), old);
    }

    #[test]
    fn a_file_listed_twice_keeps_both_listings_on_the_new_account() {
        let d = tempfile::tempdir().unwrap();
        let (mut ws, m) = vault(d.path());
        ws.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        // As if another device had added the same file at the same moment:
        // listed under its own id and key, kept here once.
        let twin_key = qn_crypto::AssetKey::generate().unwrap();
        let twin = crate::new_id();
        let mut listed = ws.manifest.attachment(&m.file).unwrap();
        listed.id = twin.clone();
        listed.key = serde_json::to_string(&twin_key.wrap(&ws.mk, &twin).unwrap()).unwrap();
        ws.write_manifest(|_, man| man.put_attachment(&listed))
            .unwrap();
        // And one whose key opens with no key of this vault: no device of
        // the account could ever open it.
        let lost = crate::new_id();
        let mut broken = listed.clone();
        broken.id = lost.clone();
        let stranger = qn_crypto::MasterKey::generate().unwrap();
        broken.key = serde_json::to_string(&twin_key.wrap(&stranger, &lost).unwrap()).unwrap();
        ws.write_manifest(|_, man| man.put_attachment(&broken))
            .unwrap();

        let phrase = ws.begin_master_rotation(PW).unwrap();
        ws.confirm_master_rotation(phrase.expose()).unwrap();
        let sha = qn_crypto::file_fingerprint(&m.bytes);
        let entry = ws
            .manifest
            .attachment(&twin)
            .expect("the twin stays listed");
        assert_eq!(entry.fingerprint, ws.mk.asset_index().fingerprint(&sha));
        assert_ne!(entry.fingerprint, listed.fingerprint);
        assert_eq!(
            (entry.note.as_str(), entry.pieces),
            (listed.note.as_str(), listed.pieces)
        );
        let wrapped: qn_crypto::WrappedAssetKey = serde_json::from_str(&entry.key).unwrap();
        assert_eq!(wrapped.asset_id, twin);
        let key = wrapped.unwrap(&ws.mk).unwrap();
        assert!(
            ws.manifest.attachment(&lost).is_none(),
            "nobody could open it"
        );

        // The new account gets the twin's pieces from here.
        ws.finish_account_move().unwrap();
        assert_eq!(ws.store.copies_to_push().unwrap(), vec![twin.clone()]);
        let pieces: Vec<Vec<u8>> = (0..entry.pieces)
            .map(|i| ws.store.copy_piece(&twin, i).unwrap())
            .collect();
        assert_eq!(key.open_file(&twin, &pieces).unwrap(), m.bytes);
        // A device of the new account that keeps only the twin keeps it as
        // the file: here, once the copy kept under the other id is gone.
        ws.store.delete_attachment(&m.file).unwrap();
        for (i, p) in pieces.iter().enumerate() {
            ws.store
                .put_inbox_piece(&twin, i as u32, entry.pieces, p)
                .unwrap();
        }
        assert!(ws.finish_attachment(&entry).unwrap().is_some());
        assert_eq!(ws.attachment_file(&twin).unwrap().1, m.bytes);
        // And a later change of keys finds nothing missing.
        assert!(!ws.files_still_on_the_server().unwrap());
    }
}
