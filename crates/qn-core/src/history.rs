//! Forgetting what a note no longer shows from its encrypted history.
//!
//! A note's history keeps every character ever typed and every element
//! ever drawn, deleted or not; anyone who holds the note's key (a device
//! of ours, a member, someone invited later) could read them back. A
//! scrub (see [`NoteDoc::scrubbed`](crate::doc::NoteDoc::scrubbed))
//! writes the history again with that content forgotten and every change
//! kept, so it still merges with every copy of the note.
//!
//! Two debts keep this going, each written to the store so that a crash
//! or a failure only delays it:
//!
//! * [`NOTE_SCRUBS`]: notes whose history kept on this device is owed a
//!   scrub. Paid a few notes at a time ([`Workspace::settle_note_scrubs`]),
//!   on opening the vault and on every sync poll.
//! * [`NOTE_FOLDS`]: notes of ours whose history on the server is owed a
//!   fold into one scrubbed snapshot (paid by the sync, see
//!   `Workspace::history_folds_owed`). Each request has a number, so the
//!   server's answer to an older fold does not clear a newer request.
//!
//! What owes them: a note's updates piling up (every [`COMPACT_AFTER`]
//! changes, see [`Workspace::maybe_compact`]), the person asking for it
//! ([`Workspace::forget_note_versions`]), a conversation rewritten to
//! forget something, a fold made by another device or by the note's owner
//! (only this device's copy is then owed), and, once, every note of a
//! vault kept by a version before the scrub.
//!
//! [`COMPACT_AFTER`]: crate::workspace

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::workspace::Workspace;
use crate::{CoreError, Result};

/// Meta key: the notes whose history kept here is owed a scrub, as a JSON
/// list of ids.
pub(crate) const NOTE_SCRUBS: &str = "note_scrubs";
/// Meta key: our notes whose history on the server is owed a scrubbed
/// fold, as a JSON map from note id to the number of the latest request.
pub(crate) const NOTE_FOLDS: &str = "note_folds";
/// Meta key: the number of the latest fold request ever made (see
/// [`owe_folds`]), kept when every request is paid.
const NOTE_FOLD_COUNT: &str = "note_fold_count";
/// Meta key: every note of this vault was owed a scrub once, here and,
/// for ours, on the server. A vault kept by a version before the scrub
/// holds in each note's history everything ever deleted from it; without
/// this it would keep it until the note changed two hundred times.
const NOTE_HISTORY_SEEDED: &str = "note_history_seeded";
/// How many notes one pass scrubs: a vault owed every note's scrub pays
/// it over several openings and polls, never holding one for long.
const SCRUBS_PER_PASS: usize = 16;

/// A JSON value kept under a meta key; the default when absent or
/// unreadable (a debt that cannot be read is better started again empty
/// than left to fail every pass).
pub(crate) fn json_meta<T: DeserializeOwned + Default>(
    st: &qn_store::Store,
    key: &str,
) -> qn_store::Result<T> {
    Ok(st
        .meta(key)?
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default())
}

/// Writes a JSON value under a meta key, or takes the key out when the
/// value is empty (`empty`), so a paid debt leaves nothing behind.
pub(crate) fn set_json_meta<T: Serialize>(
    st: &qn_store::Store,
    key: &str,
    value: &T,
    empty: bool,
) -> qn_store::Result<()> {
    if empty {
        return st.delete_meta(key);
    }
    let json = serde_json::to_vec(value).expect("a map or list of strings is JSON");
    st.set_meta(key, &json)
}

/// Adds notes to the scrub debt in [`NOTE_SCRUBS`], inside the caller's
/// transaction.
pub(crate) fn owe_scrubs<'a>(
    st: &qn_store::Store,
    ids: impl IntoIterator<Item = &'a str>,
) -> qn_store::Result<()> {
    let mut owed: BTreeSet<String> = json_meta(st, NOTE_SCRUBS)?;
    let before = owed.len();
    owed.extend(ids.into_iter().map(str::to_owned));
    if owed.len() == before {
        return Ok(());
    }
    set_json_meta(st, NOTE_SCRUBS, &owed, false)
}

/// Takes notes out of the scrub debt in [`NOTE_SCRUBS`], once paid,
/// inside the caller's transaction.
pub(crate) fn scrubs_paid<'a>(
    st: &qn_store::Store,
    ids: impl IntoIterator<Item = &'a str>,
) -> qn_store::Result<()> {
    let mut left: BTreeSet<String> = json_meta(st, NOTE_SCRUBS)?;
    let before = left.len();
    for id in ids {
        left.remove(id);
    }
    if left.len() == before {
        return Ok(());
    }
    set_json_meta(st, NOTE_SCRUBS, &left, left.is_empty())
}

/// Adds notes to the fold debt in [`NOTE_FOLDS`], inside the caller's
/// transaction: each gets a request numbered after every earlier one,
/// paid or not. The count lives in [`NOTE_FOLD_COUNT`], so a number is
/// never given twice: an answer to a fold still on its way, for a request
/// paid meanwhile, can never pay a newer one that took its number.
pub(crate) fn owe_folds<'a>(
    st: &qn_store::Store,
    ids: impl IntoIterator<Item = &'a str>,
) -> qn_store::Result<()> {
    let mut owed: BTreeMap<String, u64> = json_meta(st, NOTE_FOLDS)?;
    let counted: u64 = json_meta(st, NOTE_FOLD_COUNT)?;
    let next = owed.values().copied().max().unwrap_or(0).max(counted) + 1;
    let before = owed.clone();
    for id in ids {
        owed.insert(id.to_owned(), next);
        // Remembered for good, so a server that comes back from a backup
        // taken before the fold is owed it again (v0.9.67).
        st.set_meta(&crate::sync::fold_done_key(id), b"1")?;
    }
    if owed == before {
        return Ok(());
    }
    set_json_meta(st, NOTE_FOLD_COUNT, &next, false)?;
    set_json_meta(st, NOTE_FOLDS, &owed, false)
}

/// The notes owed a fold on the server, with each request's number.
pub(crate) fn owed_folds(st: &qn_store::Store) -> qn_store::Result<BTreeMap<String, u64>> {
    json_meta(st, NOTE_FOLDS)
}

/// Pays the fold request `number` of note `id`: taken out only if no
/// newer one came since it was sent.
pub(crate) fn fold_paid(st: &qn_store::Store, id: &str, number: u64) -> qn_store::Result<()> {
    let mut owed = owed_folds(st)?;
    if owed.get(id) != Some(&number) {
        return Ok(());
    }
    owed.remove(id);
    set_json_meta(st, NOTE_FOLDS, &owed, owed.is_empty())
}

impl Workspace {
    /// Forgets from note `id`'s history kept here what the note no longer
    /// shows (see [`NoteDoc::scrubbed`](crate::doc::NoteDoc::scrubbed)),
    /// folding its updates into one snapshot: those the server does not
    /// have yet stay apart, scrubbed too. With sync never set up, every
    /// update counts as sent first, since it has nowhere to go. The copy
    /// in memory is read again from the store, so it forgets as well.
    ///
    /// With `fold`, a note of ours that syncs is also owed a fold of its
    /// history on the server (see [`NOTE_FOLDS`]), in the same transaction
    /// as the scrub: a crash or a failed write never leaves the copy here
    /// clean and the server's with nothing asking to clean it. A scrub
    /// paying a debt or made for a fold passes `false`: owing a fold on
    /// every scrub would have two devices of ours fold each other's folds.
    pub(crate) fn scrub_note_history(&mut self, id: &str, fold: bool) -> Result<()> {
        let fold = fold && self.server_history_ours(id)?;
        let updates = self.store.updates(id)?;
        let sync = self.sync_set_up()?;
        let last = self.sent_unless_syncing(&updates, sync)?;
        let unsent: Vec<_> = updates.into_iter().filter(|u| sync && !u.synced).collect();
        let data: Vec<Vec<u8>> = unsent.iter().map(|u| u.data.clone()).collect();
        // A note we may only read cannot write the removal of replies left
        // by a thread removed elsewhere: their words go from this copy here.
        let hidden = if self.is_writable(id)? {
            Default::default()
        } else {
            self.comment_orphan_keys(id)?
        };
        let (snapshot, again) = self.peek_doc(id, |d| d.scrubbed_hiding(&data, &hidden))??;
        self.store.transaction(|st| {
            st.compact(id, &snapshot, last)?;
            for (u, data) in unsent.iter().zip(&again) {
                st.replace_update(u.seq, data)?;
            }
            if fold {
                owe_folds(st, [id])?;
            }
            Ok(())
        })?;
        self.docs.remove(id);
        Ok(())
    }

    /// Before `updates` (a note's, in order) are folded: with sync never
    /// set up (`sync` false), each counts as sent, since it has nowhere to
    /// go and folding must not keep it apart. Returns the last one's number,
    /// up to which the fold goes.
    pub(crate) fn sent_unless_syncing(
        &self,
        updates: &[qn_store::UpdateRow],
        sync: bool,
    ) -> Result<i64> {
        if !sync {
            let seqs: Vec<i64> = updates.iter().map(|u| u.seq).collect();
            self.store.mark_synced(&seqs)?;
        }
        Ok(updates.last().map_or(0, |u| u.seq))
    }

    /// Note `id` is ours and the vault syncs: its history on the server is
    /// ours to fold.
    pub(crate) fn server_history_ours(&self, id: &str) -> Result<bool> {
        Ok(self.sync_set_up()? && self.store.note_owner(id)?.is_none())
    }

    /// "Forget earlier versions": note `id`'s history here forgets now
    /// what the note no longer shows, and, for a note of ours that syncs,
    /// the server's copy is folded the same way as soon as the sync can
    /// (the next poll; it waits while the note is still syncing). For a
    /// note shared with us only our copy forgets: the server's is the
    /// owner's to fold.
    pub fn forget_note_versions(&mut self, id: &str) -> Result<()> {
        self.store.note(id)?;
        // Replies left behind by a thread removed elsewhere are still in
        // the note, out of sight: removed for good first, their words go
        // with the rest of what the note no longer shows.
        self.bury_comment_orphans(id)?;
        self.scrub_note_history(id, true)
    }

    /// Pays part of the debt in [`NOTE_SCRUBS`]: up to
    /// [`SCRUBS_PER_PASS`] notes scrubbed here. A note gone meanwhile
    /// needs none. A note that fails keeps its debt and goes to the back
    /// of the line for this session (`Workspace::scrub_failed`): every
    /// pass takes the notes not failed yet first, then the failed ones
    /// from the longest ago, so the others still move on and the failed
    /// ones take turns; the error is returned once the others were tried. Owes, once,
    /// every note of a vault that predates the scrub; a note whose owner
    /// cannot be read stops that, to be tried again, rather than being
    /// taken for someone else's and never folded on the server.
    pub(crate) fn settle_note_scrubs(&mut self) -> Result<()> {
        if self.store.meta(NOTE_HISTORY_SEEDED)?.is_none() {
            let ids = self.store.all_note_ids()?;
            let mut ours = Vec::new();
            if self.sync_set_up()? {
                for id in &ids {
                    if self.store.note_owner(id)?.is_none() {
                        ours.push(id.as_str());
                    }
                }
            }
            self.store.transaction(|st| {
                owe_scrubs(st, ids.iter().map(String::as_str))?;
                owe_folds(st, ours.iter().copied())?;
                st.set_meta(NOTE_HISTORY_SEEDED, b"1")
            })?;
        }
        let owed: BTreeSet<String> = json_meta(&self.store, NOTE_SCRUBS)?;
        let (fresh, mut retried): (Vec<String>, Vec<String>) = owed
            .into_iter()
            .partition(|id| !self.scrub_failed.contains_key(id));
        // Failed longest ago first (the sort keeps the order of ties), so
        // a note failed once is not shut out by others that keep failing.
        retried.sort_by_key(|id| self.scrub_failed[id]);
        let pass = self.scrub_failed.values().max().map_or(0, |last| last + 1);
        let mut done = Vec::new();
        let mut failed = None;
        for id in fresh.into_iter().chain(retried).take(SCRUBS_PER_PASS) {
            match self.store.note(&id) {
                Err(qn_store::StoreError::NotFound(_)) => done.push(id),
                Err(e) => {
                    failed.get_or_insert_with(|| CoreError::from(e));
                    self.scrub_failed.insert(id, pass);
                }
                Ok(_) => match self.scrub_note_history(&id, false) {
                    Ok(()) => done.push(id),
                    Err(e) => {
                        failed.get_or_insert(e);
                        self.scrub_failed.insert(id, pass);
                    }
                },
            }
        }
        if !done.is_empty() {
            for id in &done {
                self.scrub_failed.remove(id);
            }
            self.store
                .transaction(|st| scrubs_paid(st, done.iter().map(String::as_str)))?;
        }
        failed.map_or(Ok(()), Err)
    }

    /// Owes a fold on the server for every note of ours whose scrub is
    /// still owed here, inside the caller's transaction. Called when sync
    /// is set up (see [`Workspace::seed_sync`]): such a note goes up with
    /// its whole history, deleted text included, and the scrub that pays
    /// its debt later forgets only the copy here.
    pub(crate) fn owe_folds_for_owed_scrubs(&mut self) -> Result<()> {
        let owed: BTreeSet<String> = json_meta(&self.store, NOTE_SCRUBS)?;
        let mut ours = Vec::new();
        for id in &owed {
            if self.store.note_owner(id)?.is_none() {
                ours.push(id.as_str());
            }
        }
        self.store.transaction(|st| owe_folds(st, ours))?;
        Ok(())
    }

    /// [`Workspace::settle_note_scrubs`] where a failure only waits for the
    /// next try (the debt is kept): what it follows is already done, so
    /// the failure is said, not returned.
    pub(crate) fn settle_note_scrubs_or_say(&mut self) {
        if let Err(e) = self.settle_note_scrubs() {
            eprintln!("could not forget a note's earlier versions, will try again: {e}");
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use qn_crypto::KdfParams;

    use super::*;
    use crate::NoteKind;
    use crate::doc::NoteDoc;

    const PW: &str = "senha-de-teste-longa";

    /// A fresh workspace in a temporary folder (kept alive by the returned guard).
    fn ws() -> (tempfile::TempDir, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        let (ws, _) = Workspace::create(dir.path(), PW, KdfParams::insecure_fast()).unwrap();
        (dir, ws)
    }

    /// Everything note `id`'s history holds as the vault keeps it on disk
    /// (its snapshot and every update), decrypted, as JSON text.
    pub(crate) fn stored_history(ws: &Workspace, id: &str) -> String {
        let snapshot = ws.store.snapshot(id).unwrap();
        let updates: Vec<Vec<u8>> = ws
            .store
            .updates(id)
            .unwrap()
            .into_iter()
            .map(|u| u.data)
            .collect();
        NoteDoc::load(9, snapshot.as_deref(), &updates)
            .unwrap()
            .history_json()
    }

    /// A note with `SEGREDO` typed and deleted again.
    fn note_with_a_deleted_secret(ws: &mut Workspace) -> String {
        let note = ws.create_note(None, NoteKind::Doc).unwrap();
        ws.set_note_text(&note.id, "Plano\nSEGREDO 🦀").unwrap();
        ws.set_note_text(&note.id, "Plano\n🦀").unwrap();
        assert!(stored_history(ws, &note.id).contains("SEGREDO"));
        note.id
    }

    #[test]
    fn forgetting_earlier_versions_takes_deleted_text_out_of_the_vault() {
        let (d, mut ws) = ws();
        let id = note_with_a_deleted_secret(&mut ws);
        ws.forget_note_versions(&id).unwrap();
        assert!(!stored_history(&ws, &id).contains("SEGREDO"));
        // The copy in memory forgot too, and the note reads the same.
        assert!(!ws.doc(&id).unwrap().history_json().contains("SEGREDO"));
        assert_eq!(ws.doc(&id).unwrap().text(), "Plano\n🦀");
        // Nothing syncs here, so no fold is owed on a server.
        assert!(owed_folds(&ws.store).unwrap().is_empty());
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), PW).unwrap();
        assert_eq!(ws.doc(&id).unwrap().text(), "Plano\n🦀");
        ws.set_note_text(&id, "Plano\n🦀 e mais").unwrap();
        assert_eq!(ws.doc(&id).unwrap().text(), "Plano\n🦀 e mais");
    }

    #[test]
    fn many_changes_fold_into_a_history_that_forgot_what_was_deleted() {
        let (_d, mut ws) = ws();
        let id = note_with_a_deleted_secret(&mut ws);
        for i in 0..crate::workspace::COMPACT_AFTER_FOR_TESTS {
            ws.set_note_text(&id, &format!("Plano\n🦀 {i}")).unwrap();
        }
        assert!(ws.store.updates(&id).unwrap().len() < 10);
        assert!(!stored_history(&ws, &id).contains("SEGREDO"));
    }

    #[test]
    fn updates_not_sent_yet_stay_apart_and_forget_too() {
        let (_d, mut ws) = ws();
        // As if sync were set up and the server out of reach.
        ws.store.set_meta("sync_server", b"wss://exemplo").unwrap();
        let id = note_with_a_deleted_secret(&mut ws);
        let before = ws.store.updates(&id).unwrap();
        assert!(before.iter().all(|u| !u.synced));
        ws.forget_note_versions(&id).unwrap();
        let after = ws.store.updates(&id).unwrap();
        let ids = |v: &[qn_store::UpdateRow]| -> Vec<_> {
            v.iter().map(|u| (u.seq, u.update_id, u.synced)).collect()
        };
        assert_eq!(ids(&after), ids(&before), "each keeps its place and id");
        assert!(!stored_history(&ws, &id).contains("SEGREDO"));
        assert_eq!(ws.doc(&id).unwrap().text(), "Plano\n🦀");
        // Ours, and the vault syncs: the server's copy is owed the fold.
        assert!(owed_folds(&ws.store).unwrap().contains_key(&id));
    }

    #[test]
    fn a_vault_from_before_the_scrub_forgets_on_opening() {
        let (d, mut ws) = ws();
        let id = note_with_a_deleted_secret(&mut ws);
        // As a vault kept by an older version: no debt, never seeded.
        ws.store.delete_meta(NOTE_HISTORY_SEEDED).unwrap();
        ws.store.delete_meta(NOTE_SCRUBS).unwrap();
        drop(ws);
        let ws = Workspace::unlock(d.path(), PW).unwrap();
        assert!(!stored_history(&ws, &id).contains("SEGREDO"));
        assert!(ws.store.meta(NOTE_SCRUBS).unwrap().is_none());
        assert!(ws.store.meta(NOTE_HISTORY_SEEDED).unwrap().is_some());
    }

    #[test]
    fn a_conversation_that_forgets_a_memory_forgets_it_in_its_history() {
        let (_d, mut ws) = ws();
        let fact = ws.remember("Tomo losartana às 8h").unwrap();
        let chat = crate::memory::tests::chat_saving(&mut ws, &fact, true);
        assert!(stored_history(&ws, &chat).contains("losartana"));
        ws.forget_fact(&fact.id).unwrap();
        crate::memory::tests::lost_the_exchange(&mut ws, &chat);
        assert!(!stored_history(&ws, &chat).contains("losartana"));
        assert!(ws.store.meta(NOTE_SCRUBS).unwrap().is_none());
    }

    #[test]
    fn the_answer_to_an_older_fold_leaves_a_newer_request_owed() {
        let (_d, ws) = ws();
        owe_folds(&ws.store, ["a"]).unwrap();
        let first = owed_folds(&ws.store).unwrap()["a"];
        owe_folds(&ws.store, ["a", "b"]).unwrap();
        let owed = owed_folds(&ws.store).unwrap();
        assert!(owed["a"] > first);
        fold_paid(&ws.store, "a", first).unwrap();
        assert!(owed_folds(&ws.store).unwrap().contains_key("a"));
        fold_paid(&ws.store, "a", owed["a"]).unwrap();
        fold_paid(&ws.store, "b", owed["b"]).unwrap();
        assert!(ws.store.meta(NOTE_FOLDS).unwrap().is_none());
    }

    /// A fold delivered again once the copy here already holds all it
    /// carries adds nothing: nothing is stored, and the copy here owes the
    /// scrub the other side made.
    #[test]
    fn a_fold_that_adds_nothing_is_not_stored() {
        let (_d, mut ws) = ws();
        let id = note_with_a_deleted_secret(&mut ws);
        let (fold, _) = ws.doc(&id).unwrap().scrubbed(&[]).unwrap();
        let before = ws.store.updates(&id).unwrap().len();
        assert!(!ws.import_remote(&id, &fold, [7; 16]).unwrap());
        assert_eq!(ws.store.updates(&id).unwrap().len(), before);
        assert!(ws.store.meta(NOTE_SCRUBS).unwrap().is_some());
        assert_eq!(ws.doc(&id).unwrap().text(), "Plano\n🦀");
    }

    #[test]
    fn a_pass_scrubs_a_few_notes_and_leaves_the_rest_owed() {
        let (_d, mut ws) = ws();
        let ids: Vec<String> = (0..SCRUBS_PER_PASS + 2)
            .map(|_| note_with_a_deleted_secret(&mut ws))
            .collect();
        owe_scrubs(&ws.store, ids.iter().map(String::as_str)).unwrap();
        owe_scrubs(&ws.store, ["apagada-antes"]).unwrap();
        ws.settle_note_scrubs().unwrap();
        let left: BTreeSet<String> = json_meta(&ws.store, NOTE_SCRUBS).unwrap();
        assert_eq!(left.len(), 3);
        ws.settle_note_scrubs().unwrap();
        assert!(ws.store.meta(NOTE_SCRUBS).unwrap().is_none());
        for id in &ids {
            assert!(!stored_history(&ws, id).contains("SEGREDO"));
        }
    }

    /// A request paid while a fold of it may still be on its way never
    /// gives its number to a newer one: that fold's answer can only pay
    /// its own request.
    #[test]
    fn a_fold_number_is_never_given_twice() {
        let (_d, ws) = ws();
        owe_folds(&ws.store, ["a"]).unwrap();
        let first = owed_folds(&ws.store).unwrap()["a"];
        fold_paid(&ws.store, "a", first).unwrap();
        assert!(ws.store.meta(NOTE_FOLDS).unwrap().is_none());
        owe_folds(&ws.store, ["a"]).unwrap();
        let second = owed_folds(&ws.store).unwrap()["a"];
        assert!(second > first);
        // The answer to the first fold arrives late: the second stays owed.
        fold_paid(&ws.store, "a", first).unwrap();
        assert_eq!(owed_folds(&ws.store).unwrap()["a"], second);
    }

    /// Notes whose scrub keeps failing go to the back of the line: the
    /// others are still reached, however many fail.
    #[test]
    fn notes_that_keep_failing_do_not_hold_back_the_others() {
        let (_d, mut ws) = ws();
        let broken: Vec<String> = (0..SCRUBS_PER_PASS)
            .map(|_| note_with_a_deleted_secret(&mut ws))
            .collect();
        let good = note_with_a_deleted_secret(&mut ws);
        for id in &broken {
            ws.store.compact(id, b"not a snapshot", 0).unwrap();
            ws.docs.remove(id);
        }
        owe_scrubs(&ws.store, broken.iter().map(String::as_str)).unwrap();
        owe_scrubs(&ws.store, [good.as_str()]).unwrap();
        // However the ids sort, two passes reach the good note.
        let _ = ws.settle_note_scrubs();
        assert!(ws.settle_note_scrubs().is_err());
        let left: BTreeSet<String> = json_meta(&ws.store, NOTE_SCRUBS).unwrap();
        assert!(!left.contains(&good));
        assert_eq!(left.len(), SCRUBS_PER_PASS, "the broken ones stay owed");
        assert!(!stored_history(&ws, &good).contains("SEGREDO"));
    }

    /// Notes that failed take turns: with more failed notes than a pass
    /// takes, one that can be scrubbed again is reached, however the ids
    /// sort and however often the others keep failing.
    #[test]
    fn failed_notes_take_turns() {
        let (_d, mut ws) = ws();
        let notes: Vec<String> = (0..=SCRUBS_PER_PASS)
            .map(|_| note_with_a_deleted_secret(&mut ws))
            .collect();
        // The note the others would shut out if failures kept their place:
        // the last in the order the passes read the owed ids in.
        let last = notes.iter().max().unwrap().clone();
        let readable = ws.doc(&last).unwrap().snapshot().unwrap();
        for id in &notes {
            ws.store.compact(id, b"not a snapshot", 0).unwrap();
            ws.docs.remove(id);
        }
        owe_scrubs(&ws.store, notes.iter().map(String::as_str)).unwrap();
        // Two passes: every note has failed once.
        assert!(ws.settle_note_scrubs().is_err());
        assert!(ws.settle_note_scrubs().is_err());
        assert_eq!(ws.scrub_failed.len(), notes.len());
        // That note can be read again; the others keep failing.
        ws.store.compact(&last, &readable, 0).unwrap();
        for _ in 0..3 {
            let _ = ws.settle_note_scrubs();
        }
        let left: BTreeSet<String> = json_meta(&ws.store, NOTE_SCRUBS).unwrap();
        assert!(!left.contains(&last), "its turn came");
        assert_eq!(left.len(), SCRUBS_PER_PASS, "the broken ones stay owed");
    }

    /// A note still owed its scrub when sync is set up goes up with what
    /// it no longer shows: the server's copy is owed a fold before it
    /// goes. Someone else's note is not ours to fold.
    #[test]
    fn a_note_owed_a_scrub_when_sync_is_set_up_is_owed_a_fold() {
        let (_d, mut ws) = ws();
        let id = note_with_a_deleted_secret(&mut ws);
        let theirs = note_with_a_deleted_secret(&mut ws);
        ws.store.set_note_owner(&theirs, &[7; 16]).unwrap();
        owe_scrubs(&ws.store, [id.as_str(), theirs.as_str()]).unwrap();
        ws.enable_sync("wss://exemplo.org/v1/sync").unwrap();
        let owed = owed_folds(&ws.store).unwrap();
        assert!(owed.contains_key(&id));
        assert!(!owed.contains_key(&theirs));
    }

    /// Many changes to a note of ours that syncs fold it here and owe the
    /// server's copy the same fold, together.
    #[test]
    fn many_changes_to_a_synced_note_owe_its_server_fold() {
        let (_d, mut ws) = ws();
        ws.store.set_meta("sync_server", b"wss://exemplo").unwrap();
        let id = note_with_a_deleted_secret(&mut ws);
        for i in 0..crate::workspace::COMPACT_AFTER_FOR_TESTS {
            ws.set_note_text(&id, &format!("Plano\n🦀 {i}")).unwrap();
            let seqs: Vec<i64> = ws
                .store
                .updates(&id)
                .unwrap()
                .iter()
                .map(|u| u.seq)
                .collect();
            ws.store.mark_synced(&seqs).unwrap();
        }
        assert!(!stored_history(&ws, &id).contains("SEGREDO"));
        assert!(owed_folds(&ws.store).unwrap().contains_key(&id));
    }
}
