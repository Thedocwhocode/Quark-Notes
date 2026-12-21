//! Sending again what a sync server lost when it came back from a backup
//! (phase 14, deliverable 7b).
//!
//! A backup is taken once a night. If the server's disk is lost and the
//! data comes back from the latest backup, everything the server confirmed
//! after that night is gone from it: edits, new notes, key changes, shares,
//! removals and device revocations. The devices still hold all of it,
//! marked as sent. So each device, once it sees that the server came back
//! from a backup, forgets what the server had confirmed and sends again
//! everything it holds, as when the vault moves to another server, but on
//! the same server and account: the edits merge with what is there (the
//! notes are CRDTs, so a change the server already has changes nothing),
//! our notes' newest keys are announced again (step by step, when the
//! restored log stops a few keys short), everyone on our notes is invited
//! again, and removals and device revocations this device made are told
//! again.
//!
//! The device knows it from the server's log generation (protocol 14,
//! [`ServerMsg::Welcome`](qn_sync_proto::ServerMsg::Welcome)), which the
//! backup leaves out, so data brought back from it gets a new one; or,
//! for data brought back some other way, from a log that ends before the
//! place this device already read up to.
//!
//! > Analogy: a shop's ledger burns and the owner brings back last month's
//! > photocopy. Every customer who notices the new stamp on the cover, or
//! > that the ledger stops before their last receipt, hands in a copy of
//! > every receipt they hold; receipts the ledger already lists are simply
//! > set aside.

use std::collections::{HashMap, HashSet};

use qn_sync_proto::{AccountId, ClientMsg, DeviceInfo, DocId, Fixed, ItemKind};
use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;

use super::{
    ACCOUNT_CLOSE, DeviceView, EPOCH_READ, EPOCH_REUSED, LEFT_OUT_BY_RESTORE, PENDING_REVOKES,
    PendingDelete, PendingRevoke, REUSED_STEP, SyncSession, Target, device_view, store_left_out,
    store_pending_deletes,
};
use crate::history::owe_folds;
use crate::workspace::MANIFEST_FOLD;
use crate::{CoreError, Result, Workspace, now_ms};

/// Meta key: the log generation the server named at the last login
/// (protocol 14). It goes with everything else tied to a server when the
/// vault moves to another one (`Store::clear_sync_state`).
const SYNC_GENERATION: &str = "sync_log_generation";

/// Set (in `meta`) once the server is seen to have come back from a
/// backup, until every step of sending again what it lost is done (see
/// [`Workspace::finish_restore`]). Every step can run again, so one cut
/// short is simply done again from the start.
pub(super) const SYNC_RESTORED: &str = "sync_restored";

/// Meta key prefix: what this server confirmed that a backup taken
/// before it would lose, one key per item so each confirmation writes one
/// row (a JSON list rewritten whole would grow with every removal):
///
/// - `restore_done:removal:{doc}:{member}`: a person taken off a note of
///   ours (dropped when they are shared the note again);
/// - `restore_done:device:{key}`: another device of this account revoked;
/// - `restore_done:delete:{doc}`: a document of ours deleted, its value
///   `1` when the deletion waited for the index change
///   ([`PendingDelete::behind_index`]);
/// - `restore_done:fold:{note}`: a note whose history was folded on the
///   server after it was scrubbed here, so it held no forgotten text;
/// - `restore_done:manifest_fold`: the same, for the folder list.
///
/// Each is a few dozen bytes, kept for as long as the vault syncs with
/// this server, and goes with everything else tied to it when the vault
/// moves to another server or account (`Store::clear_sync_state`, which
/// names the same prefix).
const DONE: &str = "restore_done:";

/// Meta key prefix: removals and revocations still to be told again to a
/// server that came back from a backup (`restore_owed:removal:…` and
/// `restore_owed:device:…`, named like their [`DONE`] keys), each dropped
/// once the server answers it. Deletions and folds owed again go to the
/// lists that already carry them ([`PENDING_DELETES`](super::PENDING_DELETES), `NOTE_FOLDS` and
/// [`MANIFEST_FOLD`]).
const OWED: &str = "restore_owed:";

/// Meta key: the other devices of this account that the server listed
/// here (JSON, see [`KnownDevice`]), so a device that a server back from a
/// backup no longer lists can still be shown and revoked (CodeRabbit on PR
/// 100). Kept across a restore of the same server ([`Workspace::finish_restore`]),
/// cleared on a move to another one (`Store::clear_sync_state`, which names
/// the same key).
pub(super) const KNOWN_DEVICES: &str = "sync_known_devices";

/// How many of those devices are kept, the most recently seen first: an
/// account rarely has more than a handful, and a few dozen bytes each.
const KNOWN_DEVICES_MAX: usize = 64;

/// Meta key prefix: the records that closed this vault's old accounts
/// on this server after a change of keys (`closed_account:{n}`, each an
/// [`AccountClose`](super::AccountClose) as [`ACCOUNT_CLOSE`] held it),
/// kept once the server confirmed the close. A server that comes back
/// from a backup taken before the close opens the old account again, and
/// a second change of keys would close the account in use now, not that
/// one: this device closes it again with the record it kept (CodeRabbit
/// on PR 100). Kept across a restore and a move to the new account (not
/// in `Store::clear_sync_state`), forgotten on a move to another server
/// ([`forget_closes`]).
///
/// > Analogy: keeping the stub of a cancelled card. If the bank's records
/// > roll back to before the cancellation, the stub is what lets you
/// > cancel that same card again, rather than the card you carry now.
const CLOSED: &str = "closed_account:";

/// Meta key prefix: those records owed again to a server that came back
/// from a backup, named like their [`CLOSED`] keys; one at a time moves
/// into [`ACCOUNT_CLOSE`], whose session closes it ([`close_settled`]).
const CLOSE_OWED: &str = "closed_account_owed:";

/// How many of those records are kept, the newest: each takes about
/// 33 KiB and a vault rarely changes its keys more than once in a while.
const CLOSED_KEPT: usize = 4;

/// The close in [`ACCOUNT_CLOSE`] is over, inside the caller's
/// transaction: confirmed by the server (`record` is its bytes, kept
/// under [`CLOSED`] unless already there) or given up (`None`). The record
/// goes, and the next owed again after a restore takes its place, so the
/// next session closes that one.
pub(super) fn close_settled(st: &qn_store::Store, record: Option<&[u8]>) -> qn_store::Result<()> {
    if let Some(record) = record {
        let kept = secret_rows(st, CLOSED)?;
        if !kept.iter().any(|(_, v)| v.as_slice() == record) {
            let next = kept
                .last()
                .and_then(|(k, _)| k[CLOSED.len()..].parse::<u64>().ok())
                .map_or(0, |n| n + 1);
            st.set_meta(&format!("{CLOSED}{next:010}"), record)?;
            // The oldest go first: the list is in key order, and the one
            // just written is the newest.
            for (k, _) in kept
                .iter()
                .take((kept.len() + 1).saturating_sub(CLOSED_KEPT))
            {
                st.delete_meta(k)?;
            }
        }
    }
    st.delete_meta(ACCOUNT_CLOSE)?;
    next_owed_close(st)
}

/// Moves the first close owed again into [`ACCOUNT_CLOSE`] when no close
/// is waiting there, inside the caller's transaction.
fn next_owed_close(st: &qn_store::Store) -> qn_store::Result<()> {
    if st
        .meta(ACCOUNT_CLOSE)?
        .map(zeroize::Zeroizing::new)
        .is_some()
    {
        return Ok(());
    }
    let owed = secret_rows(st, CLOSE_OWED)?;
    if let Some((k, v)) = owed.first() {
        st.set_meta(ACCOUNT_CLOSE, v)?;
        st.delete_meta(k)?;
    }
    Ok(())
}

/// Forgets the closes kept for this server and the ones owed again to it,
/// inside the caller's transaction: the vault moves to another server,
/// which never held those accounts.
pub(super) fn forget_closes(st: &qn_store::Store) -> qn_store::Result<()> {
    for prefix in [CLOSED, CLOSE_OWED] {
        for (k, _) in &secret_rows(st, prefix)? {
            st.delete_meta(k)?;
        }
    }
    Ok(())
}

/// The meta rows under `prefix`, each value erased from memory when it is
/// dropped, on every way out, an early error included: a close record
/// holds the secret key of the login that closes the old account. Like
/// stubs that shred themselves when you leave the room, whichever door you
/// take.
fn secret_rows(
    st: &qn_store::Store,
    prefix: &str,
) -> qn_store::Result<Vec<(String, zeroize::Zeroizing<Vec<u8>>)>> {
    Ok(st
        .meta_prefixed(prefix)?
        .into_iter()
        .map(|(k, v)| (k, zeroize::Zeroizing::new(v)))
        .collect())
}

/// One other device of this account, as the server last listed it.
#[derive(Serialize, Deserialize)]
struct KnownDevice {
    /// The device's public key, hex.
    id: String,
    created_at: i64,
    last_seen: i64,
}

/// The key of a removal of `member` from our document `doc`, under `base`
/// ([`DONE`] or [`OWED`]).
fn removal_key(base: &str, doc: [u8; 16], member: [u8; 16]) -> String {
    format!(
        "{base}removal:{}:{}",
        Fixed(doc).to_hex(),
        Fixed(member).to_hex()
    )
}

/// The key of the revocation of our device `device`, under `base`.
fn device_key(base: &str, device: [u8; 32]) -> String {
    format!("{base}device:{}", Fixed(device).to_hex())
}

/// The key of the deletion of our document `doc` (see [`DONE`]).
fn delete_key(doc: [u8; 16]) -> String {
    format!("{DONE}delete:{}", Fixed(doc).to_hex())
}

/// The key that remembers a fold of note `note_id`'s history on the server
/// (see [`DONE`]).
pub(crate) fn fold_done_key(note_id: &str) -> String {
    format!("{DONE}fold:{note_id}")
}

/// The key that remembers a fold of the folder list on the server (see
/// [`DONE`]).
pub(crate) const MANIFEST_FOLD_DONE: &str = "restore_done:manifest_fold";

/// The removals kept under `base`, as `(document, member)`.
fn removals_under(st: &qn_store::Store, base: &str) -> Result<Vec<([u8; 16], [u8; 16])>> {
    let prefix = format!("{base}removal:");
    Ok(st
        .meta_prefixed(&prefix)?
        .into_iter()
        .filter_map(|(k, _)| {
            let (doc, member) = k[prefix.len()..].split_once(':')?;
            Some((
                Fixed::<16>::from_hex(doc)?.0,
                Fixed::<16>::from_hex(member)?.0,
            ))
        })
        .collect())
}

/// The device revocations kept under `base`.
fn devices_under(st: &qn_store::Store, base: &str) -> Result<Vec<[u8; 32]>> {
    let prefix = format!("{base}device:");
    Ok(st
        .meta_prefixed(&prefix)?
        .into_iter()
        .filter_map(|(k, _)| Some(Fixed::<32>::from_hex(&k[prefix.len()..])?.0))
        .collect())
}

/// Forgets the removal of `member` from `doc`, confirmed or owed, inside
/// the caller's transaction: they were shared the note again, so a server
/// that comes back from a backup is not told to take them off.
pub(crate) fn removal_undone(
    st: &qn_store::Store,
    doc: [u8; 16],
    member: [u8; 16],
) -> qn_store::Result<()> {
    st.delete_meta(&removal_key(DONE, doc, member))?;
    st.delete_meta(&removal_key(OWED, doc, member))
}

/// The error that ends the session once the restore is noticed: the next
/// one starts on what this device sends again.
pub(super) fn reconnect() -> CoreError {
    CoreError::Invalid(
        "the sync server came back from a backup; sending again what it lost, then connecting again"
            .into(),
    )
}

impl Workspace {
    /// The log generation the server named at login (protocol 14). A new
    /// one, after another was seen here, means the server's data came back
    /// from a backup: what it lost is sent again (see the module) and the
    /// session starts over. The first one seen is only remembered: a vault
    /// that synced before protocol 14 has nothing to compare it with (a log
    /// shorter than what it read still tells, see
    /// [`Workspace::log_shorter`]).
    pub(super) fn generation_seen(&mut self, generation: Option<Fixed<16>>) -> Result<()> {
        let Some(generation) = generation else {
            return Ok(());
        };
        match self.store.meta(SYNC_GENERATION)? {
            Some(seen) if seen.as_slice() == generation.0.as_slice() => Ok(()),
            None => self
                .store
                .set_meta(SYNC_GENERATION, &generation.0)
                .map_err(Into::into),
            Some(_) => {
                // The new generation and the mark that the work is owed go
                // together: a stop in between either leaves both (the work
                // is done at the next start) or neither (noticed again).
                self.store.transaction(|st| {
                    st.set_meta(SYNC_GENERATION, &generation.0)?;
                    st.set_meta(SYNC_RESTORED, b"1")
                })?;
                self.finish_restore()?;
                Err(reconnect())
            }
        }
    }

    /// The server says a document's log ends at `head`, before `since`,
    /// the place this device had read up to when it asked to follow it:
    /// logs never shrink (a deleted document is never used again, and a
    /// fold or an emptying keeps the head), so the server lost data, most
    /// likely brought back from a backup by hand without making a new
    /// generation. Handled as a new generation.
    pub(super) fn log_shorter(&mut self, head: u64, since: u64) -> Result<()> {
        if head >= since {
            return Ok(());
        }
        self.store.set_meta(SYNC_RESTORED, b"1")?;
        self.finish_restore()?;
        Err(reconnect())
    }

    /// Sends again everything a server that came back from a backup may
    /// have lost (see the module): what the server had confirmed is
    /// forgotten (its name, the generation just seen, the removals still
    /// waiting on their key epoch and what it confirmed that a backup would
    /// lose ([`DONE`]) stay: it is the same server; a removal whose epoch
    /// was stored is owed again, see below), and everything the vault holds is
    /// queued again, with our notes' newest keys announced, everyone on our
    /// notes invited again, the files we list sent again, and our removals,
    /// revocations, deletions and folds owed again. Every step can run
    /// again, like a move to another server.
    pub(super) fn finish_restore(&mut self) -> Result<()> {
        if self.store.meta(SYNC_RESTORED)?.is_none() {
            return Ok(());
        }
        // A removal still waiting on its key epoch stays as it is: that
        // epoch is still queued under its own id and gets its place in the
        // restored log when it is stored. One whose epoch the old log had
        // stored names a place in that log (`PendingRevoke::epoch_seq`),
        // which the restored log numbers anew: sent with it, it could take
        // off a share made after the key that left the person out. It
        // becomes a removal owed again, whose place is read from the
        // restored log before it goes ([`Workspace::restore_owed_removals`];
        // CodeRabbit on PR 100).
        //
        // > Analogy: a seat number from an old seating chart. After the
        // > hall is rearranged, the guest is found by name on the new chart,
        // > never by the old number.
        let (placed, waiting): (Vec<PendingRevoke>, Vec<PendingRevoke>) = self
            .pending_revokes()?
            .into_iter()
            .partition(|p| p.epoch_stored);
        let mut kept: Vec<(String, Vec<u8>)> = ["sync_server_name", SYNC_GENERATION, KNOWN_DEVICES]
            .into_iter()
            .filter_map(|k| {
                self.store
                    .meta(k)
                    .transpose()
                    .map(|v| v.map(|v| (k.to_owned(), v)))
            })
            .collect::<std::result::Result<_, _>>()?;
        kept.extend(self.store.meta_prefixed(DONE)?);
        // Removals already owed again stay owed, so a restore cut short and
        // done again keeps the ones made from `placed` above.
        kept.extend(self.store.meta_prefixed(&format!("{OWED}removal:"))?);
        if !waiting.is_empty() {
            kept.push((PENDING_REVOKES.to_owned(), serde_json::to_vec(&waiting)?));
        }
        for p in &placed {
            kept.push((removal_key(OWED, p.doc, p.member), b"1".to_vec()));
        }
        // What this device read stays read: the same server, and the
        // epochs it lost are announced again below. A note whose newest
        // key came here before its epoch was read may have left out people
        // still listed here, and the restored log may not show that epoch
        // any more: they leave the list first (fail closed, as a move to
        // another server does), so the key announced again never reaches
        // them (CodeRabbit on PR 100). Kept read, a restore cut short and
        // done again takes off no one else.
        kept.extend(self.store.meta_prefixed(EPOCH_READ)?);
        let left_out = self.left_out_before_move()?;
        let marks = self.left_out_marks(&left_out)?;
        self.store.transaction(|st| {
            st.clear_sync_state()?;
            for (k, v) in &kept {
                st.set_meta(k, v)?;
            }
            store_left_out(st, &left_out, &marks, LEFT_OUT_BY_RESTORE)
        })?;
        self.seed_sync()?;
        self.restart_on_new_server()?;
        self.reshare_after_account_move()?;
        self.queue_listed_copies()?;
        self.owe_again_after_restore()?;
        self.store.delete_meta(SYNC_RESTORED)?;
        Ok(())
    }

    /// What this device had the server confirm ([`DONE`]), owed again to a
    /// server that came back from a backup, in one write:
    ///
    /// - each removal from a note of ours, unless the person is back on it
    ///   (shared again, or a share on its way) or the note is gone or not
    ///   ours;
    /// - each revocation of one of our devices (the server keeps a device
    ///   it never saw as revoked, so one revoked after the backup is still
    ///   refused when it logs in);
    /// - each deletion of a document of ours, which the backup brought back
    ///   (deleting a document the server does not have is answered like a
    ///   deletion, so one made before the backup costs one message);
    /// - each fold of a note of ours, and of the folder list, made after a
    ///   scrub: the backup brought back the history the fold had dropped,
    ///   text the note no longer shows;
    /// - each old account this device closed after a change of keys
    ///   ([`CLOSED`]): a backup from before the close opened it again
    ///   (closing an account already closed costs one session).
    fn owe_again_after_restore(&mut self) -> Result<()> {
        let mine = self.account().0;
        let mut own: HashMap<[u8; 16], String> = HashMap::new();
        for note_id in self.store.all_note_ids()? {
            if self.store.note_owner(&note_id)?.is_none() {
                own.insert(self.note_doc(&note_id)?.0.0, note_id);
            }
        }
        let pending = self.pending_shares()?;
        let mut removals = Vec::new();
        for (doc, member) in removals_under(&self.store, DONE)? {
            if member == mine || pending.iter().any(|p| p.doc == doc && p.member == member) {
                continue;
            }
            let Some(note_id) = own.get(&doc) else {
                continue;
            };
            let back = self
                .store
                .members(note_id)?
                .into_iter()
                .any(|(account, _)| account == member);
            if !back {
                removals.push((doc, member));
            }
        }
        let devices = devices_under(&self.store, DONE)?;
        let server = self.configured_server()?;
        let mut deletes = self.pending_deletes()?;
        let before = deletes.len();
        if let Some(server) = &server {
            let prefix = format!("{DONE}delete:");
            for (k, v) in self.store.meta_prefixed(&prefix)? {
                let Some(doc) = Fixed::<16>::from_hex(&k[prefix.len()..]) else {
                    continue;
                };
                if !deletes
                    .iter()
                    .any(|p| p.doc == doc.0 && &p.server == server)
                {
                    deletes.push(PendingDelete {
                        doc: doc.0,
                        server: server.clone(),
                        behind_index: v.as_slice() != b"0",
                    });
                }
            }
        }
        let deletes = (deletes.len() != before)
            .then(|| serde_json::to_vec(&deletes))
            .transpose()?;
        let own_notes: HashSet<&str> = own.values().map(String::as_str).collect();
        let fold_prefix = fold_done_key("");
        let folds: Vec<String> = self
            .store
            .meta_prefixed(&fold_prefix)?
            .into_iter()
            .filter_map(|(k, _)| {
                let note_id = &k[fold_prefix.len()..];
                own_notes.contains(note_id).then(|| note_id.to_owned())
            })
            .collect();
        let manifest_fold = self.store.meta(MANIFEST_FOLD_DONE)?.is_some();
        let token: [u8; 16] = qn_crypto::random_bytes()?;
        self.store.transaction(|st| {
            for (doc, member) in &removals {
                st.set_meta(&removal_key(OWED, *doc, *member), b"1")?;
            }
            for device in &devices {
                st.set_meta(&device_key(OWED, *device), b"1")?;
            }
            if let Some(bytes) = &deletes {
                store_pending_deletes(st, Some(bytes))?;
            }
            owe_folds(st, folds.iter().map(String::as_str))?;
            if manifest_fold {
                st.set_meta(MANIFEST_FOLD, &token)?;
            }
            // Each old account this device closed, closed again (one
            // still waiting in ACCOUNT_CLOSE, from a restore cut short,
            // is not owed twice).
            let waiting = st.meta(ACCOUNT_CLOSE)?.map(zeroize::Zeroizing::new);
            for (k, v) in &secret_rows(st, CLOSED)? {
                if waiting.as_deref().map(Vec::as_slice) != Some(v.as_slice()) {
                    st.set_meta(&format!("{CLOSE_OWED}{}", &k[CLOSED.len()..]), v)?;
                }
            }
            next_owed_close(st)
        })?;
        Ok(())
    }

    /// The device revocations still owed to a server that came back from a
    /// backup, as the messages that tell it again (sent at login, see the
    /// `Welcome`).
    pub(super) fn restore_owed_devices(&self) -> Result<Vec<ClientMsg>> {
        devices_under(&self.store, OWED)?
            .into_iter()
            .map(|device| {
                Ok(ClientMsg::RevokeDevice {
                    device: Fixed(device),
                    signature: Fixed(self.identity.sign_device_revoke(&device)),
                    pq_signature: ByteBuf::from(self.identity.sign_device_revoke_pq(&device)?),
                })
            })
            .collect()
    }

    /// This account's devices as the server listed them (`items`; `me` is
    /// this device), followed by every other device this vault saw listed
    /// before and the server no longer lists, marked as off the server
    /// ([`DeviceView::on_server`]), and revoked when the server confirmed
    /// its revocation. A server that came back from a backup does not know
    /// a device that joined after it: shown here, it can still be revoked
    /// from this device before it logs in again (CodeRabbit on PR 100).
    ///
    /// > Analogy: the doorman's own notebook of everyone who ever got a key.
    /// > When the office's register is restored from an old copy, the
    /// > notebook still names the newer key holder, so the lock can still
    /// > be changed against them.
    pub(super) fn device_list(
        &self,
        items: &[DeviceInfo],
        me: &[u8; 32],
    ) -> Result<Vec<DeviceView>> {
        let mut known: Vec<KnownDevice> = match self.store.meta(KNOWN_DEVICES)? {
            // A list this version cannot read is started again.
            Some(v) => serde_json::from_slice(&v).unwrap_or_default(),
            None => Vec::new(),
        };
        let mut views: Vec<DeviceView> = items.iter().map(|d| device_view(d, me)).collect();
        for v in views.iter().filter(|v| !v.this_device) {
            match known.iter_mut().find(|k| k.id == v.id) {
                Some(k) => {
                    k.created_at = v.created_at;
                    k.last_seen = k.last_seen.max(v.last_seen);
                }
                None => known.push(KnownDevice {
                    id: v.id.clone(),
                    created_at: v.created_at,
                    last_seen: v.last_seen,
                }),
            }
        }
        known.sort_by_key(|k| std::cmp::Reverse(k.last_seen));
        known.truncate(KNOWN_DEVICES_MAX);
        for k in &known {
            if views.iter().any(|v| v.id == k.id) {
                continue;
            }
            let Some(device) = Fixed::<32>::from_hex(&k.id) else {
                continue;
            };
            if &device.0 == me {
                continue;
            }
            views.push(DeviceView {
                id: k.id.clone(),
                created_at: k.created_at,
                last_seen: k.last_seen,
                revoked: self.store.meta(&device_key(DONE, device.0))?.is_some(),
                this_device: false,
                on_server: false,
            });
        }
        self.store
            .set_meta(KNOWN_DEVICES, &serde_json::to_vec(&known)?)?;
        Ok(views)
    }

    /// The removals still owed to a server that came back from a backup,
    /// each sent once per connection, from the poll, and only once its
    /// note's log was read here and holds the note's newest key, the one
    /// that leaves the person out. The removal names where that key's epoch
    /// sits in the log, so it takes off only a grant made before it: a
    /// share that another device of ours made since the restore stays
    /// (CodeRabbit on PR 100). Someone back on the note here is skipped
    /// while their share is on its way (a share turned back owes the
    /// removal again), and no longer owed once on the note for good.
    ///
    /// > Analogy: a letter of dismissal dated after the last staff list.
    /// > It ends whoever was on that list, never someone hired after it.
    pub(super) fn restore_owed_removals(&mut self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        let owed = removals_under(&self.store, OWED)?;
        if owed.is_empty() {
            return Ok(vec![]);
        }
        let pending = self.pending_shares()?;
        let decided = self.decided_members();
        let mut out = Vec::new();
        let mut settled = Vec::new();
        // Marked sent only once every step that can fail is behind us: a
        // poll that fails halfway sends nothing, so nothing may count as
        // sent this connection (CodeRabbit on PR 100).
        let mut claims = Vec::new();
        for (doc, member) in owed {
            let id = Fixed(doc);
            let Some(Target::Note(note_id)) = s.targets.get(&id).cloned() else {
                continue;
            };
            if s.owed_removals_sent.contains(&(doc, member)) || !s.caught_up.contains(&id) {
                continue;
            }
            if pending.iter().any(|p| p.doc == doc && p.member == member) {
                continue;
            }
            let back = self
                .store
                .members(&note_id)?
                .into_iter()
                .any(|(account, _)| account == member);
            if back {
                settled.push((doc, member));
                continue;
            }
            let newest = self.newest_key_version(&note_id)?;
            let positions = self.epoch_positions(s, &note_id)?;
            let Some((&version, &top)) = positions.last_key_value() else {
                continue;
            };
            if version < newest {
                continue;
            }
            // The place of the key that left them out (the first one
            // logged from it on), not the newest: a share made after that
            // key, under it or a later one, is a share made knowing of the
            // removal and stays (CodeRabbit on PR 100). A share under an
            // older key loses to the removal, as on every device (see
            // `members`). With no decision to go by (no member record
            // here), the newest key's: a removal that never lands leaves
            // someone reading, while a share it takes by mistake is made
            // again in one step.
            let seq = decided
                .get(&(note_id, member))
                .and_then(|d| d.removed)
                .and_then(|removed| positions.range(removed..).next())
                .map_or(top, |(_, &seq)| seq);
            claims.push((doc, member));
            out.push(ClientMsg::Revoke {
                doc: id,
                member: Fixed(member),
                before: Some(seq),
            });
        }
        if !settled.is_empty() {
            self.store.transaction(|st| {
                for (doc, member) in &settled {
                    st.delete_meta(&removal_key(OWED, *doc, *member))?;
                }
                Ok(())
            })?;
        }
        s.owed_removals_sent.extend(claims);
        Ok(out)
    }

    /// The server confirmed that `member` is off `doc`: kept (unless it is
    /// this account leaving someone else's note, which nothing tells
    /// again), so a server that comes back from an older backup is told
    /// again, and no longer owed.
    pub(super) fn removal_confirmed(&mut self, doc: DocId, member: AccountId) -> Result<()> {
        let mine = member == self.account();
        self.store.transaction(|st| {
            if !mine {
                st.set_meta(&removal_key(DONE, doc.0, member.0), b"1")?;
            }
            st.delete_meta(&removal_key(OWED, doc.0, member.0))
        })?;
        Ok(())
    }

    /// The server confirmed that one of our devices is revoked: kept, and
    /// no longer owed (see [`Workspace::removal_confirmed`]).
    pub(super) fn device_revoke_confirmed(&mut self, device: [u8; 32]) -> Result<()> {
        self.store.transaction(|st| {
            st.set_meta(&device_key(DONE, device), b"1")?;
            st.delete_meta(&device_key(OWED, device))
        })?;
        Ok(())
    }

    /// The server in use confirmed that `doc` is deleted. A deletion of
    /// ours (owed here, see [`PENDING_DELETES`](super::PENDING_DELETES)) is no longer owed and is
    /// kept, in the same write, so a server that comes back from an older
    /// backup is asked again; one of another device's, or of a note that
    /// is not ours, changes nothing here (that device asks again itself).
    pub(super) fn deletion_confirmed(&mut self, doc: DocId) -> Result<()> {
        let Some(server) = self.configured_server()? else {
            return Ok(());
        };
        let mut pending = self.pending_deletes()?;
        let Some(at) = pending
            .iter()
            .position(|p| p.doc == doc.0 && p.server == server)
        else {
            return Ok(());
        };
        let entry = pending.remove(at);
        let left = (!pending.is_empty())
            .then(|| serde_json::to_vec(&pending))
            .transpose()?;
        let flag: &[u8] = if entry.behind_index { b"1" } else { b"0" };
        self.store.transaction(|st| {
            st.set_meta(&delete_key(doc.0), flag)?;
            store_pending_deletes(st, left.as_deref())
        })?;
        Ok(())
    }

    /// The server turned back the announcement, at version `announced`, of
    /// a key of `note_id` this device already held, because its log knows
    /// only up to `server_newest`: it came back from a backup taken before
    /// the note's latest key changes. Each version in between is announced
    /// first, oldest first and ahead of everything else queued for the
    /// note, built on the one before, with the keys this device holds; the
    /// turned-back announcement stays queued and goes again after them.
    /// The same holds for a key change of ours still waiting, made on top
    /// of keys the log lost. Returns `false`, changing nothing, when this is
    /// not such a case (a key change of ours that lost, or a log already
    /// holding the key) or a key in between is missing here; the epoch is
    /// then abandoned as usual.
    ///
    /// > Analogy: a staircase whose top steps were knocked off. Rebuilding
    /// > only the top step leaves it floating; the steps are laid again from
    /// > the last one standing up to the top.
    pub(super) fn climb_epochs(
        &mut self,
        note_id: &str,
        announced: u32,
        server_newest: u32,
    ) -> Result<bool> {
        if server_newest == 0 || server_newest.saturating_add(1) >= announced {
            return Ok(false);
        }
        // A log stops short of a key it already stored only after a
        // restore: epochs go one at a time, each once the one before is
        // stored. So the turned-back epoch need not be an announcement of
        // a key we held: a key change of ours still waiting (a removal)
        // goes again after the missing steps too, as the new key it is,
        // with the removal still waiting on it (CodeRabbit on PR 100).
        let mut steps = Vec::new();
        for version in server_newest + 1..announced {
            let Some(epoch) = self.reannounce_epoch(note_id, version)? else {
                return Ok(false);
            };
            steps.push((version, epoch));
        }
        let first = self.store.outbox_first_at(note_id)?.unwrap_or_else(now_ms);
        let count = steps.len() as i64;
        let mut queued = Vec::with_capacity(steps.len());
        for (version, epoch) in steps {
            let id: [u8; 16] = qn_crypto::random_bytes()?;
            queued.push((id, version, epoch));
        }
        self.store.transaction(|st| {
            for (i, (id, version, epoch)) in queued.iter().enumerate() {
                st.put_outbox(
                    id,
                    note_id,
                    ItemKind::KeyEpoch.code() as i64,
                    epoch,
                    first - count + i as i64,
                )?;
                // Zero-padded, so the marks list in version order.
                st.set_meta(
                    &format!("{EPOCH_REUSED}{note_id}{REUSED_STEP}{version:010}"),
                    id,
                )?;
            }
            Ok(())
        })?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::stale_tests::{
        ack, pushed_epoch, rotations_acked, synced_edit_acked, welcomed,
    };
    use super::*;
    use crate::sync::SyncSession;
    use qn_sync_proto::{Role, ServerMsg};

    /// A login on a fresh connection, welcomed by a server whose log
    /// generation is `generation` repeated.
    fn welcome(w: &mut Workspace, generation: u8) -> (SyncSession, Result<Vec<ClientMsg>>) {
        welcomed(w, Some(Fixed([generation; 16])))
    }

    /// Whether `out` tells the server no removal or revocation.
    fn tells_none(out: &[ClientMsg]) -> bool {
        out.iter()
            .all(|m| !matches!(m, ClientMsg::Revoke { .. } | ClientMsg::RevokeDevice { .. }))
    }

    /// The server confirms that `member` is off `doc` and that the device
    /// `device` is revoked.
    fn both_confirmed(
        w: &mut Workspace,
        s: &mut SyncSession,
        doc: DocId,
        member: AccountId,
        device: [u8; 32],
    ) {
        w.sync_handle(s, ServerMsg::Revoked { doc, member })
            .unwrap();
        w.sync_handle(
            s,
            ServerMsg::DeviceRevoked {
                device: Fixed(device),
            },
        )
        .unwrap();
    }

    /// Whether the note `note_id` waits to be sent.
    fn queued(w: &Workspace, note_id: &str) -> bool {
        w.store
            .unsynced(1000)
            .unwrap()
            .iter()
            .any(|(id, _)| id == note_id)
    }

    /// Whether the error is the one that asks to connect again after a
    /// restore.
    fn asks_to_reconnect(out: &Result<Vec<ClientMsg>>) -> bool {
        matches!(out, Err(e) if e.to_string().contains("came back from a backup"))
    }

    #[test]
    fn a_new_log_generation_sends_again_what_the_server_lost() {
        let (_d, mut w, _, note_id, _) = synced_edit_acked();
        assert!(!queued(&w, &note_id), "the edit was confirmed");

        // The first generation seen is only kept; the same one again
        // changes nothing.
        assert!(welcome(&mut w, 1).1.is_ok());
        assert!(welcome(&mut w, 1).1.is_ok());
        assert!(!queued(&w, &note_id));

        // A new one: the server came back from a backup. Everything is
        // queued again, and the login ends so the next starts afresh.
        let (_, out) = welcome(&mut w, 2);
        assert!(asks_to_reconnect(&out), "{out:?}");
        assert!(queued(&w, &note_id), "the note goes again");
        assert!(w.store.meta(SYNC_RESTORED).unwrap().is_none());
        assert_eq!(
            w.store.meta(SYNC_GENERATION).unwrap().as_deref(),
            Some(&[2u8; 16][..])
        );
        assert!(
            welcome(&mut w, 2).1.is_ok(),
            "done once, not at every login"
        );
    }

    /// A session that asked to follow `doc` from `since`, as a poll does.
    fn following_from(doc: DocId, since: u64) -> SyncSession {
        let mut s = SyncSession::ready_for_tests();
        s.subscribing
            .entry(doc)
            .or_default()
            .push_back(super::super::Subscribing {
                unparks: s.unparks,
                since,
                reread: false,
            });
        s
    }

    #[test]
    fn a_log_that_ends_before_what_was_read_is_a_restore() {
        let (_d, mut w, _, note_id, doc) = synced_edit_acked();
        w.store.advance_cursor(&doc.0, 5).unwrap();
        let subscribed = |head| ServerMsg::Subscribed {
            doc,
            head,
            writable: true,
        };

        // A head at or past where the subscription started is the usual
        // case.
        let mut s = following_from(doc, 5);
        assert!(w.sync_handle(&mut s, subscribed(5)).is_ok());
        assert!(!queued(&w, &note_id));

        // The server read its head (5) before the catch-up, which then
        // brought a later write too, so the cursor (7) is past it: a
        // healthy log, not a restore (CodeRabbit on PR 100).
        w.store.advance_cursor(&doc.0, 7).unwrap();
        let mut s = following_from(doc, 5);
        assert!(w.sync_handle(&mut s, subscribed(5)).is_ok());
        assert!(!queued(&w, &note_id));

        // Logs never shrink: one that ends before where the subscription
        // started lost data.
        let mut s = following_from(doc, 7);
        let out = w.sync_handle(&mut s, subscribed(2));
        assert!(asks_to_reconnect(&out), "{out:?}");
        assert!(queued(&w, &note_id), "the note goes again");
        assert_eq!(
            w.store.cursor(&doc.0).unwrap(),
            0,
            "read again from the start"
        );
    }

    /// Session `s` follows `doc` (note `note_id`) and read its log to the
    /// end, which holds the note's key epoch for `version` at `seq`.
    fn log_read(s: &mut SyncSession, doc: DocId, note_id: &str, version: u32, seq: u64) {
        s.targets.insert(doc, Target::Note(note_id.to_owned()));
        s.caught_up.insert(doc);
        s.epoch_logged(note_id, version, seq);
    }

    /// Takes `member` off the note and has the server store the new key at
    /// `seq`; returns what the device sends on that answer (the removal).
    fn remove_acked(
        w: &mut Workspace,
        s: &mut SyncSession,
        note_id: &str,
        doc: DocId,
        member: AccountId,
        seq: u64,
    ) -> Vec<ClientMsg> {
        w.remove_and_rotate(note_id, &member.0).unwrap();
        let (epoch, _) = pushed_epoch(&w.sync_poll(s).unwrap()).unwrap();
        w.sync_handle(s, ack(doc, epoch, seq)).unwrap()
    }

    /// Whether `out` takes `member` off `doc` with exactly `before`.
    fn removes(out: &[ClientMsg], doc: DocId, member: AccountId, before: Option<u64>) -> bool {
        out.iter().any(|m| {
            matches!(m, ClientMsg::Revoke { doc: d, member: who, before: b }
                if *d == doc && *who == member && *b == before)
        })
    }

    #[test]
    fn removals_and_revoked_devices_are_told_again_until_answered() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        let bia = Fixed([9u8; 16]);
        remove_acked(&mut w, &mut s, &note_id, doc, bia, 2);
        let laptop = [7u8; 32];
        both_confirmed(&mut w, &mut s, doc, bia, laptop);
        assert!(tells_none(&welcome(&mut w, 1).1.unwrap()));

        // Back from a backup: the revocation is told again at every login,
        // until the server answers.
        assert!(asks_to_reconnect(&welcome(&mut w, 2).1));
        for _ in 0..2 {
            let out = welcome(&mut w, 2).1.unwrap();
            assert!(out.iter().any(
                |m| matches!(m, ClientMsg::RevokeDevice { device, .. } if device.0 == laptop)
            ));
            assert!(!removes(&out, doc, bia, None), "never without a place");
        }

        // The removal waits until the note's log is read here and holds
        // its newest key (version 2), then names that key's place in the
        // log, once per connection (CodeRabbit on PR 100).
        let (mut s, _) = welcome(&mut w, 2);
        assert!(
            w.restore_owed_removals(&mut s).unwrap().is_empty(),
            "not read"
        );
        log_read(&mut s, doc, &note_id, 1, 30);
        assert!(
            w.restore_owed_removals(&mut s).unwrap().is_empty(),
            "older key"
        );
        w.log_epoch(&mut s, &note_id, 2, 40).unwrap();
        // A later key (3, at 50) is logged too: the removal still names
        // the place of key 2, which left them out, so a share made under
        // key 2 after it, knowing of the removal, stays (CodeRabbit on PR
        // 100).
        w.log_epoch(&mut s, &note_id, 3, 50).unwrap();
        let out = w.restore_owed_removals(&mut s).unwrap();
        assert!(removes(&out, doc, bia, Some(40)), "{out:?}");
        assert!(w.restore_owed_removals(&mut s).unwrap().is_empty(), "once");

        // Not sent after all (a later step of the poll failed): a later
        // poll of the same connection sends it (CodeRabbit on PR 100).
        s.release(&out);
        let out = w.restore_owed_removals(&mut s).unwrap();
        assert!(removes(&out, doc, bia, Some(40)), "released: {out:?}");

        // Cut before the server answered: the next connection does not
        // read the epoch again (the cursor is past it), and names the
        // place the vault kept (CodeRabbit on PR 100).
        let (mut s, _) = welcome(&mut w, 2);
        s.targets.insert(doc, Target::Note(note_id.clone()));
        s.caught_up.insert(doc);
        let out = w.restore_owed_removals(&mut s).unwrap();
        assert!(removes(&out, doc, bia, Some(40)), "kept: {out:?}");
        both_confirmed(&mut w, &mut s, doc, bia, laptop);
        assert!(w.store.meta_prefixed(OWED).unwrap().is_empty());
        assert!(tells_none(&welcome(&mut w, 2).1.unwrap()));

        // Another restore numbers the log again: the kept place goes.
        assert!(asks_to_reconnect(&welcome(&mut w, 3).1));
        assert!(w.stored_epochs(&note_id).unwrap().is_empty());
    }

    #[test]
    fn a_removal_owed_again_waits_for_a_share_and_ends_with_its_grant() {
        let (_d, mut w, _, note_id, doc) = synced_edit_acked();
        let bia = Fixed([9u8; 16]);
        w.removal_confirmed(doc, bia).unwrap();
        assert!(welcome(&mut w, 1).1.is_ok());
        assert!(asks_to_reconnect(&welcome(&mut w, 2).1));
        assert_eq!(
            removals_under(&w.store, OWED).unwrap(),
            vec![(doc.0, bia.0)]
        );

        // A share to them on its way: the removal waits, and stays owed
        // (a share turned back must not leave them on the server).
        let share = super::super::PendingShare::for_tests(&note_id, doc.0, bia.0, 77);
        w.put_pending_shares(&[share]).unwrap();
        let (mut s, _) = welcome(&mut w, 2);
        log_read(&mut s, doc, &note_id, 1, 30);
        assert!(w.restore_owed_removals(&mut s).unwrap().is_empty());
        assert_eq!(removals_under(&w.store, OWED).unwrap().len(), 1);

        // The grant goes through: the removal is undone, owed and kept.
        w.sync_handle(
            &mut s,
            ServerMsg::Granted {
                doc,
                member: bia,
                role: Role::Editor,
                nonce: 77,
            },
        )
        .unwrap();
        assert!(removals_under(&w.store, OWED).unwrap().is_empty());
        assert!(removals_under(&w.store, DONE).unwrap().is_empty());
    }

    /// Key 3 was stored, key 4 (a removal) is still on its way, and the
    /// server came back from a backup holding key 2: key 3 goes again
    /// first, and key 4 after it, still a key change of ours with the
    /// removal waiting on it (CodeRabbit on PR 100).
    #[test]
    fn a_waiting_key_change_goes_again_after_the_keys_the_log_lost() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        rotations_acked(
            &mut w,
            &mut s,
            &note_id,
            doc,
            &[([9u8; 16], 2), ([8u8; 16], 3)],
        );
        w.remove_and_rotate(&note_id, &[7u8; 16]).unwrap();
        let (key4, epoch) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        assert_eq!(epoch.version, 4);
        w.sync_handle(
            &mut s,
            ServerMsg::EpochStale {
                doc,
                update: Fixed(key4),
                key_version: 2,
            },
        )
        .unwrap();
        let queued: Vec<(u32, [u8; 16])> = w
            .store
            .outbox()
            .unwrap()
            .into_iter()
            .filter(|(_, n, kind, _)| n == &note_id && *kind == ItemKind::KeyEpoch.code() as i64)
            .map(|(id, _, _, data)| (qn_sync_proto::key_epoch_version(&data).unwrap(), id))
            .collect();
        assert_eq!(
            queued,
            vec![(3, queued[0].1), (4, key4)],
            "key 3, then key 4"
        );
        assert_eq!(w.newest_key_version(&note_id).unwrap(), 4, "key 4 kept");
        let waiting = w.pending_revokes().unwrap();
        assert!(
            waiting
                .iter()
                .any(|p| p.epoch == key4 && p.member == [7u8; 16]),
            "{waiting:?}"
        );
    }

    /// A poll that fails after the removal was weighed (here the cleanup of
    /// a removal no longer owed) sends nothing, so the removal is still
    /// unsent on that connection and the next poll sends it (CodeRabbit on
    /// PR 100).
    #[test]
    fn a_removal_from_a_failed_poll_goes_out_on_the_next() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        let bia = Fixed([9u8; 16]);
        remove_acked(&mut w, &mut s, &note_id, doc, bia, 2);
        both_confirmed(&mut w, &mut s, doc, bia, [7u8; 32]);
        welcome(&mut w, 1).1.unwrap();
        assert!(asks_to_reconnect(&welcome(&mut w, 2).1));
        let (mut s, _) = welcome(&mut w, 2);
        log_read(&mut s, doc, &note_id, 1, 30);
        w.log_epoch(&mut s, &note_id, 2, 40).unwrap();
        // Carl is owed a removal but is back on the note: the poll drops
        // that debt, and the drop fails.
        let carl = [5u8; 16];
        w.store
            .run_sql_for_tests(&format!(
                "INSERT INTO note_members (note_id, account, code) VALUES ('{note_id}', X'{}', 'c');
                 CREATE TEMP TRIGGER no_drop BEFORE DELETE ON meta BEGIN SELECT RAISE(ABORT, 'falha'); END;",
                "05".repeat(16)
            ))
            .unwrap();
        w.store
            .set_meta(&removal_key(OWED, doc.0, carl), b"1")
            .unwrap();
        assert!(w.restore_owed_removals(&mut s).is_err());

        w.store.run_sql_for_tests("DROP TRIGGER no_drop;").unwrap();
        let out = w.restore_owed_removals(&mut s).unwrap();
        assert!(removes(&out, doc, bia, Some(40)), "{out:?}");
        assert!(
            w.store
                .meta(&removal_key(OWED, doc.0, carl))
                .unwrap()
                .is_none()
        );
    }

    /// Key 2 left Bia out and the old log stored it at 100, but the server
    /// came back from a backup before it answered the removal. The removal
    /// is owed again and names key 2's place in the restored log (11),
    /// never the old 100: a share made there after key 2 stays (CodeRabbit
    /// on PR 100).
    #[test]
    fn a_removal_waiting_for_its_answer_takes_the_restored_logs_place() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        let bia = Fixed([9u8; 16]);
        let out = remove_acked(&mut w, &mut s, &note_id, doc, bia, 100);
        assert!(removes(&out, doc, bia, Some(100)), "{out:?}");
        // The connection drops before the answer; the server's generation
        // is known.
        let (_, out) = welcome(&mut w, 1);
        assert!(removes(&out.unwrap(), doc, bia, Some(100)), "same log");

        assert!(asks_to_reconnect(&welcome(&mut w, 2).1));
        assert!(w.pending_revokes().unwrap().is_empty(), "no old place kept");
        let (mut s, out) = welcome(&mut w, 2);
        assert!(tells_none(&out.unwrap()), "never with the old place");
        log_read(&mut s, doc, &note_id, 1, 5);
        w.log_epoch(&mut s, &note_id, 2, 11).unwrap();
        let out = w.restore_owed_removals(&mut s).unwrap();
        assert!(removes(&out, doc, bia, Some(11)), "{out:?}");

        // A restore cut short and done again keeps it owed.
        w.store.set_meta(SYNC_RESTORED, b"1").unwrap();
        w.finish_restore().unwrap();
        assert_eq!(
            removals_under(&w.store, OWED).unwrap(),
            vec![(doc.0, bia.0)]
        );

        w.sync_handle(&mut s, ServerMsg::Revoked { doc, member: bia })
            .unwrap();
        assert!(removals_under(&w.store, OWED).unwrap().is_empty());
    }

    #[test]
    fn only_removals_from_our_own_notes_are_told_again() {
        let (_d, mut w, _, _, doc) = synced_edit_acked();
        // A removal the server confirmed, of a note that is not ours.
        w.removal_confirmed(Fixed([3; 16]), Fixed([9; 16])).unwrap();
        // And one of ours.
        w.removal_confirmed(doc, Fixed([8; 16])).unwrap();
        assert!(welcome(&mut w, 1).1.is_ok());
        assert!(asks_to_reconnect(&welcome(&mut w, 2).1));
        let owed = removals_under(&w.store, OWED).unwrap();
        assert_eq!(owed, vec![(doc.0, [8; 16])], "only our own note's");
    }

    #[test]
    fn deletions_of_ours_are_asked_again_after_a_restore() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        assert!(welcome(&mut w, 1).1.is_ok());
        w.erase_note(&note_id).unwrap();
        let owed = w.pending_deletes().unwrap();
        let entry = owed.iter().find(|p| p.doc == doc.0).expect("owed").clone();
        w.sync_handle(&mut s, ServerMsg::Deleted { doc, receipt: None })
            .unwrap();
        assert!(w.pending_deletes().unwrap().iter().all(|p| p.doc != doc.0));
        assert!(w.store.meta(&delete_key(doc.0)).unwrap().is_some(), "kept");

        // Back from a backup taken before it: the document is there again,
        // so the deletion is owed again, waiting as it first did.
        assert!(asks_to_reconnect(&welcome(&mut w, 2).1));
        let again = w.pending_deletes().unwrap();
        assert!(again.contains(&entry), "{again:?}");
        // Once, however many times the restore is noticed.
        assert_eq!(again.iter().filter(|p| p.doc == doc.0).count(), 1);
    }

    #[test]
    fn folds_after_a_scrub_are_owed_again_after_a_restore() {
        use crate::history::{fold_paid, owed_folds};
        let (_d, mut w, _, note_id, _) = synced_edit_acked();
        assert!(welcome(&mut w, 1).1.is_ok());
        w.forget_note_versions(&note_id).unwrap();
        assert!(w.store.meta(&fold_done_key(&note_id)).unwrap().is_some());
        // The server folds it; the debt is paid.
        let owed = owed_folds(&w.store).unwrap();
        fold_paid(&w.store, &note_id, owed[&note_id]).unwrap();
        assert!(owed_folds(&w.store).unwrap().is_empty());
        // A fold of the folder list was made too (see `compact_manifest`'s
        // caller in `workspace.rs`), and paid.
        w.store.set_meta(MANIFEST_FOLD_DONE, b"1").unwrap();
        assert!(w.store.meta(MANIFEST_FOLD).unwrap().is_none());

        // The backup holds the history the folds had dropped: both are
        // owed again.
        assert!(asks_to_reconnect(&welcome(&mut w, 2).1));
        assert!(owed_folds(&w.store).unwrap().contains_key(&note_id));
        assert!(w.store.meta(MANIFEST_FOLD).unwrap().is_some());
    }

    #[test]
    fn leaving_someone_elses_note_is_not_kept() {
        let (_d, mut w, _, _, doc) = synced_edit_acked();
        let me = w.account();
        w.removal_confirmed(doc, me).unwrap();
        assert!(removals_under(&w.store, DONE).unwrap().is_empty());
    }

    /// A device the server listed, as the server sends it.
    fn listed(device: [u8; 32], seen: i64) -> DeviceInfo {
        DeviceInfo {
            device: Fixed(device),
            created_at: 1,
            last_seen: seen,
            revoked: false,
        }
    }

    /// A device that joined after the backup is still shown, and can be
    /// revoked, once the restored server no longer lists it (CodeRabbit on
    /// PR 100).
    #[test]
    fn a_device_the_restored_server_forgot_can_still_be_revoked() {
        let (_d, mut w, _, _, _) = synced_edit_acked();
        let me = w.device_key().unwrap().public();
        let phone = [5u8; 32];
        assert!(welcome(&mut w, 1).1.is_ok());
        let first = w
            .device_list(&[listed(me, 9), listed(phone, 8)], &me)
            .unwrap();
        assert!(first.iter().all(|d| d.on_server));

        // Back from a backup taken before the phone joined.
        assert!(asks_to_reconnect(&welcome(&mut w, 2).1));
        let (mut s, _) = welcome(&mut w, 2);
        let after = w.device_list(&[listed(me, 10)], &me).unwrap();
        let lost = after
            .iter()
            .find(|d| d.id == Fixed(phone).to_hex())
            .expect("the phone is still shown");
        assert!(!lost.on_server && !lost.revoked && !lost.this_device);
        let out = w.revoke_device(&s, &lost.id).unwrap();
        assert!(matches!(&out[..], [ClientMsg::RevokeDevice { device, .. }] if device.0 == phone));

        // The server keeps the revocation: the phone shows as revoked.
        w.sync_handle(
            &mut s,
            ServerMsg::DeviceRevoked {
                device: Fixed(phone),
            },
        )
        .unwrap();
        let after = w.device_list(&[listed(me, 11)], &me).unwrap();
        assert!(
            after
                .iter()
                .any(|d| d.id == Fixed(phone).to_hex() && d.revoked)
        );
        assert_eq!(after.iter().filter(|d| d.this_device).count(), 1);

        // Another server never knew it: the list is forgotten on a move.
        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        assert!(w.store.meta(KNOWN_DEVICES).unwrap().is_none());
    }

    /// The closes kept for a restore: each once, the newest
    /// [`CLOSED_KEPT`], and one owed again takes the place of the close
    /// that ends.
    #[test]
    fn closes_are_kept_once_and_owed_one_at_a_time() {
        let (_d, mut w, _, _, _) = synced_edit_acked();
        let records: Vec<Vec<u8>> = (0..6u8).map(|i| vec![i; 8]).collect();
        // The last two again, as a settled close seen twice: kept once.
        for r in records.iter().chain(&records[4..]) {
            w.store.set_meta(ACCOUNT_CLOSE, r).unwrap();
            w.store
                .transaction(|st| close_settled(st, Some(r)))
                .unwrap();
        }
        let kept: Vec<Vec<u8>> = w
            .store
            .meta_prefixed(CLOSED)
            .unwrap()
            .into_iter()
            .map(|(_, v)| v)
            .collect();
        assert_eq!(kept, records[2..].to_vec(), "the newest four, each once");
        // Owed again: the first moves into ACCOUNT_CLOSE, the next when
        // that one ends.
        w.store
            .transaction(|st| {
                st.set_meta(&format!("{CLOSE_OWED}a"), b"first")?;
                st.set_meta(&format!("{CLOSE_OWED}b"), b"second")?;
                next_owed_close(st)
            })
            .unwrap();
        assert_eq!(
            w.store.meta(ACCOUNT_CLOSE).unwrap().as_deref(),
            Some(&b"first"[..])
        );
        w.store.transaction(|st| close_settled(st, None)).unwrap();
        assert_eq!(
            w.store.meta(ACCOUNT_CLOSE).unwrap().as_deref(),
            Some(&b"second"[..])
        );
        w.store.transaction(|st| close_settled(st, None)).unwrap();
        assert!(w.store.meta(ACCOUNT_CLOSE).unwrap().is_none());
        assert!(w.store.meta_prefixed(CLOSE_OWED).unwrap().is_empty());
    }

    #[test]
    fn a_move_to_another_server_forgets_what_the_old_one_confirmed() {
        let (_d, mut w, _, _, doc) = synced_edit_acked();
        w.removal_confirmed(doc, Fixed([8; 16])).unwrap();
        w.device_revoke_confirmed([7; 32]).unwrap();
        w.store
            .set_meta(&removal_key(OWED, doc.0, [8; 16]), b"1")
            .unwrap();
        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        assert!(w.store.meta_prefixed(DONE).unwrap().is_empty());
        assert!(w.store.meta_prefixed(OWED).unwrap().is_empty());
    }
}
