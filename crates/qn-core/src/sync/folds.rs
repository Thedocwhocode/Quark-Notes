//! Folding the server's copy of our notes' history, scrubbed (the debt in
//! [`NOTE_FOLDS`](crate::history::NOTE_FOLDS), see [`crate::history`]).
//!
//! A fold replaces everything the server holds of a note up to this
//! device's cursor with one sealed snapshot (see
//! [`Workspace::compact_note`]), which now forgets what the note no longer
//! shows. Whoever reads the note from the server afterwards (another
//! device of ours, a member, someone invited later) gets the clean
//! history; the members' devices, seeing the fold, scrub their own copy.

use qn_sync_proto::{ClientMsg, DocId};

use super::SyncSession;
use crate::history::{fold_paid, owe_scrubs, owed_folds};
use crate::{CoreError, Result, Workspace};

/// How many history folds one poll sends: each uploads a whole note, so a
/// vault owed every note's fold (one from before the scrub) spreads them
/// over the polls.
const FOLDS_PER_POLL: usize = 4;

/// What becomes of one note's history fold in a poll (see
/// [`Workspace::history_fold`]).
enum Fold {
    /// Owed no more: the note is gone, not ours to fold, or has nothing
    /// on the server.
    Paid,
    /// Not now: it goes on a later poll.
    Waits,
    /// It goes: the fold, already among the session's folds on their way
    /// with the request it pays (see `SyncSession::folds_in_flight`).
    Goes(Vec<ClientMsg>),
}

impl Workspace {
    /// The history folds owed in [`NOTE_FOLDS`](crate::history::NOTE_FOLDS)
    /// that can go now: up to
    /// [`FOLDS_PER_POLL`], each once per connection (the share folds share
    /// that mark, so a note is never folded twice at once). A note gone,
    /// shared with us (the owner's to fold) or with nothing on the server
    /// needs none; one still syncing, with an edit of ours the fold would
    /// not cover yet, or with a key change of ours on its way, waits for a
    /// later poll. A failure is said and waits too: it
    /// only delays forgetting, and must not hold the rest of the sync.
    pub(crate) fn history_folds_owed(&mut self, s: &mut SyncSession) -> Vec<ClientMsg> {
        match self.try_history_folds(s) {
            Ok(out) => out,
            Err(e) => {
                eprintln!("quark-notes: folding a note's history on the server waits ({e})");
                Vec::new()
            }
        }
    }

    /// The work of [`Workspace::history_folds_owed`]. A note that fails
    /// is said and left owed for a later poll; the others go on, so one
    /// note that keeps failing never holds every other note's fold.
    fn try_history_folds(&mut self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        let mut out = Vec::new();
        let mut paid = Vec::new();
        let mut sent = 0;
        for (id, number) in owed_folds(&self.store)? {
            if sent >= FOLDS_PER_POLL {
                break;
            }
            match self.history_fold(s, &id, number) {
                Ok(Fold::Paid) => paid.push((id, number)),
                Ok(Fold::Waits) => {}
                Ok(Fold::Goes(fold)) => {
                    out.extend(fold);
                    sent += 1;
                }
                Err(e) => {
                    eprintln!("quark-notes: folding a note's history on the server waits ({e})");
                }
            }
        }
        if !paid.is_empty() {
            let cleared = self.store.transaction(|st| {
                for (id, number) in &paid {
                    fold_paid(st, id, *number)?;
                }
                Ok(())
            });
            if let Err(e) = cleared {
                // The folds built above will not go: given back, so this
                // connection sends them on a later poll.
                s.release(&out);
                return Err(e.into());
            }
        }
        Ok(out)
    }

    /// What becomes of the history fold owed for note `id` this poll, as
    /// request `number`.
    fn history_fold(&mut self, s: &mut SyncSession, id: &str, number: u64) -> Result<Fold> {
        match self.store.note(id) {
            Err(qn_store::StoreError::NotFound(_)) => return Ok(Fold::Paid),
            Err(e) => return Err(e.into()),
            Ok(_) => {}
        }
        let (doc, ours) = self.note_doc(id)?;
        if !ours {
            return Ok(Fold::Paid);
        }
        // The fold covers the log up to the cursor: an edit of ours not
        // answered yet, or answered but past the cursor, would stay on the
        // server with what it carried. It waits for both (an answer steps
        // the cursor over it; see `sync::own`), and for any fold of the
        // note on its way, whoever made it: the server's answer names no
        // fold, so the one it answers must be the only one.
        if s.folds_in_flight.contains_key(&doc)
            || self.store.has_unsynced(id)?
            || self.note_own_past_cursor(doc)?
        {
            return Ok(Fold::Waits);
        }
        match self.compact_note_paying(s, id, Some((id.to_owned(), number))) {
            // Nothing on the server to fold.
            Ok(fold) if fold.is_empty() => Ok(Fold::Paid),
            Ok(fold) => Ok(Fold::Goes(fold)),
            Err(CoreError::Invalid(_)) => Ok(Fold::Waits),
            Err(e) => Err(e),
        }
    }

    /// The server folded note `doc`'s history: the fold on its way is
    /// answered (the only one of the note, see
    /// `SyncSession::folds_in_flight`), and the request it paid, if a
    /// history fold, is paid (a newer one, made since, stays owed).
    pub(crate) fn history_folded(&mut self, s: &mut SyncSession, doc: DocId) -> Result<()> {
        if let Some((_, Some((id, number)))) = s.folds_in_flight.remove(&doc) {
            fold_paid(&self.store, &id, number)?;
        }
        Ok(())
    }

    /// The server turned down a history fold of note `doc` as too large:
    /// it would be turned down every time, so the request is dropped and
    /// the person told that the server keeps the note's earlier versions.
    /// `true` when `doc` had such a fold on its way.
    pub(crate) fn history_fold_refused(&mut self, s: &mut SyncSession, doc: DocId) -> Result<bool> {
        let Some((_, debt)) = s.folds_in_flight.remove(&doc) else {
            return Ok(false);
        };
        let Some((id, number)) = debt else {
            return Ok(false);
        };
        fold_paid(&self.store, &id, number)?;
        s.changes.errors.push(
            "a note's history is too large to fold on the server, so its earlier versions stay there"
                .into(),
        );
        Ok(true)
    }

    /// A fold of note `note_id` came from the server (its owner's, or
    /// another device of ours): the copy kept here still holds what the
    /// fold forgot, and owes the same scrub.
    pub(crate) fn folded_elsewhere(&self, note_id: &str) -> Result<()> {
        Ok(owe_scrubs(&self.store, [note_id])?)
    }
}

#[cfg(test)]
mod tests {
    use qn_sync_proto::{ErrorCode, Item, ItemKind, ServerMsg};
    use serde_bytes::ByteBuf;

    use super::*;
    use crate::doc::NoteDoc;
    use crate::history::{NOTE_FOLDS, NOTE_SCRUBS};
    use crate::sync::NOTE_OWN;
    use crate::sync::stale_tests::{ack, edits, one_edit_acked, workspace};

    /// The history folds in `out` for `doc`, as sealed for the server.
    fn folds(out: &[ClientMsg], doc: DocId) -> Vec<Vec<u8>> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::Compact { doc: d, data, .. } if *d == doc => Some(data.to_vec()),
                _ => None,
            })
            .collect()
    }

    /// What a member who holds the note's key reads in a fold: the whole
    /// history it hands over, as JSON text.
    fn fold_history(w: &Workspace, note_id: &str, sealed: &[u8]) -> String {
        let (version, id, _) = qn_crypto::split_update(sealed).unwrap();
        let key = w.note_key_version(note_id, version).unwrap();
        let plain = key.open_update(note_id, sealed).unwrap();
        let snapshot = w
            .check_incoming(note_id, version, &id, &plain)
            .unwrap()
            .unwrap();
        NoteDoc::load(9, Some(snapshot), &[])
            .unwrap()
            .history_json()
    }

    /// A note of ours that syncs, with `SEGREDO` typed and deleted after
    /// its first edit reached the server, every edit answered (the server
    /// gave them places 1 to `n`; returned as the last).
    fn synced_note_with_a_deleted_secret(w: &mut Workspace) -> (SyncSession, String, DocId, u64) {
        let (mut s, note_id, doc, pushed) = secret_on_its_way(w);
        let last = answer(w, &mut s, doc, &pushed, 2);
        (s, note_id, doc, last)
    }

    /// The synced note above, its earlier versions forgotten, and what the
    /// next poll sends (the history fold among it).
    fn forgotten_and_polled(w: &mut Workspace) -> (SyncSession, String, DocId, Vec<ClientMsg>) {
        let (mut s, note_id, doc, _) = synced_note_with_a_deleted_secret(w);
        w.forget_note_versions(&note_id).unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        (s, note_id, doc, out)
    }

    /// Answers the fold on its way at `last + 1`, which leaves the history
    /// request of `note_id` owed (that fold did not pay it), then sends
    /// the owed fold and answers it at `last + 2`, which pays it.
    fn first_answer_then_the_owed_fold(
        w: &mut Workspace,
        s: &mut SyncSession,
        note_id: &str,
        doc: DocId,
        last: u64,
    ) {
        w.sync_handle(s, ServerMsg::Compacted { doc, seq: last + 1 })
            .unwrap();
        assert!(owed_folds(&w.store).unwrap().contains_key(note_id));
        assert_eq!(w.store.cursor(&doc.0).unwrap(), last + 1, "past our base");
        assert_eq!(folds(&w.sync_poll(s).unwrap(), doc).len(), 1);
        w.sync_handle(s, ServerMsg::Compacted { doc, seq: last + 2 })
            .unwrap();
        assert!(w.store.meta(NOTE_FOLDS).unwrap().is_none());
    }

    /// The update ids of the edits of `doc` the next poll sends.
    fn polled_edits(w: &mut Workspace, s: &mut SyncSession, doc: DocId) -> Vec<[u8; 16]> {
        edits(&w.sync_poll(s).unwrap(), doc)
            .into_iter()
            .map(|(update, _)| update)
            .collect()
    }

    /// As [`synced_note_with_a_deleted_secret`], with the edits carrying the
    /// secret sent and not answered yet.
    fn secret_on_its_way(w: &mut Workspace) -> (SyncSession, String, DocId, Vec<[u8; 16]>) {
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let (mut s, note_id, doc) = one_edit_acked(w);
        w.set_note_text(&note_id, "antes SEGREDO da troca").unwrap();
        w.set_note_text(&note_id, "antes da troca").unwrap();
        let pushed = polled_edits(w, &mut s, doc);
        assert!(!pushed.is_empty(), "the secret's edits go out");
        (s, note_id, doc, pushed)
    }

    /// The server's answers to `pushed`, at places from `first` on; the
    /// last place given.
    fn answer(
        w: &mut Workspace,
        s: &mut SyncSession,
        doc: DocId,
        pushed: &[[u8; 16]],
        first: u64,
    ) -> u64 {
        for (i, update) in pushed.iter().enumerate() {
            w.sync_handle(s, ack(doc, *update, first + i as u64))
                .unwrap();
        }
        first + pushed.len() as u64 - 1
    }

    #[test]
    fn the_server_gets_a_fold_that_forgot_and_its_answer_pays_the_request() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc, last) = synced_note_with_a_deleted_secret(&mut w);
        assert_eq!(
            w.store.cursor(&doc.0).unwrap(),
            last,
            "stepped over our own edits"
        );
        w.forget_note_versions(&note_id).unwrap();

        let out = w.sync_poll(&mut s).unwrap();
        let sent = folds(&out, doc);
        assert_eq!(sent.len(), 1, "the fold goes on the next poll");
        let read = fold_history(&w, &note_id, &sent[0]);
        assert!(!read.contains("SEGREDO") && read.contains("antes"));
        assert!(
            folds(&w.sync_poll(&mut s).unwrap(), doc).is_empty(),
            "once per connection"
        );

        // Asked again before the answer: the answer pays only the first.
        w.forget_note_versions(&note_id).unwrap();
        first_answer_then_the_owed_fold(&mut w, &mut s, &note_id, doc, last);

        // The fold, as the members' devices get it: their copy owes the
        // same scrub, paid on their next poll.
        w.sync_handle(
            &mut s,
            ServerMsg::Updates {
                doc,
                items: vec![Item {
                    seq: last + 3,
                    data: ByteBuf::from(sent[0].clone()),
                    kind: ItemKind::Base,
                }],
                live: true,
            },
        )
        .unwrap();
        assert!(w.store.meta(NOTE_SCRUBS).unwrap().is_some());
        w.sync_poll(&mut s).unwrap();
        assert!(w.store.meta(NOTE_SCRUBS).unwrap().is_none());
        assert_eq!(w.doc(&note_id).unwrap().text(), "antes da troca");
    }

    /// A fold covers the log up to the cursor, so it waits while an edit
    /// of ours (the one that carried the secret) is not answered yet, or
    /// is answered but sits after another device's change not read yet:
    /// made then, it would leave that edit on the server.
    #[test]
    fn a_fold_waits_until_every_edit_of_ours_is_covered() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc, pushed) = secret_on_its_way(&mut w);
        w.forget_note_versions(&note_id).unwrap();
        assert!(
            folds(&w.sync_poll(&mut s).unwrap(), doc).is_empty(),
            "not answered yet"
        );

        // Answered after place 2, another device's change not read yet.
        let last = answer(&mut w, &mut s, doc, &pushed, 3);
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 1);
        assert!(
            folds(&w.sync_poll(&mut s).unwrap(), doc).is_empty(),
            "past the cursor"
        );
        assert!(w.store.meta(NOTE_OWN).unwrap().is_some());

        // That change read: the cursor steps over ours, and the fold goes.
        w.store.advance_cursor(&doc.0, 2).unwrap();
        w.note_skip_own(doc).unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), last);
        assert!(w.store.meta(NOTE_OWN).unwrap().is_none());
        assert_eq!(folds(&w.sync_poll(&mut s).unwrap(), doc).len(), 1);
        w.sync_handle(&mut s, ServerMsg::Compacted { doc, seq: last + 1 })
            .unwrap();
        assert!(w.store.meta(NOTE_FOLDS).unwrap().is_none());
    }

    /// A vault from before v0.9.57 never noted where the server put its
    /// own edits: its cursor stayed before them (here, at nothing), and a
    /// fold would cover none of them. Followed again, the server's head,
    /// read before the catch-up, steps over them, and the fold covers them.
    #[test]
    fn an_older_vault_steps_over_its_own_edits_when_followed_again() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc, pushed) = secret_on_its_way(&mut w);
        let last = answer(&mut w, &mut s, doc, &pushed, 2);
        // As an older vault left it: the cursor never moved past our own
        // edits, and where they landed was never noted.
        w.store.reset_cursor(&doc.0).unwrap();
        w.store.delete_meta(NOTE_OWN).unwrap();
        w.forget_note_versions(&note_id).unwrap();

        // The next connection follows the note again.
        s.caught_up.remove(&doc);
        assert!(
            folds(&w.sync_poll(&mut s).unwrap(), doc).is_empty(),
            "not caught up yet"
        );
        w.sync_handle(
            &mut s,
            ServerMsg::Subscribed {
                doc,
                head: last,
                writable: true,
            },
        )
        .unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), last, "over our own edits");
        let sent = folds(&w.sync_poll(&mut s).unwrap(), doc);
        assert_eq!(sent.len(), 1, "the fold goes and covers them");
        assert!(!fold_history(&w, &note_id, &sent[0]).contains("SEGREDO"));
    }

    /// An answer that comes while the note is parked (its catch-up stopped
    /// at a key not here yet) still notes where our edit landed: dropped,
    /// the cursor would never step over it, and the fold would wait for it
    /// forever.
    #[test]
    fn an_answer_while_the_note_is_parked_still_counts() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, _note_id, doc, pushed) = secret_on_its_way(&mut w);
        s.targets.remove(&doc);
        s.caught_up.remove(&doc);
        s.parked.insert(doc);
        let last = answer(&mut w, &mut s, doc, &pushed, 2);
        assert_eq!(w.store.cursor(&doc.0).unwrap(), last);
        assert!(w.store.meta(NOTE_OWN).unwrap().is_none());
    }

    /// A note whose fold fails (here, its stored history no longer reads)
    /// is said and stays owed; the other notes' folds go all the same.
    #[test]
    fn a_note_that_fails_to_fold_does_not_hold_the_others() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc, _) = synced_note_with_a_deleted_secret(&mut w);
        // A second note of ours, followed, its one edit answered.
        let other = w.create_note(None, crate::NoteKind::Doc).unwrap();
        w.set_note_text(&other.id, "outra").unwrap();
        let (other_doc, _) = w.note_doc(&other.id).unwrap();
        w.sync_poll(&mut s).unwrap();
        w.sync_handle(
            &mut s,
            ServerMsg::Subscribed {
                doc: other_doc,
                head: 0,
                writable: true,
            },
        )
        .unwrap();
        let sent = edits(&w.sync_poll(&mut s).unwrap(), other_doc);
        assert_eq!(sent.len(), 1);
        w.sync_handle(&mut s, ack(other_doc, sent[0].0, 1)).unwrap();
        // Its stored history no longer reads.
        w.store.compact(&other.id, b"not a snapshot", 0).unwrap();
        w.docs.remove(&other.id);

        crate::history::owe_folds(&w.store, [note_id.as_str(), other.id.as_str()]).unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        assert_eq!(folds(&out, doc).len(), 1, "the readable note's fold goes");
        assert!(folds(&out, other_doc).is_empty());
        assert!(owed_folds(&w.store).unwrap().contains_key(&other.id));
    }

    #[test]
    fn a_fold_too_large_for_the_server_is_dropped_and_said() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, _, doc, out) = forgotten_and_polled(&mut w);
        assert_eq!(folds(&out, doc).len(), 1);
        s.take_changes();
        w.sync_handle(
            &mut s,
            ServerMsg::Error {
                code: ErrorCode::TooLarge,
                message: "base too large".into(),
                doc: Some(doc),
            },
        )
        .unwrap();
        let errors = s.take_changes().errors;
        assert!(
            errors.iter().any(|e| e.contains("earlier versions stay")),
            "{errors:?}"
        );
        assert!(!errors.iter().any(|e| e.contains("invite")), "{errors:?}");
        assert!(w.store.meta(NOTE_FOLDS).unwrap().is_none());
    }

    #[test]
    fn a_note_shared_with_us_or_gone_owes_no_fold() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, ..) = synced_note_with_a_deleted_secret(&mut w);
        crate::history::owe_folds(&w.store, ["sumiu", &note_id]).unwrap();
        w.store.set_note_owner(&note_id, &[7; 16]).unwrap();
        w.sync_poll(&mut s).unwrap();
        assert!(w.store.meta(NOTE_FOLDS).unwrap().is_none());
    }

    /// A fold the person asked for (or a share's) is on its way when a
    /// history fold is owed: the history fold waits for its answer, and
    /// that answer pays nothing; the history fold then goes, and only its
    /// own answer pays the request. No second fold of a note goes while
    /// one is on its way, so an answer is never taken for another's.
    #[test]
    fn a_fold_on_its_way_holds_the_others_and_pays_only_its_own_request() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc, last) = synced_note_with_a_deleted_secret(&mut w);
        let direct = w.compact_note(&mut s, &note_id).unwrap();
        assert_eq!(folds(&direct, doc).len(), 1);
        assert!(w.compact_note(&mut s, &note_id).is_err(), "one at a time");
        crate::history::owe_folds(&w.store, [note_id.as_str()]).unwrap();
        assert!(folds(&w.sync_poll(&mut s).unwrap(), doc).is_empty());

        // The answer to the fold the person asked for, then the history
        // fold's own.
        first_answer_then_the_owed_fold(&mut w, &mut s, &note_id, doc, last);
    }

    /// A fold the poll built and then could not send (the poll failed
    /// later) is given back: the request stays owed, and the next poll of
    /// the same connection sends it.
    #[test]
    fn a_fold_not_sent_after_all_goes_on_a_later_poll() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc, out) = forgotten_and_polled(&mut w);
        assert_eq!(folds(&out, doc).len(), 1);
        s.release(&out);
        assert!(owed_folds(&w.store).unwrap().contains_key(&note_id));
        assert_eq!(folds(&w.sync_poll(&mut s).unwrap(), doc).len(), 1);
    }

    /// A fold the server turns back for the owner's space is not the end of
    /// it: the request stays owed, folds of our notes wait (edits do not),
    /// and once space comes free the fold goes again.
    #[test]
    fn a_fold_refused_for_space_stays_owed_and_waits_for_room() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc, last) = synced_note_with_a_deleted_secret(&mut w);
        w.forget_note_versions(&note_id).unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        let update = out
            .iter()
            .find_map(|m| match m {
                ClientMsg::Compact { doc: d, update, .. } if *d == doc => Some(*update),
                _ => None,
            })
            .expect("the history fold goes");
        s.take_changes();
        let asked = w
            .sync_handle(
                &mut s,
                ServerMsg::OverQuota {
                    doc,
                    update,
                    limit: qn_sync_proto::QuotaLimit::Storage,
                },
            )
            .unwrap();
        assert_eq!(asked, vec![ClientMsg::Usage]);
        assert!(
            owed_folds(&w.store).unwrap().contains_key(&note_id),
            "still owed"
        );
        assert!(
            folds(&w.sync_poll(&mut s).unwrap(), doc).is_empty(),
            "waits"
        );
        w.set_note_text(&note_id, "depois da troca").unwrap();
        let pushed = polled_edits(&mut w, &mut s, doc);
        assert!(!pushed.is_empty(), "edits still go: only folds wait");
        answer(&mut w, &mut s, doc, &pushed, last + 1);
        // A deletion on the server frees space: the fold goes again.
        w.sync_handle(
            &mut s,
            ServerMsg::Deleted {
                doc: qn_sync_proto::Fixed([0x5e; 16]),
                receipt: None,
            },
        )
        .unwrap();
        assert_eq!(folds(&w.sync_poll(&mut s).unwrap(), doc).len(), 1);
    }
}
