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

use qn_sync_proto::{AccountId, ClientMsg, DocId, Fixed, ItemKind};
use serde_bytes::ByteBuf;

use super::{EPOCH_REUSED, PENDING_REVOKES, PendingDelete, REUSED_STEP, store_pending_deletes};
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

    /// The server says the log of `doc` ends at `head`, before the place
    /// this device already read up to: logs never shrink (a deleted
    /// document is never used again, and a fold or an emptying keeps the
    /// head), so the server lost data, most likely brought back from a
    /// backup by hand without making a new generation. Handled as a new
    /// generation.
    pub(super) fn log_shorter(&mut self, doc: DocId, head: u64) -> Result<()> {
        if head >= self.store.cursor(&doc.0)? {
            return Ok(());
        }
        self.store.set_meta(SYNC_RESTORED, b"1")?;
        self.finish_restore()?;
        Err(reconnect())
    }

    /// Sends again everything a server that came back from a backup may
    /// have lost (see the module): what the server had confirmed is
    /// forgotten (its name, the generation just seen, the removals still on
    /// their way and what it confirmed that a backup would lose ([`DONE`])
    /// stay: it is the same server), and everything the vault holds is
    /// queued again, with our notes' newest keys announced, everyone on our
    /// notes invited again, the files we list sent again, and our removals,
    /// revocations, deletions and folds owed again. Every step can run
    /// again, like a move to another server.
    pub(super) fn finish_restore(&mut self) -> Result<()> {
        if self.store.meta(SYNC_RESTORED)?.is_none() {
            return Ok(());
        }
        let mut kept: Vec<(String, Vec<u8>)> =
            ["sync_server_name", SYNC_GENERATION, PENDING_REVOKES]
                .into_iter()
                .filter_map(|k| {
                    self.store
                        .meta(k)
                        .transpose()
                        .map(|v| v.map(|v| (k.to_owned(), v)))
                })
                .collect::<std::result::Result<_, _>>()?;
        kept.extend(self.store.meta_prefixed(DONE)?);
        self.store.transaction(|st| {
            st.clear_sync_state()?;
            for (k, v) in &kept {
                st.set_meta(k, v)?;
            }
            Ok(())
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
    ///   text the note no longer shows.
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
            Ok(())
        })?;
        Ok(())
    }

    /// What is still owed to a server that came back from a backup, as the
    /// messages that tell it again (sent at login, see the `Welcome`).
    pub(super) fn restore_owed_msgs(&self) -> Result<Vec<ClientMsg>> {
        let mut out = Vec::new();
        for device in devices_under(&self.store, OWED)? {
            out.push(ClientMsg::RevokeDevice {
                device: Fixed(device),
                signature: Fixed(self.identity.sign_device_revoke(&device)),
                pq_signature: ByteBuf::from(self.identity.sign_device_revoke_pq(&device)?),
            });
        }
        for (doc, member) in removals_under(&self.store, OWED)? {
            // No place in the log: the restored log's places are not the
            // ones the removal was first made against, and the person is
            // not on the note here (see `owe_again_after_restore`).
            out.push(ClientMsg::Revoke {
                doc: Fixed(doc),
                member: Fixed(member),
                before: None,
            });
        }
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
    /// Returns `false`, changing nothing, when this is not such a case (a
    /// key change of ours that lost, or a log already holding the key) or a
    /// key in between is missing here; the epoch is then abandoned as usual.
    ///
    /// > Analogy: a staircase whose top steps were knocked off. Rebuilding
    /// > only the top step leaves it floating; the steps are laid again from
    /// > the last one standing up to the top.
    pub(super) fn climb_epochs(
        &mut self,
        note_id: &str,
        turned_back: [u8; 16],
        announced: u32,
        server_newest: u32,
    ) -> Result<bool> {
        if server_newest == 0 || server_newest.saturating_add(1) >= announced {
            return Ok(false);
        }
        if !self.reused_epochs(note_id)?.contains(&turned_back) {
            return Ok(false);
        }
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
    use super::super::stale_tests::{ack, pushed_epoch, synced_edit_acked, welcomed};
    use super::*;
    use crate::sync::SyncSession;
    use qn_sync_proto::ServerMsg;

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

    #[test]
    fn a_log_that_ends_before_what_was_read_is_a_restore() {
        let (_d, mut w, _, note_id, doc) = synced_edit_acked();
        w.store.advance_cursor(&doc.0, 5).unwrap();

        // A head at or past the cursor is the usual case.
        let mut s = SyncSession::ready_for_tests();
        let subscribed = |head| ServerMsg::Subscribed {
            doc,
            head,
            writable: true,
        };
        assert!(w.sync_handle(&mut s, subscribed(5)).is_ok());
        assert!(!queued(&w, &note_id));

        // Logs never shrink: one that ends before it lost data.
        let mut s = SyncSession::ready_for_tests();
        let out = w.sync_handle(&mut s, subscribed(2));
        assert!(asks_to_reconnect(&out), "{out:?}");
        assert!(queued(&w, &note_id), "the note goes again");
        assert_eq!(
            w.store.cursor(&doc.0).unwrap(),
            0,
            "read again from the start"
        );
    }

    #[test]
    fn removals_and_revoked_devices_are_told_again_until_answered() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        let bia = Fixed([9u8; 16]);
        w.remove_and_rotate(&note_id, &bia.0).unwrap();
        let (epoch, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(&mut s, ack(doc, epoch, 2)).unwrap();
        let laptop = [7u8; 32];
        both_confirmed(&mut w, &mut s, doc, bia, laptop);
        assert!(tells_none(&welcome(&mut w, 1).1.unwrap()));

        // Back from a backup: both are told again at every login, the
        // removal with no place in the log, until the server answers.
        assert!(asks_to_reconnect(&welcome(&mut w, 2).1));
        for _ in 0..2 {
            let out = welcome(&mut w, 2).1.unwrap();
            assert!(out.iter().any(|m| matches!(
                m,
                ClientMsg::Revoke { doc: d, member, before: None } if *d == doc && *member == bia
            )));
            assert!(out.iter().any(
                |m| matches!(m, ClientMsg::RevokeDevice { device, .. } if device.0 == laptop)
            ));
        }
        let (mut s, _) = welcome(&mut w, 2);
        both_confirmed(&mut w, &mut s, doc, bia, laptop);
        assert!(w.store.meta_prefixed(OWED).unwrap().is_empty());
        assert!(tells_none(&welcome(&mut w, 2).1.unwrap()));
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
