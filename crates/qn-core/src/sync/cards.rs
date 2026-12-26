//! ML-KEM cards (entrega 8b, sync protocol 7): sealing invites and key
//! epochs with the hybrid suite (X25519 + ML-KEM-1024).
//!
//! Analogy: each person hangs a second padlock next to their door, a
//! model no future lock-picking machine opens, with a tag they signed
//! saying it is theirs. Before handing someone a key, the app takes their
//! padlock from the noticeboard (the sync server), checks the tag against
//! the signature it already knows from them (their share code) and, the
//! first time it checks, keeps that padlock (it pins it). From then on a
//! key goes to them inside both padlocks, the old one and the new; a
//! noticeboard that later swaps the padlock is never believed.
//!
//! In the code:
//! - each connection publishes this account's own card
//!   ([`ClientMsg::PutKemCard`]) and asks for the card of every known
//!   person that has none pinned yet ([`ClientMsg::FetchKemCard`]);
//! - a card that comes back is checked against the identity of their share
//!   code ([`KemCard::verify`]) and pinned in the contact's row;
//! - a new invite to someone without a pinned card waits for it (they
//!   publish it the first time they open the updated app), listed with the
//!   note's people as waiting, and goes out when the card comes;
//! - key epochs seal to each member with their pinned card, and in the
//!   classic suite for a member with none yet: a removal changes the key
//!   at once rather than waiting for everyone to update.

use qn_crypto::{DsaKey, KemCard, PublicIdentity, Recipient};
use qn_sync_proto::{AccountId, ClientMsg, MAX_KEM_CARD, Role};
use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;

use super::{
    Member, SyncSession, account_of, owe_rekeys_for_member, parse_share_code, role_name, role_of,
    share_code,
};
use crate::{Result, Workspace, now_ms};

/// The invites waiting for their person's ML-KEM card, as JSON
/// (`Vec<AwaitingShare>`). Kept in the encrypted vault until the card
/// comes, the person is taken off the note or the note is no longer ours.
pub(super) const SHARES_AWAITING_CARD: &str = "shares_awaiting_card";

/// How many cards one connection asks for at most, so a vault with a long
/// list of people who never updated does not flood the server each time.
const MAX_CARD_FETCHES: usize = 64;

/// How long an invite waiting for a card waits before its connection asks
/// for the card again (ms): the person may open the updated app at any
/// time, and the invite should not wait for the next login.
const CARD_ASK_AGAIN_MS: i64 = 60_000;

#[cfg(test)]
thread_local! {
    /// Whether invites wait for a pinned card in this test thread. The sharing
    /// tests written before entrega 8b exercise the share machinery itself, in
    /// the classic suite, with people whose private keys they do not keep (so
    /// no card can be signed for them); only the card tests turn the wait on.
    pub(crate) static CARD_GATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Where [`Workspace::cards_owed`] keeps how many logins have asked for
/// cards, to rotate through a list longer than [`MAX_CARD_FETCHES`].
const CARD_FETCH_TURN: &str = "card_fetch_turn";

/// Why a person's card is asked for (see [`Workspace::card_need`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CardNeed {
    /// No card pinned: invites to them wait, and keys go to them in the
    /// classic suite.
    Missing,
    /// A card from before ML-DSA: keys already go to them hybrid; only the
    /// check of their second signature waits for the upgrade.
    Legacy,
}

/// Which cards one login asks for, at most `budget`. Analogy: a clerk with
/// a fixed number of calls a day rings first the people a letter is waiting
/// on, then those with no number on file, and keeps a few calls for those
/// whose number is merely old; each day starts where the last one stopped,
/// so nobody at the bottom of a long list is never rung.
///
/// In the code: `waiting` (people an invite waits on) go first, in order
/// (they are also asked again on a timer); then `missing` (no card) and
/// `legacy` (a card without ML-DSA) share what is left, with about a
/// quarter kept for `legacy` while there are any, and either tier taking
/// what the other leaves unused. Each tier is read as a ring, starting
/// `turn` windows further on each login.
fn pick_card_fetches<T: Copy>(
    waiting: &[T],
    missing: &[T],
    legacy: &[T],
    turn: usize,
    budget: usize,
) -> Vec<T> {
    // The window of `n` items of a ring, `turn` windows on.
    fn window<T: Copy>(ring: &[T], turn: usize, n: usize) -> impl Iterator<Item = T> + '_ {
        let start = if ring.is_empty() {
            0
        } else {
            turn.wrapping_mul(n) % ring.len()
        };
        ring.iter().copied().cycle().skip(start).take(n)
    }
    let mut out: Vec<T> = waiting.iter().copied().take(budget).collect();
    let left = budget - out.len();
    let kept = legacy.len().min(left.div_ceil(4));
    let n_missing = missing.len().min(left - kept);
    let n_legacy = legacy.len().min(left - n_missing);
    out.extend(window(missing, turn, n_missing));
    out.extend(window(legacy, turn, n_legacy));
    out
}

/// An invite asked for while its person had no pinned card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct AwaitingShare {
    note_id: String,
    /// The person's share code, as [`share_code`] writes it.
    code: String,
    /// `"editor"` or `"reader"`.
    role: String,
}

impl Workspace {
    /// Who to seal a key to for `identity`: with their pinned ML-KEM card
    /// (hybrid) when there is one, in the classic suite otherwise. Our own
    /// identity always has its card.
    pub(super) fn recipient_for(&self, identity: &PublicIdentity) -> Result<Recipient> {
        if *identity == self.identity.public() {
            return Ok(self.identity.recipient());
        }
        Ok(self
            .pinned_card(identity)?
            .map(|(_, r)| r)
            .unwrap_or_else(|| Recipient::classic(*identity)))
    }

    /// The card pinned for `identity`, checked again, with who it seals to.
    /// Pinned only after it checked, inside the encrypted vault: a card that
    /// no longer reads is a damaged vault, taken as no card (the classic
    /// suite still keeps keys from the server, and Ed25519 still checks
    /// signatures).
    fn pinned_card(&self, identity: &PublicIdentity) -> Result<Option<(KemCard, Recipient)>> {
        let Some(bytes) = self.store.contact_card(&account_of(identity).0)? else {
            return Ok(None);
        };
        let pinned = serde_json::from_slice::<KemCard>(&bytes)
            .ok()
            .and_then(|c| c.verify(identity).ok().map(|r| (c, r)));
        if pinned.is_none() {
            eprintln!("a pinned key card no longer checks; taking it as no card");
        }
        Ok(pinned)
    }

    /// The ML-DSA-87 key `identity` signs with, when we know it (ML-DSA part
    /// b): ours always, someone else's from their pinned card once it carries
    /// one. With it known, their epochs and invites must carry the ML-DSA
    /// signature too (see [`qn_crypto::Signatory`]); without it, Ed25519
    /// alone is checked, as before.
    pub(crate) fn signer_dsa(&self, identity: &PublicIdentity) -> Result<Option<DsaKey>> {
        if *identity == self.identity.public() {
            return Ok(Some(self.identity.dsa_key()));
        }
        Ok(self.pinned_card(identity)?.and_then(|(c, _)| c.dsa))
    }

    /// The ML-DSA-87 key of whoever holds `account`, when we know who that
    /// is and their pinned card carries one (see [`Workspace::signer_dsa`]).
    pub(crate) fn account_dsa(&self, account: &AccountId) -> Result<Option<DsaKey>> {
        if *account == self.account() {
            return Ok(Some(self.identity.dsa_key()));
        }
        match self.known_identity(account)? {
            Some(identity) => self.signer_dsa(&identity),
            None => Ok(None),
        }
    }

    /// Whether `identity` has a card pinned here (or is our own).
    pub(super) fn has_card(&self, identity: &PublicIdentity) -> Result<bool> {
        #[cfg(test)]
        if !CARD_GATE.get() {
            return Ok(true);
        }
        Ok(*identity == self.identity.public()
            || self.store.contact_card(&account_of(identity).0)?.is_some())
    }

    /// Why to ask the server for the card of `identity`, if at all: none
    /// pinned yet, or one from before ML-DSA, which the same card with their
    /// ML-DSA key may now replace (see [`Workspace::card_received`]).
    fn card_need(&self, identity: &PublicIdentity) -> Result<Option<CardNeed>> {
        if !self.has_card(identity)? {
            return Ok(Some(CardNeed::Missing));
        }
        #[cfg(test)]
        if !CARD_GATE.get() {
            return Ok(None);
        }
        let legacy = *identity != self.identity.public()
            && self
                .pinned_card(identity)?
                .is_none_or(|(c, _)| c.dsa.is_none());
        Ok(legacy.then_some(CardNeed::Legacy))
    }

    /// What each connection sends once logged in: this account's own card,
    /// then a request for the card of each person on our notes, among the
    /// contacts or waiting for an invite, that has none pinned yet or one
    /// from before ML-DSA, at most [`MAX_CARD_FETCHES`] of them (see
    /// [`pick_card_fetches`] for which).
    pub(super) fn cards_owed(&self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        let own = serde_json::to_vec(&self.identity.kem_card()?)?;
        let mut out = vec![ClientMsg::PutKemCard {
            card: ByteBuf::from(own),
        }];
        let mut asked = std::collections::HashSet::new();
        let (mut waiting, mut missing, mut legacy) = (Vec::new(), Vec::new(), Vec::new());
        let awaited: Vec<String> = self
            .awaiting_shares()?
            .into_iter()
            .map(|a| a.code)
            .collect();
        let contacts = self.store.contacts()?.into_iter().map(|c| c.code);
        let mut members = Vec::new();
        for note_id in self.store.all_note_ids()? {
            if self.store.note_owner(&note_id)?.is_none() {
                members.extend(self.store.members(&note_id)?.into_iter().map(|(_, c)| c));
            }
        }
        let n_awaited = awaited.len();
        for (i, code) in awaited
            .into_iter()
            .chain(contacts)
            .chain(members)
            .enumerate()
        {
            let Ok(p) = parse_share_code(&code) else {
                continue;
            };
            let account = account_of(&p);
            if asked.contains(&account.0) {
                continue;
            }
            let Some(need) = self.card_need(&p)? else {
                continue;
            };
            asked.insert(account.0);
            match need {
                CardNeed::Missing if i < n_awaited => waiting.push(account),
                CardNeed::Missing => missing.push(account),
                CardNeed::Legacy => legacy.push(account),
            }
        }
        // Each login takes the next window of a long list, so no fixed
        // prefix of it keeps the budget (the turn is only a rotation, kept
        // as a plain counter).
        let turn = self.store.meta_u32(CARD_FETCH_TURN)?.unwrap_or(0);
        self.store
            .set_meta(CARD_FETCH_TURN, &turn.wrapping_add(1).to_be_bytes())?;
        let picked =
            pick_card_fetches(&waiting, &missing, &legacy, turn as usize, MAX_CARD_FETCHES);
        for account in picked {
            s.cards_asked.insert(account.0, now_ms());
            out.push(ClientMsg::FetchKemCard { account });
        }
        Ok(out)
    }

    /// The server's answer to [`ClientMsg::FetchKemCard`]. A card that
    /// checks against the identity we know for that account is pinned, and
    /// the invites waiting for it go out now, and our notes they are on
    /// owe a key change (see [`owe_rekeys_for_member`]). No card (they have
    /// not opened the updated app yet) leaves the invites waiting.
    pub(super) fn card_received(
        &mut self,
        s: &mut SyncSession,
        account: AccountId,
        card: Option<ByteBuf>,
    ) -> Result<Vec<ClientMsg>> {
        let Some(card) = card else {
            return Ok(vec![]);
        };
        // Whose card this is comes from what we know, never from the card:
        // a share code we saved, or one an invite waits on.
        let Some(identity) = self.known_identity(&account)? else {
            return Ok(vec![]);
        };
        let checked = (card.len() <= MAX_KEM_CARD)
            .then(|| serde_json::from_slice::<KemCard>(&card).ok())
            .flatten()
            .filter(|c| c.verify(&identity).is_ok());
        let Some(checked) = checked else {
            if self
                .awaiting_shares()?
                .iter()
                .any(|a| a.code == share_code(&identity))
            {
                s.changes.errors.push(
                    "the sync server gave a key card that does not belong to a person you are sharing with; the invite waits"
                        .into(),
                );
            }
            return Ok(vec![]);
        };
        let code = share_code(&identity);
        let bytes = serde_json::to_vec(&checked)?;
        self.store.transaction(|st| {
            st.remember_contact(&account.0, &code, now_ms())?;
            // A first card means every key of our notes they hold went to
            // them the classic way: those notes owe a key change, saved
            // with the card so neither is kept without the other.
            if st.pin_contact_card(&account.0, &bytes)? {
                return owe_rekeys_for_member(st, &account.0, false).map(drop);
            }
            // A card already pinned stays, with one exception: a card from
            // before ML-DSA gives way to the same card (same identity, same
            // ML-KEM key) now carrying the identity's ML-DSA key. Never the
            // other way: a server that strips the ML-DSA part later is not
            // believed. A card with another ML-KEM key (none is made that
            // way) is not taken either.
            if let Some(old) = st.contact_card(&account.0)?
                && let Ok(pinned) = serde_json::from_slice::<KemCard>(&old)
                && is_upgrade(&pinned, &checked)
                && st.upgrade_contact_card(&account.0, &old, &bytes)?
            {
                // Their ML-KEM key is the same, so the keys they hold stay
                // sealed as before; only a pass of theirs can be classic.
                owe_rekeys_for_member(st, &account.0, true)?;
            }
            Ok(())
        })?;
        self.awaiting_owed(s)
    }

    /// The invites whose person's card is pinned now, sent as shares. One
    /// that cannot go yet (a removal or key change of the note still on
    /// its way, the list of people not read yet) waits for a later poll;
    /// one whose note is gone is dropped. The same rule as for the shares
    /// a key change of ours owes (`reshares_owed`).
    pub(super) fn awaiting_owed(&mut self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        let waiting = self.awaiting_shares()?;
        if waiting.is_empty() {
            return Ok(vec![]);
        }
        let mut left = Vec::new();
        let mut out = Vec::new();
        let mut changed = false;
        for a in waiting {
            // A code that does not read, a note gone or no longer ours, or a
            // person already on it: the invite will never go out.
            let Some(p) = parse_share_code(&a.code).ok() else {
                changed = true;
                continue;
            };
            if !self.still_wanted(&a, &p)? {
                changed = true;
                continue;
            }
            if !self.has_card(&p)? {
                // Asked again now and then, once per person. One never asked
                // in this session was asked when it was made (`await_card`)
                // or when the session started (`cards_owed`).
                let account = account_of(&p);
                let now = now_ms();
                let due = match s.cards_asked.get(&account.0) {
                    Some(t) => now - t >= CARD_ASK_AGAIN_MS,
                    None => {
                        s.cards_asked.insert(account.0, now);
                        false
                    }
                };
                if due {
                    s.cards_asked.insert(account.0, now);
                    out.push(ClientMsg::FetchKemCard { account });
                }
                left.push(a);
                continue;
            }
            changed = true;
            match self.share_note(s, &a.note_id, &a.code, role_of(&a.role)) {
                Ok(msgs) => {
                    // The note's people list changed (no longer waiting):
                    // an open share window reads it again.
                    s.changes.tree = true;
                    out.extend(msgs);
                }
                // Not yet: a removal or key change of the note on its way
                // (what can never go out was dropped above).
                Err(crate::CoreError::Invalid(_)) => left.push(a),
                // The note is gone.
                Err(crate::CoreError::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }
        if changed {
            self.put_awaiting_shares(&left)?;
        }
        Ok(out)
    }

    /// Whether `account` is on `note_id`'s list of people here.
    pub(super) fn is_member(&self, note_id: &str, account: &AccountId) -> Result<bool> {
        Ok(self
            .store
            .members(note_id)?
            .iter()
            .any(|(a, _)| *a == account.0))
    }

    /// Whether a waiting invite can still go out one day: its note is still
    /// here, ours and a note (not a conversation or a memory), and the
    /// person is not on it yet (another device may have added them).
    fn still_wanted(&self, a: &AwaitingShare, person: &PublicIdentity) -> Result<bool> {
        let row = match self.store.note(&a.note_id) {
            Ok(row) => row,
            Err(qn_store::StoreError::NotFound(_)) => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        Ok(row.kind.is_note()
            && self.note_doc(&a.note_id)?.1
            && !self.is_member(&a.note_id, &account_of(person))?)
    }

    /// The identity behind an account we know: a saved contact, someone an
    /// invite waits on, or a member of one of our notes. A source whose
    /// share code does not lead to that account is passed over.
    fn known_identity(&self, account: &AccountId) -> Result<Option<PublicIdentity>> {
        let from_code = |code: &str| {
            parse_share_code(code)
                .ok()
                .filter(|p| account_of(p) == *account)
        };
        if let Some(p) = self
            .store
            .contact(&account.0)?
            .and_then(|c| from_code(&c.code))
        {
            return Ok(Some(p));
        }
        if let Some(p) = self
            .awaiting_shares()?
            .iter()
            .find_map(|a| from_code(&a.code))
        {
            return Ok(Some(p));
        }
        for note_id in self.store.all_note_ids()? {
            for (member, code) in self.store.members(&note_id)? {
                if member == account.0
                    && let Some(p) = from_code(&code)
                {
                    return Ok(Some(p));
                }
            }
        }
        Ok(None)
    }

    /// Holds an invite until `recipient` has a pinned card, replacing one
    /// already waiting for the same person on the same note, and asks the
    /// server for the card.
    pub(super) fn await_card(
        &mut self,
        note_id: &str,
        recipient: &PublicIdentity,
        role: Role,
    ) -> Result<Vec<ClientMsg>> {
        let code = share_code(recipient);
        let mut waiting = self.awaiting_shares()?;
        waiting.retain(|a| !(a.note_id == note_id && a.code == code));
        waiting.push(AwaitingShare {
            note_id: note_id.to_owned(),
            code: code.clone(),
            role: role_name(role).into(),
        });
        let account = account_of(recipient);
        let bytes = serde_json::to_vec(&waiting)?;
        self.store.transaction(|st| {
            st.remember_contact(&account.0, &code, now_ms())?;
            st.set_meta(SHARES_AWAITING_CARD, &bytes)
        })?;
        Ok(vec![ClientMsg::FetchKemCard { account }])
    }

    /// Drops the invite waiting for `code` on `note_id`. True if there was one.
    pub(super) fn cancel_awaiting(&mut self, note_id: &str, code: &str) -> Result<bool> {
        let code = share_code(&parse_share_code(code)?);
        let Some(left) = self.awaiting_without(note_id, &code)? else {
            return Ok(false);
        };
        left.save(&self.store)?;
        Ok(true)
    }

    /// The invites left waiting once the one for `code` (in its canonical
    /// form) on `note_id` is taken out, or none if there was no such
    /// invite. Saved apart or inside the transaction that replaces it.
    pub(super) fn awaiting_without(
        &self,
        note_id: &str,
        code: &str,
    ) -> Result<Option<AwaitingLeft>> {
        let mut waiting = self.awaiting_shares()?;
        let before = waiting.len();
        waiting.retain(|a| !(a.note_id == note_id && a.code == code));
        if waiting.len() == before {
            return Ok(None);
        }
        AwaitingLeft::of(&waiting).map(Some)
    }

    /// Changes the role an invite waiting for `code` on `note_id` will go
    /// out with. True if there was one.
    pub(super) fn set_awaiting_role(
        &mut self,
        note_id: &str,
        code: &str,
        role: Role,
    ) -> Result<bool> {
        let code = share_code(&parse_share_code(code)?);
        let mut waiting = self.awaiting_shares()?;
        let Some(a) = waiting
            .iter_mut()
            .find(|a| a.note_id == note_id && a.code == code)
        else {
            return Ok(false);
        };
        a.role = role_name(role).into();
        self.put_awaiting_shares(&waiting)?;
        Ok(true)
    }

    /// The invites waiting for a card on `note_id`, as the note's people
    /// list shows them (marked `waiting`).
    pub(super) fn awaiting_members(&self, note_id: &str) -> Result<Vec<Member>> {
        let mut out = Vec::new();
        for a in self.awaiting_shares()? {
            if a.note_id != note_id {
                continue;
            }
            let fingerprint = parse_share_code(&a.code)
                .map(|p| p.fingerprint())
                .unwrap_or_default();
            out.push(Member {
                name: self.contact_name(&a.code)?,
                code: a.code,
                fingerprint,
                role: a.role,
                waiting: true,
            });
        }
        Ok(out)
    }

    /// The invites waiting for a card (see [`SHARES_AWAITING_CARD`]).
    fn awaiting_shares(&self) -> Result<Vec<AwaitingShare>> {
        match self.store.meta(SHARES_AWAITING_CARD)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Vec::new()),
        }
    }

    /// Saves the invites waiting for a card, removing the entry when none are left.
    fn put_awaiting_shares(&self, waiting: &[AwaitingShare]) -> Result<()> {
        AwaitingLeft::of(waiting)?.save(&self.store)?;
        Ok(())
    }
}

/// The invites waiting for a card, ready to be written (inside a store
/// transaction or not); none left removes the entry.
pub(super) struct AwaitingLeft(Option<Vec<u8>>);

impl AwaitingLeft {
    /// `waiting`, encoded for [`AwaitingLeft::save`].
    fn of(waiting: &[AwaitingShare]) -> Result<Self> {
        let bytes = (!waiting.is_empty())
            .then(|| serde_json::to_vec(waiting))
            .transpose()?;
        Ok(Self(bytes))
    }

    /// Writes the list through `st`.
    pub(super) fn save(&self, st: &qn_store::Store) -> qn_store::Result<()> {
        match &self.0 {
            Some(bytes) => st.set_meta(SHARES_AWAITING_CARD, bytes),
            None => st.delete_meta(SHARES_AWAITING_CARD),
        }
    }
}

/// Whether `new` may replace the pinned card `old` (ML-DSA part b): same
/// owner, same ML-KEM key, and `new` adds the ML-DSA key `old` lacked. Both
/// must have checked against the owner already.
fn is_upgrade(old: &KemCard, new: &KemCard) -> bool {
    old.dsa.is_none() && new.dsa.is_some() && old.owner == new.owner && old.key == new.key
}

#[cfg(test)]
mod tests {
    use qn_crypto::{SUITE_CLASSIC, SUITE_HYBRID};
    use qn_sync_proto::{DocId, ServerMsg};

    use super::super::stale_tests::{
        ack, grant_nonce, granted, grants, one_edit_acked, pushed_epoch, pushed_epoch_of, workspace,
    };
    use super::*;

    /// Our workspace with one note on the server, and Bia's, each in a
    /// folder of its own kept for the test, with the wait for a pinned
    /// card turned on for this test thread.
    struct Scene {
        w: Workspace,
        bia: Workspace,
        s: SyncSession,
        note_id: String,
        doc: DocId,
        _dirs: [tempfile::TempDir; 2],
    }

    /// A new [`Scene`].
    fn scene() -> Scene {
        CARD_GATE.set(true);
        let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let mut w = workspace(&dirs[0]);
        let bia = workspace(&dirs[1]);
        let (s, note_id, doc) = one_edit_acked(&mut w);
        Scene {
            w,
            bia,
            s,
            note_id,
            doc,
            _dirs: dirs,
        }
    }

    /// A [`Scene`] where we just invited Bia as an editor, with her share
    /// code; the invite waits for her card.
    fn invited() -> (Scene, String) {
        let mut sc = scene();
        let code = share_code(&sc.bia.identity.public());
        sc.w.share_note(&mut sc.s, &sc.note_id, &code, Role::Editor)
            .unwrap();
        (sc, code)
    }

    /// The server's answer carrying `who`'s own card for `who`'s account.
    fn card_of(who: &Workspace) -> ServerMsg {
        ServerMsg::KemCard {
            account: who.account(),
            card: Some(ByteBuf::from(
                serde_json::to_vec(&who.identity.kem_card().unwrap()).unwrap(),
            )),
        }
    }

    /// Bia's card pinned here with no request open (another device's
    /// answer, or one that came late), so only a poll sends the invite.
    fn pin(w: &Workspace, bia: &Workspace, code: &str) {
        let account = bia.account().0;
        let card = serde_json::to_vec(&bia.identity.kem_card().unwrap()).unwrap();
        w.store.remember_contact(&account, code, 1).unwrap();
        w.store.pin_contact_card(&account, &card).unwrap();
    }

    /// The payload of the first envelope in `out`.
    fn first_envelope(out: &[ClientMsg]) -> Vec<u8> {
        out.iter()
            .find_map(|m| match m {
                ClientMsg::SendEnvelope { payload, .. } => Some(payload.to_vec()),
                _ => None,
            })
            .expect("an envelope")
    }

    /// A blank note someone was invited to stays, even while the invite
    /// still waits for their card and no manifest lists them.
    #[test]
    fn a_blank_note_with_a_waiting_invite_is_not_discarded() {
        let Scene {
            mut w,
            bia,
            mut s,
            _dirs,
            ..
        } = scene();
        let blank = w.create_note(None, crate::NoteKind::Doc).unwrap().id;
        let code = share_code(&bia.identity.public());
        w.share_note(&mut s, &blank, &code, Role::Editor).unwrap();
        assert!(w.members(&blank).unwrap()[0].waiting);
        assert!(!w.discard_untouched(&blank, None).unwrap());
        assert!(!w.note_info(&blank).unwrap().trashed);
    }

    /// An invite to someone with no card pinned sends nothing to the
    /// server but a request for the card, and shows them as waiting. Once
    /// their card comes and checks, the invite goes out and its envelope is
    /// hybrid, and they open it.
    #[test]
    fn an_invite_waits_for_the_card_and_then_goes_hybrid() {
        let Scene {
            mut w,
            bia,
            mut s,
            note_id,
            doc,
            _dirs,
            ..
        } = scene();
        let code = share_code(&bia.identity.public());

        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        assert_eq!(
            out,
            vec![ClientMsg::FetchKemCard {
                account: bia.account()
            }]
        );
        assert!(w.pending_shares().unwrap().is_empty(), "no grant yet");
        let listed = w.members(&note_id).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].waiting);
        assert_eq!(listed[0].role, "editor");

        // No card yet (they have not opened the updated app): still waiting.
        let none = ServerMsg::KemCard {
            account: bia.account(),
            card: None,
        };
        assert!(w.sync_handle(&mut s, none).unwrap().is_empty());
        assert!(w.members(&note_id).unwrap()[0].waiting);

        let out = w.sync_handle(&mut s, card_of(&bia)).unwrap();
        assert_eq!(grants(&out).len(), 1, "the invite goes out");
        let listed = w.members(&note_id).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(!listed[0].waiting);
        let out = granted(
            &mut w,
            &mut s,
            doc,
            bia.account(),
            Role::Editor,
            grant_nonce(&out),
        );
        let payload = first_envelope(&out);
        let (p, key, _, _) = bia.open_payload(&w.account().0, &payload).unwrap();
        assert_eq!(p.envelope.suite, SUITE_HYBRID);
        assert_eq!(key.version, w.note_key(&note_id).unwrap().version);
    }

    /// A card the server hands for an account that does not check against
    /// that person's identity (here, someone else's card) is not pinned,
    /// the invite keeps waiting and the user is told.
    #[test]
    fn a_card_that_does_not_check_is_refused() {
        let Scene {
            mut w,
            bia,
            mut s,
            note_id,
            _dirs,
            ..
        } = scene();
        let c = tempfile::tempdir().unwrap();
        let carol = workspace(&c);
        w.share_note(
            &mut s,
            &note_id,
            &share_code(&bia.identity.public()),
            Role::Reader,
        )
        .unwrap();
        let swapped = ServerMsg::KemCard {
            account: bia.account(),
            card: Some(ByteBuf::from(
                serde_json::to_vec(&carol.identity.kem_card().unwrap()).unwrap(),
            )),
        };
        assert!(w.sync_handle(&mut s, swapped).unwrap().is_empty());
        assert!(w.store.contact_card(&bia.account().0).unwrap().is_none());
        assert!(w.members(&note_id).unwrap()[0].waiting);
        assert_eq!(s.changes.errors.len(), 1);
        // A card as this app writes it (with its ML-DSA key and both of
        // its signatures) fits under the server's limit.
        let own = serde_json::to_vec(&w.identity.kem_card().unwrap()).unwrap();
        assert!(own.len() <= MAX_KEM_CARD, "{}", own.len());
        // Garbage and an oversized card are refused the same way.
        for bytes in [b"not a card".to_vec(), vec![b' '; MAX_KEM_CARD + 1]] {
            let bad = ServerMsg::KemCard {
                account: bia.account(),
                card: Some(ByteBuf::from(bytes)),
            };
            assert!(w.sync_handle(&mut s, bad).unwrap().is_empty());
        }
        assert!(w.store.contact_card(&bia.account().0).unwrap().is_none());
    }

    /// Taking a waiting person off the note only drops the invite: it never
    /// reached the server, so the key does not change. A new role for them
    /// changes the role the invite will go out with.
    #[test]
    fn a_waiting_invite_is_changed_or_dropped_here_only() {
        let (
            Scene {
                mut w,
                mut s,
                note_id,
                _dirs,
                ..
            },
            code,
        ) = invited();

        assert!(
            w.set_member_role(&mut s, &note_id, &code, Role::Reader)
                .unwrap()
                .is_empty()
        );
        assert_eq!(w.members(&note_id).unwrap()[0].role, "reader");

        let version = w.newest_key_version(&note_id).unwrap();
        w.unshare_note(&s, &note_id, &code).unwrap();
        assert!(w.members(&note_id).unwrap().is_empty());
        assert_eq!(w.newest_key_version(&note_id).unwrap(), version);
        assert!(pushed_epoch(&w.sync_poll(&mut s).unwrap()).is_none());
    }

    /// A long list of people whose card is merely old never keeps someone
    /// with no card at all from being asked, and over a few logins every
    /// one of them is asked: no fixed prefix holds the budget.
    #[test]
    fn card_requests_never_leave_anyone_out_for_good() {
        let legacy: Vec<u32> = (0..70).collect();
        let missing: Vec<u32> = (100..103).collect();
        let waiting = [200u32];
        let first = pick_card_fetches(&waiting, &missing, &legacy, 0, 64);
        assert_eq!(first.len(), 64);
        assert_eq!(first[0], 200, "the waiting invite first");
        assert!(missing.iter().all(|m| first.contains(m)), "{first:?}");
        let mut asked = std::collections::HashSet::new();
        for turn in 0..10 {
            let picked = pick_card_fetches(&waiting, &missing, &legacy, turn, 64);
            let unique: std::collections::HashSet<_> = picked.iter().collect();
            assert_eq!(unique.len(), picked.len(), "no one twice in a login");
            asked.extend(picked);
        }
        assert!(
            legacy.iter().all(|l| asked.contains(l)),
            "every old card asked"
        );
        // A long list with no card at all still leaves room for old cards,
        // and old cards take the room no-card people leave unused.
        let crowd: Vec<u32> = (1000..1100).collect();
        let picked = pick_card_fetches(&[], &crowd, &legacy, 0, 64);
        assert_eq!(picked.iter().filter(|x| **x < 100).count(), 16);
        assert_eq!(pick_card_fetches(&[], &[], &legacy, 0, 64).len(), 64);
        assert!(pick_card_fetches::<u32>(&[], &[], &[], 3, 64).is_empty());
    }

    /// Each connection publishes our card and asks for the missing ones
    /// once; an invite still waiting asks again only after a while.
    #[test]
    fn cards_are_published_and_asked_for_sparingly() {
        let Scene {
            mut w,
            bia,
            mut s,
            note_id,
            _dirs,
            ..
        } = scene();
        w.share_note(
            &mut s,
            &note_id,
            &share_code(&bia.identity.public()),
            Role::Editor,
        )
        .unwrap();

        let out = w.cards_owed(&mut s).unwrap();
        let ClientMsg::PutKemCard { card } = &out[0] else {
            panic!("our card goes first: {out:?}");
        };
        let ours: KemCard = serde_json::from_slice(card).unwrap();
        assert!(ours.verify(&w.identity.public()).is_ok());
        assert_eq!(
            out[1..],
            [ClientMsg::FetchKemCard {
                account: bia.account()
            }]
        );
        let asks = |out: &[ClientMsg]| {
            out.iter()
                .filter(|m| matches!(m, ClientMsg::FetchKemCard { .. }))
                .count()
        };
        assert_eq!(asks(&w.sync_poll(&mut s).unwrap()), 0, "just asked");
        s.cards_asked
            .insert(bia.account().0, now_ms() - CARD_ASK_AGAIN_MS);
        assert_eq!(asks(&w.sync_poll(&mut s).unwrap()), 1, "asked again");
        assert_eq!(asks(&w.sync_poll(&mut s).unwrap()), 0);
    }

    /// ML-DSA part b: a card pinned from before ML-DSA is asked for again,
    /// and gives way to the same card carrying the person's ML-DSA key, whose
    /// signatures are then required. Never the other way: the card stripped
    /// again is not believed, nor is a card with another ML-KEM key.
    #[test]
    fn a_card_from_before_ml_dsa_gives_way_to_the_full_card_never_back() {
        let Scene {
            mut w,
            bia,
            mut s,
            _dirs,
            ..
        } = scene();
        let account = bia.account();
        let full = bia.identity.kem_card().unwrap();
        let mut old = full.clone();
        old.dsa = None;
        old.dsa_signature.clear();
        old.dsa_proof.clear();
        let old_bytes = serde_json::to_vec(&old).unwrap();
        let code = share_code(&bia.identity.public());
        w.store.remember_contact(&account.0, &code, 1).unwrap();
        w.store.pin_contact_card(&account.0, &old_bytes).unwrap();
        assert_eq!(w.signer_dsa(&bia.identity.public()).unwrap(), None);
        let asks = |out: &[ClientMsg]| {
            out.iter()
                .filter(|m| matches!(m, ClientMsg::FetchKemCard { account: a } if *a == account))
                .count()
        };
        assert_eq!(asks(&w.cards_owed(&mut s).unwrap()), 1, "asked again");

        w.sync_handle(&mut s, card_of(&bia)).unwrap();
        assert_eq!(
            w.signer_dsa(&bia.identity.public()).unwrap(),
            Some(bia.identity.dsa_key())
        );
        assert_eq!(
            w.account_dsa(&account).unwrap(),
            Some(bia.identity.dsa_key())
        );
        assert_eq!(asks(&w.cards_owed(&mut s).unwrap()), 0);

        // The server hands the stripped card again: the full one stays.
        let stripped = ServerMsg::KemCard {
            account,
            card: Some(ByteBuf::from(old_bytes)),
        };
        w.sync_handle(&mut s, stripped).unwrap();
        assert_eq!(
            w.signer_dsa(&bia.identity.public()).unwrap(),
            Some(bia.identity.dsa_key())
        );

        // Only the same card with the ML-DSA key added counts as an upgrade.
        let c = tempfile::tempdir().unwrap();
        let carol = workspace(&c);
        let mut other_key = full.clone();
        other_key.key = carol.identity.kem_card().unwrap().key;
        assert!(is_upgrade(&old, &full));
        assert!(!is_upgrade(&old, &other_key));
        assert!(!is_upgrade(&full, &full));
        assert!(!is_upgrade(&full, &old));
    }

    /// A key change seals to each member with their pinned card, and in
    /// the classic suite to one with none yet; our own envelope is always
    /// hybrid.
    #[test]
    fn a_key_change_is_hybrid_for_whoever_has_a_card() {
        let Scene {
            mut w,
            bia,
            mut s,
            note_id,
            _dirs,
            ..
        } = scene();
        let c = tempfile::tempdir().unwrap();
        let carol = workspace(&c);
        for who in [&bia, &carol] {
            let code = share_code(&who.identity.public());
            w.store
                .add_member_since(&note_id, &who.account().0, &code, "reader", 1)
                .unwrap();
        }
        w.sync_handle(&mut s, card_of(&bia)).unwrap();
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (_, epoch) =
            pushed_epoch_of(&w.sync_poll(&mut s).unwrap(), &note_id).expect("an epoch");
        let suite_for = |who: &Workspace| {
            epoch
                .envelopes
                .iter()
                .find(|e| e.recipient_x25519 == who.identity.public().x25519)
                .map(|e| e.suite)
        };
        assert_eq!(suite_for(&w), Some(SUITE_HYBRID));
        assert_eq!(suite_for(&bia), Some(SUITE_HYBRID));
        assert_eq!(suite_for(&carol), Some(SUITE_CLASSIC));
        for who in [&w, &bia, &carol] {
            assert!(epoch.key_for(&who.identity).unwrap().is_some());
        }
    }

    /// `who` listed on our note with `role`, as a share from before key
    /// cards left them (nothing pinned for them yet).
    fn listed(w: &Workspace, note_id: &str, who: &Workspace, role: &str) {
        let code = share_code(&who.identity.public());
        w.store
            .add_member_since(note_id, &who.account().0, &code, role, 1)
            .unwrap();
    }

    /// A [`Scene`] with Carol listed on the note as `carol_role` and Bia as
    /// `bia_role` (or not at all), both from before key cards: Carol, and
    /// the folder that keeps her vault for the test.
    fn with_carol(
        bia_role: Option<&str>,
        carol_role: &str,
    ) -> (Scene, Workspace, tempfile::TempDir) {
        let sc = scene();
        let c = tempfile::tempdir().unwrap();
        let carol = workspace(&c);
        if let Some(role) = bia_role {
            listed(&sc.w, &sc.note_id, &sc.bia, role);
        }
        listed(&sc.w, &sc.note_id, &carol, carol_role);
        (sc, carol, c)
    }

    /// The suite of the envelope in `epoch` addressed to `who`, if any.
    fn suite_for(epoch: &qn_crypto::KeyEpoch, who: &Workspace) -> Option<u16> {
        epoch
            .envelopes
            .iter()
            .find(|e| e.recipient_x25519 == who.identity.public().x25519)
            .map(|e| e.suite)
    }

    /// The fresta of entrega 8b closed: a member whose card was not there
    /// when the key last changed got it the classic way. Their first card
    /// makes the note owe a key change, saved with the card, and the next
    /// poll makes it, hybrid for them; it is done once the server stores
    /// it. The same card again owes nothing more.
    #[test]
    fn a_first_card_changes_the_key_of_the_notes_they_are_on() {
        let (sc, carol, _c) = with_carol(Some("editor"), "reader");
        let Scene {
            mut w,
            bia,
            mut s,
            note_id,
            doc,
            _dirs,
        } = sc;
        let before = w.newest_key_version(&note_id).unwrap();

        w.sync_handle(&mut s, card_of(&bia)).unwrap();
        let owed = w.role_rekeys().unwrap();
        assert_eq!(owed.len(), 1);
        assert_eq!(
            (owed[0].note_id.as_str(), owed[0].epoch),
            (note_id.as_str(), None)
        );

        let (eid, epoch) =
            pushed_epoch_of(&w.sync_poll(&mut s).unwrap(), &note_id).expect("the key changes");
        assert_eq!(epoch.version, before + 1);
        assert_eq!(suite_for(&epoch, &bia), Some(SUITE_HYBRID));
        assert_eq!(
            suite_for(&epoch, &carol),
            Some(SUITE_CLASSIC),
            "no card yet"
        );
        assert!(epoch.key_for(&bia.identity).unwrap().is_some());
        assert_eq!(w.role_rekeys().unwrap()[0].epoch, Some(eid));
        w.sync_handle(&mut s, ack(doc, eid, 2)).unwrap();
        assert!(w.role_rekeys().unwrap().is_empty(), "done once stored");

        w.sync_handle(&mut s, card_of(&bia)).unwrap();
        assert!(
            w.role_rekeys().unwrap().is_empty(),
            "the same card owes nothing"
        );
    }

    /// A card that arrives for someone on no note of ours, or only on a
    /// note someone else owns, owes no key change: we do not hand out the
    /// keys of notes we do not own.
    #[test]
    fn a_card_owes_key_changes_only_on_our_notes_they_are_on() {
        let (sc, carol, _c) = with_carol(None, "editor");
        let Scene {
            mut w,
            bia,
            mut s,
            note_id,
            _dirs,
            ..
        } = sc;
        let code = share_code(&bia.identity.public());
        w.store
            .remember_contact(&bia.account().0, &code, 1)
            .unwrap();
        w.sync_handle(&mut s, card_of(&bia)).unwrap();
        assert!(w.role_rekeys().unwrap().is_empty(), "not on any note");

        w.store.set_note_owner(&note_id, &[7; 16]).unwrap();
        w.sync_handle(&mut s, card_of(&carol)).unwrap();
        assert!(w.role_rekeys().unwrap().is_empty(), "not our note");
    }

    /// A card from before ML-DSA that now carries the ML-DSA key keeps the
    /// same ML-KEM key, so the keys they hold need no new seal: only a note
    /// where they edit, and that takes edits signed with both keys, owes a
    /// key change, whose pass for them carries their ML-DSA key. A reader
    /// there owes none.
    #[test]
    fn a_card_that_gains_ml_dsa_changes_the_key_only_where_they_edit() {
        let (sc, carol, _c) = with_carol(Some("editor"), "reader");
        let Scene {
            mut w,
            bia,
            mut s,
            note_id,
            _dirs,
            ..
        } = sc;
        for who in [&bia, &carol] {
            let mut old = who.identity.kem_card().unwrap();
            old.dsa = None;
            old.dsa_signature.clear();
            old.dsa_proof.clear();
            let bytes = serde_json::to_vec(&old).unwrap();
            let code = share_code(&who.identity.public());
            w.store
                .remember_contact(&who.account().0, &code, 1)
                .unwrap();
            assert!(w.store.pin_contact_card(&who.account().0, &bytes).unwrap());
        }

        w.sync_handle(&mut s, card_of(&carol)).unwrap();
        assert!(
            w.role_rekeys().unwrap().is_empty(),
            "a reader keeps her key"
        );

        w.sync_handle(&mut s, card_of(&bia)).unwrap();
        assert_eq!(w.role_rekeys().unwrap().len(), 1);
        let (_, epoch) =
            pushed_epoch_of(&w.sync_poll(&mut s).unwrap(), &note_id).expect("the key changes");
        let key = w.note_key_version(&note_id, epoch.version).unwrap();
        let passes = epoch.editor_passes(&key).unwrap();
        let (_, pass) = passes
            .iter()
            .find(|(who, _)| *who == bia.identity.public())
            .expect("her pass");
        assert_eq!(pass.editor_dsa(), Some(&bia.identity.dsa_key()));
    }

    /// Someone already on the note holds its key: sharing with them again
    /// goes out now, without waiting for a card, and they are listed once.
    #[test]
    fn sharing_again_with_a_member_does_not_wait() {
        let Scene {
            mut w,
            bia,
            mut s,
            note_id,
            _dirs,
            ..
        } = scene();
        let code = share_code(&bia.identity.public());
        w.store
            .add_member_since(&note_id, &bia.account().0, &code, "reader", 1)
            .unwrap();
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        assert_eq!(grants(&out).len(), 1, "it goes out now");
        assert!(w.awaiting_shares().unwrap().is_empty());
        let listed = w.members(&note_id).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(!listed[0].waiting);
    }

    /// A waiting invite that can never go out (the person was added from
    /// another device, the note is gone) is dropped on the next poll and
    /// never listed twice.
    #[test]
    fn a_waiting_invite_that_cannot_go_out_is_dropped() {
        let (
            Scene {
                mut w,
                bia,
                mut s,
                note_id,
                _dirs,
                ..
            },
            code,
        ) = invited();
        w.store
            .add_member_since(&note_id, &bia.account().0, &code, "reader", 1)
            .unwrap();
        assert_eq!(w.members(&note_id).unwrap().len(), 1, "listed once");
        w.sync_poll(&mut s).unwrap();
        assert!(w.awaiting_shares().unwrap().is_empty());

        let gone = AwaitingShare {
            note_id: "no-such-note".into(),
            code,
            role: "editor".into(),
        };
        w.put_awaiting_shares(&[gone]).unwrap();
        w.sync_poll(&mut s).unwrap();
        assert!(w.awaiting_shares().unwrap().is_empty());
    }

    /// A contact saved with a code that does not lead to the account (an
    /// old or damaged row) does not hide the identity an invite waits on.
    #[test]
    fn a_bad_contact_row_does_not_block_the_card() {
        let Scene {
            mut w,
            bia,
            mut s,
            note_id,
            _dirs,
            ..
        } = scene();
        let code = share_code(&bia.identity.public());
        w.store
            .remember_contact(&bia.account().0, "qn1:not-a-code", 1)
            .unwrap();
        w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        let out = w.sync_handle(&mut s, card_of(&bia)).unwrap();
        assert_eq!(grants(&out).len(), 1);
    }

    /// A card pinned with no request open sends the waiting invite on the
    /// next poll, and says the people list changed so an open share window
    /// reads it again.
    #[test]
    fn a_card_pinned_later_sends_the_invite_and_says_so() {
        let (
            Scene {
                mut w,
                bia,
                mut s,
                _dirs,
                ..
            },
            code,
        ) = invited();
        pin(&w, &bia, &code);
        s.take_changes();
        let out = w.sync_poll(&mut s).unwrap();
        assert_eq!(grants(&out).len(), 1);
        assert!(s.take_changes().tree);
    }

    /// A direct share made once the card is pinned replaces the invite
    /// that was waiting: the older role is never sent after it.
    #[test]
    fn a_direct_share_replaces_a_waiting_invite() {
        let (
            Scene {
                mut w,
                bia,
                mut s,
                note_id,
                _dirs,
                ..
            },
            code,
        ) = invited();
        pin(&w, &bia, &code);
        let out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        assert_eq!(grants(&out).len(), 1);
        assert!(w.awaiting_shares().unwrap().is_empty());
        let out = w.sync_poll(&mut s).unwrap();
        assert!(grants(&out).is_empty(), "the editor invite is not sent");
        let listed = w.members(&note_id).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].role, "reader");
    }
}
