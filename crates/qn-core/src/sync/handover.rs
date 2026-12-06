//! Following a note's owner to their new identity, after they changed
//! their vault's keys (finding 8, part 2c).
//!
//! Analogy: a friend moves house and sends a change-of-address card,
//! signed with both the old key and the new one. Notes they shared with
//! us lived at the old address (the old account), which is now closed.
//! Their app invites everyone on their notes again from the new address,
//! with the card inside the invite; ours checks the card against the
//! owner it knows for that note and, once the user accepts, moves the
//! note to the new address. The card proves the old key agreed; only
//! comparing the new safety number in person proves the old key was not
//! stolen, so two cards that send one person to two places are both held
//! until the user throws the wrong one away.

use std::collections::{BTreeSet, HashMap, HashSet};

use qn_crypto::{IdentityHandover, PublicIdentity};
use qn_store::IncomingShare as InboxRow;
use qn_sync_proto::{ClientMsg, Fixed};
use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;

use super::{
    IDENTITY_HANDOVER, IncomingHandover, PendingShare, ShareContext, SyncSession, account_of,
    parse_share_code, role_of, share_code, share_nonce,
};
use crate::{CoreError, Result, Workspace, now_ms};

/// Meta key: the moves this vault followed, as old account (hex) to the
/// new identity's share code. Once one is followed, an invite that sends
/// the same old identity anywhere else is held, whatever note it names.
const MOVES_TAKEN: &str = "identity_moves_taken";

/// Meta key: the owners of notes shared with us still to be told of our
/// change of keys ([`NoticeOwed`]).
const NOTICES_OWED: &str = "identity_notices_owed";

/// Meta key: our notes to share again with someone's new identity, once
/// the removal of their old one is through ([`HandoverOwed`]).
const HANDOVERS_OWED: &str = "identity_handovers_owed";

/// How many sessions a notice is sent in before it is given up: the
/// owner's account may be gone (closed after a change of keys of theirs),
/// and the server's refusal names no notice.
const NOTICE_TRIES: u32 = 5;

/// What a notice carries in the envelope: our handover, nothing else. It
/// is signed by both identities, so neither the server nor anyone else
/// can make one; it holds only public keys, so it is not sealed (the
/// server already sees the new account write to the same people). An app
/// from before this version does not read it as an invite and drops it.
#[derive(Serialize, Deserialize)]
struct HandoverNotice {
    identity_handover: IdentityHandover,
}

/// Whether an inbox payload is a notice of someone's change of keys, not
/// an invite: those are listed apart ([`Workspace::incoming_handovers`]).
pub(super) fn is_notice(payload: &[u8]) -> bool {
    serde_json::from_slice::<HandoverNotice>(payload).is_ok()
}

/// A notice still to send to the owner of a note shared with us.
#[derive(Clone, Serialize, Deserialize)]
struct NoticeOwed {
    /// The owner's account, hex.
    to: String,
    nonce: u64,
    /// Sessions it was sent in so far.
    tries: u32,
}

/// One of our notes to share again with a new identity, with the role
/// the old one had.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct HandoverOwed {
    note_id: String,
    /// The new identity's share code.
    code: String,
    role: String,
    /// The old identity's account, hex: the share waits while it is still
    /// listed on the note.
    old: String,
}

impl Workspace {
    /// This vault's own handover, once its keys changed: carried by every
    /// invite it seals from then on. One made for an identity no longer
    /// in use (a later change replaced it) is not carried.
    pub(super) fn own_handover(&self) -> Result<Option<IdentityHandover>> {
        let Some(raw) = self.store.meta(IDENTITY_HANDOVER)? else {
            return Ok(None);
        };
        let h: IdentityHandover = serde_json::from_slice(&raw)?;
        Ok((h.new == self.identity.public()).then_some(h))
    }

    /// Whether a handover's signatures hold for this vault: the Ed25519
    /// pair always, and each identity's ML-DSA signature as well once its
    /// card is pinned here (ML-DSA part c), so a card with the second
    /// signature torn off moves nothing. A failed read of the vault is an
    /// error, never taken for a card that does not hold.
    fn handover_holds(&self, h: &IdentityHandover) -> Result<bool> {
        let old = self.signer_dsa(&h.old)?;
        let new = self.signer_dsa(&h.new)?;
        Ok(h.verify(old.as_ref(), new.as_ref()).is_ok())
    }

    /// The moves this vault has followed (see [`MOVES_TAKEN`]).
    fn moves_taken(&self) -> Result<HashMap<String, String>> {
        match self.store.meta(MOVES_TAKEN)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(HashMap::new()),
        }
    }

    /// The move an invite asks for: the note is here and someone else's,
    /// the invite comes from another identity than the owner this vault
    /// knows, and it carries that owner's handover to it, both signatures
    /// holding. `None` when the invite moves nothing; it is then an
    /// ordinary invite (and one to a note here from anyone but its owner
    /// is turned down).
    pub(super) fn move_in_invite(
        &self,
        note_id: &str,
        sender: &PublicIdentity,
        ctx: &ShareContext,
    ) -> Result<Option<IdentityHandover>> {
        let Some(h) = &ctx.handover else {
            return Ok(None);
        };
        if self.store.note(note_id).is_err() {
            return Ok(None);
        }
        let Some(owner) = self.store.note_owner(note_id)? else {
            return Ok(None);
        };
        if owner == account_of(sender).0
            || h.new != *sender
            || account_of(&h.old).0 != owner
            || !self.handover_holds(h)?
        {
            return Ok(None);
        }
        Ok(Some(h.clone()))
    }

    /// Whether the move cannot be taken as it is: this vault already
    /// followed the same old identity to another one, or (before any was
    /// followed) another invite still waiting (`skip`: this one's inbox
    /// id) moves it to another. One of the two was made by someone holding
    /// a stolen old key.
    pub(super) fn move_disputed(&self, h: &IdentityHandover, skip: u64) -> Result<bool> {
        let old = Fixed(account_of(&h.old).0).to_hex();
        // Once the user followed it, that choice settles every later
        // invite: the same move goes through, any other is held.
        if let Some(taken) = self.moves_taken()?.get(&old) {
            return Ok(*taken != share_code(&h.new));
        }
        for row in self.store.incoming_shares()? {
            if row.id == skip || row.answer.is_some() {
                continue;
            }
            let other = if is_notice(&row.payload) {
                self.notice_in_row(&row)?
            } else {
                let Ok((p, _, _, ctx)) = self.open_payload(&row.sender, &row.payload) else {
                    continue;
                };
                self.move_in_invite(&p.envelope.note_id, &p.envelope.sender, &ctx)?
            };
            if let Some(other) = other
                && other.old == h.old
                && other.new != h.new
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Moves `note_id` to the handover's new identity: its owner becomes
    /// the new account (whose document the note is now read from and
    /// written to), the move is remembered, and the person is remembered
    /// under the new code with the name the user gave them, not yet
    /// verified: the new fingerprint is still to be compared.
    pub(super) fn take_move(&mut self, note_id: &str, h: &IdentityHandover) -> Result<()> {
        self.remember_move(h, Some(note_id))
    }

    /// Remembers that the user followed `h`: later moves of the same old
    /// identity elsewhere are held, and the person is remembered under the
    /// new code with the name the user gave them, not yet verified. With
    /// `note_id`, that note's owner becomes the new account, in the same
    /// write.
    fn remember_move(&mut self, h: &IdentityHandover, note_id: Option<&str>) -> Result<()> {
        let old = account_of(&h.old).0;
        let new = account_of(&h.new).0;
        let code = share_code(&h.new);
        let mut taken = self.moves_taken()?;
        taken.insert(Fixed(old).to_hex(), code.clone());
        let taken = serde_json::to_vec(&taken)?;
        let name = self
            .store
            .contact(&old)?
            .map(|c| c.name)
            .unwrap_or_default();
        self.store.transaction(|st| {
            if let Some(note_id) = note_id {
                st.set_note_owner(note_id, &new)?;
            }
            st.set_meta(MOVES_TAKEN, &taken)?;
            st.remember_contact(&new, &code, now_ms())?;
            if !name.is_empty() && st.contact(&new)?.is_some_and(|c| c.name.is_empty()) {
                st.set_contact_name(&new, &name)?;
            }
            Ok(())
        })?;
        Ok(())
    }
}

/// Telling the owners of notes shared with us about our change of keys,
/// and, as an owner, following someone on our notes to their new keys.
///
/// Analogy: the same change-of-address card, the other way round. When we
/// move, we post the card to everyone who lent us a key to their place
/// (the owners of notes shared with us); each of them decides whether to
/// cut a new key for our new address. Their app takes the old address off
/// the note (the note moves to a new key, so a stolen old key opens
/// nothing written from then on) and shares it again with the new one,
/// with the same role.
impl Workspace {
    /// The change-of-keys notices still owed (see [`NOTICES_OWED`]).
    fn notices_owed_list(&self) -> Result<Vec<NoticeOwed>> {
        match self.store.meta(NOTICES_OWED)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Vec::new()),
        }
    }

    /// Saves the notices still owed, removing the entry when none are left.
    fn put_notices_owed(&self, owed: &[NoticeOwed]) -> Result<()> {
        if owed.is_empty() {
            self.store.delete_meta(NOTICES_OWED)?;
        } else {
            self.store
                .set_meta(NOTICES_OWED, &serde_json::to_vec(owed)?)?;
        }
        Ok(())
    }

    /// After a change of keys moved the vault to a new account, the owner
    /// of each note shared with us (and not taken back from us) is owed a
    /// notice with our handover, once per owner. Running again adds no
    /// owner twice.
    pub(super) fn notify_owners_after_account_move(&mut self) -> Result<()> {
        if self.own_handover()?.is_none() {
            return Ok(());
        }
        let mut owners = BTreeSet::new();
        for (note_id, owner) in self.store.shared_notes()? {
            if matches!(self.store.shared_access(&note_id)?, Some((_, false))) {
                owners.insert(Fixed(owner).to_hex());
            }
        }
        let mut owed = self.notices_owed_list()?;
        let before = owed.len();
        for to in owners {
            if owed.iter().any(|n| n.to == to) {
                continue;
            }
            owed.push(NoticeOwed {
                to,
                nonce: share_nonce()?,
                tries: 0,
            });
        }
        if owed.len() != before {
            self.put_notices_owed(&owed)?;
        }
        Ok(())
    }

    /// The notices to send in this session: each once per session, and
    /// given up after [`NOTICE_TRIES`] sessions without the server's
    /// `Sent`.
    pub(super) fn notices_owed(&mut self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        let mut owed = self.notices_owed_list()?;
        if owed.is_empty() {
            return Ok(vec![]);
        }
        let Some(h) = self.own_handover()? else {
            // A later change of keys replaced the identity this handover
            // was for: there is nothing true left to tell.
            self.put_notices_owed(&[])?;
            return Ok(vec![]);
        };
        let payload = serde_json::to_vec(&HandoverNotice {
            identity_handover: h,
        })?;
        let mut out = Vec::new();
        let mut changed = false;
        owed.retain_mut(|n| {
            if s.notices_sent.contains(&n.nonce) {
                return true;
            }
            if n.tries >= NOTICE_TRIES {
                changed = true;
                return false;
            }
            let Some(to) = Fixed::<16>::from_hex(&n.to) else {
                changed = true;
                return false;
            };
            n.tries += 1;
            changed = true;
            s.notices_sent.insert(n.nonce);
            out.push(ClientMsg::SendEnvelope {
                to,
                payload: ByteBuf::from(payload.clone()),
                nonce: n.nonce,
                doc: None,
                key_version: None,
            });
            true
        });
        if changed {
            self.put_notices_owed(&owed)?;
        }
        Ok(out)
    }

    /// The server took one of our notices: it is no longer owed. Whether
    /// `nonce` was a notice's.
    pub(super) fn notice_sent(&mut self, nonce: u64) -> Result<bool> {
        if nonce == 0 {
            return Ok(false);
        }
        let mut owed = self.notices_owed_list()?;
        let before = owed.len();
        owed.retain(|n| n.nonce != nonce);
        if owed.len() == before {
            return Ok(false);
        }
        self.put_notices_owed(&owed)?;
        Ok(true)
    }

    /// Our own notes `old` is on, with its role on each.
    fn notes_with_member(&self, old: &[u8; 16]) -> Result<Vec<(String, String)>> {
        let mut out = Vec::new();
        for note_id in self.store.all_note_ids()? {
            if self.store.note_owner(&note_id)?.is_some() {
                continue;
            }
            if let Some((_, _, role)) = self
                .store
                .members_with_roles(&note_id)?
                .into_iter()
                .find(|(a, _, _)| a == old)
            {
                out.push((note_id, role));
            }
        }
        Ok(out)
    }

    /// The handover a notice in the inbox carries, if it holds: both
    /// signatures, sent from the new identity's account, neither identity
    /// ours, and the old one on at least one of our notes. `None`
    /// otherwise: it asks nothing of this vault.
    fn notice_in_row(&self, row: &InboxRow) -> Result<Option<IdentityHandover>> {
        let Ok(notice) = serde_json::from_slice::<HandoverNotice>(&row.payload) else {
            return Ok(None);
        };
        let h = notice.identity_handover;
        let me = self.identity.public();
        if account_of(&h.new).0 != row.sender
            || h.new == me
            || h.old == me
            || !self.handover_holds(&h)?
            || self.notes_with_member(&account_of(&h.old).0)?.is_empty()
        {
            return Ok(None);
        }
        Ok(Some(h))
    }

    /// Notices of a change of keys from someone on our notes, waiting for
    /// an answer. One that asks nothing of this vault is dropped.
    pub fn incoming_handovers(&self) -> Result<Vec<IncomingHandover>> {
        let mut out = Vec::new();
        for row in self.store.incoming_shares()? {
            if row.answer.is_some() || !is_notice(&row.payload) {
                continue;
            }
            let Some(h) = self.notice_in_row(&row)? else {
                self.drop_unstarted_moves(&row.payload)?;
                self.store.answer_incoming_share(row.id, "decline")?;
                continue;
            };
            let old = account_of(&h.old).0;
            let mut notes = Vec::new();
            for (note_id, _) in self.notes_with_member(&old)? {
                notes.push(self.store.note(&note_id)?.title);
            }
            out.push(IncomingHandover {
                id: row.id,
                from_code: share_code(&h.new),
                from_fingerprint: h.new.fingerprint(),
                moved_from_code: share_code(&h.old),
                moved_from_name: self
                    .store
                    .contact(&old)?
                    .map(|c| c.name)
                    .unwrap_or_default(),
                notes,
                disputed: self.move_disputed(&h, row.id)?,
            });
        }
        Ok(out)
    }

    /// Follows someone on our notes to their new keys: their old identity
    /// is taken off each of our notes it is on (each moves to a new key,
    /// as any removal does), and each is shared again with the new
    /// identity, with the role the old one had, once that removal is
    /// through (`handovers_owed`). Returns the notes. Needs the sync
    /// server: a removal reads who is on the note first.
    pub fn accept_handover(&mut self, s: &SyncSession, id: u64) -> Result<Vec<String>> {
        s.connected_to("answer this")?;
        self.same_account(s)?;
        let row = self
            .store
            .incoming_shares()?
            .into_iter()
            .find(|r| r.id == id && r.answer.is_none() && is_notice(&r.payload))
            .ok_or_else(|| CoreError::NotFound(format!("notice {id}")))?;
        let Some(h) = self.notice_in_row(&row)? else {
            self.drop_unstarted_moves(&row.payload)?;
            self.store.answer_incoming_share(id, "decline")?;
            return Err(CoreError::Invalid(
                "this notice does not hold, or names no one on your notes, so it was turned down"
                    .into(),
            ));
        };
        if self.move_disputed(&h, id)? {
            return Err(CoreError::Invalid(
                "another message says this person moved to a different identity: compare fingerprints with them and decline the wrong one first"
                    .into(),
            ));
        }
        self.members_read(s)?;
        let old = account_of(&h.old).0;
        let code = share_code(&h.new);
        let notes = self.notes_with_member(&old)?;
        // Every note's key change is checked for before any is made: one
        // refused halfway would leave the others moved and this one not.
        for (note_id, _) in &notes {
            if !self.members_settled(note_id)? {
                return Err(CoreError::Invalid(
                    "a newest key of one of these notes, made on another of your devices, is still on its way here; try again once it has synced"
                        .into(),
                ));
            }
        }
        // Owed before any removal: a write that fails halfway leaves the
        // notice open, and answering it again finds the notes still to do
        // (one already done no longer lists the old identity, and is owed
        // already).
        let mut owed = self.handovers_owed_list()?;
        for (note_id, role) in &notes {
            let item = HandoverOwed {
                note_id: note_id.clone(),
                code: code.clone(),
                role: role.clone(),
                old: Fixed(old).to_hex(),
            };
            if !owed.contains(&item) {
                owed.push(item);
            }
        }
        self.put_handovers_owed(&owed)?;
        for (note_id, _) in &notes {
            self.remove_and_rotate(note_id, &old)?;
        }
        self.remember_move(&h, None)?;
        self.store.answer_incoming_share(id, "accept")?;
        Ok(notes.into_iter().map(|(n, _)| n).collect())
    }

    /// Turns down a notice: nothing changes on our notes, and a move begun
    /// on it and cut halfway stops where it is ([`Self::drop_unstarted_moves`]).
    pub fn decline_handover(&mut self, id: u64) -> Result<()> {
        if let Some(row) = self
            .store
            .incoming_shares()?
            .into_iter()
            .find(|r| r.id == id && is_notice(&r.payload))
        {
            self.drop_unstarted_moves(&row.payload)?;
        }
        Ok(self.store.answer_incoming_share(id, "decline")?)
    }

    /// A notice turned down, by the person or because it no longer holds
    /// (since v0.9.53 a card without the second signature of a passport
    /// whose ML-DSA key we now know), takes back the shares again owed for
    /// it on notes where the old identity is still listed: its removal
    /// never happened there, so the note simply stays as it was. Without
    /// this, an answer cut halfway would leave those shares owed forever
    /// (`handovers_owed` waits while the old identity is listed), holding
    /// back any change of our own keys. A note whose removal already went
    /// through keeps its share again: the move started there, when the
    /// notice held, and stopping now would leave the person off the note.
    fn drop_unstarted_moves(&self, payload: &[u8]) -> Result<()> {
        let Ok(notice) = serde_json::from_slice::<HandoverNotice>(payload) else {
            return Ok(());
        };
        let h = notice.identity_handover;
        let old = Fixed(account_of(&h.old).0).to_hex();
        let code = share_code(&h.new);
        let owed = self.handovers_owed_list()?;
        let mut left = Vec::with_capacity(owed.len());
        for item in &owed {
            // A failed read stops here, before the notice is answered: it
            // stays open and the clean-up runs again on the next answer.
            if item.old == old && item.code == code && self.old_still_listed(item)? {
                continue;
            }
            left.push(item.clone());
        }
        if left.len() != owed.len() {
            self.put_handovers_owed(&left)?;
        }
        Ok(())
    }

    /// Whether the old identity of a share owed is still on its note (its
    /// removal not made, or not through yet). A note no longer here lists
    /// no one. A failed read is an error, not a "no": the callers keep the
    /// share owed, or the notice open, and try again.
    fn old_still_listed(&self, item: &HandoverOwed) -> Result<bool> {
        let Some(old) = Fixed::<16>::from_hex(&item.old) else {
            return Ok(false);
        };
        Ok(self
            .store
            .members(&item.note_id)?
            .iter()
            .any(|(a, _)| *a == old.0))
    }

    /// The re-shares still owed to new identities (see [`HANDOVERS_OWED`]).
    fn handovers_owed_list(&self) -> Result<Vec<HandoverOwed>> {
        match self.store.meta(HANDOVERS_OWED)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Vec::new()),
        }
    }

    /// Saves the re-shares still owed, removing the entry when none are left.
    fn put_handovers_owed(&self, owed: &[HandoverOwed]) -> Result<()> {
        if owed.is_empty() {
            self.store.delete_meta(HANDOVERS_OWED)?;
        } else {
            self.store
                .set_meta(HANDOVERS_OWED, &serde_json::to_vec(owed)?)?;
        }
        Ok(())
    }

    /// Shares owed to new identities, each once the removal of the old
    /// one from that note is confirmed by the server: a share before it
    /// would be refused (`share_note`), and its key would be the one the
    /// old identity still holds. One whose old identity is still listed
    /// (a removal that failed halfway; answering the notice again makes
    /// it) waits too. A note deleted meanwhile, or no longer ours, is dropped;
    /// one that cannot be read or shared yet waits for the next poll.
    pub(super) fn handovers_owed(&mut self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        let owed = self.handovers_owed_list()?;
        if owed.is_empty() || self.members_read(s).is_err() {
            return Ok(vec![]);
        }
        let revoking: HashSet<[u8; 16]> =
            self.pending_revokes()?.into_iter().map(|p| p.doc).collect();
        let mut out = Vec::new();
        let mut left = Vec::new();
        for item in owed {
            // Only a note that is gone, or no longer ours, drops the share:
            // any other failure to read it keeps it for the next poll.
            match self.store.note(&item.note_id) {
                Ok(_) => {}
                Err(qn_store::StoreError::NotFound(_)) => continue,
                Err(e) => {
                    eprintln!(
                        "could not read a note to share it again after a change of keys, will try again: {e}"
                    );
                    left.push(item);
                    continue;
                }
            }
            let (doc, ours) = match self.note_doc(&item.note_id) {
                Ok(found) => found,
                Err(e) => {
                    eprintln!(
                        "could not read a note to share it again after a change of keys, will try again: {e}"
                    );
                    left.push(item);
                    continue;
                }
            };
            if !ours {
                continue;
            }
            // A failed read of who is on the note keeps the share owed for
            // the next poll, as a removal still under way does.
            let listed = self.old_still_listed(&item).unwrap_or_else(|e| {
                eprintln!("could not read who is on a note to share it again, will try again: {e}");
                true
            });
            if revoking.contains(&doc.0) || listed {
                left.push(item);
                continue;
            }
            match self.share_note(s, &item.note_id, &item.code, role_of(&item.role)) {
                Ok(msgs) => out.extend(msgs),
                Err(e) => {
                    eprintln!(
                        "could not share a note again after a change of keys, will try again: {e}"
                    );
                    left.push(item);
                }
            }
        }
        // A test can make this save fail (`fail_handovers_store`).
        #[cfg(test)]
        let fails = std::mem::take(&mut self.fail_handovers_store);
        #[cfg(not(test))]
        let fails = false;
        let saved = if fails {
            Err(CoreError::Invalid("could not save the shares owed".into()))
        } else {
            self.put_handovers_owed(&left)
        };
        if let Err(e) = saved {
            // Nothing built here goes: given back to the session, so a
            // note's fold does not stay claimed (holding the note's other
            // folds, and the share again, for the rest of the connection).
            // The shares owed stay stored as they were, for the next poll.
            s.release(&out);
            return Err(e);
        }
        Ok(out)
    }

    /// Whether a notice or a share again after a change of keys is still
    /// owed by this vault.
    fn identity_changes_owed(&self) -> Result<bool> {
        Ok(!self.notices_owed_list()?.is_empty() || !self.handovers_owed_list()?.is_empty())
    }
}

impl Workspace {
    /// What, about sharing, keeps this vault from changing its keys now,
    /// in words for the person; `None` when nothing does. Notes of our own
    /// shared with others follow the change (`reshare_after_account_move`),
    /// and the owners of notes shared with us are told of it
    /// (`notify_owners_after_account_move`); these do not:
    /// - invites and notices not answered yet: sealed to the old identity and kept in
    ///   the old account's inbox, which closing deletes;
    /// - shares, removals and role changes still on their way to the
    ///   server: each was made for the old account's documents;
    /// - a note of ours whose newest key reached this device through the
    ///   manifest before the epoch announcing it was read here
    ///   ([`Workspace::members_settled`]): that epoch may have left out
    ///   someone still listed here, and the move would hand them the new
    ///   key and invite them again. Connecting reads the epoch;
    /// - notices of a change of keys still to send, ours or a share again
    ///   after someone else's: each is made for the account in use now.
    pub(crate) fn sharing_holds_rotation(&self) -> Result<Option<&'static str>> {
        if self
            .store
            .incoming_shares()?
            .iter()
            .any(|r| r.answer.is_none())
        {
            return Ok(Some(
                "answer the invites waiting for you first: they are addressed to your current keys",
            ));
        }
        if !self.pending_shares()?.is_empty()
            || !self.pending_revokes()?.is_empty()
            || !self.pending_roles()?.is_empty()
            || !self.role_rekeys()?.is_empty()
            || !self.reshares()?.is_empty()
            || !self.removals_to_record()?.is_empty()
            || self.identity_changes_owed()?
        {
            return Ok(Some(
                "changes to who is on your notes are still on their way to the sync server: connect and let them finish first",
            ));
        }
        for note_id in self.store.all_note_ids()? {
            if self.store.note_owner(&note_id)?.is_none()
                && !self.store.members(&note_id)?.is_empty()
                && !self.members_settled(&note_id)?
            {
                return Ok(Some(
                    "who is on one of your notes is still being settled with the sync server: connect and let it finish first",
                ));
            }
        }
        Ok(None)
    }

    /// After a change of keys moved the vault to a new account, everyone
    /// on our notes is invited again from it, with the role they have and
    /// the note's newest key (made for the new account, see
    /// `build_rekeyed_copy`). The invite carries our handover
    /// (`share_payload`), so their app moves the note they already have
    /// to the new account instead of turning the invite down. Each goes
    /// out like any share: its grant waits for the key's epoch, queued by
    /// `restart_on_new_server`. Running again adds nothing twice.
    pub(super) fn reshare_after_account_move(&mut self) -> Result<()> {
        let mut pending = self.pending_shares()?;
        let before = pending.len();
        for note_id in self.store.all_note_ids()? {
            if self.store.note_owner(&note_id)?.is_some() {
                continue;
            }
            let members = self.store.members_with_roles(&note_id)?;
            if members.is_empty() {
                continue;
            }
            let (doc, _) = self.note_doc(&note_id)?;
            let key = self.note_key_version(&note_id, self.newest_key_version(&note_id)?)?;
            for (member, code, role) in members {
                if pending.iter().any(|p| p.doc == doc.0 && p.member == member) {
                    continue;
                }
                let Ok(recipient) = parse_share_code(&code) else {
                    continue;
                };
                let role = role_of(&role);
                pending.push(PendingShare {
                    doc: doc.0,
                    member,
                    note_id: note_id.clone(),
                    role,
                    key_version: key.version,
                    payload: self.share_payload(&note_id, &recipient, role, &key)?,
                    was_member: true,
                    granted: false,
                    nonce: share_nonce()?,
                    prev_role: Some(role),
                    code: share_code(&recipient),
                    reseal_for: None,
                    superseded: Vec::new(),
                    recorded: None,
                    recorded_seq: None,
                    fold: false,
                    keys_held: Some(true),
                });
            }
        }
        if pending.len() != before {
            self.put_pending_shares(&pending)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::stale_tests::pin_card_of;
    use super::super::{ShareMeta, SharePayload};
    use super::*;
    use crate::NoteKind;
    use qn_crypto::{ContentKind, KdfParams, NoteKey, seal_share};
    use qn_sync_proto::Role;

    const PASSWORD: &str = "correct horse battery staple 42";
    const SERVER: &str = "ws://127.0.0.1:1/v1/sync";

    fn workspace(d: &tempfile::TempDir) -> Workspace {
        Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0
    }

    /// An invite sealed by `from`, carrying `handover` in its context.
    fn invite(
        from: &Workspace,
        to: &PublicIdentity,
        note_id: &str,
        key: &NoteKey,
        handover: Option<IdentityHandover>,
    ) -> Vec<u8> {
        let ctx = serde_json::to_vec(&ShareContext {
            role: "editor".into(),
            envelope_id: Fixed(qn_crypto::random_bytes::<16>().unwrap()).to_hex(),
            issued_at: now_ms(),
            signed_from: None,
            edits_pq_from: None,
            pass: None,
            handover,
        })
        .unwrap();
        let meta = serde_json::to_vec(&ShareMeta {
            kind: "doc".into(),
            title: "Projeto".into(),
        })
        .unwrap();
        serde_json::to_vec(&SharePayload {
            envelope: seal_share(
                &from.identity,
                &qn_crypto::Recipient::classic(*to),
                note_id,
                key,
                &ctx,
            )
            .unwrap(),
            meta: key.encrypt(note_id, ContentKind::Meta, &meta).unwrap(),
            older: Vec::new(),
        })
        .unwrap()
    }

    /// Carla holds Ana's note, accepted from Ana's invite.
    fn carla_with_anas_note(ana: &mut Workspace, carla: &mut Workspace, id: u64) -> String {
        let note = ana.create_note(None, NoteKind::Doc).unwrap();
        ana.set_note_text(&note.id, "# Projeto\nantes").unwrap();
        let key = ana.note_key(&note.id).unwrap();
        let first = ana
            .share_payload(&note.id, &carla.identity.public(), Role::Editor, &key)
            .unwrap();
        carla
            .store
            .put_incoming_share(id, &ana.account().0, &first, now_ms())
            .unwrap();
        carla.accept_share(id).unwrap();
        carla
            .name_contact(&share_code(&ana.identity.public()), "Ana")
            .unwrap();
        note.id
    }

    /// The whole path with no server between: Ana shares a note with
    /// Carla, changes her keys, and Carla's app moves the note to Ana's
    /// new account when Carla accepts the new invite, which shows it as a
    /// move from the Ana she knows.
    #[test]
    fn an_owners_shared_notes_follow_them_to_the_new_identity() {
        let (ad, cd, md) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let (mut ana, mut carla, mallory) = (workspace(&ad), workspace(&cd), workspace(&md));
        ana.enable_sync(SERVER).unwrap();
        let note = carla_with_anas_note(&mut ana, &mut carla, 1);
        let carla_code = share_code(&carla.identity.public());
        let carla_account = account_of(&carla.identity.public()).0;
        // On Ana's side, Carla is on the note as an editor, recorded like
        // any delivered share.
        ana.store
            .add_member_since(&note, &carla_account, &carla_code, "editor", 1)
            .unwrap();
        ana.record_member_added(&note, &carla_code, 1, Role::Editor)
            .unwrap();
        // A record Ana never signed decides nothing, before or after.
        let dan_d = tempfile::tempdir().unwrap();
        let dan = workspace(&dan_d);
        let dan_code = share_code(&dan.identity.public());
        let dan_account = account_of(&dan.identity.public()).0;
        let forged = qn_crypto::MemberEvent::Added {
            version: 1,
            seq: 1,
            role: "editor",
            code: &dan_code,
        };
        let sig = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            mallory.identity.sign_member(&note, &dan_account, &forged),
        );
        ana.write_manifest(|_, m| {
            m.put_member_added(
                &note,
                &Fixed(dan_account).to_hex(),
                &dan_code,
                1,
                1,
                "falso",
                "editor",
                &sig,
            )
        })
        .unwrap();
        let decided = |w: &Workspace| -> Vec<[u8; 16]> {
            let mut v: Vec<[u8; 16]> = w
                .decided_members()
                .into_iter()
                .filter(|((n, _), d)| *n == note && d.active())
                .map(|((_, a), _)| a)
                .collect();
            v.sort();
            v
        };
        assert_eq!(decided(&ana), vec![carla_account]);
        let old_ana = ana.identity.public();
        let (old_doc, _) = carla.note_doc(&note).unwrap();

        let phrase = ana.begin_master_rotation(PASSWORD).unwrap();
        ana.confirm_master_rotation(phrase.expose()).unwrap();
        let new_ana = ana.identity.public();
        assert_ne!(new_ana, old_ana);

        // Ana's list still counts Carla, signed again by the new identity,
        // and still not Dan.
        assert_eq!(decided(&ana), vec![carla_account]);
        let h = ana.own_handover().unwrap().expect("a handover is kept");
        h.verify(None, None).unwrap();
        assert_eq!((h.old, h.new), (old_ana, new_ana));

        // The new account invites Carla again, at the note's new place,
        // under the key made for it.
        let pending = ana.pending_shares().unwrap();
        assert_eq!(pending.len(), 1);
        let p = &pending[0];
        let (new_doc, ours) = ana.note_doc(&note).unwrap();
        assert!(ours);
        assert_ne!(new_doc, old_doc);
        assert_eq!(p.doc, new_doc.0);
        assert_eq!(p.member, carla_account);
        assert_eq!(p.role, Role::Editor);
        assert!(p.was_member && !p.granted);
        let newest = ana.newest_key_version(&note).unwrap();
        assert_eq!(p.key_version, newest);
        assert_eq!(newest, 2, "one version up for the new account");
        // Running the move's last step again adds nothing twice.
        ana.reshare_after_account_move().unwrap();
        assert_eq!(ana.pending_shares().unwrap().len(), 1);

        carla
            .store
            .put_incoming_share(2, &ana.account().0, &p.payload, now_ms())
            .unwrap();
        let inbox = carla.incoming_shares().unwrap();
        assert_eq!(inbox.len(), 1);
        assert_eq!(inbox[0].moved_from_code, Some(share_code(&old_ana)));
        assert_eq!(inbox[0].moved_from_name, "Ana");
        assert_eq!(inbox[0].from_fingerprint, new_ana.fingerprint());
        assert!(!inbox[0].move_disputed);
        assert!(!inbox[0].known_sender, "the new identity is new to Carla");

        assert_eq!(carla.accept_share(2).unwrap(), note);
        assert_eq!(
            carla.store.note_owner(&note).unwrap(),
            Some(ana.account().0)
        );
        let (doc_now, ours) = carla.note_doc(&note).unwrap();
        assert!(!ours);
        assert_eq!(doc_now, new_doc, "Carla follows the note at its new place");
        assert!(carla.reread_wanted.contains(&new_doc));
        assert_eq!(carla.newest_key_version(&note).unwrap(), newest);
        assert_eq!(
            carla.store.shared_access(&note).unwrap(),
            Some(("editor".into(), false))
        );
        let contact = carla.store.contact(&ana.account().0).unwrap().unwrap();
        assert_eq!(contact.name, "Ana", "the name she gave Ana carries over");
        assert!(!contact.verified, "the new fingerprint is still to compare");
        // The text itself comes from the sync server, under the keys she
        // keeps; the note stays hers to open.
        carla.read_note(&note).unwrap();
        // Her other devices learn the new owner from the manifest.
        let listed = carla
            .manifest
            .notes()
            .into_iter()
            .find(|n| n.id == note)
            .unwrap();
        assert_eq!(listed.owner, Some(Fixed(ana.account().0).to_hex()));
        assert!(carla.incoming_shares().unwrap().is_empty());
    }

    /// Someone holding Ana's stolen old key can sign a handover to
    /// themselves. While two invites move Ana to different identities,
    /// neither is taken; once the user turned the wrong one down and
    /// followed the other, that choice settles every later invite.
    #[test]
    fn a_rival_move_of_the_same_identity_waits_for_the_user() {
        let dirs: Vec<_> = (0..4).map(|_| tempfile::tempdir().unwrap()).collect();
        let mut ana = workspace(&dirs[0]);
        let mut carla = workspace(&dirs[1]);
        let ana2 = workspace(&dirs[2]);
        let mallory = workspace(&dirs[3]);
        let note = carla_with_anas_note(&mut ana, &mut carla, 100);
        let other = carla_with_anas_note(&mut ana, &mut carla, 101);
        let to = carla.identity.public();
        let key = ana.note_key(&note).unwrap().rotate().unwrap();
        let honest = IdentityHandover::create(&ana.identity, &ana2.identity).unwrap();
        let stolen = IdentityHandover::create(&ana.identity, &mallory.identity).unwrap();
        let put = |c: &mut Workspace, id: u64, from: &Workspace, n: &str, h: &IdentityHandover| {
            let bytes = invite(from, &to, n, &key, Some(h.clone()));
            c.store
                .put_incoming_share(id, &from.account().0, &bytes, now_ms())
                .unwrap();
        };
        put(&mut carla, 2, &ana2, &note, &honest);
        put(&mut carla, 3, &mallory, &note, &stolen);
        let inbox = carla.incoming_shares().unwrap();
        assert_eq!(inbox.len(), 2);
        assert!(inbox.iter().all(|s| s.move_disputed));
        for id in [2, 3] {
            let e = carla.accept_share(id).unwrap_err().to_string();
            assert!(e.contains("decline the wrong invite"), "{e}");
        }
        assert_eq!(carla.incoming_shares().unwrap().len(), 2, "both stay open");
        assert_eq!(
            carla.store.note_owner(&note).unwrap(),
            Some(ana.account().0)
        );

        carla.decline_share(3).unwrap();
        assert!(!carla.incoming_shares().unwrap()[0].move_disputed);
        carla.accept_share(2).unwrap();
        assert_eq!(
            carla.store.note_owner(&note).unwrap(),
            Some(ana2.account().0)
        );

        // Mallory again, for the other note: held, since Carla followed Ana
        // elsewhere. Ana's real invite for it goes through even while
        // Mallory's waits.
        put(&mut carla, 4, &mallory, &other, &stolen);
        put(&mut carla, 5, &ana2, &other, &honest);
        let inbox = carla.incoming_shares().unwrap();
        let disputed = |id| inbox.iter().find(|s| s.id == id).unwrap().move_disputed;
        assert!(disputed(4));
        assert!(!disputed(5));
        assert!(carla.accept_share(4).is_err());
        assert_eq!(
            carla.store.note_owner(&other).unwrap(),
            Some(ana.account().0)
        );
        carla.accept_share(5).unwrap();
        assert_eq!(
            carla.store.note_owner(&other).unwrap(),
            Some(ana2.account().0)
        );
        // Mallory's for the first note, now Ana's new one's: an invite to a
        // note here from someone other than its owner, turned down.
        put(&mut carla, 6, &mallory, &note, &stolen);
        let e = carla.accept_share(6).unwrap_err().to_string();
        assert!(e.contains("belongs to someone else"), "{e}");
        assert_eq!(
            carla.store.note_owner(&note).unwrap(),
            Some(ana2.account().0)
        );
    }

    /// A handover that does not hold moves nothing, and the invite is
    /// what it would be without one.
    #[test]
    fn a_handover_that_does_not_hold_moves_nothing() {
        let dirs: Vec<_> = (0..5).map(|_| tempfile::tempdir().unwrap()).collect();
        let mut ana = workspace(&dirs[0]);
        let mut carla = workspace(&dirs[1]);
        let ana2 = workspace(&dirs[2]);
        let mallory = workspace(&dirs[3]);
        let bob = workspace(&dirs[4]);
        let note = carla_with_anas_note(&mut ana, &mut carla, 1);
        let to = carla.identity.public();
        let key = ana.note_key(&note).unwrap().rotate().unwrap();
        let honest = IdentityHandover::create(&ana.identity, &ana2.identity).unwrap();
        let mut broken = honest.clone();
        broken.new_sig = broken.old_sig.clone();
        let cases = [
            // A signature that does not hold.
            (2, &ana2, broken),
            // From someone who is not the note's owner.
            (
                3,
                &ana2,
                IdentityHandover::create(&bob.identity, &ana2.identity).unwrap(),
            ),
            // Sealed by someone other than the handover's new identity.
            (4, &mallory, honest.clone()),
        ];
        for (id, from, h) in cases {
            let bytes = invite(from, &to, &note, &key, Some(h));
            carla
                .store
                .put_incoming_share(id, &from.account().0, &bytes, now_ms())
                .unwrap();
            let shown = carla
                .incoming_shares()
                .unwrap()
                .into_iter()
                .find(|s| s.id == id)
                .unwrap();
            assert_eq!(shown.moved_from_code, None, "case {id}");
            let e = carla.accept_share(id).unwrap_err().to_string();
            assert!(e.contains("belongs to someone else"), "case {id}: {e}");
            assert_eq!(
                carla.store.note_owner(&note).unwrap(),
                Some(ana.account().0)
            );
            assert_eq!(carla.newest_key_version(&note).unwrap(), 1);
        }
        // A note not here: an ordinary invite, the handover aside.
        let fresh = "nota-nova";
        let new_key = NoteKey::generate().unwrap();
        let bytes = invite(&ana2, &to, fresh, &new_key, Some(honest));
        carla
            .store
            .put_incoming_share(5, &ana2.account().0, &bytes, now_ms())
            .unwrap();
        let shown = carla.incoming_shares().unwrap();
        assert_eq!(shown[0].moved_from_code, None);
        assert_eq!(carla.accept_share(5).unwrap(), fresh);
        assert_eq!(
            carla.store.note_owner(fresh).unwrap(),
            Some(ana2.account().0)
        );
        assert_eq!(
            carla.store.note_owner(&note).unwrap(),
            Some(ana.account().0)
        );
    }

    /// ML-DSA part c: once the old identity's card is pinned here, a
    /// handover with that identity's ML-DSA signature torn off moves
    /// nothing, whether it comes in an invite (to a member) or in a notice
    /// (to an owner); the whole handover still does.
    #[test]
    fn a_handover_without_the_known_ml_dsa_signature_moves_nothing() {
        let dirs: Vec<_> = (0..4).map(|_| tempfile::tempdir().unwrap()).collect();
        let mut ana = workspace(&dirs[0]);
        let mut carla = workspace(&dirs[1]);
        let (ana2, carla2) = (workspace(&dirs[2]), workspace(&dirs[3]));
        let note = anas_note_with_carla(&mut ana, &mut carla, 1);
        pin_card_of(&carla, &ana);
        pin_card_of(&ana, &carla);
        let torn = |old: &Workspace, new: &Workspace| {
            let whole = IdentityHandover::create(&old.identity, &new.identity).unwrap();
            let mut torn = whole.clone();
            torn.old_pq_sig.clear();
            (whole, torn)
        };

        // To Carla, a member: the owner's move in an invite.
        let (whole, stripped) = torn(&ana, &ana2);
        let to = carla.identity.public();
        let key = ana.note_key(&note).unwrap().rotate().unwrap();
        for (id, h) in [(2, stripped), (3, whole)] {
            let bytes = invite(&ana2, &to, &note, &key, Some(h));
            carla
                .store
                .put_incoming_share(id, &ana2.account().0, &bytes, now_ms())
                .unwrap();
        }
        let moved = |id| {
            carla
                .incoming_shares()
                .unwrap()
                .into_iter()
                .find(|s| s.id == id)
                .and_then(|s| s.moved_from_code)
        };
        assert_eq!(moved(2), None, "torn: an invite to a note here");
        assert_eq!(moved(3), Some(share_code(&ana.identity.public())));
        // A torn move turned down (a card made on v0.9.51 or v0.9.52 has
        // no second signature at all): once Carla deletes her copy for
        // good, Ana's new identity shares the note again as a new one.
        assert!(carla.accept_share(2).is_err());
        carla.trash_note(&note).unwrap();
        carla.purge_note(&note).unwrap();
        let again = invite(&ana2, &to, &note, &key, None);
        carla
            .store
            .put_incoming_share(6, &ana2.account().0, &again, now_ms())
            .unwrap();
        assert_eq!(carla.accept_share(6).unwrap(), note);
        assert_eq!(
            carla.store.note_owner(&note).unwrap(),
            Some(ana2.account().0)
        );

        // To Ana, the owner: a member's move in a notice.
        let (whole, stripped) = torn(&carla, &carla2);
        let from = carla2.account().0;
        put_notice(&mut ana, 4, &from, &stripped);
        assert!(ana.incoming_handovers().unwrap().is_empty());
        assert_eq!(answer(&ana, 4).as_deref(), Some("decline"));
        put_notice(&mut ana, 5, &from, &whole);
        let shown = ana.incoming_handovers().unwrap();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].id, 5);
    }

    /// An answer cut halfway, then a notice that no longer holds: Ana
    /// accepted Carla's move while Carla's ML-DSA key was unknown, the
    /// first note's removal went through and the second's did not. Once
    /// Carla's old card reaches Ana, the card (made before v0.9.53, with no
    /// second signature) is turned down: the second note stays as it was,
    /// with the old Carla on it and nothing owed, and the move begun on
    /// the first one finishes. Declining a notice by hand does the same.
    #[test]
    fn a_move_cut_halfway_stops_cleanly_when_its_notice_no_longer_holds() {
        let dirs: Vec<_> = (0..3).map(|_| tempfile::tempdir().unwrap()).collect();
        let mut ana = workspace(&dirs[0]);
        let mut carla = workspace(&dirs[1]);
        let carla2 = workspace(&dirs[2]);
        ana.enable_sync(SERVER).unwrap();
        let first = anas_note_with_carla(&mut ana, &mut carla, 1);
        let second = anas_note_with_carla(&mut ana, &mut carla, 2);
        let old = carla.account().0;
        let mut legacy = IdentityHandover::create(&carla.identity, &carla2.identity).unwrap();
        legacy.old_pq_sig.clear();
        legacy.new_pq_sig.clear();
        put_notice(&mut ana, 9, &carla2.account().0, &legacy);
        assert_eq!(
            ana.incoming_handovers().unwrap().len(),
            1,
            "no key known yet"
        );

        let owed_for = |note: &str| HandoverOwed {
            note_id: note.to_owned(),
            code: share_code(&carla2.identity.public()),
            role: "editor".into(),
            old: Fixed(old).to_hex(),
        };
        ana.put_handovers_owed(&[owed_for(&first), owed_for(&second)])
            .unwrap();
        ana.store.remove_member(&first, &old).unwrap();

        pin_card_of(&ana, &carla);
        assert!(ana.incoming_handovers().unwrap().is_empty());
        assert_eq!(answer(&ana, 9).as_deref(), Some("decline"));
        let left = ana.handovers_owed_list().unwrap();
        assert!(
            left == vec![owed_for(&first)],
            "only the move begun is owed"
        );
        assert!(
            ana.store
                .members(&second)
                .unwrap()
                .iter()
                .any(|(a, _)| *a == old),
            "the second note keeps the old Carla"
        );
        pin_card_of(&ana, &carla2);
        let mut sa = session_with_list_read(&ana);
        shares_owed_go_to(&mut ana, &mut sa, &carla2);
        assert!(!ana.identity_changes_owed().unwrap());

        // Declined by hand, a whole notice takes back what was not begun.
        ana.put_handovers_owed(&[owed_for(&second)]).unwrap();
        let whole = IdentityHandover::create(&carla.identity, &carla2.identity).unwrap();
        put_notice(&mut ana, 10, &carla2.account().0, &whole);
        assert_eq!(ana.incoming_handovers().unwrap().len(), 1);
        ana.decline_handover(10).unwrap();
        assert!(ana.handovers_owed_list().unwrap().is_empty());
        assert!(!ana.identity_changes_owed().unwrap());
    }

    /// The shares owed built, then their queue not saved: what was built
    /// goes back to the session (the share's grant held for a later poll
    /// of the same connection, as a note's fold would be), and the share
    /// stays owed until a save goes through.
    #[test]
    fn shares_owed_whose_queue_is_not_saved_are_given_back() {
        let dirs: Vec<_> = (0..3).map(|_| tempfile::tempdir().unwrap()).collect();
        let (mut ana, mut carla) = (workspace(&dirs[0]), workspace(&dirs[1]));
        let carla2 = workspace(&dirs[2]);
        ana.enable_sync(SERVER).unwrap();
        let note = anas_note_with_carla(&mut ana, &mut carla, 1);
        let owed = HandoverOwed {
            note_id: note.clone(),
            code: share_code(&carla2.identity.public()),
            role: "editor".into(),
            old: Fixed(carla.account().0).to_hex(),
        };
        ana.put_handovers_owed(std::slice::from_ref(&owed)).unwrap();
        ana.store.remove_member(&note, &carla.account().0).unwrap();
        pin_card_of(&ana, &carla2);
        let mut sa = session_with_list_read(&ana);

        ana.fail_handovers_store = true;
        assert!(ana.handovers_owed(&mut sa).is_err());
        assert!(ana.handovers_owed_list().unwrap() == vec![owed]);
        assert!(
            !sa.grants_held.is_empty(),
            "the share's grant was given back"
        );

        shares_owed_go_to(&mut ana, &mut sa, &carla2);
        assert!(ana.handovers_owed_list().unwrap().is_empty());
    }

    /// Ana's poll of the shares owed, which shares a note with `to`.
    fn shares_owed_go_to(ana: &mut Workspace, sa: &mut SyncSession, to: &Workspace) {
        let out = ana.handovers_owed(sa).unwrap();
        assert!(
            out.iter().any(|m| matches!(
                m,
                ClientMsg::Grant { member, .. } if *member == to.account()
            )),
            "{out:?}"
        );
    }

    /// Ana's note shared with Carla as an editor, on both sides: Carla
    /// holds it, Ana lists her (recorded like any delivered share) under
    /// the name "Carla".
    fn anas_note_with_carla(ana: &mut Workspace, carla: &mut Workspace, id: u64) -> String {
        let note = carla_with_anas_note(ana, carla, id);
        let code = share_code(&carla.identity.public());
        let account = account_of(&carla.identity.public()).0;
        ana.store
            .add_member_since(&note, &account, &code, "editor", 1)
            .unwrap();
        ana.record_member_added(&note, &code, 1, Role::Editor)
            .unwrap();
        ana.name_contact(&code, "Carla").unwrap();
        note
    }

    /// A session ready to change who is on our notes: logged in, the
    /// manifest read.
    fn session_with_list_read(w: &Workspace) -> SyncSession {
        let mut s = SyncSession::ready_for_tests();
        s.caught_up.insert(w.manifest_doc());
        s
    }

    /// A notice of `h`, as the new identity's account drops it in `to`'s
    /// inbox.
    fn put_notice(to: &mut Workspace, id: u64, from: &[u8; 16], h: &IdentityHandover) {
        let payload = serde_json::to_vec(&HandoverNotice {
            identity_handover: h.clone(),
        })
        .unwrap();
        to.store
            .put_incoming_share(id, from, &payload, now_ms())
            .unwrap();
    }

    fn answer(w: &Workspace, id: u64) -> Option<String> {
        w.store
            .incoming_shares()
            .unwrap()
            .into_iter()
            .find(|r| r.id == id)
            .and_then(|r| r.answer)
    }

    /// The whole path with no server between, the other way round: Carla,
    /// on Ana's note, changes her keys. Her app tells Ana once, and Ana's
    /// app, when Ana accepts, takes Carla's old identity off the note and
    /// shares it again with the new one, with the same role, once the
    /// removal is through. Carla keeps her copy to read meanwhile.
    #[test]
    fn a_member_who_changed_keys_tells_the_owner_who_shares_again() {
        let (ad, cd) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut ana, mut carla) = (workspace(&ad), workspace(&cd));
        ana.enable_sync(SERVER).unwrap();
        carla.enable_sync(SERVER).unwrap();
        let note = anas_note_with_carla(&mut ana, &mut carla, 1);
        let old_carla = carla.identity.public();
        let old_account = account_of(&old_carla).0;
        // Carla's pass to edit under key 1 names her old identity.
        let pass = qn_crypto::EditorPass::issue(&ana.identity, &note, 1, &old_carla);
        carla.keep_editor_pass(&note, 1, &pass).unwrap();
        assert!(carla.editor_pass(&note).unwrap().is_some());

        let phrase = carla.begin_master_rotation(PASSWORD).unwrap();
        carla.confirm_master_rotation(phrase.expose()).unwrap();
        let new_carla = carla.identity.public();
        assert_ne!(new_carla, old_carla);
        assert!(
            carla.editor_pass(&note).unwrap().is_none(),
            "a pass for the old identity is of no use to the new one"
        );
        carla.finish_account_move().unwrap();
        carla.read_note(&note).unwrap();

        // One notice to Ana's account, once per session.
        let mut s = SyncSession::ready_for_tests();
        let out = carla.notices_owed(&mut s).unwrap();
        assert_eq!(out.len(), 1);
        let (payload, nonce) = match &out[0] {
            ClientMsg::SendEnvelope {
                to,
                payload,
                nonce,
                doc: None,
                key_version: None,
            } => {
                assert_eq!(*to, ana.account());
                (payload.to_vec(), *nonce)
            }
            other => panic!("{other:?}"),
        };
        assert!(carla.notices_owed(&mut s).unwrap().is_empty());
        // Running the move's last step again adds no owner twice.
        carla.notify_owners_after_account_move().unwrap();
        assert_eq!(carla.notices_owed_list().unwrap().len(), 1);
        // A second change of keys waits until the notice is through.
        let held = carla.sharing_holds_rotation().unwrap().unwrap();
        assert!(held.contains("still on their way"), "{held}");

        ana.store
            .put_incoming_share(7, &carla.account().0, &payload, now_ms())
            .unwrap();
        assert!(
            ana.incoming_shares().unwrap().is_empty(),
            "a notice is not an invite"
        );
        assert_eq!(answer(&ana, 7), None, "and is not turned down as one");
        let shown = ana.incoming_handovers().unwrap();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].moved_from_code, share_code(&old_carla));
        assert_eq!(shown[0].moved_from_name, "Carla");
        assert_eq!(shown[0].from_code, share_code(&new_carla));
        assert_eq!(shown[0].from_fingerprint, new_carla.fingerprint());
        assert_eq!(shown[0].notes, vec!["Projeto".to_string()]);
        assert!(!shown[0].disputed);

        // Answering needs the server, with the list of people read.
        assert!(ana.accept_handover(&SyncSession::new(), 7).is_err());
        let e = ana
            .accept_handover(&SyncSession::ready_for_tests(), 7)
            .unwrap_err();
        assert!(e.to_string().contains("still syncing"), "{e}");
        let mut sa = session_with_list_read(&ana);
        assert_eq!(ana.accept_handover(&sa, 7).unwrap(), vec![note.clone()]);
        assert_eq!(answer(&ana, 7).as_deref(), Some("accept"));
        assert!(ana.incoming_handovers().unwrap().is_empty());
        assert!(
            ana.pending_revokes()
                .unwrap()
                .iter()
                .any(|p| p.member == old_account),
            "the old identity comes off the note, under a new key"
        );
        // The share again waits for that removal.
        assert!(ana.handovers_owed(&mut sa).unwrap().is_empty());
        assert_eq!(ana.handovers_owed_list().unwrap().len(), 1);
        assert!(ana.identity_changes_owed().unwrap());
        assert!(ana.sharing_holds_rotation().unwrap().is_some());
        // The server confirmed the removal.
        ana.put_pending_revokes(&[]).unwrap();
        // While the old identity is still listed (a removal that failed
        // halfway), the share again waits.
        let old_code = share_code(&old_carla);
        ana.store
            .add_member_since(&note, &old_account, &old_code, "editor", 1)
            .unwrap();
        assert!(ana.handovers_owed(&mut sa).unwrap().is_empty());
        ana.store.remove_member(&note, &old_account).unwrap();
        let out = ana.handovers_owed(&mut sa).unwrap();
        assert!(
            out.iter().any(|m| matches!(
                m,
                ClientMsg::Grant { member, role: Role::Editor, .. } if *member == carla.account()
            )),
            "{out:?}"
        );
        assert!(ana.handovers_owed_list().unwrap().is_empty());
        assert!(!ana.identity_changes_owed().unwrap());
        let pending = ana.pending_shares().unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].member, carla.account().0);
        assert_eq!(pending[0].role, Role::Editor);
        let contact = ana.store.contact(&carla.account().0).unwrap().unwrap();
        assert_eq!(
            contact.name, "Carla",
            "the name she gave Carla carries over"
        );
        assert!(!contact.verified, "the new fingerprint is still to compare");

        // The server took Carla's notice: it is no longer owed.
        assert!(carla.notice_sent(nonce).unwrap());
        assert!(carla.notices_owed_list().unwrap().is_empty());
        assert!(!carla.notice_sent(nonce).unwrap());
        assert_eq!(carla.sharing_holds_rotation().unwrap(), None);
    }

    /// A notice is given up after a few sessions without the server's
    /// word that it was delivered: the owner's account may be gone.
    #[test]
    fn a_notice_the_server_never_takes_is_given_up() {
        let (ad, cd) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut ana, mut carla) = (workspace(&ad), workspace(&cd));
        carla.enable_sync(SERVER).unwrap();
        anas_note_with_carla(&mut ana, &mut carla, 1);
        let phrase = carla.begin_master_rotation(PASSWORD).unwrap();
        carla.confirm_master_rotation(phrase.expose()).unwrap();
        carla.finish_account_move().unwrap();
        for _ in 0..NOTICE_TRIES {
            let mut s = SyncSession::ready_for_tests();
            assert_eq!(carla.notices_owed(&mut s).unwrap().len(), 1);
        }
        let mut s = SyncSession::ready_for_tests();
        assert!(carla.notices_owed(&mut s).unwrap().is_empty());
        assert!(carla.notices_owed_list().unwrap().is_empty());
    }

    /// A notice that does not hold, or asks nothing of this vault, is
    /// dropped without a word, and cannot be accepted.
    #[test]
    fn a_notice_that_asks_nothing_is_dropped() {
        let dirs: Vec<_> = (0..5).map(|_| tempfile::tempdir().unwrap()).collect();
        let mut ana = workspace(&dirs[0]);
        let mut carla = workspace(&dirs[1]);
        let carla2 = workspace(&dirs[2]);
        let mallory = workspace(&dirs[3]);
        let bob = workspace(&dirs[4]);
        anas_note_with_carla(&mut ana, &mut carla, 1);
        let honest = IdentityHandover::create(&carla.identity, &carla2.identity).unwrap();
        let mut broken = honest.clone();
        broken.new_sig = broken.old_sig.clone();
        let cases = [
            // A signature that does not hold.
            (2, carla2.account().0, broken),
            // From an account other than the new identity's.
            (3, mallory.account().0, honest.clone()),
            // Someone on none of Ana's notes.
            (
                4,
                carla2.account().0,
                IdentityHandover::create(&bob.identity, &carla2.identity).unwrap(),
            ),
            // Moving someone to Ana herself.
            (
                5,
                ana.account().0,
                IdentityHandover::create(&carla.identity, &ana.identity).unwrap(),
            ),
        ];
        let sa = session_with_list_read(&ana);
        for (id, from, h) in cases {
            put_notice(&mut ana, id, &from, &h);
            assert!(ana.accept_handover(&sa, id).is_err(), "case {id}");
            assert_eq!(answer(&ana, id).as_deref(), Some("decline"), "case {id}");
        }
        put_notice(&mut ana, 6, &mallory.account().0, &honest);
        assert!(ana.incoming_handovers().unwrap().is_empty());
        assert_eq!(answer(&ana, 6).as_deref(), Some("decline"));
        assert!(ana.pending_revokes().unwrap().is_empty());
        assert!(ana.handovers_owed_list().unwrap().is_empty());
    }

    /// Someone holding Carla's stolen old key can sign a handover to
    /// themselves. While two notices move Carla to different identities,
    /// neither is accepted; the user turns the wrong one down, and once
    /// one is followed, any later move of the same old identity elsewhere
    /// is held.
    #[test]
    fn a_rival_notice_waits_for_the_user() {
        let dirs: Vec<_> = (0..5).map(|_| tempfile::tempdir().unwrap()).collect();
        let mut ana = workspace(&dirs[0]);
        let mut carla = workspace(&dirs[1]);
        let carla2 = workspace(&dirs[2]);
        let mallory = workspace(&dirs[3]);
        let eve = workspace(&dirs[4]);
        anas_note_with_carla(&mut ana, &mut carla, 1);
        let honest = IdentityHandover::create(&carla.identity, &carla2.identity).unwrap();
        let stolen = IdentityHandover::create(&carla.identity, &mallory.identity).unwrap();
        put_notice(&mut ana, 2, &carla2.account().0, &honest);
        put_notice(&mut ana, 3, &mallory.account().0, &stolen);
        let shown = ana.incoming_handovers().unwrap();
        assert_eq!(shown.len(), 2);
        assert!(shown.iter().all(|h| h.disputed));
        let sa = session_with_list_read(&ana);
        for id in [2, 3] {
            let e = ana.accept_handover(&sa, id).unwrap_err().to_string();
            assert!(e.contains("different identity"), "{e}");
        }
        assert!(ana.pending_revokes().unwrap().is_empty());
        ana.decline_handover(3).unwrap();
        assert!(!ana.incoming_handovers().unwrap()[0].disputed);
        ana.accept_handover(&sa, 2).unwrap();
        // A later move of the same old identity elsewhere is held.
        let later = IdentityHandover::create(&carla.identity, &eve.identity).unwrap();
        ana.put_pending_revokes(&[]).unwrap();
        // Carla's old identity is off the note now; a second note keeps
        // her on, so the later notice still names someone listed.
        let other = ana.create_note(None, NoteKind::Doc).unwrap().id;
        let old_code = share_code(&carla.identity.public());
        ana.store
            .add_member_since(&other, &carla.account().0, &old_code, "reader", 1)
            .unwrap();
        put_notice(&mut ana, 4, &eve.account().0, &later);
        let shown = ana.incoming_handovers().unwrap();
        assert_eq!(shown.len(), 1);
        assert!(shown[0].disputed);
        assert!(ana.accept_handover(&sa, 4).is_err());
    }

    /// A share owed for a note deleted meanwhile is dropped, not kept for
    /// ever (it would hold every later change of keys).
    #[test]
    fn a_share_owed_for_a_deleted_note_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let mut ana = workspace(&dir);
        let note = ana.create_note(None, NoteKind::Doc).unwrap().id;
        let item = |id: &str| HandoverOwed {
            note_id: id.to_owned(),
            code: "c".into(),
            role: "editor".into(),
            old: "00".into(),
        };
        ana.put_handovers_owed(&[item("gone"), item(&note)])
            .unwrap();
        ana.trash_note(&note).unwrap();
        ana.purge_note(&note).unwrap();
        let mut sa = session_with_list_read(&ana);
        assert!(ana.handovers_owed(&mut sa).unwrap().is_empty());
        assert!(ana.handovers_owed_list().unwrap().is_empty());
        assert!(!ana.identity_changes_owed().unwrap());
    }
}
