//! Bringing an older device of the account along after another device
//! changed the vault's keys (finding 8, part 3).
//!
//! Analogy: the household changed the locks of the house and gave up the
//! old address. A cottage still keeps a spare of the old key, and things
//! nobody at the house has seen: a letter written there, a page added to
//! a notebook. Whoever goes to the cottage with the new key (the new
//! recovery phrase) packs what is there into a box, moves in at the new
//! address, and unpacks each thing once they see what the house already
//! holds: a page the house lacks goes into its notebook, a notebook the
//! house never had goes on its shelf, and a notebook the house threw out
//! on purpose stays out.
//!
//! In the code, the box is the carry, kept in the new database:
//! [`Workspace::relink`] puts in it each of the person's own notes (their
//! whole history), the notes shared with them that hold edits not sent
//! yet, the files attached to their own notes, and the list of notes and
//! folders this device knew (its manifest). The sync server deletes what
//! the old account held once the device that changed the keys closes it,
//! so what only this device read would be lost otherwise.
//!
//! The box is unpacked as sync brings the new account's manifest and
//! notes ([`Workspace::carry_owed`]). To tell a note the house threw out
//! from one it never had, the two manifests are merged in memory only:
//! a note removed by a device that had seen it stays removed, one no
//! device of the new account ever saw comes back, under its own id and a
//! first key every device bringing it back derives alike. Nothing of the
//! old manifest itself is written: it names the old identity and keys.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use qn_crypto::{
    Identity, KdfParams, MasterKey, RecoveryPhrase, Vault, VaultHeader, WrappedAssetKey,
    file_fingerprint,
};
use qn_store::{NoteKind, Store, StoreError};
use serde::{Deserialize, Serialize};

use super::{ACCOUNT_CLOSE, SyncSession, Target};
use crate::attachment::{AttachmentError, piece_count};
use crate::doc::NoteDoc;
use crate::manifest::Manifest;
use crate::rotation::{
    DB_NEXT, HEADER_NEXT, finish, lock_and_open_again, remove_if_there, write_file,
};
use crate::workspace::{SCRATCH_OWNER, Words};
use crate::{CoreError, Result, Workspace};

/// Meta key: the notes in the carry ([`CarriedNote`]), as JSON.
const CARRY_NOTES: &str = "carry_notes";
/// Meta key prefix: a carried note's whole history (a Loro snapshot).
const CARRY_NOTE: &str = "carry_note/";
/// Meta key: the manifest this device had before, to merge in memory.
const CARRY_MANIFEST: &str = "carry_manifest";
/// Meta key: the files in the carry ([`CarriedFile`]), as JSON.
const CARRY_FILES: &str = "carry_files";
/// Meta key prefix: a carried file's sealed pieces, `id/index`.
const CARRY_PIECE: &str = "carry_piece/";
/// Meta key prefix: a carried note this device put back on the new
/// account, with the pin and trash it had here ([`MadeHere`]), until its
/// history and those marks are all in place.
const CARRY_MADE: &str = "carry_made/";
/// Meta key: the sync server said this vault's account is closed.
pub(crate) const ACCOUNT_CLOSED_HERE: &str = "account_closed_here";

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CarriedNote {
    id: String,
    kind: String,
    /// Shared with us by someone else: it comes back only once they
    /// share it again with the new identity.
    received: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CarriedFile {
    id: String,
    note: String,
    name: String,
    sha256: String,
    /// The file's key, wrapped again under the new Master Key.
    key: String,
    pieces: u32,
}

/// A carried note's place in this device's list, kept while it is being
/// put back: a retry after its history failed to merge must still put it
/// in the trash or pin it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct MadeHere {
    pinned: bool,
    trashed: bool,
    /// Marked sensitive (phase 20, deliverable 8b). Kept by an earlier
    /// version without it, it reads as unmarked and the list's mark counts.
    #[serde(default)]
    sensitive: bool,
}

/// What the carry still holds, for the screen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CarryLeft {
    /// Notes not merged yet (their turn comes as sync brings them).
    pub notes: usize,
    /// Of those, notes shared with us that wait for their owner to share
    /// them again with the new identity.
    pub waiting_for_owners: usize,
    /// Attached files not put back yet.
    pub files: usize,
}

/// Wraps again, under `new_mk`, the keys of the files still waiting in a
/// carry, inside the database copy a change of keys made on this device
/// is building (`build_rekeyed_copy`): a joining of new keys that had not
/// put everything back yet. Left under the old Master Key, the next carry
/// poll could not open them and would let the files go. A key that does
/// not open under `old_mk` now is left as it is: no device can open that
/// file, and the carry lets it go as before. Any other failure stops the
/// change before the copy takes the original's place.
pub(crate) fn rewrap_carried_files(
    st: &Store,
    old_mk: &MasterKey,
    new_mk: &MasterKey,
) -> std::result::Result<(), StoreError> {
    let Some(raw) = st.meta(CARRY_FILES)? else {
        return Ok(());
    };
    let bad = |e: &dyn std::fmt::Display| StoreError::Invalid(format!("carried file key: {e}"));
    let mut files: Vec<CarriedFile> = serde_json::from_slice(&raw).map_err(|e| bad(&e))?;
    for f in &mut files {
        let key = serde_json::from_str::<WrappedAssetKey>(&f.key)
            .ok()
            .filter(|w| w.asset_id == f.id)
            .and_then(|w| w.unwrap(old_mk).ok());
        let Some(key) = key else { continue };
        let again = key.wrap(new_mk, &f.id).map_err(|e| bad(&e))?;
        f.key = serde_json::to_string(&again).map_err(|e| bad(&e))?;
    }
    st.set_meta(
        CARRY_FILES,
        &serde_json::to_vec(&files).expect("plain data serializes"),
    )
}

impl Workspace {
    /// Whether the sync server said this vault's account is closed: another
    /// device of it changed the vault's keys. [`Workspace::relink`] with the
    /// new recovery phrase brings this device to the new account.
    pub fn account_closed_here(&self) -> Result<bool> {
        Ok(self.store.meta(ACCOUNT_CLOSED_HERE)?.is_some())
    }

    /// What is still to be brought over from before the vault's keys
    /// changed (see [`Workspace::relink`]).
    pub fn carry_left(&self) -> Result<CarryLeft> {
        let notes = self.carried_notes()?;
        Ok(CarryLeft {
            notes: notes.len(),
            waiting_for_owners: notes.iter().filter(|n| n.received).count(),
            files: self.carried_files()?.len(),
        })
    }

    /// Brings this device to the account the vault moved to when another
    /// device changed its keys. `header` is the one that device left on
    /// the sync server for linking (found with the new phrase, see
    /// [`Workspace::link_lookup`]); `phrase` opens it, and `password` is
    /// this device's own password, asked again like for a change of keys,
    /// which stays this device's password.
    ///
    /// What this device holds that the new account may not have (see the
    /// module notes) goes with it and is merged as sync brings the new
    /// account here. Like the change of keys, it is made so a power cut at
    /// any moment leaves a vault that opens: the new database is built
    /// beside the old one and takes its place in one rename; until then
    /// the vault is as it was, and after it the next unlock with the same
    /// password finishes putting the new header in place.
    pub fn relink(
        &mut self,
        header: VaultHeader,
        phrase: &str,
        password: &str,
        kdf: KdfParams,
    ) -> Result<()> {
        if self.store.meta(ACCOUNT_CLOSE)?.is_some() {
            return Err(CoreError::Invalid(
                "this device changed the vault's keys itself and has not closed the old account yet: connect to the sync server first"
                    .into(),
            ));
        }
        let server = self
            .sync_config()?
            .map(|c| c.server)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                CoreError::Invalid(
                    "sync is off on this device: turn it on with the server the other device uses"
                        .into(),
                )
            })?;
        let base = self.current_header()?;
        if header.vault_id != base.vault_id {
            return Err(CoreError::Invalid(
                "that recovery phrase opens another vault".into(),
            ));
        }
        // A phrase that does not parse tells nothing about the vault, so it
        // does not count as a guess.
        let phrase = RecoveryPhrase::parse(phrase).map_err(|_| CoreError::WrongRecoveryPhrase)?;
        let new_mk = {
            let _turn = crate::guard::turn();
            crate::guard::check(&self.dir)?;
            // The count clears only once the phrase is right too.
            crate::guard::counted(
                &self.dir,
                Vault::unlock(&base, password, 0),
                CoreError::WrongPassword,
            )?;
            crate::guard::guess(
                &self.dir,
                Vault::recover(&header, &phrase, 0),
                CoreError::WrongRecoveryPhrase,
            )?
        };
        if Identity::from_master(&new_mk).public() == self.identity.public() {
            return Err(CoreError::Invalid(
                "this device already has the vault's newest keys".into(),
            ));
        }
        let device_header = Vault::change_password(&header, &new_mk, password, kdf)?;
        // A change of keys started here and never confirmed would leave its
        // header beside the vault, where the move below puts its own.
        self.cancel_master_rotation()?;
        let copy_path = self.dir.join(DB_NEXT);
        remove_if_there(&copy_path)?;
        if let Err(e) = self.build_carry(&copy_path, &new_mk) {
            let _ = remove_if_there(&copy_path);
            return Err(e);
        }
        if let Err(e) = write_file(
            &self.dir,
            HEADER_NEXT,
            &serde_json::to_vec_pretty(&device_header)?,
        ) {
            let _ = remove_if_there(&self.dir.join(HEADER_NEXT));
            let _ = remove_if_there(&copy_path);
            return Err(e);
        }
        // The moment of the move is the rename. Before it, the vault is as
        // it was; after it, the database opens only with the new key and the
        // next unlock finishes the header (`rotation::settle`, the same
        // password opens the new header). A failed rename takes the new
        // header and the copy away before the original opens again.
        let dir = self.dir.clone();
        self.rename_copy_in(&copy_path, || {
            let _ = remove_if_there(&dir.join(HEADER_NEXT));
            let _ = remove_if_there(&copy_path);
        })?;
        if let Err(e) = finish(&self.dir, &device_header) {
            eprintln!(
                "Quark Notes: this device joined the vault's new keys, but its new header could not be put in place yet ({e}); the next unlock does it"
            );
        }
        self.close_scratch();
        let dir = self.dir.clone();
        *self = match Workspace::open(&dir, device_header, new_mk, Words::Typed) {
            Ok(ws) => ws,
            Err(_) => return Err(lock_and_open_again()),
        };
        // The vault has moved already; sync left off is turned on again from
        // the settings, and the carry waits for it.
        if let Err(e) = self.enable_sync(&server) {
            eprintln!(
                "Quark Notes: sync could not be turned on again after joining the new keys ({e})"
            );
        }
        Ok(())
    }

    /// Fills the new database at `path`, under the new Master Key, with the
    /// carry and with what is this device's own (its contacts, its scratch
    /// disk's owner).
    fn build_carry(&mut self, path: &Path, new_mk: &MasterKey) -> Result<()> {
        let mut copy = Store::open(path, &new_mk.database_key())?;
        // Not a vault being made: its words were typed to get here, so an
        // unlock that finds this database first does not ask for them.
        copy.set_meta("seen_generation", &0u64.to_be_bytes())?;
        // A box still not unpacked from an earlier change of keys goes into
        // the new one: its notes and files may be the only copy there is.
        let mut earlier: HashMap<String, (CarriedNote, Vec<u8>)> = HashMap::new();
        for n in self.carried_notes()? {
            if let Some(snapshot) = self.store.meta(&format!("{CARRY_NOTE}{}", n.id))? {
                earlier.insert(n.id.clone(), (n, snapshot));
            }
        }
        let mut notes = Vec::new();
        for id in self.store.all_note_ids()? {
            let row = self.store.note(&id)?;
            let received = self.store.note_owner(&id)?.is_some();
            let before = earlier.remove(&id);
            let live = if received {
                // Edits sent already live on the owner's account, which
                // stays: only edits still here need to travel. A note shared
                // to read only, or no longer, can take none of ours.
                let unsent = self.store.updates(&id)?.iter().any(|u| !u.synced);
                unsent
                    && match self.ensure_writable(&id) {
                        Ok(()) => true,
                        Err(CoreError::ReadOnly(_)) => false,
                        Err(e) => return Err(e),
                    }
            } else {
                true
            };
            let snapshot = match (live, &before) {
                (true, None) => self.peek_doc(&id, NoteDoc::snapshot)??,
                (true, Some((_, older))) => {
                    let mine = self.peek_doc(&id, NoteDoc::snapshot)??;
                    NoteDoc::load(self.peer, Some(&mine), std::slice::from_ref(older))?
                        .snapshot()?
                }
                (false, Some((_, older))) => older.clone(),
                (false, None) => continue,
            };
            copy.set_meta(&format!("{CARRY_NOTE}{id}"), &snapshot)?;
            notes.push(CarriedNote {
                id,
                kind: row.kind.as_str().into(),
                received: received || before.is_some_and(|(n, _)| n.received),
            });
        }
        for (id, (n, snapshot)) in earlier {
            copy.set_meta(&format!("{CARRY_NOTE}{id}"), &snapshot)?;
            notes.push(n);
        }
        for n in &notes {
            if let Some(made) = self.store.meta(&format!("{CARRY_MADE}{}", n.id))? {
                copy.set_meta(&format!("{CARRY_MADE}{}", n.id), &made)?;
            }
        }
        let mut files = Vec::new();
        let mut listed = HashSet::new();
        for row in self.store.all_attachments()? {
            if self.store.note_owner(&row.note_id)?.is_some() {
                continue;
            }
            // A failed read stops the move: the old database stays, with
            // what may be the only copy of this file.
            let pieces = self.store.attachment_pieces(&row.id)?;
            // A file not all here yet is only on the server: nothing of it
            // can travel from this device.
            if pieces.len() != piece_count(row.size) as usize {
                continue;
            }
            let key = serde_json::from_slice::<WrappedAssetKey>(&row.key)
                .ok()
                .filter(|w| w.asset_id == row.id)
                .and_then(|w| w.unwrap(&self.mk).ok());
            let Some(key) = key else { continue };
            let again = serde_json::to_string(&key.wrap(new_mk, &row.id)?)?;
            copy.transaction(|st| {
                for (i, piece) in pieces.iter().enumerate() {
                    st.set_meta(&format!("{CARRY_PIECE}{}/{i}", row.id), piece)?;
                }
                Ok(())
            })?;
            listed.insert(row.id.clone());
            files.push(CarriedFile {
                id: row.id.clone(),
                note: row.note_id.clone(),
                name: row.name.clone(),
                sha256: row.sha256.clone(),
                key: again,
                pieces: pieces.len() as u32,
            });
        }
        for f in self.carried_files()? {
            if listed.contains(&f.id) {
                continue;
            }
            let mut pieces = Vec::with_capacity(f.pieces as usize);
            for i in 0..f.pieces {
                if let Some(p) = self.store.meta(&format!("{CARRY_PIECE}{}/{i}", f.id))? {
                    pieces.push(p);
                }
            }
            if pieces.len() != f.pieces as usize {
                continue;
            }
            let key = serde_json::from_str::<WrappedAssetKey>(&f.key)
                .ok()
                .filter(|w| w.asset_id == f.id)
                .and_then(|w| w.unwrap(&self.mk).ok());
            let Some(key) = key else { continue };
            let again = serde_json::to_string(&key.wrap(new_mk, &f.id)?)?;
            copy.transaction(|st| {
                for (i, piece) in pieces.iter().enumerate() {
                    st.set_meta(&format!("{CARRY_PIECE}{}/{i}", f.id), piece)?;
                }
                Ok(())
            })?;
            files.push(CarriedFile { key: again, ..f });
        }
        // What this device knew, with what it had not unpacked yet from an
        // earlier box: both tell what a device removed after seeing it.
        let manifest = self.merged_manifest()?.snapshot()?;
        let contacts = self.store.contacts()?;
        let scratch = self.store.meta(SCRATCH_OWNER)?;
        copy.transaction(|st| {
            st.set_meta(CARRY_MANIFEST, &manifest)?;
            st.set_meta(
                CARRY_NOTES,
                &serde_json::to_vec(&notes).expect("plain data serializes"),
            )?;
            st.set_meta(
                CARRY_FILES,
                &serde_json::to_vec(&files).expect("plain data serializes"),
            )?;
            // The people this device knows, with the names and checks
            // given here; the new account knows nobody yet.
            for c in &contacts {
                st.remember_contact(&c.account, &c.code, c.first_seen)?;
                if !c.name.is_empty() {
                    st.set_contact_name(&c.account, &c.name)?;
                }
                if c.verified {
                    st.set_contact_verified(&c.account, true)?;
                }
            }
            // The scratch disk keeps sweeping what this vault left there.
            if let Some(owner) = &scratch {
                st.set_meta(SCRATCH_OWNER, owner)?;
            }
            Ok(())
        })?;
        drop(copy);
        std::fs::File::open(path)?.sync_all()?;
        Ok(())
    }

    /// The notes waiting in the carry, or none.
    fn carried_notes(&self) -> Result<Vec<CarriedNote>> {
        Ok(match self.store.meta(CARRY_NOTES)? {
            Some(raw) => serde_json::from_slice(&raw)?,
            None => Vec::new(),
        })
    }

    /// The files waiting in the carry, or none.
    fn carried_files(&self) -> Result<Vec<CarriedFile>> {
        Ok(match self.store.meta(CARRY_FILES)? {
            Some(raw) => serde_json::from_slice(&raw)?,
            None => Vec::new(),
        })
    }

    /// Unpacks what is in the carry and can be decided now. Waits for the
    /// new account's manifest to be read to its end: a note it does not
    /// list yet may only not have been read. A carried note it lists waits
    /// for its own log to be read, so only what the new account lacks is
    /// sent. One item's failure leaves it for the next poll and never stops
    /// the poll.
    pub(crate) fn carry_owed(&mut self, s: &mut SyncSession) -> Result<()> {
        let notes = self.carried_notes()?;
        let files = self.carried_files()?;
        if notes.is_empty() && files.is_empty() {
            return Ok(());
        }
        if !s.caught_up.contains(&self.manifest_doc()) {
            return Ok(());
        }
        let merged = self.merged_manifest()?;
        let caught: HashSet<String> = s
            .targets
            .iter()
            .filter_map(|(doc, t)| match t {
                Target::Note(n) if s.caught_up.contains(doc) => Some(n.clone()),
                _ => None,
            })
            .collect();
        let mut notes_left = Vec::new();
        for n in notes {
            match self.carry_note(&n, &merged, &caught) {
                // Merged: its history goes. If that fails it stays on the
                // list, so the list is still written below and the next try
                // (a merge that adds nothing) drops it then.
                Ok(true) => {
                    // Put back or merged here: the open screen hears of it
                    // like any note that changed.
                    if self.store.note(&n.id).is_ok() {
                        s.changes.notes.insert(n.id.clone());
                        s.changes.tree = true;
                    }
                    if let Err(e) = self.store.delete_meta(&format!("{CARRY_NOTE}{}", n.id)) {
                        eprintln!(
                            "Quark Notes: could not drop a merged note kept from before the change of keys ({e})"
                        );
                        notes_left.push(n);
                    }
                }
                Ok(false) => notes_left.push(n),
                Err(e) => {
                    eprintln!(
                        "Quark Notes: a note kept from before the change of keys waits for the next try ({e})"
                    );
                    notes_left.push(n);
                }
            }
        }
        // A file goes back once its note's turn is over.
        let waiting: HashSet<&str> = notes_left.iter().map(|n| n.id.as_str()).collect();
        let mut files_left = Vec::new();
        for f in files {
            if waiting.contains(f.note.as_str()) {
                files_left.push(f);
                continue;
            }
            match self.carry_file(&f, &merged) {
                Ok(true) => {
                    if self.store.note(&f.note).is_ok() {
                        s.changes.attachments.insert(f.note.clone());
                    }
                    let mut kept = None;
                    for i in 0..f.pieces {
                        if let Err(e) = self
                            .store
                            .delete_meta(&format!("{CARRY_PIECE}{}/{i}", f.id))
                        {
                            kept = Some(e);
                        }
                    }
                    if let Some(e) = kept {
                        eprintln!(
                            "Quark Notes: could not drop a carried file's pieces after it was listed ({e})"
                        );
                        files_left.push(f);
                    }
                }
                Ok(false) => files_left.push(f),
                Err(e) => {
                    eprintln!(
                        "Quark Notes: a file kept from before the change of keys waits for the next try ({e})"
                    );
                    files_left.push(f);
                }
            }
        }
        if notes_left.is_empty() && files_left.is_empty() {
            self.store.transaction(|st| {
                st.delete_meta(CARRY_NOTES)?;
                st.delete_meta(CARRY_FILES)?;
                st.delete_meta(CARRY_MANIFEST)
            })?;
        } else {
            let notes = serde_json::to_vec(&notes_left)?;
            let files = serde_json::to_vec(&files_left)?;
            self.store.transaction(|st| {
                st.set_meta(CARRY_NOTES, &notes)?;
                st.set_meta(CARRY_FILES, &files)
            })?;
        }
        Ok(())
    }

    /// The new account's manifest with the one this device had merged in,
    /// in memory only: it tells what a device of the new account removed
    /// after seeing it from what none of them ever saw.
    fn merged_manifest(&self) -> Result<Manifest> {
        let merged = Manifest::load(self.peer, Some(&self.manifest.snapshot()?), &[])?;
        if let Some(old) = self.store.meta(CARRY_MANIFEST)? {
            merged.import(&old)?;
        }
        Ok(merged)
    }

    /// One carried note: `true` once its turn is over (merged, brought
    /// back, or let go because a device that had seen it removed it).
    fn carry_note(
        &mut self,
        n: &CarriedNote,
        merged: &Manifest,
        caught: &HashSet<String>,
    ) -> Result<bool> {
        // Its history gone means an earlier poll finished it and stopped
        // before the list was written again.
        let Some(snapshot) = self.store.meta(&format!("{CARRY_NOTE}{}", n.id))? else {
            return Ok(true);
        };
        if self.manifest.has_note(&n.id) {
            if self.store.note(&n.id).is_err() || !caught.contains(&n.id) {
                return Ok(false);
            }
            // Shared with us to read only now, or no longer: nothing of ours
            // can go into it. A failed look leaves it for the next try.
            match self.ensure_writable(&n.id) {
                Ok(()) => {}
                Err(CoreError::ReadOnly(_)) => return Ok(true),
                Err(e) => return Err(e),
            }
            self.merge_carried(&n.id, &snapshot)?;
            // Put back here by an earlier try whose merge failed: its pin and
            // trash still come.
            self.finish_made(&n.id)?;
            return Ok(true);
        }
        if n.received {
            return Ok(false);
        }
        let Some(entry) = merged.notes().into_iter().find(|e| e.id == n.id) else {
            return Ok(true);
        };
        if entry.owner.is_some() {
            return Ok(true);
        }
        let folder = self.carried_folder(entry.folder.as_deref(), merged)?;
        let key = self.mk.carried_note_key(&n.id);
        let made_key = format!("{CARRY_MADE}{}", n.id);
        // Marks kept from an earlier change of keys win over the list's,
        // which may have been written before they were set.
        let inherited = self.store.meta(&made_key)?;
        let mut made: MadeHere = match &inherited {
            Some(raw) => serde_json::from_slice(raw)?,
            None => MadeHere {
                pinned: entry.pinned,
                trashed: entry.trashed.is_some(),
                sensitive: entry.sensitive,
            },
        };
        // A folder deleted elsewhere while guarded passes its guard to the
        // notes it held, as `Workspace::project_manifest` does for notes it
        // projects: the note lands at the top level, so its own mark is all
        // that is left to guard it.
        let lost_guard = entry.folder.as_ref().is_some_and(|f| {
            merged.guarded_gone().contains(f) && !merged.folders().iter().any(|m| &m.id == f)
        });
        made.sensitive |= entry.sensitive || lost_guard;
        let mut row = self.make_note_as(
            n.id.clone(),
            key,
            entry.created,
            folder.as_deref(),
            NoteKind::parse(&n.kind),
        )?;
        // The mark goes on before the note is first listed: the new
        // account never sees it unmarked, and its text never opens freely.
        row.sensitive = made.sensitive;
        let kept = self
            .store
            .put_note(&row)
            .map_err(CoreError::from)
            .and_then(|()| {
                Ok(self
                    .store
                    .set_meta(&made_key, &serde_json::to_vec(&made)?)?)
            });
        if let Err(e) = kept {
            self.drop_unlisted(&row.id);
            return Err(e);
        }
        if let Err(e) = self.mirror_note(&row.id) {
            self.drop_unlisted(&row.id);
            // Only a mark this try wrote goes: one kept from an earlier
            // change of keys must still put the note in the trash or pin
            // it on the retry.
            if inherited.is_none() {
                let _ = self.store.delete_meta(&made_key);
            }
            return Err(e);
        }
        self.merge_carried(&n.id, &snapshot)?;
        self.finish_made(&n.id)?;
        Ok(true)
    }

    /// The pin and trash of a note the carry put back, once its history is
    /// in: they go last, so a note in this device's trash never shows up
    /// empty in the trash elsewhere first.
    fn finish_made(&mut self, id: &str) -> Result<()> {
        let key = format!("{CARRY_MADE}{id}");
        let Some(raw) = self.store.meta(&key)? else {
            return Ok(());
        };
        let made: MadeHere = serde_json::from_slice(&raw)?;
        if made.sensitive {
            let mut row = self.store.note(id)?;
            if !row.sensitive {
                row.sensitive = true;
                self.store.put_note(&row)?;
            }
        }
        if made.pinned {
            self.set_pinned(id, true)?;
        }
        if made.trashed && self.store.note(id)?.trashed_at.is_none() {
            self.trash_note(id)?;
        }
        // An earlier try may have changed the row and stopped before the
        // manifest: the manifest is written from the row again, so the
        // other devices see the note pinned or in the trash too.
        self.mirror_note(id)?;
        self.store.delete_meta(&key)?;
        // A note put back may be an article a matrix cites, whose cells a
        // summary made while it was missing left out (phase 20, 8b2b3).
        self.matrices_follow_guards();
        Ok(())
    }

    /// Merges a carried history into a note, as an edit of this device:
    /// only what the note lacks is stored and sent.
    fn merge_carried(&mut self, id: &str, snapshot: &[u8]) -> Result<()> {
        let update = (|| -> Result<Option<Vec<u8>>> {
            let doc = self.doc(id)?;
            let before = doc.version();
            // What it adds is read below, merged or not by a scrub.
            let _ = doc.import(snapshot)?;
            Ok(if doc.version() == before {
                None
            } else {
                Some(doc.updates_since(&before)?)
            })
        })();
        let stored = update.and_then(|u| self.after_change(id, u).map(|_| ()));
        if stored.is_err() {
            // The document in memory may hold what was not stored: read it
            // again from the store next time.
            self.docs.remove(id);
        }
        stored
    }

    /// Where a brought-back note goes: its folder if the vault has it, or
    /// brought back with the folders above it that no device removed
    /// after seeing them; the top of the vault when its folder was removed.
    fn carried_folder(
        &mut self,
        folder: Option<&str>,
        merged: &Manifest,
    ) -> Result<Option<String>> {
        let Some(id) = folder else { return Ok(None) };
        if self.require_folder(id).is_ok() {
            return Ok(Some(id.into()));
        }
        let all = merged.folders();
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        let mut at = Some(id.to_owned());
        while let Some(cur) = at.take() {
            if self.require_folder(&cur).is_ok() || !seen.insert(cur.clone()) {
                break;
            }
            let Some(f) = all.iter().find(|f| f.id == cur) else {
                break;
            };
            chain.push(f.clone());
            at.clone_from(&f.parent);
        }
        if chain.first().is_none_or(|f| f.id != id) {
            return Ok(None);
        }
        for f in chain.iter().rev() {
            let parent = f
                .parent
                .as_deref()
                .filter(|p| self.require_folder(p).is_ok())
                .map(str::to_owned);
            self.recreate_folder(f, parent.as_deref())?;
        }
        Ok(Some(id.into()))
    }

    /// One carried file: `true` once its turn is over (put back, already
    /// here, or let go). Waits while its note is in the trash.
    fn carry_file(&mut self, f: &CarriedFile, merged: &Manifest) -> Result<bool> {
        // Removed by a device that had seen it, or listed already.
        if merged.attachment(&f.id).is_none() || self.manifest.attachment(&f.id).is_some() {
            return Ok(true);
        }
        let fingerprint = self.mk.asset_index().fingerprint(&f.sha256);
        if self
            .manifest
            .attachments()
            .iter()
            .any(|a| a.fingerprint == fingerprint)
        {
            return Ok(true);
        }
        // Its note gone for good lets the file go. Any other failure to
        // read the note keeps the file for the next poll: its pieces may be
        // the only copy.
        let note = match self.store.note(&f.note) {
            Ok(note) => note,
            Err(StoreError::NotFound(_)) => return Ok(true),
            Err(e) => return Err(e.into()),
        };
        if note.trashed_at.is_some() {
            return Ok(false);
        }
        // The reader already failed on it in this session: it waits for the
        // next one rather than hold the vault again on every poll.
        if self.carry_unread.contains(&f.id) {
            return Ok(false);
        }
        let mut pieces = Vec::with_capacity(f.pieces as usize);
        for i in 0..f.pieces {
            match self.store.meta(&format!("{CARRY_PIECE}{}/{i}", f.id))? {
                Some(p) => pieces.push(p),
                None => return Ok(true),
            }
        }
        let opened = serde_json::from_str::<WrappedAssetKey>(&f.key)
            .ok()
            .filter(|w| w.asset_id == f.id)
            .and_then(|w| w.unwrap(&self.mk).ok())
            .and_then(|key| key.open_file(&f.id, &pieces).ok())
            .filter(|bytes| file_fingerprint(bytes) == f.sha256);
        let Some(bytes) = opened else {
            eprintln!(
                "Quark Notes: a file kept from before the change of keys no longer opens; it is let go"
            );
            return Ok(true);
        };
        match self.attach_carried(&f.note, &f.name, &bytes) {
            // A note in the trash may come back: the pieces stay.
            Err(CoreError::Attachment(AttachmentError::InTrash)) => Ok(false),
            // A reader that failed may read the file in the next session;
            // until then the carry skips it. The pieces stay.
            Err(CoreError::Attachment(AttachmentError::ReaderFailed)) => {
                self.carry_unread.insert(f.id.clone());
                Ok(false)
            }
            Ok(()) | Err(CoreError::Attachment(_) | CoreError::ReadOnly(_)) => Ok(true),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KdfParams, NoteKind};

    fn listed(w: &Workspace, id: &str) -> crate::manifest::ManifestNote {
        w.manifest.notes().into_iter().find(|n| n.id == id).unwrap()
    }

    fn vault(dir: &Path) -> Workspace {
        Workspace::create(dir, "senha-de-teste-longa", KdfParams::insecure_fast())
            .unwrap()
            .0
    }

    /// What the device that changed the keys lists: the manifest a carry
    /// is decided against.
    /// A note written on the old account (marked sensitive or not) whose
    /// text waits on a new device to be put back: the folders on disk, the
    /// note's id, the old account's listing and the new device.
    /// A note of another vault waiting to be carried here: its id, the
    /// manifest it is carried against and this vault. `sensitive` marks the
    /// note itself; `guarded_folder_gone` puts it in a marked folder that a
    /// third device deleted without holding the note (so the list still
    /// names the folder, which no longer exists).
    fn waiting_note(
        text: &str,
        sensitive: bool,
        guarded_folder_gone: bool,
    ) -> ([tempfile::TempDir; 2], String, Manifest, Workspace) {
        let (d1, d2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let mut other = vault(d1.path());
        let folder = if guarded_folder_gone {
            let f = other.create_folder("Pacientes", None).unwrap();
            other.set_folder_sensitive(&f.id, true).unwrap();
            Some(f.id)
        } else {
            None
        };
        let id = other
            .create_note(folder.as_deref(), NoteKind::Doc)
            .unwrap()
            .id;
        other.set_note_text(&id, text).unwrap();
        if sensitive {
            other.set_note_sensitive(&id, true).unwrap();
        }
        let snapshot = other.peek_doc(&id, NoteDoc::snapshot).unwrap().unwrap();
        let merged = listing_of(&other);
        if let Some(f) = &folder {
            merged.remove_folder(f).unwrap();
            merged.mark_guarded_gone(f).unwrap();
        }
        let w = vault(d2.path());
        w.store
            .set_meta(&format!("{CARRY_NOTE}{id}"), &snapshot)
            .unwrap();
        ([d1, d2], id, merged, w)
    }

    fn listing_of(w: &Workspace) -> Manifest {
        Manifest::load(w.peer, Some(&w.manifest.snapshot().unwrap()), &[]).unwrap()
    }

    /// A PDF attached on another vault: the manifest a carry is decided
    /// against, which lists it, with the note it is on there, its id and
    /// its bytes.
    fn attached_elsewhere(dir: &Path, words: &str) -> (Manifest, String, String, Vec<u8>) {
        let mut other = vault(dir);
        let note = other.create_note(None, NoteKind::Doc).unwrap().id;
        let pdf = crate::attachment::tests::pdf("Artigo", None, words);
        let id = match other.attach_pdf(&note, "artigo.pdf", &pdf).unwrap() {
            crate::PdfAdded::Kept { attachment, .. } => attachment.id,
            got => panic!("expected Kept, got {got:?}"),
        };
        (listing_of(&other), note, id, pdf)
    }

    /// `bytes` kept in `w`'s carry as file `id` for `note`: sealed under a
    /// new file key wrapped under `w`'s Master Key, its pieces stored.
    fn carried_here(w: &mut Workspace, id: &str, note: &str, bytes: &[u8]) -> CarriedFile {
        let key = qn_crypto::AssetKey::generate().unwrap();
        let pieces = key.seal_file(id, bytes).unwrap();
        for (i, p) in pieces.iter().enumerate() {
            w.store
                .set_meta(&format!("{CARRY_PIECE}{id}/{i}"), p)
                .unwrap();
        }
        CarriedFile {
            id: id.to_owned(),
            note: note.to_owned(),
            name: "artigo.pdf".into(),
            sha256: file_fingerprint(bytes),
            key: serde_json::to_string(&key.wrap(&w.mk, id).unwrap()).unwrap(),
            pieces: pieces.len() as u32,
        }
    }

    const FAIL_MANIFEST: &str = "CREATE TEMP TRIGGER fail_manifest BEFORE INSERT ON manifest_updates \
        BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;";

    /// A carried file whose note cannot be read just now (the store failed)
    /// waits for the next poll: its pieces may be the only copy. Only a note
    /// that is not here at all lets it go.
    #[test]
    fn a_carried_file_waits_while_its_note_cannot_be_read() {
        let (d1, d2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (merged, note, id, pdf) = attached_elsewhere(d1.path(), "um");
        let mut w = vault(d2.path());
        let f = CarriedFile {
            id,
            note,
            name: "artigo.pdf".into(),
            sha256: file_fingerprint(&pdf),
            key: String::new(),
            pieces: 1,
        };
        w.store
            .run_sql_for_tests("ALTER TABLE notes RENAME TO notes_fora")
            .unwrap();
        assert!(
            w.carry_file(&f, &merged).is_err(),
            "a failed read keeps the file"
        );
        w.store
            .run_sql_for_tests("ALTER TABLE notes_fora RENAME TO notes")
            .unwrap();
        assert!(
            w.carry_file(&f, &merged).unwrap(),
            "a note not here lets the file go"
        );
    }

    /// A carried PDF the isolated reader fails on keeps its pieces and is
    /// not tried again in the same session (each try may hold the vault
    /// for the reader's full time); a new session tries it again.
    #[test]
    fn a_carried_file_the_reader_fails_on_waits_for_the_next_session() {
        let (d1, d2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (merged, _, id, bytes) = attached_elsewhere(d1.path(), "tres");
        let mut w = vault(d2.path());
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let f = carried_here(&mut w, &id, &note, &bytes);
        w.fail_pdf_reader = true;
        assert!(
            !w.carry_file(&f, &merged).unwrap(),
            "a failed reader keeps it"
        );
        assert!(w.carry_unread.contains(&id));
        // The reader would work now, but this session does not try again.
        assert!(!w.carry_file(&f, &merged).unwrap(), "skipped this session");
        assert!(w.attachments(&note).unwrap().is_empty());
        assert!(
            w.store
                .meta(&format!("{CARRY_PIECE}{id}/0"))
                .unwrap()
                .is_some()
        );
        // A new session (the set starts empty) reads it and puts it back.
        w.carry_unread.clear();
        assert!(
            w.carry_file(&f, &merged).unwrap(),
            "read in the next session"
        );
        assert_eq!(w.attachments(&note).unwrap().len(), 1);
    }

    /// The pin and trash a note kept from an earlier change of keys are
    /// not lost when putting the note back fails half way: the retry still
    /// puts it in the trash, here and in the manifest.
    #[test]
    fn a_mark_from_an_earlier_change_survives_a_failed_try() {
        let (_dirs, id, merged, mut w) = waiting_note("# Na lixeira", false, false);
        let made_key = format!("{CARRY_MADE}{id}");
        let made = MadeHere {
            pinned: false,
            trashed: true,
            sensitive: false,
        };
        w.store
            .set_meta(&made_key, &serde_json::to_vec(&made).unwrap())
            .unwrap();
        let n = CarriedNote {
            id: id.clone(),
            kind: NoteKind::Doc.as_str().into(),
            received: false,
        };
        let caught = HashSet::new();
        w.store.run_sql_for_tests(FAIL_MANIFEST).unwrap();
        assert!(w.carry_note(&n, &merged, &caught).is_err());
        assert!(
            w.store.meta(&made_key).unwrap().is_some(),
            "the mark from the earlier change stays for the retry"
        );
        w.store
            .run_sql_for_tests("DROP TRIGGER fail_manifest")
            .unwrap();
        assert!(w.carry_note(&n, &merged, &caught).unwrap());
        assert!(w.store.note(&id).unwrap().trashed_at.is_some());
        assert!(
            listed(&w, &id).trashed.is_some(),
            "in the trash for the others too"
        );
        assert_eq!(w.read_note(&id).unwrap().body, "# Na lixeira");
    }

    /// A note marked sensitive on the old account comes back marked
    /// (phase 20, deliverable 8b): the new account never lists it free,
    /// here or for the other devices, and its text stays behind the drawer.
    #[test]
    fn a_carried_note_keeps_its_sensitive_mark() {
        // Marked itself, or guarded by a marked folder deleted elsewhere by
        // a device that did not hold it.
        for (sensitive, gone) in [(true, false), (false, true)] {
            let (_dirs, id, merged, mut w) = waiting_note("# Prontuário", sensitive, gone);
            let n = CarriedNote {
                id: id.clone(),
                kind: NoteKind::Doc.as_str().into(),
                received: false,
            };
            assert!(w.carry_note(&n, &merged, &HashSet::new()).unwrap());
            let row = w.store.note(&id).unwrap();
            assert!(row.sensitive, "marked here ({sensitive}, {gone})");
            assert_eq!(row.folder_id, None);
            assert!(listed(&w, &id).sensitive, "marked for the others too");
            assert!(w.note_guarded(&id).unwrap());
        }
    }

    /// A carried note brings the matrices in step with the marks (phase
    /// 20, 8b2b3): a matrix whose search text no longer fits them, as one
    /// summed up while a cited article was missing, is remade.
    #[test]
    fn a_carried_note_brings_the_matrices_in_step_with_the_marks() {
        let (_dirs, id, merged, mut w) = waiting_note("# Artigo", false, false);
        let bib = "@article{lima2023,\n  title = {Caminhada},\n  author = {Lima, Clara},\n  year = {2023}\n}";
        let article = w.import_references(None, bib).unwrap().added[0].id.clone();
        let m = w.create_note(None, NoteKind::Matrix).unwrap().id;
        let ops: Vec<crate::MatrixOp> = serde_json::from_value(serde_json::json!([
            {"op": "addColumn", "id": "pop", "name": "Amostra"},
            {"op": "addRow", "id": "a", "note": article},
            {"op": "setCell", "row": "a", "col": "pop", "text": "84 adultos",
             "page": 2, "quote": "foram incluídos"},
        ]))
        .unwrap();
        w.matrix_apply(&m, &ops).unwrap();
        let found = |w: &Workspace| {
            w.search("incluídos")
                .unwrap()
                .iter()
                .any(|h| h.note.id == m)
        };
        assert!(found(&w));
        // A mark that reached the store past the matrices.
        let mut row = w.store.note(&article).unwrap();
        row.sensitive = true;
        w.store.put_note(&row).unwrap();
        assert!(found(&w));
        let n = CarriedNote {
            id,
            kind: NoteKind::Doc.as_str().into(),
            received: false,
        };
        assert!(w.carry_note(&n, &merged, &HashSet::new()).unwrap());
        assert!(!found(&w), "the matrix kept the guarded cells");
    }

    /// A change of keys made on this device before a joining of new keys
    /// put every file back: the files still waiting open under the new
    /// Master Key, so the next carry poll can put them back.
    #[test]
    fn a_change_of_keys_here_keeps_the_waiting_files_open() {
        let d = tempfile::tempdir().unwrap();
        let mut w = vault(d.path());
        let bytes = crate::attachment::tests::pdf("Artigo", None, "dois");
        let id = "arquivo-que-espera".to_owned();
        let f = carried_here(&mut w, &id, "nota", &bytes);
        w.store
            .set_meta(CARRY_FILES, &serde_json::to_vec(&vec![f]).unwrap())
            .unwrap();
        let phrase = w.begin_master_rotation("senha-de-teste-longa").unwrap();
        w.confirm_master_rotation(phrase.expose()).unwrap();
        let waiting = w.carried_files().unwrap();
        assert_eq!(waiting.len(), 1);
        let mut kept = Vec::new();
        for i in 0..waiting[0].pieces {
            kept.push(
                w.store
                    .meta(&format!("{CARRY_PIECE}{id}/{i}"))
                    .unwrap()
                    .unwrap(),
            );
        }
        let opened = serde_json::from_str::<WrappedAssetKey>(&waiting[0].key)
            .unwrap()
            .unwrap(&w.mk)
            .expect("the key opens under the new Master Key")
            .open_file(&id, &kept)
            .unwrap();
        assert_eq!(opened, bytes);
    }

    /// A note brought back in the trash: an earlier try put it in the
    /// trash on this device and stopped before writing the manifest. The
    /// retry writes the manifest too, so the other devices see it there.
    #[test]
    fn a_retry_puts_in_the_manifest_what_an_earlier_try_left_only_in_the_row() {
        let d = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(d.path(), "senha-de-teste-longa", KdfParams::insecure_fast())
            .unwrap()
            .0;
        let id = w.create_note(None, NoteKind::Doc).unwrap().id;
        let mut row = w.store.note(&id).unwrap();
        row.trashed_at = Some(1);
        w.store.put_note(&row).unwrap();
        assert!(listed(&w, &id).trashed.is_none());
        let key = format!("{CARRY_MADE}{id}");
        let made = MadeHere {
            pinned: false,
            trashed: true,
            sensitive: false,
        };
        w.store
            .set_meta(&key, &serde_json::to_vec(&made).unwrap())
            .unwrap();
        w.finish_made(&id).unwrap();
        assert!(
            listed(&w, &id).trashed.is_some(),
            "in the trash for the others too"
        );
        assert!(w.store.meta(&key).unwrap().is_none());
    }

    /// A device that joined the new keys and was cut before it opened them:
    /// its new 24 words were typed to get there, so the unlock that finds
    /// the new database does not take it for a vault being made.
    #[test]
    fn a_cut_after_joining_new_keys_does_not_ask_for_the_words() {
        let d = tempfile::tempdir().unwrap();
        let mut w = vault(d.path());
        let (header, new_mk, _) =
            Vault::rotate_master(&w.header, &w.mk, "senha-de-teste-longa").unwrap();
        let copy = d.path().join(DB_NEXT);
        w.build_carry(&copy, &new_mk).unwrap();
        w.rename_copy_in(&copy, || {}).unwrap();
        finish(d.path(), &header).unwrap();
        drop(w);
        let w = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(!w.words_unchecked().unwrap());
    }
}
