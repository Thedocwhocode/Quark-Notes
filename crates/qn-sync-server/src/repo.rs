//! Where the server keeps its (encrypted) data.
//!
//! The trait is the contract; [`MemRepo`] keeps everything in memory (tests,
//! a quick local server) and [`crate::PgRepo`] keeps it in Postgres or
//! pgrust. The server process serialises writes per document itself, so a
//! repo never has to resolve races between two appends to the same doc.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, Mutex};

use qn_sync_proto::{
    AccountId, DSA_KEY_PINNED, DeviceInfo, DocId, Fixed, ItemKind, QuotaLimit, Role, SubIntent,
    UpdateId, key_epoch_version,
};

use crate::limits::{Ceiling, passed};

#[derive(Debug, thiserror::Error)]
pub enum RepoError {
    #[error("database error: {0}")]
    Db(String),
    #[error("{0}")]
    Conflict(&'static str),
    /// The account was closed for good (protocol 4).
    #[error("this account was closed")]
    Closed,
    /// Storing the item would pass the owner's ceiling (protocol 12);
    /// nothing changed.
    #[error("the owner's {0:?} ceiling would be passed")]
    OverQuota(QuotaLimit),
}

pub type RepoResult<T> = Result<T, RepoError>;

pub type DeviceId = Fixed<32>;

/// Why [`Repo::create_doc`] refuses a document that was deleted: its id can
/// never be used again, so a device that still lists the note does not
/// bring it back. The same words go to the device in the refusal.
pub use qn_sync_proto::DOC_DELETED;

/// Why [`Repo::push_envelope`] refuses an envelope: the recipient's inbox
/// already holds as many as it may.
pub const INBOX_FULL: &str = "the recipient's inbox is full";

/// Why [`Repo::push_envelope`] refuses an envelope: what the sender's
/// envelopes already keep waiting, across all recipients, is at its cap.
pub const SENT_FULL: &str = "too many envelopes from this account are waiting";

/// How many envelopes may wait, counted when one is stored
/// ([`Repo::push_envelope`]): per recipient, so no one fills an inbox, and
/// in bytes per sender, so no account fills the disk by spreading envelopes
/// over many inboxes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvelopeCaps {
    /// Envelopes waiting in one recipient's inbox.
    pub inbox: usize,
    /// Bytes of the envelopes one sender has waiting, all recipients.
    pub sent_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    NoDoc,
    Denied,
    Owner,
    Editor,
    Reader,
}

impl Access {
    /// Whether this access lets the account read the document.
    pub fn can_read(self) -> bool {
        matches!(self, Self::Owner | Self::Editor | Self::Reader)
    }

    /// Whether this access lets the account write to the document: owner or editor.
    pub fn can_write(self) -> bool {
        matches!(self, Self::Owner | Self::Editor)
    }

    /// The access a member of a document has with this role.
    fn of_member(role: Role) -> Self {
        match role {
            Role::Editor => Self::Editor,
            Role::Reader => Self::Reader,
        }
    }
}

/// One stored log item: its sequence number, ciphertext and kind.
pub type StoredItem = (u64, Vec<u8>, ItemKind);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredEnvelope {
    pub id: u64,
    pub from: AccountId,
    pub payload: Vec<u8>,
}

/// What closing an account took away: its devices, whose live sessions
/// end, and each document it owned with the members who lose it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClosedAccount {
    pub devices: Vec<DeviceId>,
    pub docs: Vec<(DocId, Vec<AccountId>)>,
}

/// What deleting an account took away (protocol 23): what closing it
/// does, and the envelopes it had sent that were still waiting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeletedAccount {
    pub closed: ClosedAccount,
    pub envelopes: u64,
}

/// What deleting a document did (protocol 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deletion {
    /// The document and everything kept for it are gone.
    Gone,
    /// There was no such document: never made, or already deleted.
    Missing,
    /// The document belongs to someone else; nothing changed.
    NotOwner,
}

/// What became of a [`Repo::settle`] (protocol 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settling {
    /// Kept for good from now on (or already, or gone: nothing to keep).
    Settled,
    /// Still provisional: its log was emptied at this head after the last
    /// emptying the device saw, so pieces it counts as sent are gone.
    Reaped(u64),
    /// Someone else's document: only its owner settles it.
    NotOwner,
}

/// Outcome of an append: the update's sequence number, and whether the
/// server already had it (a device resending after a lost Ack).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appended {
    pub seq: u64,
    pub duplicate: bool,
}

pub trait Repo: Send + Sync + 'static {
    /// Records an account (its public identity keys) and one of its devices,
    /// and when it was last seen. Returns false if the device was revoked,
    /// and [`RepoError::Closed`] if the account was closed.
    fn register_device(
        &self,
        account: AccountId,
        identity: [u8; 64],
        device: DeviceId,
        cert: [u8; 64],
    ) -> impl Future<Output = RepoResult<bool>> + Send;

    /// Whether the server knows the account (it registered a device once).
    fn account_exists(&self, account: AccountId) -> impl Future<Output = RepoResult<bool>> + Send;

    /// Whether the account was closed for good.
    fn is_closed(&self, account: AccountId) -> impl Future<Output = RepoResult<bool>> + Send;

    /// The documents the account owns.
    fn owned_docs(&self, account: AccountId)
    -> impl Future<Output = RepoResult<Vec<DocId>>> + Send;

    /// Closes the account for good, in one step: logins are refused from
    /// now on, every device is revoked, and what it owned is deleted (its
    /// documents with their logs and members, its memberships in other
    /// people's documents, its inbox and its vault headers). Envelopes it
    /// sent stay with their recipients. `None` if it was already closed.
    fn close_account(
        &self,
        account: AccountId,
    ) -> impl Future<Output = RepoResult<Option<ClosedAccount>>> + Send;

    /// Deletes the account and what the server keeps of it, in one step
    /// (protocol 23): what [`Repo::close_account`] does, and also its
    /// devices, the envelopes it sent that are still waiting, and its
    /// identity, card, pinned key and usage. Only the id stays, closed, so
    /// its other devices are told it is closed instead of making it again.
    /// An account closed before, or not on record (a backup restored from
    /// before it was made), is deleted too: its id is kept closed all the
    /// same. `None` only if it was already deleted.
    fn delete_account(
        &self,
        account: AccountId,
    ) -> impl Future<Output = RepoResult<Option<DeletedAccount>>> + Send;

    /// Deletes one of the owner's documents for good, in one step: its log
    /// (key epochs and bases included), its members and the share envelopes
    /// that name it. The id is kept as deleted (with its owner, so closing
    /// the account forgets it too), and [`Repo::create_doc`] refuses it from
    /// then on. `receipt` is the owner's sealed proof of the deletion
    /// (protocol 12), kept with the id for [`Repo::deletion_receipt`].
    fn delete_doc(
        &self,
        doc: DocId,
        owner: AccountId,
        receipt: Option<&[u8]>,
    ) -> impl Future<Output = RepoResult<Deletion>> + Send;

    /// The receipt `owner` sent when deleting `doc`, if the document is one
    /// of theirs that was deleted with one: for the owner's devices that
    /// still follow it (see `ClientMsg::DeleteDoc`).
    fn deletion_receipt(
        &self,
        doc: DocId,
        owner: AccountId,
    ) -> impl Future<Output = RepoResult<Option<Vec<u8>>>> + Send;

    /// The account's public identity keys (X25519 ‖ Ed25519).
    fn identity(
        &self,
        account: AccountId,
    ) -> impl Future<Output = RepoResult<Option<[u8; 64]>>> + Send;

    /// The account's devices, revoked ones included, oldest first.
    fn devices(
        &self,
        account: AccountId,
    ) -> impl Future<Output = RepoResult<Vec<DeviceInfo>>> + Send;

    /// Revokes one of the account's devices. A device the server does not
    /// know yet is recorded as revoked (a tombstone, v0.9.67): after the
    /// server came back from a backup, a revocation made after it is told
    /// again by the device that made it, and the revoked device may not
    /// have logged in since the backup either, so it must be refused when
    /// it does. False if the device belongs to another account, or the
    /// account already has [`MAX_DEVICES`] devices on record (a signed
    /// revocation of made-up keys cannot fill the database).
    /// `Err(Closed)` once the account was closed.
    fn revoke_device(
        &self,
        account: AccountId,
        device: DeviceId,
        signature: [u8; 64],
    ) -> impl Future<Output = RepoResult<bool>> + Send;

    /// Stores the account's ML-KEM card (protocol 7), replacing the one
    /// stored before. The connection checked the card against the
    /// account's identity first (protocol 9) and passes its ML-DSA-87 key,
    /// if it has one, as `dsa`: the first such key is pinned for good, and
    /// a card that would drop or swap the pinned key is refused with
    /// `Conflict(DSA_KEY_PINNED)`, the card stored before left in place.
    /// `Err(Closed)` once the account was closed.
    fn put_kem_card(
        &self,
        account: AccountId,
        card: Vec<u8>,
        dsa: Option<Vec<u8>>,
    ) -> impl Future<Output = RepoResult<()>> + Send;

    /// The account's pinned ML-DSA-87 key (protocol 9), as its encoded
    /// bytes; `None` until a card with one was stored.
    fn dsa_key(
        &self,
        account: AccountId,
    ) -> impl Future<Output = RepoResult<Option<Vec<u8>>>> + Send;

    /// Pins `dsa` as the account's ML-DSA-87 key if none is pinned yet and
    /// the account is open; otherwise changes nothing. For a card stored
    /// before protocol 9, whose key the connection checked at login.
    fn pin_dsa_key(
        &self,
        account: AccountId,
        dsa: Vec<u8>,
    ) -> impl Future<Output = RepoResult<()>> + Send;

    /// The account's ML-KEM card; `None` when it published none or was closed.
    fn kem_card(
        &self,
        account: AccountId,
    ) -> impl Future<Output = RepoResult<Option<Vec<u8>>>> + Send;

    /// Stores the header; refuses (Conflict) one whose generation is lower
    /// than the account's current header, and `Err(Closed)` once the
    /// account was closed.
    fn put_header(
        &self,
        account: AccountId,
        lookup: Fixed<32>,
        blob: Vec<u8>,
        generation: u64,
    ) -> impl Future<Output = RepoResult<()>> + Send;

    /// The header stored under this lookup key, if any.
    fn header(&self, lookup: Fixed<32>)
    -> impl Future<Output = RepoResult<Option<Vec<u8>>>> + Send;

    /// Creates the doc for `owner`; no-op if it exists with that owner.
    /// `Err(Closed)` once the owner's account was closed, and
    /// `Err(Conflict(DOC_DELETED))` for a document that was deleted.
    ///
    /// `intent` (protocol 13) says how a new one is kept: for good
    /// ([`SubIntent::Plain`]), or provisional, until [`Repo::settle`]
    /// ([`SubIntent::Upload`], [`SubIntent::Follow`]). A document that
    /// exists keeps how it is kept (one kept for good never becomes
    /// provisional again); [`SubIntent::Upload`] counts as activity on a
    /// provisional one, so [`Repo::reap`] leaves it alone for a while.
    fn create_doc(
        &self,
        doc: DocId,
        owner: AccountId,
        intent: SubIntent,
    ) -> impl Future<Output = RepoResult<()>> + Send;

    /// The head at which a provisional document's log was last emptied by
    /// [`Repo::reap`]; 0 when it never was, when it is kept for good, or
    /// when there is no such document.
    fn reaped_head(&self, doc: DocId) -> impl Future<Output = RepoResult<u64>> + Send;

    /// Owner only: keeps a provisional document for good, unless its log
    /// was emptied after `reaped_seen` (the newest emptying the device
    /// took in), which leaves it provisional and says at which head. A
    /// document kept for good already, or gone, answers
    /// [`Settling::Settled`].
    fn settle(
        &self,
        doc: DocId,
        owner: AccountId,
        reaped_seen: u64,
    ) -> impl Future<Output = RepoResult<Settling>> + Send;

    /// Up to `limit` provisional documents with items that nobody wrote to,
    /// or followed to send to, since `cutoff` (milliseconds since 1970),
    /// longest untouched first: what [`Repo::reap`] would empty.
    fn provisional_before(
        &self,
        cutoff: i64,
        limit: u32,
    ) -> impl Future<Output = RepoResult<Vec<DocId>>> + Send;

    /// Empties a provisional document untouched since `cutoff`, in one
    /// step: its log goes and what it kept comes off its owner's count, but
    /// the document stays, with its owner and head, so its id still works
    /// (no deletion is recorded: a device that sends the pieces again
    /// continues the log after the head). Returns the head it was emptied
    /// at; `None` when it is not provisional, was touched since, has
    /// nothing new to empty, or is gone (decided again here, after
    /// [`Repo::provisional_before`]).
    fn reap(&self, doc: DocId, cutoff: i64)
    -> impl Future<Output = RepoResult<Option<u64>>> + Send;

    /// What the account may do with the document: owner, member by role, `Denied`, or
    /// `NoDoc` when it does not exist.
    fn access(
        &self,
        doc: DocId,
        account: AccountId,
    ) -> impl Future<Output = RepoResult<Access>> + Send;

    /// The sequence number of the document's newest update; 0 for an empty or unknown one.
    fn head(&self, doc: DocId) -> impl Future<Output = RepoResult<u64>> + Send;

    /// Adds an update to the document's log and gives its sequence number; an update
    /// this device already pushed keeps its place and is marked a duplicate.
    /// A new update counts as activity on a provisional document (see
    /// [`Repo::reap`]).
    ///
    /// With a `ceiling`, the update goes in only if the document owner's
    /// documents then hold no more than it allows; otherwise nothing changes
    /// and the answer is [`RepoError::OverQuota`]. The check and the write
    /// are one step, so two pushes at once cannot both slip under it.
    /// `None` stores it whatever the use (a key epoch: a removal must always
    /// get through), though it still counts.
    fn append(
        &self,
        doc: DocId,
        device: DeviceId,
        update: UpdateId,
        data: Vec<u8>,
        kind: ItemKind,
        ceiling: Option<Ceiling>,
    ) -> impl Future<Output = RepoResult<Appended>> + Send;

    /// Where an update this device already pushed sits in the log, if it
    /// is there: a retry is answered with its original place.
    fn stored_seq(
        &self,
        doc: DocId,
        device: DeviceId,
        update: UpdateId,
    ) -> impl Future<Output = RepoResult<Option<u64>>> + Send;

    /// Items after `since`, oldest first, skipping those `exclude` wrote.
    fn updates_since(
        &self,
        doc: DocId,
        since: u64,
        exclude: DeviceId,
        limit: u32,
    ) -> impl Future<Output = RepoResult<Vec<StoredItem>>> + Send;

    /// The newest key version announced by a key epoch in the document's
    /// log, or 0 if it has none. Epochs survive compaction, so the log
    /// always holds the newest one.
    fn newest_key_version(&self, doc: DocId) -> impl Future<Output = RepoResult<u32>> + Send;

    /// Appends `data` as a base item and deletes the edits up to `covers`,
    /// in one step. Returns the base's sequence number.
    ///
    /// A fold usually frees space, and one that does always goes in. One
    /// whose base is larger than what it replaces is held to `ceiling` like
    /// an append ([`RepoError::OverQuota`], nothing changed).
    fn compact(
        &self,
        doc: DocId,
        covers: u64,
        device: DeviceId,
        update: UpdateId,
        data: Vec<u8>,
        ceiling: Option<Ceiling>,
    ) -> impl Future<Output = RepoResult<u64>> + Send;

    /// What the documents `account` owns keep: bytes of their logs' items
    /// and the number of items (protocol 12). Only what the server stores
    /// for the log is counted, not the ids around it.
    fn usage(&self, account: AccountId) -> impl Future<Output = RepoResult<(u64, u64)>> + Send;

    /// The bytes every document's log keeps, all accounts together: what the
    /// disk alarm watches.
    fn total_stored(&self) -> impl Future<Output = RepoResult<u64>> + Send;

    /// The log's generation (protocol 14, phase 14 deliverable 7b): a random
    /// id kept with the data, made the first time it is asked for and made
    /// anew when the data came back from a backup (the backup leaves it
    /// out), so the devices know to send again what the restored data lost.
    fn log_generation(&self) -> impl Future<Output = RepoResult<[u8; 16]>> + Send;

    /// Adds or changes a member (`Some(role)`) or removes one (`None`).
    /// Adding a closed account fails with [`RepoError::Closed`].
    fn set_member(
        &self,
        doc: DocId,
        member: AccountId,
        role: Option<Role>,
    ) -> impl Future<Output = RepoResult<()>> + Send;

    /// Takes `member` off the document. With `before`, only if the member's
    /// latest grant was made while the log's head was below `before`.
    /// Returns whether the member is still there afterwards.
    fn remove_member(
        &self,
        doc: DocId,
        member: AccountId,
        before: Option<u64>,
    ) -> impl Future<Output = RepoResult<bool>> + Send;

    /// Changes the role of an existing member, keeping the point its grant
    /// was made at (a role change hands over no key). Returns false, and
    /// changes nothing, if `member` is not a member.
    fn set_role(
        &self,
        doc: DocId,
        member: AccountId,
        role: Role,
    ) -> impl Future<Output = RepoResult<bool>> + Send;

    /// Fails with [`RepoError::Closed`] if `to` or `from` was closed, with
    /// `Err(Conflict(INBOX_FULL))` if `to` already has `caps.inbox`
    /// envelopes waiting, and with `Err(Conflict(SENT_FULL))` if this one
    /// would take what `from` has waiting past `caps.sent_bytes`. Counted
    /// and stored in one step, so sends at once never pass either cap. A
    /// share's envelope names its document (`doc`), so deleting the
    /// document takes the envelope too.
    fn push_envelope(
        &self,
        to: AccountId,
        from: AccountId,
        payload: Vec<u8>,
        doc: Option<DocId>,
        caps: EnvelopeCaps,
    ) -> impl Future<Output = RepoResult<u64>> + Send;

    /// The envelopes waiting in the account's inbox, oldest first.
    fn envelopes(
        &self,
        to: AccountId,
    ) -> impl Future<Output = RepoResult<Vec<StoredEnvelope>>> + Send;

    /// Removes an envelope from the account's inbox; one that is not theirs is left alone.
    fn drop_envelope(&self, to: AccountId, id: u64) -> impl Future<Output = RepoResult<()>> + Send;
}

// ------------------------------------------------------------------ memory

#[derive(Clone)]
struct Doc {
    owner: AccountId,
    /// Each member's role and the log's head when it was last granted.
    members: HashMap<AccountId, (Role, u64)>,
    updates: BTreeMap<u64, (DeviceId, UpdateId, Vec<u8>, ItemKind)>,
    seen: HashMap<(DeviceId, UpdateId), u64>,
    head: u64,
    /// Bytes and items the log keeps now, kept up to date by every change
    /// to `updates`, so the owner's usage is a sum over documents rather
    /// than a walk through every item at every push.
    kept: (u64, u64),
    /// Kept only until settled (protocol 13, see [`SubIntent`]).
    provisional: bool,
    /// When it was last written to or followed to send to (milliseconds).
    touched_at: i64,
    /// The head at which [`Repo::reap`] last emptied it (0: never).
    reaped_head: u64,
}

impl Doc {
    /// Adds an item at the end of the log and remembers which device sent
    /// it under which id (for retries); gives back its place in the log.
    fn push(&mut self, device: DeviceId, update: UpdateId, data: Vec<u8>, kind: ItemKind) -> u64 {
        self.head += 1;
        let seq = self.head;
        self.kept.0 += data.len() as u64;
        self.kept.1 += 1;
        self.updates.insert(seq, (device, update, data, kind));
        self.seen.insert((device, update), seq);
        self.touched_at = now();
        seq
    }

    /// Whether [`Repo::reap`] would empty it: provisional, untouched since
    /// `cutoff`, and holding items written after its last emptying.
    fn reapable(&self, cutoff: i64) -> bool {
        self.provisional && self.touched_at < cutoff && self.head > self.reaped_head
    }

    /// Whether the log, after a change of `bytes` and `items`, stays within
    /// a ceiling's own room for it (`own_log`, the folder list's small
    /// changes); a change that grows nothing always does. The same test as
    /// in the database (`pg::add_usage`).
    fn own_room_fits(&self, c: Ceiling, bytes: i64, items: i64) -> bool {
        let Some((room_bytes, room_items)) = c.own_log else {
            return false;
        };
        let fits =
            |now: u64, by: i64, room: u64| by <= 0 || now.saturating_add(by.unsigned_abs()) <= room;
        fits(self.kept.0, bytes, room_bytes) && fits(self.kept.1, items, room_items)
    }
}

#[derive(Clone)]
struct Device {
    account: AccountId,
    revoked: bool,
    created_at: i64,
    last_seen: i64,
}

/// The most devices, revoked ones and tombstones included, the server keeps
/// on record for one account (see [`Repo::revoke_device`]).
pub const MAX_DEVICES: usize = 1024;

/// The time now, in milliseconds since 1970 (0 if the clock is set before).
pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Clone, Default)]
struct Mem {
    /// The log's generation, made on first use (see [`Repo::log_generation`]).
    generation: Option<[u8; 16]>,
    accounts: HashMap<AccountId, [u8; 64]>,
    /// Each account's ML-KEM card (protocol 7).
    kem_cards: HashMap<AccountId, Vec<u8>>,
    /// Each account's pinned ML-DSA-87 key (protocol 9).
    dsa_keys: HashMap<AccountId, Vec<u8>>,
    closed: HashSet<AccountId>,
    devices: HashMap<DeviceId, Device>,
    headers: HashMap<Fixed<32>, (AccountId, Vec<u8>, u64)>,
    docs: HashMap<DocId, Doc>,
    /// Deleted documents, their owners (protocol 5) and the owner's
    /// receipt (protocol 12).
    deleted: HashMap<DocId, (AccountId, Option<Vec<u8>>)>,
    /// Each envelope's recipient, sender, payload and, for a share, its document.
    envelopes: BTreeMap<u64, (AccountId, AccountId, Vec<u8>, Option<DocId>)>,
    next_envelope: u64,
}

impl Mem {
    /// The document `doc`, to change, or a conflict if there is none.
    fn doc_mut(&mut self, doc: DocId) -> RepoResult<&mut Doc> {
        self.docs
            .get_mut(&doc)
            .ok_or(RepoError::Conflict("no such doc"))
    }

    /// The bytes and items the logs of `owner`'s documents keep: the sum of
    /// each document's running total, one step per document.
    fn usage_of(&self, owner: AccountId) -> (u64, u64) {
        self.docs
            .values()
            .filter(|d| d.owner == owner)
            .fold((0, 0), |(b, n), d| (b + d.kept.0, n + d.kept.1))
    }

    /// Closes `account` (see [`Repo::close_account`]); `None` if it was
    /// already closed. Shared by a close and a deletion.
    fn close(&mut self, account: AccountId) -> Option<ClosedAccount> {
        if !self.closed.insert(account) {
            return None;
        }
        let mut out = ClosedAccount::default();
        for (id, d) in self.devices.iter_mut() {
            if d.account == account {
                d.revoked = true;
                out.devices.push(*id);
            }
        }
        out.devices.sort_by_key(|d| d.0);
        self.headers.retain(|_, (owner, _, _)| owner != &account);
        self.kem_cards.remove(&account);
        self.dsa_keys.remove(&account);
        let owned: Vec<DocId> = self
            .docs
            .iter()
            .filter(|(_, d)| d.owner == account)
            .map(|(id, _)| *id)
            .collect();
        for id in owned {
            if let Some(d) = self.docs.remove(&id) {
                let mut members: Vec<AccountId> = d.members.into_keys().collect();
                members.sort_by_key(|a| a.0);
                out.docs.push((id, members));
            }
        }
        out.docs.sort_by_key(|(id, _)| id.0);
        for d in self.docs.values_mut() {
            d.members.remove(&account);
        }
        self.envelopes.retain(|_, (to, _, _, _)| to != &account);
        self.deleted.retain(|_, (owner, _)| owner != &account);
        Some(out)
    }
}

/// Everything in memory. Lost on restart; for tests and local trials.
/// Clones share the same data, so a test can keep one to look inside.
#[derive(Clone, Default)]
pub struct MemRepo(Arc<Mutex<Mem>>);

impl MemRepo {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every byte this repository keeps, one piece per stored field:
    /// account keys, headers, document logs, members, envelopes. Counters,
    /// flags and timestamps are numbers and are left out. For audits such as
    /// the test that searches the server for anything in clear.
    pub fn stored_bytes(&self) -> Vec<Vec<u8>> {
        // A poisoned lock still holds the data, and an audit must see it.
        let m = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut out: Vec<Vec<u8>> = Vec::new();
        for (id, key) in &m.accounts {
            out.push(id.0.to_vec());
            out.push(key.to_vec());
        }
        for (id, card) in m.kem_cards.iter().chain(&m.dsa_keys) {
            out.push(id.0.to_vec());
            out.push(card.clone());
        }
        for (id, d) in &m.devices {
            out.push(id.0.to_vec());
            out.push(d.account.0.to_vec());
        }
        for (lookup, (account, blob, _)) in &m.headers {
            out.push(lookup.0.to_vec());
            out.push(account.0.to_vec());
            out.push(blob.clone());
        }
        for (id, d) in &m.docs {
            out.push(id.0.to_vec());
            out.push(d.owner.0.to_vec());
            out.extend(d.members.keys().map(|a| a.0.to_vec()));
            for (device, update, data, _) in d.updates.values() {
                out.push(device.0.to_vec());
                out.push(update.0.to_vec());
                out.push(data.clone());
            }
        }
        for (to, from, payload, doc) in m.envelopes.values() {
            out.push(to.0.to_vec());
            out.push(from.0.to_vec());
            out.push(payload.clone());
            out.extend(doc.map(|d| d.0.to_vec()));
        }
        for (id, (owner, receipt)) in &m.deleted {
            out.push(id.0.to_vec());
            out.push(owner.0.to_vec());
            out.extend(receipt.clone());
        }
        out
    }

    /// Every update in every document's log, as `(document, blob)`, for
    /// tests that look at how what reached the server was sealed.
    pub fn logged_updates(&self) -> Vec<(DocId, Vec<u8>)> {
        let m = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        m.docs
            .iter()
            .flat_map(|(id, d)| d.updates.values().map(|u| (*id, u.2.clone())))
            .collect()
    }

    /// The role `account` holds on every document it is a member of, for
    /// tests that check what the server enforces, not what a vault shows.
    pub fn roles_of(&self, account: AccountId) -> Vec<(DocId, Role)> {
        let m = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        m.docs
            .iter()
            .filter_map(|(id, d)| d.members.get(&account).map(|(r, _)| (*id, *r)))
            .collect()
    }

    /// The payloads waiting in `to`'s inbox, oldest first, for tests that
    /// look at what a stored invite shows.
    pub fn inbox_of(&self, to: AccountId) -> Vec<Vec<u8>> {
        let m = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        m.envelopes
            .values()
            .filter(|e| e.0 == to)
            .map(|e| e.2.clone())
            .collect()
    }

    /// Whether `account` has published its ML-KEM card here.
    pub fn has_kem_card(&self, account: AccountId) -> bool {
        let m = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        m.kem_cards.contains_key(&account)
    }

    /// A copy of everything stored now, as a nightly backup would take it,
    /// and the same data brought back from it: a separate store holding
    /// this one's data as it is at this moment, under a new log generation
    /// (a backup leaves the generation out, see [`Repo::log_generation`]).
    /// For the tests of a server restored from a backup.
    ///
    /// > Analogy: the photocopy of the ledger kept in the safe. Bring it
    /// > back and the ledger is as it was that night, with a fresh stamp on
    /// > the cover so every clerk knows to check their own receipts again.
    pub fn restored_copy(&self) -> MemRepo {
        let m = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut copy = m.clone();
        copy.generation = None;
        MemRepo(Arc::new(Mutex::new(copy)))
    }

    /// Runs `f` on the data with the lock held; a lock poisoned by a panic is a `Db` error.
    fn with<T>(&self, f: impl FnOnce(&mut Mem) -> RepoResult<T>) -> RepoResult<T> {
        let mut g = self
            .0
            .lock()
            .map_err(|_| RepoError::Db("poisoned".into()))?;
        f(&mut g)
    }
}

impl Repo for MemRepo {
    async fn register_device(
        &self,
        account: AccountId,
        identity: [u8; 64],
        device: DeviceId,
        _cert: [u8; 64],
    ) -> RepoResult<bool> {
        self.with(|m| {
            if m.closed.contains(&account) {
                return Err(RepoError::Closed);
            }
            match m.accounts.get(&account) {
                Some(existing) if existing != &identity => {
                    return Err(RepoError::Conflict("account id clash"));
                }
                Some(_) => {}
                None => {
                    m.accounts.insert(account, identity);
                }
            }
            match m.devices.get_mut(&device) {
                Some(d) if d.account != account => {
                    Err(RepoError::Conflict("device belongs to another account"))
                }
                Some(d) => {
                    if !d.revoked {
                        d.last_seen = now();
                    }
                    Ok(!d.revoked)
                }
                None => {
                    m.devices.insert(
                        device,
                        Device {
                            account,
                            revoked: false,
                            created_at: now(),
                            last_seen: now(),
                        },
                    );
                    Ok(true)
                }
            }
        })
    }

    async fn account_exists(&self, account: AccountId) -> RepoResult<bool> {
        // A deleted account is known by its closed id alone.
        self.with(|m| Ok(m.accounts.contains_key(&account) || m.closed.contains(&account)))
    }

    async fn is_closed(&self, account: AccountId) -> RepoResult<bool> {
        self.with(|m| Ok(m.closed.contains(&account)))
    }

    async fn owned_docs(&self, account: AccountId) -> RepoResult<Vec<DocId>> {
        self.with(|m| {
            let mut out: Vec<DocId> = m
                .docs
                .iter()
                .filter(|(_, d)| d.owner == account)
                .map(|(id, _)| *id)
                .collect();
            out.sort_by_key(|d| d.0);
            Ok(out)
        })
    }

    async fn close_account(&self, account: AccountId) -> RepoResult<Option<ClosedAccount>> {
        self.with(|m| Ok(m.close(account)))
    }

    async fn delete_account(&self, account: AccountId) -> RepoResult<Option<DeletedAccount>> {
        self.with(|m| {
            // Deleted already: closed, with no identity left.
            if m.closed.contains(&account) && !m.accounts.contains_key(&account) {
                return Ok(None);
            }
            // Open, closed first. Closed before, or never seen (`close`
            // then marks the id closed), nothing open is left to close.
            let mut closed = m.close(account).unwrap_or_default();
            // The devices counted are the ones removed, so an account
            // closed before still reports its own.
            closed.devices = m
                .devices
                .iter()
                .filter(|(_, d)| d.account == account)
                .map(|(id, _)| *id)
                .collect();
            closed.devices.sort_by_key(|d| d.0);
            m.devices.retain(|_, d| d.account != account);
            m.headers.retain(|_, (owner, _, _)| owner != &account);
            let before = m.envelopes.len();
            m.envelopes.retain(|_, (_, from, _, _)| from != &account);
            let envelopes = (before - m.envelopes.len()) as u64;
            // Only the id stays, closed (in `closed`).
            m.accounts.remove(&account);
            Ok(Some(DeletedAccount { closed, envelopes }))
        })
    }

    async fn delete_doc(
        &self,
        doc: DocId,
        owner: AccountId,
        receipt: Option<&[u8]>,
    ) -> RepoResult<Deletion> {
        self.with(|m| match m.docs.get(&doc) {
            None => Ok(Deletion::Missing),
            Some(d) if d.owner != owner => Ok(Deletion::NotOwner),
            Some(_) => {
                m.docs.remove(&doc);
                m.deleted.insert(doc, (owner, receipt.map(<[u8]>::to_vec)));
                m.envelopes
                    .retain(|_, (_, _, _, about)| *about != Some(doc));
                Ok(Deletion::Gone)
            }
        })
    }

    async fn identity(&self, account: AccountId) -> RepoResult<Option<[u8; 64]>> {
        self.with(|m| Ok(m.accounts.get(&account).copied()))
    }

    async fn devices(&self, account: AccountId) -> RepoResult<Vec<DeviceInfo>> {
        self.with(|m| {
            let mut out: Vec<DeviceInfo> = m
                .devices
                .iter()
                .filter(|(_, d)| d.account == account)
                .map(|(id, d)| DeviceInfo {
                    device: *id,
                    created_at: d.created_at,
                    last_seen: d.last_seen,
                    revoked: d.revoked,
                })
                .collect();
            out.sort_by_key(|d| (d.created_at, d.device.0));
            Ok(out)
        })
    }

    async fn revoke_device(
        &self,
        account: AccountId,
        device: DeviceId,
        _signature: [u8; 64],
    ) -> RepoResult<bool> {
        self.with(|m| match m.devices.get_mut(&device) {
            _ if m.closed.contains(&account) => Err(RepoError::Closed),
            Some(d) if d.account == account => {
                d.revoked = true;
                Ok(true)
            }
            Some(_) => Ok(false),
            None => {
                let on_record = m.devices.values().filter(|d| d.account == account).count();
                if on_record >= MAX_DEVICES {
                    return Ok(false);
                }
                m.devices.insert(
                    device,
                    Device {
                        account,
                        revoked: true,
                        created_at: now(),
                        last_seen: 0,
                    },
                );
                Ok(true)
            }
        })
    }

    async fn put_kem_card(
        &self,
        account: AccountId,
        card: Vec<u8>,
        dsa: Option<Vec<u8>>,
    ) -> RepoResult<()> {
        self.with(|m| {
            if m.closed.contains(&account) {
                return Err(RepoError::Closed);
            }
            if let Some(pinned) = m.dsa_keys.get(&account)
                && dsa.as_ref() != Some(pinned)
            {
                return Err(RepoError::Conflict(DSA_KEY_PINNED));
            }
            if let Some(dsa) = dsa {
                m.dsa_keys.entry(account).or_insert(dsa);
            }
            m.kem_cards.insert(account, card);
            Ok(())
        })
    }

    async fn dsa_key(&self, account: AccountId) -> RepoResult<Option<Vec<u8>>> {
        self.with(|m| Ok(m.dsa_keys.get(&account).cloned()))
    }

    async fn pin_dsa_key(&self, account: AccountId, dsa: Vec<u8>) -> RepoResult<()> {
        self.with(|m| {
            if !m.closed.contains(&account) {
                m.dsa_keys.entry(account).or_insert(dsa);
            }
            Ok(())
        })
    }

    async fn kem_card(&self, account: AccountId) -> RepoResult<Option<Vec<u8>>> {
        self.with(|m| Ok(m.kem_cards.get(&account).cloned()))
    }

    async fn put_header(
        &self,
        account: AccountId,
        lookup: Fixed<32>,
        blob: Vec<u8>,
        generation: u64,
    ) -> RepoResult<()> {
        self.with(|m| {
            if m.closed.contains(&account) {
                return Err(RepoError::Closed);
            }
            if let Some((owner, _, _)) = m.headers.get(&lookup)
                && owner != &account
            {
                return Err(RepoError::Conflict("lookup taken"));
            }
            if m.headers
                .values()
                .any(|(owner, _, g)| owner == &account && *g > generation)
            {
                return Err(RepoError::Conflict(qn_sync_proto::HEADER_OLDER));
            }
            // One header per account: drop the old location on rotation.
            m.headers.retain(|_, (owner, _, _)| owner != &account);
            m.headers.insert(lookup, (account, blob, generation));
            Ok(())
        })
    }

    async fn deletion_receipt(&self, doc: DocId, owner: AccountId) -> RepoResult<Option<Vec<u8>>> {
        self.with(|m| {
            Ok(match m.deleted.get(&doc) {
                Some((o, receipt)) if *o == owner => receipt.clone(),
                _ => None,
            })
        })
    }

    async fn header(&self, lookup: Fixed<32>) -> RepoResult<Option<Vec<u8>>> {
        self.with(|m| Ok(m.headers.get(&lookup).map(|(_, b, _)| b.clone())))
    }

    async fn create_doc(&self, doc: DocId, owner: AccountId, intent: SubIntent) -> RepoResult<()> {
        self.with(|m| match m.docs.get_mut(&doc) {
            _ if m.closed.contains(&owner) => Err(RepoError::Closed),
            None if m.deleted.contains_key(&doc) => Err(RepoError::Conflict(DOC_DELETED)),
            Some(d) if d.owner != owner => Err(RepoError::Conflict("doc has another owner")),
            Some(d) => {
                if d.provisional && intent == SubIntent::Upload {
                    d.touched_at = now();
                }
                Ok(())
            }
            None => {
                m.docs.insert(
                    doc,
                    Doc {
                        owner,
                        members: HashMap::new(),
                        updates: BTreeMap::new(),
                        seen: HashMap::new(),
                        head: 0,
                        kept: (0, 0),
                        provisional: intent != SubIntent::Plain,
                        touched_at: now(),
                        reaped_head: 0,
                    },
                );
                Ok(())
            }
        })
    }

    async fn reaped_head(&self, doc: DocId) -> RepoResult<u64> {
        self.with(|m| {
            Ok(m.docs
                .get(&doc)
                .filter(|d| d.provisional)
                .map_or(0, |d| d.reaped_head))
        })
    }

    async fn settle(&self, doc: DocId, owner: AccountId, reaped_seen: u64) -> RepoResult<Settling> {
        self.with(|m| {
            Ok(match m.docs.get_mut(&doc) {
                None => Settling::Settled,
                Some(d) if d.owner != owner => Settling::NotOwner,
                Some(d) if d.provisional && d.reaped_head > reaped_seen => {
                    Settling::Reaped(d.reaped_head)
                }
                Some(d) => {
                    d.provisional = false;
                    Settling::Settled
                }
            })
        })
    }

    async fn provisional_before(&self, cutoff: i64, limit: u32) -> RepoResult<Vec<DocId>> {
        self.with(|m| {
            let mut due: Vec<(i64, DocId)> = m
                .docs
                .iter()
                .filter(|(_, d)| d.reapable(cutoff))
                .map(|(id, d)| (d.touched_at, *id))
                .collect();
            due.sort();
            Ok(due
                .into_iter()
                .take(limit as usize)
                .map(|(_, id)| id)
                .collect())
        })
    }

    async fn reap(&self, doc: DocId, cutoff: i64) -> RepoResult<Option<u64>> {
        self.with(|m| {
            let Some(d) = m.docs.get_mut(&doc).filter(|d| d.reapable(cutoff)) else {
                return Ok(None);
            };
            // Key epochs stay, as in a fold: a member still needs the chain
            // of keys. The retry marks go with the items: a device that
            // sends the same piece again stores it again, after the head.
            d.updates
                .retain(|_, (_, _, _, kind)| *kind == ItemKind::KeyEpoch);
            let left = &d.updates;
            d.seen.retain(|_, seq| left.contains_key(seq));
            d.kept = left.values().fold((0, 0), |(b, n), (_, _, data, _)| {
                (b + data.len() as u64, n + 1)
            });
            d.reaped_head = d.head;
            Ok(Some(d.head))
        })
    }

    async fn access(&self, doc: DocId, account: AccountId) -> RepoResult<Access> {
        self.with(|m| {
            Ok(match m.docs.get(&doc) {
                None => Access::NoDoc,
                Some(d) if d.owner == account => Access::Owner,
                Some(d) => match d.members.get(&account).map(|(r, _)| r) {
                    Some(role) => Access::of_member(*role),
                    None => Access::Denied,
                },
            })
        })
    }

    async fn head(&self, doc: DocId) -> RepoResult<u64> {
        self.with(|m| Ok(m.docs.get(&doc).map(|d| d.head).unwrap_or(0)))
    }

    async fn append(
        &self,
        doc: DocId,
        device: DeviceId,
        update: UpdateId,
        data: Vec<u8>,
        kind: ItemKind,
        ceiling: Option<Ceiling>,
    ) -> RepoResult<Appended> {
        self.with(|m| {
            let d = m.doc_mut(doc)?;
            if let Some(seq) = d.seen.get(&(device, update)) {
                return Ok(Appended {
                    seq: *seq,
                    duplicate: true,
                });
            }
            let owner = d.owner;
            let room = ceiling.filter(|c| !d.own_room_fits(*c, data.len() as i64, 1));
            if let Some(c) = room {
                let (bytes, items) = m.usage_of(owner);
                if let Some(limit) = passed((bytes + data.len() as u64, items + 1), c) {
                    return Err(RepoError::OverQuota(limit));
                }
            }
            let seq = m.doc_mut(doc)?.push(device, update, data, kind);
            Ok(Appended {
                seq,
                duplicate: false,
            })
        })
    }

    async fn stored_seq(
        &self,
        doc: DocId,
        device: DeviceId,
        update: UpdateId,
    ) -> RepoResult<Option<u64>> {
        self.with(|m| {
            Ok(m.docs
                .get(&doc)
                .and_then(|d| d.seen.get(&(device, update)).copied()))
        })
    }

    async fn updates_since(
        &self,
        doc: DocId,
        since: u64,
        exclude: DeviceId,
        limit: u32,
    ) -> RepoResult<Vec<StoredItem>> {
        self.with(|m| {
            let Some(d) = m.docs.get(&doc) else {
                return Ok(Vec::new());
            };
            Ok(d.updates
                .range(since + 1..)
                .filter(|(_, (dev, _, _, _))| dev != &exclude)
                .take(limit as usize)
                .map(|(s, (_, _, data, kind))| (*s, data.clone(), *kind))
                .collect())
        })
    }

    async fn newest_key_version(&self, doc: DocId) -> RepoResult<u32> {
        self.with(|m| {
            Ok(m.docs
                .get(&doc)
                .into_iter()
                .flat_map(|d| d.updates.values())
                .filter(|(_, _, _, kind)| *kind == ItemKind::KeyEpoch)
                .filter_map(|(_, _, data, _)| key_epoch_version(data))
                .max()
                .unwrap_or(0))
        })
    }

    async fn compact(
        &self,
        doc: DocId,
        covers: u64,
        device: DeviceId,
        update: UpdateId,
        data: Vec<u8>,
        ceiling: Option<Ceiling>,
    ) -> RepoResult<u64> {
        self.with(|m| {
            let d = m.docs.get(&doc).ok_or(RepoError::Conflict("no such doc"))?;
            if covers > d.head {
                return Err(RepoError::Conflict("covers more than the log holds"));
            }
            // What the fold takes out: the items up to `covers`, key epochs
            // aside (they stay).
            let (freed, gone) = d
                .updates
                .range(..=covers)
                .filter(|(_, (_, _, _, kind))| *kind != ItemKind::KeyEpoch)
                .fold((0u64, 0u64), |(b, n), (_, (_, _, data, _))| {
                    (b + data.len() as u64, n + 1)
                });
            let owner = d.owner;
            let len = data.len() as u64;
            let delta = (len as i64 - freed as i64, 1 - gone as i64);
            let room = ceiling.filter(|c| !d.own_room_fits(*c, delta.0, delta.1));
            if let Some(c) = room {
                // Only a count the fold grows is held to its ceiling, as in
                // the database (`pg::add_usage`).
                let (bytes, items) = m.usage_of(owner);
                let after = (
                    if len > freed { bytes - freed + len } else { 0 },
                    if gone == 0 { items + 1 } else { 0 },
                );
                if let Some(limit) = passed(after, c) {
                    return Err(RepoError::OverQuota(limit));
                }
            }
            let d = m.doc_mut(doc)?;
            let seq = d.push(device, update, data, ItemKind::Base);
            d.updates
                .retain(|s, (_, _, _, kind)| *s > covers || *kind == ItemKind::KeyEpoch);
            d.kept = (d.kept.0 - freed, d.kept.1 - gone);
            Ok(seq)
        })
    }

    /// The bytes and items `account`'s documents keep, walking the logs in memory.
    async fn usage(&self, account: AccountId) -> RepoResult<(u64, u64)> {
        self.with(|m| Ok(m.usage_of(account)))
    }

    /// Every byte the server keeps in document logs, summed over every
    /// log in memory.
    async fn total_stored(&self) -> RepoResult<u64> {
        self.with(|m| {
            Ok(m.docs
                .values()
                .flat_map(|d| d.updates.values())
                .map(|(_, _, data, _)| data.len() as u64)
                .sum())
        })
    }

    /// Made from the system's random source the first time; kept in memory
    /// with the data, so a server restarted on memory alone (everything
    /// lost) starts a new generation too.
    async fn log_generation(&self) -> RepoResult<[u8; 16]> {
        self.with(|m| {
            if let Some(g) = m.generation {
                return Ok(g);
            }
            let mut g = [0u8; 16];
            getrandom::fill(&mut g).map_err(|e| RepoError::Db(e.to_string()))?;
            m.generation = Some(g);
            Ok(g)
        })
    }

    async fn set_member(
        &self,
        doc: DocId,
        member: AccountId,
        role: Option<Role>,
    ) -> RepoResult<()> {
        self.with(|m| {
            if role.is_some() && m.closed.contains(&member) {
                return Err(RepoError::Closed);
            }
            let d = m.doc_mut(doc)?;
            match role {
                Some(r) => {
                    let at = d.head;
                    d.members.insert(member, (r, at));
                }
                None => {
                    d.members.remove(&member);
                }
            }
            Ok(())
        })
    }

    async fn remove_member(
        &self,
        doc: DocId,
        member: AccountId,
        before: Option<u64>,
    ) -> RepoResult<bool> {
        self.with(|m| {
            let d = m.doc_mut(doc)?;
            if let Some((_, at)) = d.members.get(&member)
                && before.is_some_and(|b| *at >= b)
            {
                return Ok(true);
            }
            d.members.remove(&member);
            Ok(false)
        })
    }

    async fn set_role(&self, doc: DocId, member: AccountId, role: Role) -> RepoResult<bool> {
        self.with(|m| {
            let d = m.doc_mut(doc)?;
            Ok(match d.members.get_mut(&member) {
                Some((r, _)) => {
                    *r = role;
                    true
                }
                None => false,
            })
        })
    }

    async fn push_envelope(
        &self,
        to: AccountId,
        from: AccountId,
        payload: Vec<u8>,
        doc: Option<DocId>,
        caps: EnvelopeCaps,
    ) -> RepoResult<u64> {
        self.with(|m| {
            if m.closed.contains(&to) || m.closed.contains(&from) {
                return Err(RepoError::Closed);
            }
            if m.envelopes.values().filter(|(t, ..)| t == &to).count() >= caps.inbox {
                return Err(RepoError::Conflict(INBOX_FULL));
            }
            let sent: u64 = m
                .envelopes
                .values()
                .filter(|(_, f, ..)| f == &from)
                .map(|(_, _, p, _)| p.len() as u64)
                .sum();
            if sent.saturating_add(payload.len() as u64) > caps.sent_bytes {
                return Err(RepoError::Conflict(SENT_FULL));
            }
            m.next_envelope += 1;
            let id = m.next_envelope;
            m.envelopes.insert(id, (to, from, payload, doc));
            Ok(id)
        })
    }

    async fn envelopes(&self, to: AccountId) -> RepoResult<Vec<StoredEnvelope>> {
        self.with(|m| {
            Ok(m.envelopes
                .iter()
                .filter(|(_, (t, _, _, _))| t == &to)
                .map(|(id, (_, from, payload, _))| StoredEnvelope {
                    id: *id,
                    from: *from,
                    payload: payload.clone(),
                })
                .collect())
        })
    }

    async fn drop_envelope(&self, to: AccountId, id: u64) -> RepoResult<()> {
        self.with(|m| {
            if m.envelopes.get(&id).is_some_and(|(t, _, _, _)| t == &to) {
                m.envelopes.remove(&id);
            }
            Ok(())
        })
    }
}
