//! Sync without I/O. The network client feeds every server message to
//! [`Workspace::sync_handle`] and sends back whatever it returns; it calls
//! [`Workspace::sync_poll`] after local edits. Keeping the protocol logic
//! here, away from sockets, lets the tests drive two or three devices
//! through a fake server in plain synchronous code.
//!
//! What goes up is always sealed on this device first: note updates under
//! the note's key, the manifest under a key derived from the Master Key,
//! share envelopes to the recipient's public key. The server only orders
//! and relays.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use qn_crypto::{
    ContentKind, DeviceKey, EditorPass, IdentityHandover, InviteInside, KeyEpoch, NoteKey,
    PublicIdentity, RecoveryPhrase, ShareEnvelope, Signatory, Vault, VaultHeader, WrappedNoteKey,
    open_invite, piece_blob, seal_invite, split_piece, split_update,
};
use qn_sync_proto::{
    AccountId, Auth, ClientMsg, DOC_DELETED, DeviceInfo, DocId, ErrorCode, Fixed, HEADER_OLDER,
    Item, ItemKind, MANIFEST_SALT, MAX_BASE, MAX_SMALL_BLOB, OWN_ACCOUNT_CLOSED,
    OWN_ACCOUNT_DELETED, PQ_SIGNATURE_REQUIRED, PROTOCOL_VERSION, QuotaLimit, Role, SMALL_ITEM,
    ServerMsg, Sub, SubIntent, Usage, account_id, asset_salt, doc_id, doc_salt, to_hex,
};
use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;

use crate::workspace::{MANIFEST_FOLD, MANIFEST_PROJECT, MANIFEST_SCRUB};
use crate::{CoreError, Result, Workspace, now_ms};

pub(crate) mod carry;
use carry::ACCOUNT_CLOSED_HERE;
pub use carry::CarryLeft;
mod cards;
mod folds;
mod own;
pub(crate) use own::NOTE_OWN;
mod handover;
use handover::is_notice;
mod members;
use members::Decided;
mod restore;
pub(crate) use restore::{MANIFEST_FOLD_DONE, fold_done_key, removal_undone};

#[cfg(test)]
thread_local! {
    /// Tests only: makes sealing the header for linking devices fail.
    static FAIL_HEADER_SEAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How many updates one poll pushes at most; the rest go on the next poll.
const PUSH_BATCH: u32 = 256;
/// How many pages of edits one poll looks through at most.
const MAX_PUSH_PAGES: u32 = 64;
/// How many pieces of attached files are on their way at once. Each is
/// up to a mebibyte, so a few keep the line busy without filling it.
const PIECES_IN_FLIGHT: usize = 4;
/// How many pieces still to send one poll looks through at most.
const PIECE_SCAN: u32 = 64;
/// How many settles of our uploads one poll sends at most (protocol 13);
/// the rest go on the next.
const SETTLE_SCAN: u32 = 64;

const SHARE_CODE_PREFIX: &str = "qn1:";

/// Someone's public "share code": what you give a person so they can share
/// a note with you. It carries only public keys.
pub fn share_code(id: &PublicIdentity) -> String {
    let mut raw = [0u8; 64];
    raw[..32].copy_from_slice(&id.x25519);
    raw[32..].copy_from_slice(&id.ed25519);
    format!("{SHARE_CODE_PREFIX}{}", URL_SAFE_NO_PAD.encode(raw))
}

/// Reads a share code back into the public identity it carries,
/// refusing anything that is not one.
pub fn parse_share_code(code: &str) -> Result<PublicIdentity> {
    let bad = || CoreError::NotShareCode;
    let body = code
        .trim()
        .strip_prefix(SHARE_CODE_PREFIX)
        .ok_or_else(bad)?;
    let raw = URL_SAFE_NO_PAD.decode(body).map_err(|_| bad())?;
    let raw: [u8; 64] = raw.try_into().map_err(|_| bad())?;
    let mut id = PublicIdentity {
        x25519: [0; 32],
        ed25519: [0; 32],
    };
    id.x25519.copy_from_slice(&raw[..32]);
    id.ed25519.copy_from_slice(&raw[32..]);
    Ok(id)
}

/// Longest name the user can give a contact, in characters.
pub const MAX_CONTACT_NAME: usize = 60;

/// Where the removals still owed to the server are kept (in `meta`).
const PENDING_REVOKES: &str = "pending_revokes";

/// Where the server documents still to delete for good are kept (in
/// `meta`): a note erased here, and its attached files, each one its own
/// document, with the server each is on. Written in the same transaction
/// as the manifest change that drops the note (see `Workspace::erase_note`),
/// and cleared one by one as that server confirms (protocol 5), so a
/// deletion survives a closed app or a lost connection.
pub(crate) const PENDING_DELETES: &str = "pending_deletes";

/// Stores the deletions owed as [`PENDING_DELETES`] holds them (`None`:
/// nothing owed, the key goes), in `st`, which may be a transaction that
/// also stores the change they belong to.
pub(crate) fn store_pending_deletes(
    st: &qn_store::Store,
    owed: Option<&[u8]>,
) -> qn_store::Result<()> {
    match owed {
        Some(bytes) => st.set_meta(PENDING_DELETES, bytes),
        None => st.delete_meta(PENDING_DELETES),
    }
}

/// One entry of [`PENDING_DELETES`]. The server is kept with the document:
/// after a move to another server, a deletion owed to the old one is never
/// sent to the new one (which would answer that it has no such document,
/// and the request would be dropped while the old server still keeps it).
/// It goes if the vault comes back to that server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct PendingDelete {
    pub(crate) doc: [u8; 16],
    pub(crate) server: String,
    /// Waits for the index change even when deletions go first
    /// ([`SyncSession::deletes_before_index`]): a file removed on its own
    /// (or one of a note that is not ours). Its receipt could not reach
    /// our other devices, which do not follow a file's document once they
    /// hold the file, so the index change is the only way they learn it
    /// went. A note of ours goes first, with the files it takes along: its
    /// receipt drops it on the other devices. An entry kept by a version
    /// before this field reads as waiting ([`waits_behind_index`]): it
    /// cannot tell whether it was such a file, and waiting is how every
    /// deletion went then.
    #[serde(default = "waits_behind_index")]
    pub(crate) behind_index: bool,
}

/// The order an entry of [`PENDING_DELETES`] kept before
/// [`PendingDelete::behind_index`] existed goes in: behind the index
/// change, as all deletions went then, so a shared note's file queued
/// by an older version never goes before the index change that tells our
/// other devices it went.
fn waits_behind_index() -> bool {
    true
}

/// Where the shares not yet delivered are kept (in `meta`).
const PENDING_SHARES: &str = "pending_shares";
/// Meta key: our notes whose key must change because someone's role there
/// changed, or because a member's key card just arrived (see
/// [`owe_rekeys_for_member`]), each with the epoch of ours that does it
/// once one is queued. Saved with the role change or the card, and cleared
/// only when the server stores that epoch: a key change that fails, or
/// that loses to another device's epoch (which may still hold the old
/// editor's pass, or the key sealed the classic way), is made again.
const ROLE_REKEYS: &str = "role_rekeys";

/// One entry of [`ROLE_REKEYS`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct RoleRekey {
    note_id: String,
    epoch: Option<[u8; 16]>,
    /// After our epoch lost: the winner's version, whose epoch must be
    /// read here before the key changes again on top of it (trying the
    /// same version again would only lose again).
    #[serde(default)]
    after: Option<u32>,
}

/// `all` with each note of `notes` owing a key change with no epoch yet:
/// an entry already there for it is replaced, so a key change on its way
/// (made before the reason for this one) is made again.
fn with_rekeys_owed(
    mut all: Vec<RoleRekey>,
    notes: impl IntoIterator<Item = String>,
) -> Vec<RoleRekey> {
    for note_id in notes {
        all.retain(|r| r.note_id != note_id);
        all.push(RoleRekey {
            note_id,
            epoch: None,
            after: None,
        });
    }
    all
}

/// Owes, through `st` (inside the caller's transaction, the one that pins
/// the card), a key change on each of our notes where `account` is a
/// member: their key card was just pinned, so every key of those notes
/// they hold went to them the classic way (see [`Workspace::rotate`]), and
/// the next one, made by the poll (`role_rekeys_owed`), reaches them with
/// ML-KEM-1024 too. With `editors_only` (a card from before ML-DSA that
/// now carries their ML-DSA key), only the notes where they edit and that
/// take edits signed with both keys: their pass there carries no ML-DSA
/// key of theirs, so a reader without their card checks their edits with
/// Ed25519 alone (the limit of ML-DSA part c3); the new key's pass carries
/// it, and every reader checks both signatures.
/// Returns how many notes owe one now.
fn owe_rekeys_for_member(
    st: &qn_store::Store,
    account: &[u8; 16],
    editors_only: bool,
) -> qn_store::Result<usize> {
    let mut notes = Vec::new();
    for (note_id, role) in st.our_notes_with_member(account)? {
        if editors_only
            && (role == "reader"
                || st
                    .meta(&format!("{}{note_id}", crate::edits::EDITS_PQ_FROM))?
                    .is_none())
        {
            continue;
        }
        notes.push(note_id);
    }
    if notes.is_empty() {
        return Ok(0);
    }
    let bad = |e: serde_json::Error| qn_store::StoreError::Invalid(e.to_string());
    let all = match st.meta(ROLE_REKEYS)? {
        Some(bytes) => serde_json::from_slice(&bytes).map_err(bad)?,
        None => Vec::new(),
    };
    let n = notes.len();
    let all = with_rekeys_owed(all, notes);
    st.set_meta(ROLE_REKEYS, &serde_json::to_vec(&all).map_err(bad)?)?;
    Ok(n)
}

/// Set (in `meta`) while the vault moves to another sync server, until
/// every step of the move is done (see `Workspace::finish_server_move`).
const SYNC_MOVING: &str = "sync_moving";

/// Meta key prefix: the outbox id of the epoch that announces, on a new
/// server, a key this device already held (see `restart_on_new_server`).
/// Turning that epoch back must not forget the key: it is not a candidate
/// made for a key change, it is the key the note already uses.
const EPOCH_REUSED: &str = "epoch_reused:";
/// What follows a note's [`EPOCH_REUSED`] key in the marks of the steps
/// that announce older keys we held, one version each, when a server that
/// came back from a backup knows fewer of the note's keys than we do (see
/// `Workspace::climb_epochs`): `epoch_reused:{note}@{version}`.
const REUSED_STEP: char = '@';
/// Meta key: the manifest's document (16 bytes) and the newest place in its
/// log the server gave a change of ours (8 bytes, big-endian). A fold of
/// the server's copy waits until this device has read that far, so the
/// base takes our own changes in too (see `Workspace::manifest_fold_owed`).
pub(crate) const MANIFEST_PUSHED: &str = "manifest_pushed";
/// Meta key: the manifest's document (16 bytes) and the places in its log,
/// past this device's cursor, that the server gave changes of ours (8 bytes
/// each, big-endian, in order). The server never sends a device its own
/// changes, so when another device's change lands before one of ours and
/// reaches us after our answer, the cursor steps over ours from this list
/// once it reaches them (see `Workspace::manifest_skip_own`).
pub(crate) const MANIFEST_OWN: &str = "manifest_own";
/// The most places of our own changes past the cursor kept for one
/// document ([`MANIFEST_OWN`], [`NOTE_OWN`]). Each leaves once the
/// cursor passes it, so the list stays short; past this many the oldest
/// goes, and the cursor waits at it until a later read moves it on.
const OWN_PLACES_MAX: usize = 4096;
/// Set (in `meta`) after the vault's keys changed, until the old account's
/// sync state is forgotten and everything the vault holds is queued for
/// the new account (see `Workspace::finish_account_move`).
pub(crate) const ACCOUNT_MOVING: &str = "account_moving";
/// What closing the old account takes after the vault's keys changed (an
/// [`AccountClose`]), made while the old identity was still at hand and
/// kept until the server confirms the account is closed.
pub(crate) const ACCOUNT_CLOSE: &str = "account_close";
/// The old identity's handover to the new one (an [`IdentityHandover`]),
/// made during the change of keys of a vault that syncs. Every invite this
/// vault seals afterwards carries it, so the people on its notes follow
/// them to the new account (see `sync/handover.rs`).
pub(crate) const IDENTITY_HANDOVER: &str = "identity_handover";

/// Everything a session needs to log in as the old account one last time
/// and close it: its public identity, a device key made only for that
/// login with the old identity's certificate for it, and the old
/// identity's signature on the request. None of it can sign anything else
/// in the old identity's name.
///
/// The key is a new one, not this device's: another device may have
/// revoked this one while it was offline, and a revoked key never logs in
/// again, which would leave the close stuck for good. A fresh key gives no
/// power the old identity did not already have (it could certify any
/// device), and the close ends the account it logs in to.
#[derive(Serialize, Deserialize, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub(crate) struct AccountClose {
    #[zeroize(skip)]
    identity: PublicIdentity,
    /// The closing login's secret key, wiped when the record is dropped.
    /// A fixed array, so reading it back never grows a buffer that would
    /// leave pieces of the key in freed memory.
    device: [u8; 32],
    #[zeroize(skip)]
    cert: Vec<u8>,
    #[zeroize(skip)]
    signature: Vec<u8>,
    /// The old identity's ML-DSA-87 signatures over the same certificate
    /// and close request (protocol 9), which the server requires once it
    /// pinned the old account's ML-DSA key. Empty in a record written
    /// before v0.9.54, which then cannot close a pinned account (see
    /// `Workspace::old_account_left_open`).
    #[zeroize(skip)]
    #[serde(default)]
    cert_pq: Vec<u8>,
    #[zeroize(skip)]
    #[serde(default)]
    signature_pq: Vec<u8>,
}

impl AccountClose {
    /// The stored device certificate, refusing a damaged record.
    fn cert(&self) -> Result<[u8; 64]> {
        self.cert
            .as_slice()
            .try_into()
            .map_err(|_| CoreError::Invalid("damaged account close record".into()))
    }

    /// The stored signature on the close request, refusing a damaged record.
    fn signature(&self) -> Result<[u8; 64]> {
        self.signature
            .as_slice()
            .try_into()
            .map_err(|_| CoreError::Invalid("damaged account close record".into()))
    }
}

/// Set when a move to another server took people off notes whose newest
/// key's epoch had not been read here (see
/// [`Workspace::left_out_before_move`]); the person is told at the next
/// connection.
/// Meta key prefix: the newest key epoch of each note read here (see
/// [`Workspace::epoch_read`]), `epoch_read:{note}`. Cleared with the rest
/// of a server's state on a move (`Store::clear_sync_state`, which names
/// the same prefix), kept across a restore of the same server.
const EPOCH_READ: &str = "epoch_read:";
/// Meta key prefix: a note whose announcement of a key we already held
/// (sent again after a restore) the server turned back, `epoch_turned_back:
/// {note}`, holding that key's version. The restored log holds another
/// epoch for it, which this device has not read yet: until it does (or the
/// server stores one of ours at that version or later), the note's edits
/// wait, since the key in use here may not be the one the log names, and
/// the log's may still hand the key to someone removed here (CodeRabbit on
/// PR 100). Cleared with the rest of a server's state on a move.
const EPOCH_TURNED_BACK: &str = "epoch_turned_back:";
/// Meta key prefix: a note whose newest key epoch hands the key to someone
/// this device knows only through a share of ours still waiting on the
/// server's answer, while someone removed with no share code could be
/// behind that key (`epoch_awaits_share:{note}`, holding the epoch's
/// version and its recipients' keys). Until no such share is left, the
/// note's edits wait; then the check runs again on the same recipients:
/// granted, the share vouches for them; refused, the key counts as handed
/// to the codeless removal and changes again (CodeRabbit on PR 100).
/// Cleared with the rest of a server's state on a move.
const EPOCH_AWAITS_SHARE: &str = "epoch_awaits_share:";

/// Meta key prefix: where in each note's log this device saw each of the
/// note's key epochs (`epoch_logged:{note}:{version, 8 hex digits}`, the
/// log position, see [`Workspace::log_epoch`]), so a removal owed after a
/// restore can name the place of the key that left the person out on a
/// later connection too. Cleared with
/// the rest of a server's state on a move or a restore
/// (`Store::clear_sync_state`, which names the same prefix): a log that
/// came back from a backup numbers its entries again.
const EPOCH_LOGGED: &str = "epoch_logged:";

const MOVE_LEFT_OUT: &str = "move_left_out";

/// The values of [`MOVE_LEFT_OUT`]: who took the people off, a move to
/// another server or a server that came back from a backup.
const LEFT_OUT_BY_MOVE: &[u8] = b"1";
const LEFT_OUT_BY_RESTORE: &[u8] = b"restore";

/// What the app says when an old account could not be closed because its
/// close record predates the ML-DSA-87 signatures (see
/// `Workspace::old_account_left_open`).
pub const OLD_ACCOUNT_LEFT_OPEN: &str = "the old account on the sync server could not be closed: its keys were changed before v0.9.54 and the server now requires a signature only the old keys could make; it stays open there with what was sealed before, and the next connection logs in as the new account";

/// What the app says when the server refused the old identity's own
/// ML-DSA-87 signature on closing: the key it pinned for the old account is
/// not the old identity's (see `Workspace::old_account_left_open`).
pub const OLD_ACCOUNT_KEY_FOREIGN: &str = "the old account on the sync server could not be closed: the server refused the old keys' own ML-DSA-87 signature, so the key it holds for that account is someone else's; the old account stays open there with what was sealed before, and the next connection logs in as the new account";

/// Meta key: this device moved to new keys but the old account stayed open
/// on the sync server (`Workspace::old_account_left_open`). Holds which
/// case, and stays until the person dismisses the notice, so a reconnect
/// that clears the error never hides it.
const OLD_ACCOUNT_NOTICE: &str = "old_account_notice";

/// Why the old account stayed open on the sync server after a change of
/// keys, kept until the person dismisses it
/// ([`Workspace::old_account_notice`]). Analogy: a note on the fridge
/// saying the old flat was never handed back, which stays there after the
/// phone line comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OldAccountNotice {
    /// The close record was made before v0.9.54, and the server asked for
    /// the second signature it could not carry ([`OLD_ACCOUNT_LEFT_OPEN`]).
    LeftOpen,
    /// The server refused the old keys' own ML-DSA-87 signature
    /// ([`OLD_ACCOUNT_KEY_FOREIGN`]).
    KeyForeign,
}

impl OldAccountNotice {
    /// How the notice is written in the vault.
    fn as_bytes(self) -> &'static [u8] {
        match self {
            Self::LeftOpen => b"left_open",
            Self::KeyForeign => b"key_foreign",
        }
    }
}

/// Room reserved for a written [`AccountClose`] record, at least twice its
/// size (about 33 KiB since v0.9.54: two ML-DSA-87 signatures of 4627
/// bytes, written as JSON numbers).
const CLOSE_RECORD_ROOM: usize = 128 * 1024;

/// What a key epoch of one note must show to be taken (ML-DSA part b).
///
/// Analogy: once a notary started stamping their deeds with a second,
/// forgery-proof seal, a deed dated after the first double-sealed one that
/// shows only the old seal is a fake. The older deeds, stamped before the
/// notary got the new seal, stay good with the old one alone.
///
/// In the code: an epoch at version `pq_seen` or above must carry the
/// owner's ML-DSA signature, once one was taken (`pq_seen > 0`); an older
/// one is checked with Ed25519 alone unless it carries an ML-DSA signature,
/// which must then hold. `pq_seen` is the earliest version this device has
/// seen double-sealed: the first epoch it checked with the owner's ML-DSA
/// signature, or, on the owner's own devices, the first key change they
/// made after updating, once the server stored it. A first post-update key
/// change whose second seal was torn off before this device read it looks
/// exactly like one from before the update, so it passes on Ed25519 alone;
/// from the first double-sealed epoch this device sees, the rule holds.
struct EpochRule {
    /// The note's owner, as the vault has it (we, for our own notes).
    owner: AccountId,
    /// The owner's ML-DSA-87 key, when known (see `Workspace::account_dsa`).
    dsa: Option<qn_crypto::DsaKey>,
    /// See `Workspace::epoch_pq_seen`.
    pq_seen: u32,
}

/// A key epoch that passed [`Workspace::check_epoch`], and whether its
/// ML-DSA signature was checked with it (it may then lower the note's
/// `epoch_pq` mark to its version).
struct CheckedEpoch {
    epoch: KeyEpoch,
    pq_checked: bool,
}

/// An opened share: the envelope (its `note_id` filled in from the sealed
/// part), the note's key, its kind and title, and the signed context.
type OpenedShare = (SharePayload, NoteKey, ShareMeta, ShareContext);

/// The value of an [`EPOCH_AWAITS_SHARE`] mark: the epoch's version (4
/// bytes, big-endian), then its recipients' X25519 keys, 32 bytes each,
/// sorted so the same epoch always writes the same bytes.
fn awaits_share_bytes(version: u32, kept: &HashSet<[u8; 32]>) -> Vec<u8> {
    let mut keys: Vec<&[u8; 32]> = kept.iter().collect();
    keys.sort();
    let mut bytes = version.to_be_bytes().to_vec();
    for k in keys {
        bytes.extend_from_slice(k);
    }
    bytes
}

/// Reads back what [`awaits_share_bytes`] wrote, or nothing for a value of
/// the wrong length.
fn awaits_share_parts(bytes: &[u8]) -> Option<(u32, HashSet<[u8; 32]>)> {
    let (version, keys) = bytes.split_first_chunk::<4>()?;
    let (kept, rest) = keys.as_chunks::<32>();
    rest.is_empty()
        .then(|| (u32::from_be_bytes(*version), kept.iter().copied().collect()))
}

/// People taken off our notes before a move, and the shares still on their
/// way that are left (`None`: none).
#[derive(Default)]
struct LeftOut {
    /// `(note, account, the key version they are left out of)`.
    members: Vec<(String, [u8; 16], u32)>,
    shares: Option<Vec<u8>>,
}

/// Takes the people in `left_out` off, inside the caller's transaction:
/// off the member list, with their shares on their way, kept out by
/// `marks` (see `Workspace::left_out_marks`), and the person told at the
/// next connection why (`by`, a value of [`MOVE_LEFT_OUT`]). Nothing when
/// nobody is left out.
fn store_left_out(
    st: &qn_store::Store,
    left_out: &LeftOut,
    marks: &[(String, Vec<u8>)],
    by: &[u8],
) -> qn_store::Result<()> {
    if left_out.members.is_empty() {
        return Ok(());
    }
    for (note_id, account, _) in &left_out.members {
        st.remove_member(note_id, account)?;
    }
    for (key, value) in marks {
        st.set_meta(key, value)?;
    }
    match &left_out.shares {
        Some(bytes) => st.set_meta(PENDING_SHARES, bytes)?,
        None => st.delete_meta(PENDING_SHARES)?,
    }
    st.set_meta(MOVE_LEFT_OUT, by)
}

/// A share on its way. The grant goes first, naming the key version it
/// hands over; the envelope with that key goes only once the server granted
/// access, so a grant the server turns back (another device of ours stored
/// a newer key in the meantime) never leaves the person with a key that no
/// longer opens the note. Kept on disk until the server stored the
/// envelope, and sent again on every connection until then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct PendingShare {
    doc: [u8; 16],
    member: [u8; 16],
    note_id: String,
    role: Role,
    key_version: u32,
    payload: Vec<u8>,
    /// Was the person already a member before this share?
    was_member: bool,
    granted: bool,
    /// Random, echoed by the server in `Granted`, `GrantStale`, `Sent` and
    /// `EnvelopeStale`, so a reply finds the very share it answers even
    /// when another share to the same person replaced it meanwhile.
    #[serde(default)]
    nonce: u64,
    /// Their role before this share, if they were a member: restored when
    /// the server turns the share back.
    #[serde(default)]
    prev_role: Option<Role>,
    /// Their share code, to seal the envelope again under a newer key.
    #[serde(default)]
    code: String,
    /// The server turned the envelope back for this newer key: it goes
    /// again, sealed under that key, once the key is here.
    #[serde(default)]
    reseal_for: Option<u32>,
    /// Earlier grants to the same person that this share replaced (or
    /// that it made before being sealed again under a newer key) while
    /// their answer was still on its way: the server may yet grant one. A
    /// `Granted` for one makes its role what the server holds, so a
    /// refusal of this share leaves them with it; a refusal of one changes
    /// nothing.
    #[serde(default)]
    superseded: Vec<Superseded>,
    /// The key version whose share the manifest already records for
    /// them (finding 15): a share sealed again under a newer key records
    /// that one once its envelope goes through.
    #[serde(default)]
    recorded: Option<u32>,
    /// The `seq` the grant was recorded under, kept by the later record
    /// under a newer key (see `record_member_added_seq`).
    #[serde(default)]
    recorded_seq: Option<u64>,
    /// The invite could not carry every older key of the note (see
    /// [`Workspace::share_note`]): the note's history on the server is
    /// folded first, under the key the invite hands over, and the grant
    /// waits for the server's `Compacted`. Kept on disk, so a fold the
    /// server turned down or a connection that dropped before the answer
    /// never lets the grant go alone; it is asked again on the next
    /// connection.
    #[serde(default)]
    fold: bool,
    /// Did the person hold the note's keys before this share? Not the same
    /// as `was_member`: the server may list them (a grant went through)
    /// while no envelope reached them yet, and then an invite that leaves
    /// older keys out still folds the history first. `None` on a share
    /// written before v0.9.53, where `was_member` stands in.
    #[serde(default)]
    keys_held: Option<bool>,
}

impl PendingShare {
    /// A share to `member` of note `note_id` (document `doc`) waiting for
    /// its grant (`nonce`), with no envelope, for tests.
    #[cfg(test)]
    fn for_tests(note_id: &str, doc: [u8; 16], member: [u8; 16], nonce: u64) -> Self {
        Self {
            doc,
            member,
            note_id: note_id.to_owned(),
            role: Role::Editor,
            key_version: 1,
            payload: vec![],
            was_member: false,
            granted: false,
            nonce,
            prev_role: None,
            code: String::new(),
            reseal_for: None,
            superseded: vec![],
            recorded: None,
            recorded_seq: None,
            fold: false,
            keys_held: None,
        }
    }

    /// Whether the person already holds the note's keys, so an invite
    /// that leaves older ones out needs no fold (see `keys_held`).
    fn holds_keys(&self) -> bool {
        self.keys_held.unwrap_or(self.was_member)
    }
}

/// A grant a share replaced before the server answered it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Superseded {
    nonce: u64,
    role: Role,
    key_version: u32,
}

/// The grants of share `p`: those it replaced that are still unanswered
/// and name its key (asked again on a new connection, whose server answers
/// them in order; one under an older key would only be turned back, and
/// stays listed for a late answer), then its own.
fn grants_of(p: &PendingShare) -> Vec<ClientMsg> {
    p.superseded
        .iter()
        .filter(|e| e.key_version >= p.key_version)
        .map(|e| ClientMsg::Grant {
            doc: Fixed(p.doc),
            member: Fixed(p.member),
            role: e.role,
            key_version: Some(e.key_version),
            nonce: e.nonce,
        })
        .chain(std::iter::once(grant_msg(p)))
        .collect()
}

/// The message that asks the server to give a member access to a note.
fn grant_msg(p: &PendingShare) -> ClientMsg {
    ClientMsg::Grant {
        doc: Fixed(p.doc),
        member: Fixed(p.member),
        role: p.role,
        key_version: Some(p.key_version),
        nonce: p.nonce,
    }
}

/// The message that sends a member the sealed key of a note.
fn envelope_msg(p: &PendingShare) -> ClientMsg {
    ClientMsg::SendEnvelope {
        to: Fixed(p.member),
        payload: ByteBuf::from(p.payload.clone()),
        nonce: p.nonce,
        doc: Some(Fixed(p.doc)),
        key_version: Some(p.key_version),
    }
}

/// A nonce for a share: random, never 0 (0 means "none").
fn share_nonce() -> Result<u64> {
    let raw: [u8; 8] = qn_crypto::random_bytes()?;
    Ok(u64::from_le_bytes(raw).max(1))
}

/// A removal the server has not confirmed yet. The `Revoke` goes out only
/// once the server has stored the key epoch that leaves the removed member
/// out (`epoch_stored`), so from the moment the removal lands the server
/// already turns back edits under the old key. It is kept on disk until the
/// server answers `Revoked`, and sent again on every connection until then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct PendingRevoke {
    epoch: [u8; 16],
    doc: [u8; 16],
    member: [u8; 16],
    epoch_stored: bool,
    /// Where the server stored the epoch in the note's log. The removal
    /// carries it, so it takes off only a grant made before that point: a
    /// share another device of ours made after the epoch stays.
    #[serde(default)]
    epoch_seq: Option<u64>,
    /// The server turned the epoch back: another device of ours stored the
    /// epoch for that version first, and the newest is now this one. Once
    /// that key is here, the key changes again (one version up, built on
    /// the winner) and the removal waits on that new epoch.
    #[serde(default)]
    rotate_after: Option<u32>,
}

/// The server account id of a public identity.
pub(crate) fn account_of(id: &PublicIdentity) -> AccountId {
    account_id(&id.x25519, &id.ed25519)
}

/// Where this vault syncs, as stored in the (encrypted) database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SyncConfig {
    pub server: String,
}

/// A share waiting in this account's inbox, opened and checked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IncomingShare {
    pub id: u64,
    pub title: String,
    pub kind: String,
    pub from_code: String,
    /// Compare this with the sender out of band (a call, in person).
    pub from_fingerprint: String,
    /// `"editor"` or `"reader"`, as the owner chose.
    pub role: String,
    /// We have dealt with this person before (trust on first use).
    pub known_sender: bool,
    /// We compared their fingerprint and marked them verified.
    pub verified_sender: bool,
    /// The name the user gave this person, or empty.
    pub from_name: String,
    /// For an invite to a note this vault already has, from its owner's
    /// new identity after they changed their keys: the old identity's
    /// share code. Accepting moves the note to the new identity; compare
    /// the new fingerprint with them first.
    pub moved_from_code: Option<String>,
    /// The name the user gave the old identity, or empty.
    pub moved_from_name: String,
    /// Another invite says the same old identity moved somewhere else:
    /// one of the two was not made by the person. Neither can be
    /// accepted until the user, after comparing fingerprints, declines
    /// the wrong one.
    pub move_disputed: bool,
}

/// Someone on our notes changed their vault's keys and says so: their old
/// identity hands over to the new one (both signed). Accepting takes the
/// old identity off each of our notes it is on (the note moves to a new
/// key) and shares those notes again with the new one, with the same role.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IncomingHandover {
    pub id: u64,
    /// The new identity's share code.
    pub from_code: String,
    /// Compare this with the person out of band before accepting.
    pub from_fingerprint: String,
    /// The old identity's share code, the one on our notes.
    pub moved_from_code: String,
    /// The name the user gave the old identity, or empty.
    pub moved_from_name: String,
    /// The titles of our notes the old identity is on.
    pub notes: Vec<String>,
    /// Another notice or invite says the same old identity moved
    /// somewhere else: neither can be accepted until the user declines the
    /// wrong one.
    pub disputed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Member {
    pub code: String,
    pub fingerprint: String,
    pub role: String,
    /// The name the user gave this person, or empty.
    pub name: String,
    /// The invite is waiting for this person's ML-KEM card: they have not
    /// opened the updated app since sync protocol 7 (entrega 8b).
    pub waiting: bool,
}

/// Someone we shared with or got a share from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Contact {
    pub code: String,
    pub fingerprint: String,
    pub first_seen: i64,
    pub verified: bool,
    /// Given by the user, kept only in this vault, never sent.
    pub name: String,
}

/// One device of this account, as the server lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DeviceView {
    /// The device's public key, hex.
    pub id: String,
    pub created_at: i64,
    pub last_seen: i64,
    pub revoked: bool,
    pub this_device: bool,
    /// False for a device the server listed here before and no longer
    /// lists (it came back from a backup taken before the device joined).
    /// It can still be revoked: the server keeps a revocation for a device
    /// it does not know, and refuses that device from then on.
    pub on_server: bool,
}

/// Signed inside the share envelope: what the owner grants, and an id so a
/// replayed invite is recognised.
#[derive(Serialize, Deserialize)]
struct ShareContext {
    role: String,
    envelope_id: String,
    issued_at: i64,
    /// From which key version the note takes only signed edits, as the
    /// owner knows it (see `edits.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signed_from: Option<u32>,
    /// From which key version the note takes only edits signed with both
    /// keys (ML-DSA part c3), as the owner knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edits_pq_from: Option<u32>,
    /// For an editor: the owner's pass for the key handed over, hex (a
    /// hybrid pass since v0.9.55, vouching for the editor's ML-DSA key
    /// when the owner knows it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pass: Option<String>,
    /// The owner's old identity handing over to the one that sealed this
    /// invite, after the owner changed their vault's keys: lets a note
    /// already shared under the old identity follow it to the new account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    handover: Option<IdentityHandover>,
}

/// The name a role is stored and sent under.
fn role_name(role: Role) -> &'static str {
    match role {
        Role::Editor => "editor",
        Role::Reader => "reader",
    }
}

/// The role a stored name stands for; anything but "reader" is editor.
fn role_of(name: &str) -> Role {
    if name == "reader" {
        Role::Reader
    } else {
        Role::Editor
    }
}

/// What the envelope payload carries: the sealed key, plus the note's kind
/// and title sealed under that same key so the server learns neither, and
/// the note's older keys sealed under it too: what was written before a key
/// change is the note's history, and someone shared after the change needs
/// it to read the note at all. An invite from an older app carries none.
#[derive(Serialize, Deserialize)]
struct SharePayload {
    envelope: ShareEnvelope,
    #[serde(with = "serde_bytes")]
    meta: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    older: Vec<OlderKey>,
}

/// One older version of the note's key, sealed under the key the envelope
/// carries (see [`NoteKey::seal_older`]).
#[derive(Serialize, Deserialize)]
struct OlderKey {
    version: u32,
    #[serde(with = "serde_bytes")]
    sealed: Vec<u8>,
}

/// The most older keys an invite may carry. A note changes key once per
/// removal; an invite past this is refused rather than read.
const MAX_OLDER_KEYS: usize = 4096;

/// What `,"older":[]` adds to the payload: the field and its brackets.
const OLDER_FIELD: usize = r#","older":[]"#.len();

#[derive(Serialize, Deserialize)]
struct ShareMeta {
    kind: String,
    title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Manifest,
    Note(String),
    /// An attached file, by its id: one document per file, holding its
    /// sealed pieces.
    Attachment(String),
}

/// A document this account follows: its id, what it holds, the salt it is
/// subscribed with when it is ours, and why it is followed (protocol 13).
type Followed = (DocId, Target, Option<qn_sync_proto::Salt>, SubIntent);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    AwaitChallenge,
    AwaitWelcome,
    Ready,
    /// Logged in as the old account to close it, after the vault's keys
    /// changed: waiting for the server's welcome.
    ClosingAwaitWelcome,
    /// The close was sent: waiting for the server to confirm.
    Closing,
}

/// A request the server turned down.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Refusal {
    /// Why, as the window's phrases name it ("not_found").
    pub code: &'static str,
    /// The same words as in [`SyncChanges::errors`].
    pub text: String,
}

/// What changed during a call, for the UI to refresh.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SyncChanges {
    /// Notes whose content changed.
    pub notes: BTreeSet<String>,
    /// Folders, note list, pins or trash changed.
    pub tree: bool,
    /// The inbox of incoming shares changed.
    pub shares: bool,
    /// Errors the server reported, in plain words.
    pub errors: Vec<String>,
    /// Which of `errors` are the server turning a request down, each with
    /// its code, so the window can say it in the person's language.
    pub refusals: Vec<Refusal>,
    /// This account's devices, when the server just listed them.
    pub devices: Option<Vec<DeviceView>>,
    /// What this account keeps on the server and sent today, against its
    /// ceilings, when the server just said (protocol 12).
    pub usage: Option<Usage>,
    /// Notes whose attached files changed (one came, or was removed).
    pub attachments: BTreeSet<String>,
    /// Notes with a file on its way here that moved on (a piece came) or
    /// had its upload left unfinished, or taken up again (protocol 13).
    /// Only the note's row of attachments reads again: what is kept did
    /// not change.
    pub incoming: BTreeSet<String>,
    /// The server just said this device's own account is closed (another
    /// device changed the vault's keys): the screen offers joining the new
    /// keys at once, though the connection only says it dropped.
    pub account_closed: bool,
    /// The server just said this device's account is deleted (protocol 23):
    /// in answer to [`Workspace::delete_account`], or at login, when it was
    /// deleted before (from here or from another device).
    pub account_deleted: Option<AccountDeleted>,
    /// The server turned this device's request to delete the account down,
    /// in plain words; nothing was deleted.
    pub account_delete_refused: Option<String>,
}

/// The server's word that this device's account is deleted (protocol 23).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct AccountDeleted {
    /// What it deleted, when it answers this session's own request; `None`
    /// when it only refused a login for an account deleted before.
    pub deleted: Option<DeletedOnServer>,
}

/// What the server deleted with an account, as it counted it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct DeletedOnServer {
    /// The account's own notes (documents), with their history.
    pub notes: u64,
    /// The account's devices.
    pub devices: u64,
    /// Invites and handovers it sent that were still waiting.
    pub invites: u64,
}

impl SyncChanges {
    /// Whether this round of sync changed nothing the app needs to show.
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
            && !self.tree
            && !self.shares
            && self.errors.is_empty()
            && self.devices.is_none()
            && self.usage.is_none()
            && self.attachments.is_empty()
            && self.incoming.is_empty()
            && !self.account_closed
            && self.account_deleted.is_none()
            && self.account_delete_refused.is_none()
    }
}

/// A fold of a note on its way to the server: the id of the update it
/// carries, and the history request it pays (note id and request number),
/// if a history fold.
type FoldInFlight = ([u8; 16], Option<(String, u64)>);

/// How long sending stays paused after the server said the account is
/// full, before this connection tries again (ms). The server confirming
/// the deletion of a document in the full account lifts that account's
/// pause at once; a pause for the day always waits its time.
const QUOTA_RETRY_MS: i64 = 15 * 60 * 1000;

/// Sending held back because the server turned an item away for one of the
/// account's ceilings (protocol 12): until `until` (ms), large items wait
/// (pieces of attached files), and with `all` every change of content
/// waits too. Key changes always go: the server never refuses them for
/// space, and taking a member out must not wait.
///
/// > Analogy: a full suitcase. You stop packing the big things first; only
/// > when even socks no longer fit do you stop packing altogether, until
/// > something comes out.
///
/// With `folds`, folds of notes wait too: one was turned back for space,
/// and stays owed until the pause ends.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
struct QuotaPause {
    all: bool,
    folds: bool,
    until: i64,
}

/// Whose ceiling a [`QuotaPause`] is about. Space and items are counted
/// against a document's owner, so a full owner holds back only changes to
/// that owner's documents (a person whose share lives in a full account
/// still syncs their own notes). The day's allowance is counted against
/// whoever writes, so it holds back everything this device sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
enum PauseFor {
    Owner([u8; 16]),
    Day,
}

/// How long the person is told at most once that the server is full,
/// across connections (ms): a connection that drops and comes back must
/// not repeat it every few seconds.
const QUOTA_SAID_EVERY_MS: i64 = 60 * 60 * 1000;

/// Store key: when the person was last told that the server is full (ms).
const QUOTA_SAID_AT: &str = "sync_quota_said_at";

/// Store key: the [`QuotaPause`]s standing, with the server they are
/// about ([`SavedPauses`]), so a connection that drops and comes back
/// keeps waiting instead of knocking again at once.
const QUOTA_PAUSES: &str = "sync_quota_pauses";

/// The pauses kept in the store across connections ([`QUOTA_PAUSES`]).
/// They are about one server: another one starts without them. They are
/// also about one account: a move to a new account, on this server or
/// another, drops them with the rest of the sync state
/// (`Store::clear_sync_state`).
#[derive(Serialize, Deserialize)]
struct SavedPauses {
    server: String,
    pauses: Vec<(PauseFor, QuotaPause)>,
}

/// One connection's worth of sync state. Start a new one per connection.
pub struct SyncSession {
    phase: Phase,
    targets: HashMap<DocId, Target>,
    in_flight: HashSet<[u8; 16]>,
    /// Pieces of attached files on their way, by update id.
    pieces: HashMap<[u8; 16], (String, u32)>,
    /// Documents waiting for a key this device does not have yet. They are
    /// followed again once a key arrives (manifest or key epoch).
    parked: HashSet<DocId>,
    /// Subscriptions sent and not answered yet, oldest first, each with
    /// the count of [`SyncSession::unpark`] calls when it went out and the
    /// place in the log it asked to read from (its `since`). The server
    /// answers them in the order they went, so the front is the one an
    /// answer is for, and an answer with more behind it is for a
    /// subscription a newer one replaced (see
    /// [`SyncSession::subscription_answered`]).
    subscribing: HashMap<DocId, VecDeque<Subscribing>>,
    /// Notes followed again from the start of their log (older keys came
    /// in), until that subscription is answered: a live update before then
    /// was sent to the subscription before it. Taking that subscription
    /// back unsent ([`SyncSession::release`]) leaves the note here, so the
    /// next poll's subscription reads from the start in its place.
    rereading: HashSet<DocId>,
    /// How many times parked documents were followed again.
    unparks: u64,
    /// Documents whose log this session has read up to the head the server
    /// gave when following them. A note's edits wait for it: a key epoch
    /// travels in the note's own log, so an edit sealed before reading the
    /// log could use a key that a removed member still holds.
    caught_up: HashSet<DocId>,
    /// Notes whose edit the server turned back as sealed under an older key
    /// than the note's newest, with that version. Their edits wait until
    /// this device holds that key (its epoch is in the log, on its way).
    awaiting_key: HashMap<DocId, u32>,
    /// Our key epochs on their way, by update id: the note and the version
    /// they announce, so the `Ack` records the version as announced.
    epochs_in_flight: HashMap<[u8; 16], (String, u32)>,
    /// Deletions sent on this connection and not answered yet
    /// ([`Workspace::deletes_owed`]).
    deleting: HashSet<DocId>,
    /// This connection asked the server to delete the account
    /// ([`Workspace::delete_account`]) and the answer has not come.
    deleting_account: bool,
    /// Settles of our files' documents sent on this connection (protocol
    /// 13, [`Workspace::settles_owed`]), by document: the file and the
    /// emptied head the settle named. Each goes once a connection.
    settling: HashMap<DocId, (String, u64)>,
    /// The newest head the server said it emptied each document at on this
    /// connection (protocol 13). An `Ack` at or below it is for a piece
    /// that went before the emptying, so it is gone: the piece is not
    /// marked as on the server, and goes again.
    reaped: HashMap<DocId, u64>,
    /// The emptied head each settle the server took on this connection
    /// named (protocol 13). A live notice of that same emptying can still
    /// arrive after the answer (it travels apart from it): it is old news,
    /// and the file is not sent again for it.
    settled: HashMap<DocId, u64>,
    /// Shares whose grant this session holds back, by nonce, until no key
    /// change of ours is queued for the note and its newest key's epoch is
    /// read here (see [`Workspace::grant_ready`]).
    grants_held: HashSet<u64>,
    /// Notes whose fold for a share (see `PendingShare::fold`) went on
    /// this connection: not sent again until the next one, whether the
    /// server answers `Compacted` or turns it down.
    folds_sent: HashSet<DocId>,
    /// Folds of our notes' history on their way on this connection, by
    /// document: the fold's update id and, for a history fold (see
    /// [`crate::history`]), the note and the number of the request it
    /// pays. Every fold is here from the moment it goes until the server
    /// answers it, whoever made it (a poll, a share, the person), and no
    /// other fold of the note goes meanwhile (see
    /// [`Workspace::compact_note`]): the server's `Compacted` names no
    /// update, so only one fold a note at a time tells which request it
    /// answers. One the server turns down for another reason than its size
    /// or a newer key stays here until the connection ends: no fold of
    /// that note goes before, and a debt it would have paid stays owed.
    folds_in_flight: HashMap<DocId, FoldInFlight>,
    /// Role changes this session holds back, by nonce, while a share to
    /// the same person on the same note waits for the server's answer to
    /// its grant (see [`Workspace::roles_released`]).
    roles_held: HashSet<u64>,
    /// Notices of our change of keys sent in this session, by nonce: each
    /// goes once per session (see [`Workspace::notices_owed`]).
    notices_sent: HashSet<u64>,
    /// The generations of the vault's header sent on this connection that
    /// no answer has been matched to yet, oldest first
    /// ([`Workspace::header_owed`]). The server answers only a refusal, and
    /// answers on a connection come in the order sent, so the n-th refusal
    /// is for the n-th of these or a later one: taking the oldest never
    /// marks a generation newer than the one refused.
    headers_unanswered: VecDeque<u64>,
    /// Whether the files whose pieces were all here when the session began
    /// have been looked at (a step that stopped before keeping them, or a
    /// note that came since).
    inbox_checked: bool,
    /// A document was just read to its end, so work that waited for it
    /// (an edit, a carried note, the subscriptions it lists) can go now:
    /// the client polls soon instead of on its next tick
    /// ([`SyncSession::take_poll_wanted`]).
    poll_wanted: bool,
    /// The account the server welcomed this session as. The vault's keys
    /// can change while the session is open (finding 8): from then on the
    /// connection belongs to an account the vault no longer is, and the
    /// session refuses to go on (see [`Workspace::same_account`]).
    account: Option<AccountId>,
    /// The fold of the manifest sent on this connection, as its update id
    /// and the token of [`MANIFEST_FOLD`] it answers. One per connection
    /// until the server answers it: a refusal leaves it here, so the fold
    /// is not sent again and again (see `Workspace::manifest_fold_owed`).
    manifest_fold: Option<([u8; 16], Vec<u8>)>,
    /// The server turned a change of ours to the account index away for
    /// the account's ceilings (protocol 12): the index's own room is used
    /// up too, which happens when its history was already over that room
    /// (an account from before the room existed). Waiting would never
    /// free it, and the deletion of a note waits for the index change that
    /// drops it, so the index is folded instead, with the changes still
    /// queued here in the base: a fold frees the room of the log it
    /// replaces (see `Workspace::manifest_fold_owed`). Index changes are
    /// not pushed one by one meanwhile.
    manifest_full: bool,
    /// The last manifest update of ours that the fold on its way carries
    /// (its place in the store), when it was built for room
    /// ([`SyncSession::manifest_full`]): the server's answer marks the
    /// updates up to it as sent, so the deletions waiting for them go.
    manifest_fold_carries: Option<i64>,
    /// For the rest of this connection, the deletions owed go before the
    /// index changes that drop their notes. Set when the index is full
    /// ([`SyncSession::manifest_full`]) and the fold for room cannot help:
    /// its base is larger than the server takes ([`SyncSession::fold_base_cap`])
    /// or the server refused it for the account's ceilings. The order
    /// would otherwise hold the deletions for ever, and they are what
    /// frees the space those changes wait for. The cost is small: until
    /// the change arrives, another device keeps the note listed and finds
    /// its document gone (it stops following it, and drops the note when
    /// the index says so).
    deletes_before_index: bool,
    /// The largest sealed base the server takes in a fold ([`MAX_BASE`]);
    /// a field so a test can lower it without building a 16 MiB index.
    fold_base_cap: usize,
    /// The index sealed larger than [`SyncSession::fold_base_cap`] on this
    /// connection: no fold of it is built again (sealing it on every poll
    /// only to drop it), and if the index then turns out full, the
    /// deletions go first at once (see `Workspace::manifest_fold_owed`).
    /// Kept apart from [`SyncSession::manifest_fold`], which stands only
    /// for a fold actually sent.
    manifest_fold_oversize: bool,
    /// When this connection last asked the server for each person's
    /// ML-KEM card (ms), so an invite waiting for one asks again now and
    /// then, not on every poll (see `Workspace::awaiting_owed`).
    cards_asked: HashMap<[u8; 16], i64>,
    /// Sending held back after the server said an account is full, or the
    /// day's allowance is used up, by whose ceiling it is.
    quota_pauses: HashMap<PauseFor, QuotaPause>,
    /// Whether the pauses kept from an earlier connection were read into
    /// [`SyncSession::quota_pauses`] (once per connection, see
    /// `Workspace::quota_pauses_loaded`).
    pauses_loaded: bool,
    /// Whether this connection already told the person the account is full
    /// (once is enough; the space used is on the sync screen).
    quota_said: bool,
    /// Sizes of the changes of content on their way, by update id, so a
    /// refusal for space tells a large item from a small one.
    push_sizes: HashMap<[u8; 16], usize>,
    /// Size of the newest fold sent for each document (at most one is on
    /// its way per document), so a fold turned back for the day tells
    /// whether even small items no longer fit. One entry per document,
    /// overwritten by the next fold: it cannot grow past the documents.
    fold_sizes: HashMap<DocId, usize>,
    /// The key epochs of each note read in its log on this connection, or
    /// stored there by us, as version -> `seq`. A removal owed again to a
    /// server that came back from a backup takes off only the grants made
    /// before the place of the key that left the person out (see
    /// `Workspace::restore_owed_removals`).
    epochs_logged: HashMap<String, BTreeMap<u32, u64>>,
    /// The removals owed to such a server sent on this connection, as
    /// `(document, member)`: each goes once per connection.
    owed_removals_sent: HashSet<([u8; 16], [u8; 16])>,
    changes: SyncChanges,
}

impl Default for SyncSession {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncSession {
    /// Whether `doc` is a note's document this connection follows, or
    /// followed until it stopped at a key not here yet (parked): an answer
    /// about a change of ours to it is a place of ours in its log (see
    /// `sync::own`), parked or not.
    fn follows_note(&self, doc: DocId) -> bool {
        matches!(self.targets.get(&doc), Some(Target::Note(_))) || self.parked.contains(&doc)
    }

    /// Forgets a push of ours that will not be answered on this connection
    /// (given back, or turned away), so a later poll offers it again.
    fn forget_push(&mut self, update: &[u8; 16]) {
        self.in_flight.remove(update);
        self.pieces.remove(update);
        self.epochs_in_flight.remove(update);
        self.push_sizes.remove(update);
    }

    /// Remembers that the log of `note_id` holds its key epoch for
    /// `version` at `seq` (see [`SyncSession::epochs_logged`]).
    fn epoch_logged(&mut self, note_id: &str, version: u32, seq: u64) {
        self.epochs_logged
            .entry(note_id.to_owned())
            .or_default()
            .insert(version, seq);
    }

    /// Ends the pauses whose time is up (`now` in ms): whatever waited goes
    /// on the next poll, and the server says again if it is still full.
    fn end_quota_pauses(&mut self, now: i64) {
        self.quota_pauses.retain(|_, p| now < p.until);
    }

    /// Whether a change of content of `len` bytes to a document of `owner`
    /// waits for a pause. Our account index (`index`) is never held for its
    /// owner's ceilings when the change is small: the server keeps extra
    /// room there, so a full account can still delete notes.
    fn quota_holds(&self, owner: [u8; 16], index: bool, len: usize) -> bool {
        let stops = |p: &QuotaPause, all: bool| (all && p.all) || len > SMALL_ITEM;
        self.quota_pauses
            .get(&PauseFor::Day)
            .is_some_and(|p| stops(p, true))
            || self
                .quota_pauses
                .get(&PauseFor::Owner(owner))
                .is_some_and(|p| stops(p, !index))
    }

    /// Whether folds of `owner`'s notes wait: one was turned back for space
    /// (or for the day) and the pause has not ended.
    fn folds_held(&self, owner: [u8; 16]) -> bool {
        [PauseFor::Day, PauseFor::Owner(owner)]
            .iter()
            .any(|k| self.quota_pauses.get(k).is_some_and(|p| p.folds))
    }

    /// Undoes what [`Workspace::sync_poll`] claimed for messages that will
    /// not be sent after all, so the next poll offers them again.
    pub fn release(&mut self, msgs: &[ClientMsg]) {
        for m in msgs {
            match m {
                ClientMsg::Push { update, .. } => self.forget_push(&update.0),
                ClientMsg::Subscribe { docs } => {
                    for sub in docs {
                        self.targets.remove(&sub.doc);
                        // The newest one went last and was not sent.
                        if let Some(sent) = self.subscribing.get_mut(&sub.doc) {
                            sent.pop_back();
                            if sent.is_empty() {
                                self.subscribing.remove(&sub.doc);
                            }
                        }
                    }
                }
                ClientMsg::DeleteDoc { doc, .. } => {
                    self.deleting.remove(doc);
                }
                // A settle not sent after all: the store still owes it, so
                // a later poll of this connection sends it.
                ClientMsg::Settle { doc, .. } => {
                    self.settling.remove(doc);
                }
                ClientMsg::Compact { update, .. }
                    if self
                        .manifest_fold
                        .as_ref()
                        .is_some_and(|(id, _)| id == &update.0) =>
                {
                    self.manifest_fold = None;
                    self.manifest_fold_carries = None;
                }
                // A note's fold for a share (`Workspace::fold_ready`) not
                // sent after all: no answer will come for it, so a later
                // poll of this connection sends it. One the server turned
                // down was sent, and stays marked.
                ClientMsg::Compact { doc, update, .. } => {
                    self.folds_sent.remove(doc);
                    // Not on its way after all: a history fold not sent
                    // stays owed, and another fold of the note may go.
                    if self
                        .folds_in_flight
                        .get(doc)
                        .is_some_and(|(id, _)| id == &update.0)
                    {
                        self.folds_in_flight.remove(doc);
                    }
                }
                // Not sent after all, so no answer will come for it: it goes
                // on a later poll, not only on the next connection.
                ClientMsg::PutHeader { generation, .. } => {
                    if let Some(i) = self
                        .headers_unanswered
                        .iter()
                        .rposition(|g| g == generation)
                    {
                        self.headers_unanswered.remove(i);
                    }
                }
                // A removal owed after a restore, not sent after all: the
                // vault still owes it, so a later poll of this connection
                // sends it (CodeRabbit on PR 100).
                ClientMsg::Revoke { doc, member, .. } => {
                    self.owed_removals_sent.remove(&(doc.0, member.0));
                }
                ClientMsg::Grant {
                    nonce, key_version, ..
                } if *nonce != 0 => {
                    if key_version.is_some() {
                        self.grants_held.insert(*nonce);
                    } else {
                        self.roles_held.insert(*nonce);
                    }
                }
                _ => {}
            }
        }
    }

    /// A session waiting for the server's login challenge.
    pub fn new() -> Self {
        Self {
            phase: Phase::AwaitChallenge,
            targets: HashMap::new(),
            in_flight: HashSet::new(),
            pieces: HashMap::new(),
            parked: HashSet::new(),
            subscribing: HashMap::new(),
            rereading: HashSet::new(),
            unparks: 0,
            caught_up: HashSet::new(),
            awaiting_key: HashMap::new(),
            epochs_in_flight: HashMap::new(),
            deleting: HashSet::new(),
            deleting_account: false,
            settling: HashMap::new(),
            reaped: HashMap::new(),
            settled: HashMap::new(),
            grants_held: HashSet::new(),
            folds_sent: HashSet::new(),
            folds_in_flight: HashMap::new(),
            roles_held: HashSet::new(),
            notices_sent: HashSet::new(),
            headers_unanswered: VecDeque::new(),
            inbox_checked: false,
            poll_wanted: false,
            account: None,
            manifest_fold: None,
            manifest_full: false,
            manifest_fold_carries: None,
            deletes_before_index: false,
            fold_base_cap: MAX_BASE,
            manifest_fold_oversize: false,
            cards_asked: HashMap::new(),
            quota_pauses: HashMap::new(),
            pauses_loaded: false,
            quota_said: false,
            push_sizes: HashMap::new(),
            fold_sizes: HashMap::new(),
            epochs_logged: HashMap::new(),
            owed_removals_sent: HashSet::new(),
            changes: SyncChanges::default(),
        }
    }

    /// Whether the session is past the login and can sync.
    pub fn is_ready(&self) -> bool {
        self.phase == Phase::Ready
    }

    /// Refuses, with "connect to the sync server to {what}", a step that
    /// needs the server (sharing, devices, folds) while not logged in.
    pub(crate) fn connected_to(&self, what: &str) -> Result<()> {
        if self.is_ready() {
            Ok(())
        } else {
            Err(CoreError::Invalid(format!(
                "connect to the sync server to {what}"
            )))
        }
    }

    /// A session past the handshake, for tests that drive sync without a
    /// server.
    #[cfg(test)]
    pub(crate) fn ready_for_tests() -> Self {
        Self {
            phase: Phase::Ready,
            ..Self::new()
        }
    }

    /// The documents this session follows, for tests.
    #[cfg(test)]
    pub(crate) fn followed_for_tests(&self) -> Vec<DocId> {
        self.targets.keys().copied().collect()
    }

    /// Whether a document was read to its end since the last call: what
    /// waited for it is sent by the next [`Workspace::sync_poll`], which
    /// the client then runs soon rather than on its timer.
    pub fn take_poll_wanted(&mut self) -> bool {
        std::mem::take(&mut self.poll_wanted)
    }

    /// Whether notes changed on this device since the changes were last
    /// taken (the client's tests use it to fail the send that follows).
    pub fn notes_changed(&self) -> bool {
        !self.changes.notes.is_empty()
    }

    /// Takes the changes collected so far.
    pub fn take_changes(&mut self) -> SyncChanges {
        std::mem::take(&mut self.changes)
    }

    /// Takes the answer the server just gave to a subscription of `doc`
    /// off the line: the count of unparks when it went out, and whether a
    /// newer subscription of the same document is still unanswered. Such
    /// an answer is for one the newer replaced (the note was parked and
    /// followed again meanwhile): its head says nothing of what the newer
    /// one still has to read. `None` when none was waiting.
    fn subscription_answered(&mut self, doc: &DocId) -> Option<(Subscribing, bool)> {
        let sent = self.subscribing.get_mut(doc)?;
        let at = sent.pop_front();
        let later = !sent.is_empty();
        if !later {
            self.subscribing.remove(doc);
        }
        at.map(|at| (at, later))
    }

    /// Follows parked documents again from their cursor.
    fn unpark(&mut self) {
        self.unparks += 1;
        for doc in self.parked.drain() {
            self.targets.remove(&doc);
        }
    }
}

/// A subscription on its way (see [`SyncSession::subscribing`]).
#[derive(Clone, Copy, Debug)]
struct Subscribing {
    /// How many times parked documents had been followed again when it
    /// went out ([`SyncSession::unpark`]).
    unparks: u64,
    /// The place in the document's log it asked to read from: the cursor
    /// when it went out.
    since: u64,
    /// Whether it went out to read the log again from the start (older
    /// keys came in, see [`SyncSession::rereading`]): only its answer ends
    /// that reading. One from before it, answered after a command took the
    /// newer one back (see [`SyncSession::release`]), does not.
    reread: bool,
}

/// Meta key: the generation of this vault's header that the server turned
/// down for holding a newer one (see [`Workspace::header_owed`]).
const HEADER_SUPERSEDED: &str = "header_superseded";

/// How the client words the server's answer that this device's account was
/// closed by a change of keys made on another device: the window looks for
/// it in the connection's status to offer joining the new account.
pub const ACCOUNT_CLOSED_TEXT: &str = "this account was closed after its keys were changed";

/// How the client words the server's answer that this device's account was
/// deleted from another device (protocol 23): there is no new account to
/// join, so the window does not offer it. What this device then does with
/// its own copy is phase 20 deliverable 8d2b.
pub const ACCOUNT_DELETED_TEXT: &str = "this account was deleted from another device";

/// The name of an error code from the server in the window's phrases.
fn refusal_code(code: ErrorCode, message: &str) -> &'static str {
    match code {
        ErrorCode::BadRequest => "bad_request",
        ErrorCode::Unauthenticated | ErrorCode::AuthFailed => "device",
        ErrorCode::Forbidden => "forbidden",
        ErrorCode::NotFound => "not_found",
        ErrorCode::TooLarge => "too_large",
        ErrorCode::Unsupported => "unsupported",
        ErrorCode::Internal => "internal",
        ErrorCode::AccountClosed => match message {
            OWN_ACCOUNT_DELETED => "account_deleted",
            OWN_ACCOUNT_CLOSED => "account_closed",
            _ => "their_account_closed",
        },
    }
}

/// The words the app shows for an error code from the server.
fn error_text(code: ErrorCode, message: &str) -> String {
    let what = match code {
        ErrorCode::AccountClosed if message == OWN_ACCOUNT_DELETED => ACCOUNT_DELETED_TEXT,
        ErrorCode::AccountClosed if message != OWN_ACCOUNT_CLOSED => {
            "that person changed their keys and their old account was closed"
        }
        ErrorCode::BadRequest => "the server did not understand a request",
        ErrorCode::Unauthenticated | ErrorCode::AuthFailed => "the server refused this device",
        ErrorCode::Forbidden => "not allowed",
        ErrorCode::NotFound => "not found on the server",
        ErrorCode::TooLarge => "too large",
        ErrorCode::Unsupported => "this server version is not supported",
        ErrorCode::Internal => "the server had a problem",
        ErrorCode::AccountClosed => ACCOUNT_CLOSED_TEXT,
    };
    format!("{what} ({message})")
}

impl Workspace {
    /// This vault's account id on the server.
    pub fn account(&self) -> AccountId {
        self.identity.account_id()
    }

    /// Refuses a session logged in as an account the vault no longer is:
    /// after a change of keys (finding 8), nothing sealed with the new keys
    /// may travel on the connection the old account opened, and nothing the
    /// server sends there is about this vault any more. The caller drops
    /// the connection, and the next one closes the old account first.
    fn same_account(&self, s: &SyncSession) -> Result<()> {
        match s.account {
            Some(a) if a != self.account() => Err(CoreError::Invalid(
                "the vault's keys changed while connected: connecting again as the new account"
                    .into(),
            )),
            // Only the welcome makes a session ready, and it records the
            // account; tests drive sessions made ready without one.
            None if !cfg!(test) => Err(CoreError::Invalid(
                "a sync session was ready without knowing its account".into(),
            )),
            _ => Ok(()),
        }
    }

    /// The share code others type to share a note with this vault.
    pub fn my_share_code(&self) -> String {
        share_code(&self.identity.public())
    }

    /// This identity's fingerprint, for checking a contact face to face.
    pub fn my_fingerprint(&self) -> String {
        self.identity.public().fingerprint()
    }

    /// Where this vault syncs, or `None` when sync is off.
    pub fn sync_config(&self) -> Result<Option<SyncConfig>> {
        if self.store.meta("sync_enabled")?.is_none() {
            return Ok(None);
        }
        let server = self
            .store
            .meta("sync_server")?
            .map(|v| String::from_utf8_lossy(&v).into_owned())
            .unwrap_or_default();
        Ok(Some(SyncConfig { server }))
    }

    /// The server this vault last synced with, even while sync is off:
    /// `None` only for a vault that never turned sync on, so the server
    /// keeps nothing of it.
    pub fn sync_server_ever(&self) -> Result<Option<String>> {
        Ok(self
            .store
            .meta("sync_server")?
            .map(|v| String::from_utf8_lossy(&v).into_owned()))
    }

    /// Turns sync on with a server URL (`wss://…/v1/sync`). Creates this
    /// device's key the first time.
    pub fn enable_sync(&mut self, server: &str) -> Result<()> {
        let server = check_server_url(server)?;
        let server = server.as_str();
        if self.store.meta("device_key")?.is_none() {
            let key = DeviceKey::generate()?;
            self.store
                .set_meta("device_key", key.to_bytes().as_slice())?;
        }
        let previous = self.store.meta("sync_server")?;
        // The old account left by a change of keys is closed on the server
        // it lives on; another server would get the close instead.
        if previous.is_some()
            && previous.as_deref() != Some(server.as_bytes())
            && self.store.meta(ACCOUNT_CLOSE)?.is_some()
        {
            return Err(CoreError::Invalid(
                "the account left by the change of keys is still open on the current sync server: connect to it once to close it before moving to another"
                    .into(),
            ));
        }
        if previous.as_deref() != Some(server.as_bytes()) {
            // Leaving a server: what the old server's log could still have
            // told us is settled here first, while this device still knows
            // which epochs it read (a move already under way settled it).
            let left_out = if previous.is_some() && self.store.meta(SYNC_MOVING)?.is_none() {
                self.left_out_before_move()?
            } else {
                LeftOut::default()
            };
            let left_out_meta = self.left_out_marks(&left_out)?;
            // A different server knows nothing of our cursors, its name or
            // our notes. The new address, the mark that the move is under
            // way and the old server's state forgotten go in one
            // transaction; the rest of the move follows and the mark goes
            // only once all of it is done.
            self.store.transaction(|st| {
                store_left_out(st, &left_out, &left_out_meta, LEFT_OUT_BY_MOVE)?;
                st.set_meta(SYNC_MOVING, b"1")?;
                st.set_meta("sync_server", server.as_bytes())?;
                restore::forget_closes(st)?;
                st.clear_sync_state()
            })?;
        }
        // Also finishes a move that an earlier call left halfway.
        self.finish_server_move()?;
        self.store.set_meta("sync_enabled", b"1")?;
        Ok(())
    }

    /// Who leaves our notes before the vault moves to another server: a
    /// note whose newest key reached this device through the manifest
    /// before the epoch announcing it was read here (see
    /// [`Workspace::members_settled`]) may have left out people this
    /// device still lists, and the new server will never show us that
    /// epoch: the move announces the key there to the people listed here
    /// and seals shares on their way under it. Fail closed: everyone listed
    /// before that key leaves the list, with any share to them still on its
    /// way, and the person is told at the next connection. Someone the
    /// epoch kept is shared with again by hand; nobody it left out gets the
    /// key back.
    ///
    /// A server that came back from a backup may have lost that epoch too,
    /// so its restore takes the same people off (see `restore.rs`).
    fn left_out_before_move(&self) -> Result<LeftOut> {
        let mut members = Vec::new();
        let mut docs: Vec<([u8; 16], Vec<[u8; 16]>)> = Vec::new();
        for note_id in self.store.all_note_ids()? {
            if self.store.note_owner(&note_id)?.is_some() || self.members_settled(&note_id)? {
                continue;
            }
            let newest = self.newest_key_version(&note_id)?;
            let gone: Vec<[u8; 16]> = self
                .store
                .members_since(&note_id)?
                .into_iter()
                .filter(|(_, _, since)| *since < newest)
                .map(|(account, _, _)| account)
                .collect();
            if gone.is_empty() {
                continue;
            }
            let (doc, _) = self.note_doc(&note_id)?;
            docs.push((doc.0, gone.clone()));
            members.extend(gone.into_iter().map(|a| (note_id.clone(), a, newest)));
        }
        if members.is_empty() {
            return Ok(LeftOut::default());
        }
        let mut shares = self.pending_shares()?;
        shares.retain(|p| {
            !docs
                .iter()
                .any(|(doc, gone)| p.doc == *doc && gone.contains(&p.member))
        });
        let shares = (!shares.is_empty())
            .then(|| serde_json::to_vec(&shares))
            .transpose()?;
        Ok(LeftOut { members, shares })
    }

    /// The marks that keep the people in `left_out` out of the shared
    /// member list until a share hands them that key or a newer one (finding
    /// 15): `(meta key, value)`, one per note. Not a removal in the
    /// manifest: they may be someone a device of ours shared with and this
    /// one had not read yet.
    fn left_out_marks(&self, left_out: &LeftOut) -> Result<Vec<(String, Vec<u8>)>> {
        let mut notes: HashMap<&str, Vec<([u8; 16], u32)>> = HashMap::new();
        for (note_id, account, version) in &left_out.members {
            notes.entry(note_id).or_default().push((*account, *version));
        }
        notes
            .into_iter()
            .map(|(note_id, people)| self.left_out_with(note_id, &people))
            .collect()
    }

    /// Finishes a move to another server that stopped halfway (a crash, a
    /// full disk): the new server's log starts with everything we hold,
    /// our notes' newest keys are announced there and shares on their way
    /// start over from the grant. Every step can run again, so a move cut
    /// short is simply done again from the start; nothing talks to the new
    /// server until it is done (see [`Workspace::sync_handle`]).
    fn finish_server_move(&mut self) -> Result<()> {
        if self.store.meta(SYNC_MOVING)?.is_none() {
            return Ok(());
        }
        self.store.clear_sync_state()?;
        self.seed_sync()?;
        self.restart_on_new_server()?;
        self.queue_listed_copies()?;
        self.store.delete_meta(SYNC_MOVING)?;
        Ok(())
    }

    /// A session may not start on a server the vault is still moving to:
    /// it would read and confirm things with the old server's state. The
    /// move is finished first and the session starts again.
    fn no_move_halfway(&mut self) -> Result<()> {
        if self.store.meta(ACCOUNT_MOVING)?.is_some() {
            self.finish_account_move()?;
            return Err(CoreError::Invalid(
                "the move to the new account was just prepared; connecting again".into(),
            ));
        }
        // The server came back from a backup and the work of sending again
        // what it lost was cut short: it is done first (see `restore.rs`).
        if self.store.meta(restore::SYNC_RESTORED)?.is_some() {
            self.finish_restore()?;
            return Err(restore::reconnect());
        }
        if self.store.meta(SYNC_MOVING)?.is_none() {
            return Ok(());
        }
        self.finish_server_move()?;
        Err(CoreError::Invalid(
            "the move to the new sync server was just finished; connecting again".into(),
        ))
    }

    /// After the vault's keys changed, the new account starts empty on the
    /// same server: the old account's cursors and epoch bookkeeping are
    /// forgotten (the server's name stays: it is the same server), and
    /// everything the vault holds is queued for the new account, with each
    /// note's newest key announced there. Every step can run again, like a
    /// move to another server.
    pub(crate) fn finish_account_move(&mut self) -> Result<()> {
        if self.store.meta(ACCOUNT_MOVING)?.is_none() {
            return Ok(());
        }
        let name = self.store.meta("sync_server_name")?;
        self.store.transaction(|st| {
            st.clear_sync_state()?;
            match &name {
                Some(n) => st.set_meta("sync_server_name", n),
                None => Ok(()),
            }
        })?;
        self.seed_sync()?;
        self.restart_on_new_server()?;
        self.reshare_after_account_move()?;
        self.notify_owners_after_account_move()?;
        self.queue_listed_copies()?;
        self.store.delete_meta(ACCOUNT_MOVING)?;
        Ok(())
    }

    /// The record that closes the account in use now, for a change of the
    /// vault's keys about to replace it (see [`AccountClose`]).
    pub(crate) fn account_close_record(&self) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        let device = DeviceKey::generate()?;
        let record = AccountClose {
            identity: self.identity.public(),
            device: *device.to_bytes(),
            cert: self.identity.certify_device(&device.public()).to_vec(),
            signature: self.identity.sign_account_close().to_vec(),
            cert_pq: self.identity.certify_device_pq(&device.public())?,
            signature_pq: self.identity.sign_account_close_pq()?,
        };
        // Written into room reserved up front (the record takes about
        // 33 KiB), so the buffer holding the key never moves and leaves no
        // copy behind; it is wiped when dropped.
        let mut out = zeroize::Zeroizing::new(Vec::with_capacity(CLOSE_RECORD_ROOM));
        serde_json::to_writer(&mut *out, &record)?;
        Ok(out)
    }

    /// The record that closes the old account after a change of keys, if
    /// one is still waiting (see [`ACCOUNT_CLOSE`]).
    fn account_close(&self) -> Result<Option<AccountClose>> {
        let Some(raw) = self.store.meta(ACCOUNT_CLOSE)? else {
            return Ok(None);
        };
        let raw = zeroize::Zeroizing::new(raw);
        Ok(Some(serde_json::from_slice(&raw)?))
    }

    /// The server confirmed the old account is closed (or said it already
    /// was): the record goes, and the session ends so the next one logs in
    /// as the new account.
    fn old_account_closed(&mut self) -> Result<Vec<ClientMsg>> {
        // Kept, so a server that comes back from a backup taken before
        // this close gets it again (see `restore.rs`).
        let record = self.store.meta(ACCOUNT_CLOSE)?.map(zeroize::Zeroizing::new);
        self.store
            .transaction(|st| restore::close_settled(st, record.as_deref().map(Vec::as_slice)))?;
        Err(CoreError::Invalid(
            "the old account on the sync server is closed; connecting as the new one".into(),
        ))
    }

    /// The server requires an ML-DSA-87 signature for the old account
    /// that the close record cannot give: either the record was written
    /// before v0.9.54 and has none (the old identity that could sign is
    /// gone with the old keys), or its signature is the old identity's own
    /// and the server pinned another key for the account. The refusal is
    /// final either way, and waiting would keep this vault off the new
    /// account for good (and block the next change of keys), so the record
    /// goes and the old account stays open on the server, holding only
    /// what was sealed before the change. Trusting the server's word here
    /// gives it nothing: it is the one that would have to delete the old
    /// account's data in the first place.
    fn old_account_left_open(&mut self) -> Result<Vec<ClientMsg>> {
        let legacy = self
            .account_close()?
            .is_some_and(|c| c.cert_pq.is_empty() || c.signature_pq.is_empty());
        let (notice, text) = if legacy {
            (OldAccountNotice::LeftOpen, OLD_ACCOUNT_LEFT_OPEN)
        } else {
            (OldAccountNotice::KeyForeign, OLD_ACCOUNT_KEY_FOREIGN)
        };
        // The notice is written before the record goes: a stop in between
        // keeps the record, and the next connection tries again.
        self.store.set_meta(OLD_ACCOUNT_NOTICE, notice.as_bytes())?;
        self.store
            .transaction(|st| restore::close_settled(st, None))?;
        Err(CoreError::Invalid(text.into()))
    }

    /// Whether this device moved to new keys and left the old account open
    /// on the sync server, and why. It stays until
    /// [`Workspace::dismiss_old_account_notice`], so the screen keeps telling
    /// the person, after the connection comes back, that the other devices
    /// still on the old account need the new recovery phrase.
    pub fn old_account_notice(&self) -> Result<Option<OldAccountNotice>> {
        Ok(match self.store.meta(OLD_ACCOUNT_NOTICE)?.as_deref() {
            None => None,
            Some(b"key_foreign") => Some(OldAccountNotice::KeyForeign),
            Some(_) => Some(OldAccountNotice::LeftOpen),
        })
    }

    /// The person read the notice of [`Workspace::old_account_notice`].
    pub fn dismiss_old_account_notice(&mut self) -> Result<()> {
        self.store.delete_meta(OLD_ACCOUNT_NOTICE)?;
        Ok(())
    }

    /// The key epoch, in its wire form, that announces again version
    /// `version` of one of our notes, a key this device already holds,
    /// built on the version before it (`None` below version 2, or when
    /// either key is missing here). Everyone on the note now gets it, as in
    /// a key change; nobody taken off since is among them.
    fn reannounce_epoch(&self, note_id: &str, version: u32) -> Result<Option<Vec<u8>>> {
        if version < 2 {
            return Ok(None);
        }
        let (Ok(prev), Ok(key)) = (
            self.note_key_version(note_id, version - 1),
            self.note_key_version(note_id, version),
        ) else {
            return Ok(None);
        };
        // Only the members who held this key: one shared later (whose
        // `since` is past it) was never given it, and a step re-sent after a
        // restore must not hand them history written before they joined
        // (local review of v0.9.67). The newest key reaches every member,
        // since each one's `since` is at most the newest version.
        let mut recipients = vec![self.identity.recipient()];
        let mut holders = HashSet::new();
        for (account, code, since) in self.store.members_since(note_id)? {
            if since > version {
                continue;
            }
            if let Ok(p) = parse_share_code(&code) {
                recipients.push(self.recipient_for(&p)?);
                holders.insert(account);
            }
        }
        // The key is the one the note already uses, with history under
        // it: the epoch carries only the marks the note already holds
        // from that key on. Marking it signed or `edits_pq` anew would
        // have every reader refuse the edits written under it before,
        // unsigned or signed with Ed25519 alone (CodeRabbit on PR 88).
        let signed = self.signed_from(note_id)?.is_some_and(|v| v <= version);
        let pq = signed && self.edits_pq_from(note_id)?.is_some_and(|v| v <= version);
        let epoch = if signed {
            let mut editors = self.note_editors(note_id)?;
            editors.retain(|(p, _)| holders.contains(&account_of(p).0));
            KeyEpoch::create_signed_marked(
                &self.identity,
                note_id,
                &prev,
                &key,
                &recipients,
                &editors,
                pq,
            )?
        } else {
            KeyEpoch::create(&self.identity, note_id, &prev, &key, &recipients)?
        };
        // The wire form leaves the note's id out (entrega 8b2).
        Ok(Some(epoch.to_wire()?))
    }

    /// A new server holds none of our notes' key epochs, memberships or
    /// envelopes. Each of our notes whose key changed is announced there
    /// with the key we hold, before anything is sealed under it (its edits
    /// wait behind the queued epoch), so the server knows the newest key
    /// and refuses the old one, which a person removed earlier still holds.
    /// A note with an epoch of ours already queued is announced by that
    /// one. Shares on their way start over from the grant.
    fn restart_on_new_server(&mut self) -> Result<()> {
        let queued: HashSet<String> = self.outbox_epochs()?.into_iter().map(|(_, n)| n).collect();
        for note_id in self.store.all_note_ids()? {
            if queued.contains(&note_id) || self.store.note_owner(&note_id)?.is_some() {
                continue;
            }
            let newest = self.newest_key_version(&note_id)?;
            let Some(epoch) = self.reannounce_epoch(&note_id, newest)? else {
                continue;
            };
            let id: [u8; 16] = qn_crypto::random_bytes()?;
            self.store.transaction(|st| {
                st.put_outbox(
                    &id,
                    &note_id,
                    ItemKind::KeyEpoch.code() as i64,
                    &epoch,
                    now_ms(),
                )?;
                st.set_meta(&format!("{EPOCH_REUSED}{note_id}"), &id)
            })?;
        }
        let mut pending = self.pending_shares()?;
        for p in &mut pending {
            p.granted = false;
            p.reseal_for = None;
            p.nonce = share_nonce()?;
            // The new server never saw the grants this share replaced.
            p.superseded.clear();
            // The grant names the key announced above, which goes first: a
            // share made under an older key is sealed again under it, or
            // the new server would turn it back. A note with a key change
            // of ours queued keeps its share as it is for now: its grant
            // waits until that change is stored or turned back, and is
            // then sealed under the key that won (`grant_ready`).
            if queued.contains(&p.note_id) {
                continue;
            }
            let newest = self.newest_key_version(&p.note_id)?;
            if p.key_version < newest
                && let (Ok(key), Ok(recipient)) = (
                    self.note_key_version(&p.note_id, newest),
                    parse_share_code(&p.code),
                )
            {
                let role = self.sealing_role(p)?;
                p.payload = self.share_payload(&p.note_id, &recipient, role, &key)?;
                p.key_version = newest;
            }
        }
        self.put_pending_shares(&pending)
    }

    /// Switches sync off on this device; the setup stays for switching it on again.
    pub fn disable_sync(&mut self) -> Result<()> {
        self.store.delete_meta("sync_enabled")?;
        Ok(())
    }

    /// This device's signing key, which sync needs to log in.
    fn device_key(&self) -> Result<DeviceKey> {
        let raw = zeroize::Zeroizing::new(
            self.store
                .meta("device_key")?
                .ok_or_else(|| CoreError::Invalid("sync is not set up on this device".into()))?,
        );
        Ok(DeviceKey::from_bytes(&raw)?)
    }

    /// The server document that holds this account's manifest.
    fn manifest_doc(&self) -> DocId {
        doc_id(&self.account(), &MANIFEST_SALT)
    }

    /// The server document of a note, and whether the note is ours (a note
    /// shared with us lives under its owner's account).
    pub(crate) fn note_doc(&self, note_id: &str) -> Result<(DocId, bool)> {
        let salt = doc_salt(note_id);
        Ok(match self.store.note_owner(note_id)? {
            Some(owner) => (doc_id(&Fixed(owner), &salt), false),
            None => (doc_id(&self.account(), &salt), true),
        })
    }

    /// Notes owing a reading of their log from the start (a note someone
    /// else shared, from before this device's vault listed what did not
    /// open): their cursor goes back to the start and the poll follows them
    /// again from there, as when older keys come in. The mark is turned to
    /// an ordinary wait once the cursor is back, so a stop in between only
    /// repeats this.
    fn reread_owed(&mut self) -> Result<()> {
        for id in self.store.notes_owing_reread()? {
            let (doc, _) = self.note_doc(&id)?;
            self.store.reset_cursor(&doc.0)?;
            self.store.retry_note_content(&id)?;
            self.reread_wanted.insert(doc);
        }
        Ok(())
    }

    /// The server document of an attached file, and its salt.
    pub(crate) fn asset_doc(&self, attachment_id: &str) -> (DocId, qn_sync_proto::Salt) {
        let salt = asset_salt(attachment_id);
        (doc_id(&self.account(), &salt), salt)
    }

    /// Every document this account should follow: the manifest, each note
    /// that is ours or was shared with us, and each attached file that has
    /// pieces to send or is still to come here, each with why it is
    /// followed (protocol 13): a file this device sends is an upload (the
    /// server keeps its document as on its way, and each subscription
    /// counts as activity), one still to come here is only followed.
    fn all_targets(&self) -> Result<Vec<Followed>> {
        let mut out = vec![(
            self.manifest_doc(),
            Target::Manifest,
            Some(MANIFEST_SALT),
            SubIntent::Plain,
        )];
        let shared: HashMap<String, [u8; 16]> = self.store.shared_notes()?.into_iter().collect();
        for n in self.store.all_note_ids()? {
            let salt = doc_salt(&n);
            match shared.get(&n) {
                Some(owner) => out.push((
                    doc_id(&Fixed(*owner), &salt),
                    Target::Note(n),
                    None,
                    SubIntent::Plain,
                )),
                None => out.push((
                    doc_id(&self.account(), &salt),
                    Target::Note(n),
                    Some(salt),
                    SubIntent::Plain,
                )),
            }
        }
        let mut sending: BTreeSet<String> = self.store.attachments_to_push()?.into_iter().collect();
        sending.extend(self.store.copies_to_push()?);
        // A file is fetched only when this device has its note and has
        // neither that file nor the same file kept under another id.
        let files: BTreeSet<String> = self
            .awaited_files()?
            .into_iter()
            .map(|a| a.id)
            .filter(|id| !sending.contains(id))
            .collect();
        for (id, intent) in sending
            .into_iter()
            .map(|id| (id, SubIntent::Upload))
            .chain(files.into_iter().map(|id| (id, SubIntent::Follow)))
        {
            let (doc, salt) = self.asset_doc(&id);
            out.push((doc, Target::Attachment(id), Some(salt), intent));
        }
        Ok(out)
    }

    /// Handles one message from the server and returns the replies.
    pub fn sync_handle(&mut self, s: &mut SyncSession, msg: ServerMsg) -> Result<Vec<ClientMsg>> {
        self.no_move_halfway()?;
        if s.is_ready() {
            self.same_account(s)?;
        }
        // A session that logged in as the old account only closes it.
        if matches!(s.phase, Phase::ClosingAwaitWelcome | Phase::Closing) {
            match &msg {
                ServerMsg::Welcome { account, .. } if s.phase == Phase::ClosingAwaitWelcome => {
                    let close = self.account_close()?.ok_or_else(|| {
                        CoreError::Invalid("the old account's close record is gone".into())
                    })?;
                    if *account != account_of(&close.identity) {
                        return Err(CoreError::Invalid(
                            "the server welcomed the wrong account".into(),
                        ));
                    }
                    s.phase = Phase::Closing;
                    return Ok(vec![ClientMsg::CloseAccount {
                        signature: Fixed(close.signature()?),
                        pq_signature: ByteBuf::from(close.signature_pq.clone()),
                    }]);
                }
                ServerMsg::AccountClosed if s.phase == Phase::Closing => {
                    return self.old_account_closed();
                }
                ServerMsg::Error {
                    code: ErrorCode::AccountClosed,
                    ..
                } => return self.old_account_closed(),
                ServerMsg::Error {
                    code: ErrorCode::AuthFailed,
                    message,
                    ..
                } if message == PQ_SIGNATURE_REQUIRED => {
                    return self.old_account_left_open();
                }
                ServerMsg::Error { message, .. } => {
                    return Err(CoreError::Invalid(format!(
                        "closing the old account on the sync server failed: {message}"
                    )));
                }
                _ => return Ok(vec![]),
            }
        }
        match msg {
            ServerMsg::Challenge {
                protocol,
                server_name,
                nonce,
            } => {
                if s.phase != Phase::AwaitChallenge {
                    return Err(CoreError::Invalid("unexpected challenge".into()));
                }
                if protocol != PROTOCOL_VERSION {
                    return Err(CoreError::Invalid(format!(
                        "the server speaks protocol {protocol}; this app speaks {PROTOCOL_VERSION}"
                    )));
                }
                // Trust on first use: a server that changes its name is
                // not the one we synced with.
                match self.store.meta("sync_server_name")? {
                    Some(n) if n != server_name.as_bytes() => {
                        return Err(CoreError::Invalid(format!(
                            "the server now calls itself {server_name:?}, not the name it had before; refusing to log in"
                        )));
                    }
                    Some(_) => {}
                    None => self
                        .store
                        .set_meta("sync_server_name", server_name.as_bytes())?,
                }
                let client_nonce: [u8; 32] = qn_crypto::random_bytes()?;
                // After the vault's keys changed, the old account is closed
                // first, in a session of its own.
                let (public, device, cert, cert_pq, phase) = match self.account_close()? {
                    Some(close) => (
                        close.identity,
                        DeviceKey::from_bytes(&close.device)?,
                        close.cert()?,
                        close.cert_pq.clone(),
                        Phase::ClosingAwaitWelcome,
                    ),
                    None => {
                        let device = self.device_key()?;
                        let cert = self.identity.certify_device(&device.public());
                        let cert_pq = self.identity.certify_device_pq(&device.public())?;
                        let public = self.identity.public();
                        (public, device, cert, cert_pq, Phase::AwaitWelcome)
                    }
                };
                let account = account_of(&public);
                let signature = device.sign_auth(&server_name, &nonce.0, &client_nonce, &account);
                s.phase = phase;
                Ok(vec![ClientMsg::Auth(Auth {
                    identity_x25519: Fixed(public.x25519),
                    identity_ed25519: Fixed(public.ed25519),
                    device: Fixed(device.public()),
                    cert: Fixed(cert),
                    client_nonce: Fixed(client_nonce),
                    signature: Fixed(signature),
                    cert_pq: ByteBuf::from(cert_pq),
                })])
            }
            ServerMsg::Welcome {
                account,
                generation,
            } => {
                if account != self.account() || s.phase != Phase::AwaitWelcome {
                    return Err(CoreError::Invalid(
                        "the server welcomed the wrong account".into(),
                    ));
                }
                // A new log generation: the server came back from a backup.
                // What it lost is queued again and the session starts over
                // (protocol 14, see `restore.rs`).
                self.generation_seen(generation)?;
                s.phase = Phase::Ready;
                s.account = Some(account);
                if let Some(why) = self.store.meta(MOVE_LEFT_OUT)? {
                    self.store.delete_meta(MOVE_LEFT_OUT)?;
                    s.changes.tree = true;
                    let what = if why.as_slice() == LEFT_OUT_BY_RESTORE {
                        "the sync server came back from a backup, which"
                    } else {
                        "moving to the new sync server"
                    };
                    s.changes.errors.push(format!(
                        "{what} took people off shared notes whose newest key had not fully synced here (share them again if they should keep them)"
                    ));
                }
                // The shared member list (finding 15): this device's list
                // goes into the manifest once, and what the manifest holds
                // already (perhaps read by an older version) comes back in.
                self.backfill_members()?;
                if self.project_members()? {
                    s.changes.tree = true;
                }
                let mut out = Vec::new();
                // Shares not delivered yet, before the poll: a poll may seal
                // a turned-back envelope again, and that one must not also
                // go out here in its old form.
                let shares = self.shares_owed(s)?;
                out.extend(self.sync_poll(s)?);
                // Removals confirmed by no server yet, whose epoch is stored.
                out.extend(self.revokes_owed()?);
                out.extend(shares);
                // Role changes the server has not confirmed (see
                // `set_member_role`).
                out.extend(self.roles_owed(s)?);
                // Our ML-KEM card, and the cards still missing (entrega 8b).
                out.extend(self.cards_owed(s)?);
                // Device revocations a server that came back from a backup
                // has to be told again (its removals go from the poll, once
                // each note's log is read: see `restore_owed_removals`).
                out.extend(self.restore_owed_devices()?);
                Ok(out)
            }
            ServerMsg::Ack {
                doc, update, seq, ..
            } => {
                s.push_sizes.remove(&update.0);
                // A piece that went before the server emptied its document
                // (protocol 13) is gone with it: it goes again.
                if s.reaped.get(&doc).is_some_and(|head| seq <= *head)
                    && s.pieces.remove(&update.0).is_some()
                {
                    return self.sync_poll(s);
                }
                if let Some((file, place)) = s.pieces.remove(&update.0) {
                    self.store.mark_piece_pushed(&file, place)?;
                    // A piece of a listed copy is not kept here: it goes
                    // once the server has it.
                    self.store.drop_copy_piece(&file, place)?;
                    // This device holds the whole file, so nothing in its
                    // document is news here: the cursor moves past what was
                    // sent, and a later connection does not fetch it back.
                    let (doc, _) = self.asset_doc(&file);
                    self.store.advance_cursor(&doc.0, seq)?;
                    // A slot is free: send the next piece.
                    return self.sync_poll(s);
                }
                // A removal waiting on this key epoch can go now: the server
                // holds the new key, so it already refuses the old one. It is
                // marked before the epoch leaves the outbox, so a crash in
                // between sends the removal again rather than never.
                // The mark of an announcement goes with its outbox entry, in
                // one transaction below: a stop in between must not leave the
                // epoch queued without its mark (a refusal would then throw
                // the key in use away).
                let mut reused_mark = None;
                if let Some((note_id, v)) = s.epochs_in_flight.remove(&update.0) {
                    self.log_epoch(s, &note_id, v, seq)?;
                    // Stored: from now on we may seal under this key.
                    self.raise_epoch_seen(&note_id, v)?;
                    self.raise_epoch_read(&note_id, v)?;
                    self.clear_turned_back(&note_id, v)?;
                    // Someone this epoch left out without our deciding it
                    // (shared on another device, not read here yet) is owed
                    // this key once the share reaches us (finding 15).
                    self.raise_epoch_made(&note_id, v)?;
                    // Someone listed here after this epoch was built, before
                    // this answer, is not in it: owed its key now.
                    let sent = self
                        .store
                        .outbox()?
                        .into_iter()
                        .find(|(id, ..)| *id == update.0)
                        .and_then(|(_, _, _, data)| KeyEpoch::from_wire(&data, &note_id).ok());
                    if let Some(epoch) = sent {
                        self.owe_missed_by_epoch(&note_id, &epoch)?;
                        // Double-signed with our ML-DSA key and stored: from
                        // this version on, an epoch of this note without that
                        // signature is refused here at once, not only once
                        // the log is read back. An epoch queued by an app from
                        // before v0.9.51 carries none and moves nothing.
                        if self.signed_with_our_dsa(&epoch) {
                            self.lower_epoch_pq(&note_id, v)?;
                        }
                        // Ours and stored: from this key on, the note takes
                        // only signed edits here too, without waiting for
                        // the epoch to come back from the log.
                        if epoch.signed {
                            self.lower_signed_from(&note_id, v)?;
                        }
                        if epoch.edits_pq {
                            self.lower_edits_pq_from(&note_id, v)?;
                        }
                    }
                    reused_mark = self
                        .reused_marks(&note_id)?
                        .into_iter()
                        .find(|(_, id)| *id == update.0)
                        .map(|(mark, _)| mark);
                    // Only now does the key go to the manifest, for this
                    // account's other devices: an epoch the server turned
                    // back must leave no copy of its key behind.
                    self.mirror_note(&note_id)?;
                }
                let mut out = Vec::new();
                let mut pending = self.pending_revokes()?;
                let mut changed = false;
                for p in pending.iter_mut().filter(|p| p.epoch == update.0) {
                    if !p.epoch_stored || p.epoch_seq != Some(seq) {
                        p.epoch_stored = true;
                        p.epoch_seq = Some(seq);
                        changed = true;
                    }
                    out.push(ClientMsg::Revoke {
                        doc: Fixed(p.doc),
                        member: Fixed(p.member),
                        before: p.epoch_seq,
                    });
                }
                if changed {
                    self.put_pending_revokes(&pending)?;
                }
                // A key change owed by a role change is done once stored.
                let mut rekeys = self.role_rekeys()?;
                let owed = rekeys.len();
                rekeys.retain(|r| r.epoch != Some(update.0));
                let rekeys = (rekeys.len() != owed)
                    .then(|| serde_json::to_vec(&rekeys))
                    .transpose()?;
                self.store.transaction(|st| {
                    if let Some(bytes) = &rekeys {
                        st.set_meta(ROLE_REKEYS, bytes)?;
                    }
                    st.mark_pushed(&update.0)?;
                    st.drop_outbox(&update.0)?;
                    if let Some(mark) = &reused_mark {
                        st.delete_meta(mark)?;
                    }
                    Ok(())
                })?;
                if doc == self.manifest_doc() {
                    self.manifest_acked(seq)?;
                } else if s.follows_note(doc) {
                    self.note_acked(doc, seq)?;
                }
                if s.in_flight.remove(&update.0) {
                    // A key epoch going through frees the note's held edits.
                    out.extend(self.sync_poll(s)?);
                }
                Ok(out)
            }
            ServerMsg::Updates { doc, items, live } => {
                // A log to be read again from the start (older keys came
                // in): what the subscription before brings would step its
                // cursor, put back to the start, over what it skipped. The
                // next poll follows it again from the start, and all of it
                // comes then.
                if self.reread_wanted.contains(&doc) {
                    return Ok(vec![]);
                }
                // Likewise while a newer subscription is on its way: what
                // comes before the older one's answer is that one's
                // catch-up, and the newer one brings all of it again from
                // the place it asked for, which the cursor has not passed.
                if s.subscribing.get(&doc).is_some_and(|sent| sent.len() > 1) {
                    return Ok(vec![]);
                }
                // A live update for a note followed again from the start,
                // before that subscription is answered, was sent to the one
                // before it (the server queued it before it took the new
                // one): the new catch-up, read after that, brings it, and
                // taken now it would step the cursor over what the catch-up
                // has to bring first.
                if live && s.rereading.contains(&doc) {
                    return Ok(vec![]);
                }
                let Some(target) = s.targets.get(&doc).cloned() else {
                    return Ok(vec![]);
                };
                self.receive(s, doc, &target, items)?;
                if s.awaiting_key.contains_key(&doc) && s.is_ready() {
                    // The key change an edit was turned back for may have
                    // just come: seal it again under the new key.
                    return self.sync_poll(s);
                }
                if target == Target::Manifest && s.is_ready() {
                    // The manifest may have brought notes to follow.
                    return self.sync_poll(s);
                }
                if s.is_ready() && (!s.grants_held.is_empty() || self.waits_on_key(&doc)?) {
                    // A removal, an envelope or a grant waits on a newer key
                    // of this note, which this batch may have brought.
                    return self.sync_poll(s);
                }
                Ok(vec![])
            }
            ServerMsg::Envelope { id, from, payload } => {
                let fresh = self
                    .store
                    .put_incoming_share(id, &from.0, &payload, now_ms())?;
                if fresh {
                    s.changes.shares = true;
                }
                Ok(vec![])
            }
            ServerMsg::Revoked { doc, member } if member == self.account() => {
                s.subscribing.remove(&doc);
                // We lost access to a shared note. Keep our copy, read-only;
                // stop following it for this session. A parked note (waiting
                // for a key) is no longer in the targets, so look it up.
                let target = match s.targets.remove(&doc) {
                    Some(t) => Some(t),
                    None => self
                        .all_targets()?
                        .into_iter()
                        .find(|(d, ..)| *d == doc)
                        .map(|(_, t, ..)| t),
                };
                if let Some(Target::Note(id)) = target {
                    s.parked.remove(&doc);
                    self.store.set_shared_revoked(&id, true)?;
                }
                s.changes.tree = true;
                Ok(vec![])
            }
            ServerMsg::Subscribed {
                doc,
                head,
                writable,
            } => {
                // An answer to a subscription a newer one replaced: the
                // newer one's catch-up comes after it, and its head would
                // step the cursor over what that catch-up has to bring
                // (an update this device parked on, say). Its own answer
                // does the rest.
                let answered = s.subscription_answered(&doc);
                if answered.is_some_and(|(_, later)| later) {
                    return Ok(vec![]);
                }
                // The answer to a subscription from before older keys came
                // in: its head would step the cursor, put back to the start,
                // over what did not open, and the note would count as whole.
                // The next poll follows it again from the start.
                if self.reread_wanted.contains(&doc) {
                    return Ok(vec![]);
                }
                // While the log is read again from the start, only the
                // answer to the subscription that does it counts. One from
                // before it (its newer one taken back unsent, see
                // `SyncSession::release`) has the same head problem as
                // above: the next poll follows it again from the start.
                if s.rereading.contains(&doc) && !answered.is_some_and(|(sent, _)| sent.reread) {
                    return Ok(vec![]);
                }
                // The answer to the subscription that reads it again from
                // the start: live updates count again from here.
                s.rereading.remove(&doc);
                // A log that ends before what this device had read when it
                // asked to follow it: the server lost data (see
                // `Workspace::log_shorter`). Compared with that place, not
                // with the cursor now: the catch-up may already have read
                // past the head the server gave, with writes made after it
                // (CodeRabbit on PR 100).
                if let Some((sent, _)) = answered {
                    self.log_shorter(head, sent.since)?;
                }
                // The server sends a document's catch-up before saying it
                // is followed, on the same connection, so every key epoch
                // that was in the log when this device subscribed has been
                // read by now. One committed during or after the
                // subscription comes live, after this message: it races
                // with this device's edits exactly as it does for an editor
                // who was already online. A catch-up that stopped at an
                // update under a key not here yet (parked, no longer a
                // target) is not caught up.
                if s.targets.contains_key(&doc) && s.caught_up.insert(doc) {
                    s.poll_wanted = true;
                }
                // A note's document read to its end: its content is here,
                // whatever it holds (phase 20, 8d), unless an update in it
                // could not be opened (the mark stays then).
                if let Some(Target::Note(id)) = s.targets.get(&doc) {
                    self.store.clear_note_awaiting(id)?;
                }
                // Everything up to `head` that did not come is ours (see
                // `Workspace::note_subscribed`).
                if matches!(s.targets.get(&doc), Some(Target::Note(_))) {
                    self.note_subscribed(doc, head)?;
                }
                self.mirror_role(s, doc, writable)?;
                Ok(vec![])
            }
            ServerMsg::Access { doc, writable } => {
                self.mirror_role(s, doc, writable)?;
                Ok(vec![])
            }
            ServerMsg::Devices { items } => {
                let me = self.device_key()?.public();
                s.changes.devices = Some(self.device_list(&items, &me)?);
                Ok(vec![])
            }
            ServerMsg::DeviceRevoked { device } => {
                // Kept, to tell again a server that comes back from an
                // older backup (see `restore.rs`).
                self.device_revoke_confirmed(device.0)?;
                Ok(vec![ClientMsg::ListDevices])
            }
            ServerMsg::OverQuota { doc, update, limit } => {
                Ok(self.over_quota(s, doc, update, limit))
            }
            ServerMsg::Usage(usage) => {
                s.changes.usage = Some(usage);
                Ok(vec![])
            }
            ServerMsg::Settled { doc } => {
                // Kept for good now: nothing more is owed for it, unless an
                // emptying newer than the one the settle named was heard of.
                if let Some((file, reaped_seen)) = s.settling.remove(&doc) {
                    self.store.settled(&file, reaped_seen)?;
                    let kept = s.settled.entry(doc).or_insert(0);
                    *kept = (*kept).max(reaped_seen);
                }
                Ok(vec![])
            }
            ServerMsg::Reaped { doc, head } => {
                self.document_reaped(s, doc, head)?;
                self.sync_poll(s)
            }
            ServerMsg::Error { code, message, doc } => {
                // A fold the server turned down for its size. One that
                // only forgot earlier versions is dropped, and said
                // (`Workspace::history_fold_refused`). One an invite waits
                // for (see `PendingShare::fold`): the invite stays held,
                // and is not sent alone; said, since it may never fit.
                if code == ErrorCode::TooLarge
                    && let Some(d) = doc
                {
                    let history = self.history_fold_refused(s, d)?;
                    let invite = self
                        .pending_shares()?
                        .iter()
                        .any(|p| p.fold && Fixed(p.doc) == d);
                    if invite || (s.folds_sent.contains(&d) && !history) {
                        s.changes.errors.push(
                            "a note's history is too large to fold on the server, so an invite to it waits".into(),
                        );
                    }
                }
                // Another device of the account changed the vault's keys and
                // closed this account: this device joins the new one with the
                // new recovery phrase (`Workspace::relink`). The same code
                // about someone else's account (an envelope or a share for a
                // contact who changed keys) says nothing about ours.
                if code == ErrorCode::AccountClosed && message == OWN_ACCOUNT_CLOSED {
                    self.store.set_meta(ACCOUNT_CLOSED_HERE, b"1")?;
                    s.changes.account_closed = true;
                }
                // This account is deleted (protocol 23): from this device,
                // whose answer may have been lost with the connection, or
                // from another one. Nothing of it is left on the server.
                if code == ErrorCode::AccountClosed && message == OWN_ACCOUNT_DELETED {
                    s.deleting_account = false;
                    s.changes.account_deleted = Some(AccountDeleted { deleted: None });
                }
                // The request to delete the account was turned down (a
                // signature the server would not take): nothing was
                // deleted, and the screen says why.
                if s.deleting_account && code == ErrorCode::AuthFailed && doc.is_none() {
                    s.deleting_account = false;
                    s.changes.account_delete_refused = Some(error_text(code, &message));
                }
                // Another device of the account put up a newer header: ours
                // stops going up until its generation changes.
                // The refusal names no generation. Refusals come in the
                // order the headers went, and the server says nothing when
                // it stores one, so the oldest header still unanswered is
                // marked: the one refused is that one or a later one, never
                // an earlier. A change of password may have sent a newer
                // generation before this answer came; that one is not
                // marked by an answer meant for the older, and goes again
                // on the next connection if it was lost.
                if code == ErrorCode::Forbidden && doc.is_none() && message == HEADER_OLDER {
                    if let Some(sent) = s.headers_unanswered.pop_front() {
                        self.store
                            .set_meta(HEADER_SUPERSEDED, &sent.to_be_bytes())?;
                    }
                    return Ok(vec![]);
                }
                // A subscription the server turned down (we were taken off
                // the note, or it is not ours to follow) is not followed in
                // this session. Kept as followed, an invite that let us back
                // in would never subscribe it again. It waits, parked, for a
                // newer key; if one already came while the answer was on its
                // way, the next poll asks again.
                // A deletion the server refused (not ours to delete): it is
                // not asked again. Any other answer naming it (none today)
                // leaves it owed, for the next connection.
                if let Some(d) = doc
                    && matches!(code, ErrorCode::Forbidden | ErrorCode::NotFound)
                    && s.deleting.remove(&d)
                {
                    self.forget_pending_delete(d)?;
                }
                if let Some(d) = doc
                    && let Some((sent, later)) = s.subscription_answered(&d)
                {
                    // A refusal of a subscription a newer one replaced:
                    // the newer one gets its own answer.
                    if later {
                        return Ok(vec![]);
                    }
                    let target = s.targets.remove(&d);
                    s.caught_up.remove(&d);
                    let outdated = sent.unparks != s.unparks;
                    if !outdated {
                        s.parked.insert(d);
                    }
                    // A note another device of ours deleted for good: it
                    // goes here when the manifest saying so comes in, never
                    // on the server's word alone.
                    if code == ErrorCode::NotFound && message == DOC_DELETED {
                        return Ok(vec![]);
                    }
                    // A note shared with us that the server no longer has:
                    // its owner deleted it while this device was away (had
                    // we been online, the server would have said `Revoked`).
                    // Our copy stays, read only, as it would have then; an
                    // invite that brings us back makes it writable again.
                    if code == ErrorCode::NotFound
                        && let Some(Target::Note(id)) = &target
                        && self.store.note_owner(id)?.is_some()
                    {
                        s.parked.remove(&d);
                        self.store.set_shared_revoked(id, true)?;
                        s.changes.tree = true;
                        return Ok(vec![]);
                    }
                    // Being turned away from a note we were taken off, or
                    // an answer to an ask made before an invite let us back
                    // in, is what we expect, not an error to show.
                    if code == ErrorCode::Forbidden
                        && let Some(Target::Note(id)) = target
                        && (outdated || matches!(self.store.shared_access(&id)?, Some((_, true))))
                    {
                        return Ok(vec![]);
                    }
                }
                let text = error_text(code, &message);
                s.changes.refusals.push(Refusal {
                    code: refusal_code(code, &message),
                    text: text.clone(),
                });
                s.changes.errors.push(text);
                Ok(vec![])
            }
            ServerMsg::Stale {
                doc,
                update,
                key_version,
            } => {
                // Nothing was stored. The edit stays local and goes again,
                // sealed under the newer key, once that key is here.
                s.push_sizes.remove(&update.0);
                let wanted = s.awaiting_key.entry(doc).or_insert(0);
                *wanted = (*wanted).max(key_version);
                // The server holds an epoch for that version: sealing under
                // it is allowed as soon as we have the key.
                if let Some(Target::Note(note_id)) = s.targets.get(&doc).cloned() {
                    self.raise_epoch_seen(&note_id, key_version)?;
                }
                // A fold of ours turned back: answered, so another may go.
                // A history fold stays owed and goes again by itself; one
                // the person or a share asked for is said.
                let history = match s.folds_in_flight.get(&doc) {
                    Some((id, debt)) if *id == update.0 => {
                        let history = debt.is_some();
                        s.folds_in_flight.remove(&doc);
                        history
                    }
                    _ => false,
                };
                if !s.in_flight.remove(&update.0) && !history {
                    // Not an edit of ours on its way: a fold of the history.
                    s.changes.errors.push(
                        "the note's key changed while its history was being folded; fold it again in a moment"
                            .into(),
                    );
                }
                self.sync_poll(s)
            }
            ServerMsg::Revoked { doc, member } => {
                // The server confirmed a removal we asked for. Kept, to tell
                // again a server that comes back from an older backup.
                self.removal_confirmed(doc, member)?;
                let mut pending = self.pending_revokes()?;
                let before = pending.len();
                pending.retain(|p| !(p.epoch_stored && p.doc == doc.0 && p.member == member.0));
                if pending.len() != before {
                    self.put_pending_revokes(&pending)?;
                }
                Ok(vec![])
            }
            ServerMsg::Granted { nonce, .. } => {
                // A role change of ours went through: recorded in the
                // manifest now, and no longer sent.
                if nonce != 0 && self.role_applied(nonce)? {
                    return Ok(vec![]);
                }
                // Access is in place: the key can go. A role change from an
                // older version carries nonce 0 and has nothing waiting on
                // it.
                let mut pending = self.pending_shares()?;
                let mut out = Vec::new();
                if nonce == 0 {
                    return Ok(out);
                }
                let mut granted = None;
                let mut own = false;
                let mut changed = false;
                // Whoever the grant was for is on the note on the server.
                let mut back_on = None;
                if let Some(p) = pending.iter_mut().find(|p| p.nonce == nonce && !p.granted) {
                    back_on = Some((p.doc, p.member));
                    p.granted = true;
                    p.superseded.clear();
                    out.push(envelope_msg(p));
                    if p.recorded != Some(p.key_version) {
                        granted = Some((
                            p.note_id.clone(),
                            p.code.clone(),
                            p.member,
                            p.key_version,
                            p.role,
                        ));
                        p.recorded = Some(p.key_version);
                        own = true;
                    }
                    changed = true;
                } else if let Some(p) = pending
                    .iter_mut()
                    .find(|p| !p.granted && p.superseded.iter().any(|e| e.nonce == nonce))
                {
                    // A grant this share replaced went through: the server
                    // holds them with that role now, which a refusal of
                    // this share must leave in place (replies come in the
                    // order the grants went, so this one is the latest).
                    back_on = Some((p.doc, p.member));
                    let i = p.superseded.iter().position(|e| e.nonce == nonce);
                    if let Some(i) = i {
                        let earlier = p.superseded.remove(i);
                        p.prev_role = Some(earlier.role);
                        p.was_member = true;
                        granted = Some((
                            p.note_id.clone(),
                            p.code.clone(),
                            p.member,
                            earlier.key_version,
                            earlier.role,
                        ));
                    }
                    changed = true;
                }
                // The server holds them now: the account's other devices
                // learn of it through the manifest (finding 15). The
                // manifest goes first: if it fails, the share stays as it
                // was, its grant goes again on the next connection, and
                // that grant's answer records it.
                if let Some((note_id, code, member, version, role)) = granted {
                    let code = if code.is_empty() {
                        self.store
                            .members(&note_id)?
                            .into_iter()
                            .find(|(a, _)| *a == member)
                            .map(|(_, c)| c)
                            .unwrap_or_default()
                    } else {
                        code
                    };
                    if !code.is_empty() {
                        let seq =
                            self.record_member_added_seq(&note_id, &code, version, None, role)?;
                        if own && let Some(p) = pending.iter_mut().find(|p| p.nonce == nonce) {
                            p.recorded_seq = Some(seq);
                        }
                    }
                }
                // Their earlier removal is undone: a server that comes back
                // from a backup is not told it again. Only now, not when the
                // share was made: a grant turned back leaves the removal in
                // place (CodeRabbit on PR 100). Before the share is saved,
                // so a write that fails here answers the grant again.
                if let Some((doc, member)) = back_on {
                    self.store
                        .transaction(|st| removal_undone(st, doc, member))?;
                }
                if changed {
                    self.put_pending_shares(&pending)?;
                }
                // A role change made after this share goes now, after it.
                out.extend(self.roles_released(s)?);
                Ok(out)
            }
            ServerMsg::Sent { to, nonce } => {
                if self.notice_sent(nonce)? {
                    return Ok(vec![]);
                }
                let mut pending = self.pending_shares()?;
                // Shares carry a nonce; an envelope sent without one (an
                // older device) is matched as before, oldest first.
                let found = if nonce != 0 {
                    pending.iter().position(|p| p.nonce == nonce)
                } else {
                    pending.iter().position(|p| p.granted && p.member == to.0)
                };
                if let Some(i) = found {
                    // An envelope sealed again under a newer key than its
                    // grant's went through: the manifest records the key
                    // they actually hold.
                    let p = &pending[i];
                    // A share granted before this record existed (an
                    // older version of the app) has none: it is recorded
                    // here too, at `seq` 0, below every signed decision.
                    if p.granted
                        && !p.recorded.is_some_and(|v| v >= p.key_version)
                        && !p.code.is_empty()
                    {
                        let (note_id, code, version, role) =
                            (p.note_id.clone(), p.code.clone(), p.key_version, p.role);
                        let seq = Some(p.recorded_seq.unwrap_or(0));
                        self.record_member_added_seq(&note_id, &code, version, seq, role)?;
                    }
                    pending.remove(i);
                    self.put_pending_shares(&pending)?;
                }
                Ok(vec![])
            }
            ServerMsg::GrantStale {
                doc,
                key_version,
                nonce,
                member_role,
                ..
            } => {
                // The share handed over a key that is not the note's newest
                // (another device of ours changed it while this share was
                // on its way). Nothing was granted by it; the person is not
                // left with a key that no longer opens the note. The server
                // says what role they hold now: a grant of ours that went
                // through earlier, its reply lost with a connection, keeps
                // them in, and so they stay on our list with that role.
                let mut pending = self.pending_shares()?;
                if nonce != 0
                    && let Some(p) = pending
                        .iter_mut()
                        .find(|p| !p.granted && p.superseded.iter().any(|e| e.nonce == nonce))
                {
                    // A grant this share replaced was refused: nothing
                    // changed on the server by it, nor here.
                    p.superseded.retain(|e| e.nonce != nonce);
                    // Off the server's list, they get the keys only from an
                    // invite; on it, what this share knew still stands.
                    p.keys_held = Some(p.holds_keys() && member_role.is_some());
                    p.prev_role = member_role;
                    p.was_member = member_role.is_some();
                    self.put_pending_shares(&pending)?;
                    return Ok(vec![]);
                }
                if nonce != 0
                    && let Some(i) = pending.iter().position(|p| p.nonce == nonce && !p.granted)
                {
                    if key_version < pending[i].key_version {
                        // The server is behind the key this share hands
                        // over. A share only ever names a key whose epoch
                        // the server already confirmed (`sealing_key`), so
                        // this is a server that lost what it stored. The
                        // share is kept as it is, nothing granted, and asks
                        // again on the next connection.
                        return Ok(vec![]);
                    }
                    let mut p = pending.remove(i);
                    // The server's answer wins over what we wrote down when
                    // the share was made: a removal made since, on another
                    // device, takes them off; a grant of ours that went
                    // through keeps them in with its role.
                    p.prev_role = member_role;
                    p.was_member = member_role.is_some();
                    let seen = match s.targets.get(&doc) {
                        Some(Target::Note(note_id)) => Some(format!("epoch_seen:{note_id}")),
                        _ => None,
                    };
                    let rest = (!pending.is_empty())
                        .then(|| serde_json::to_vec(&pending))
                        .transpose()?;
                    // One transaction: the local member, the pending list and
                    // the epoch go back together or not at all.
                    self.store.transaction(|st| {
                        match (&p.prev_role, p.was_member, p.code.is_empty()) {
                            // They keep the role the server still enforces.
                            (Some(role), true, false) => {
                                st.add_member_with_role(
                                    &p.note_id,
                                    &p.member,
                                    &p.code,
                                    role_name(*role),
                                )?;
                            }
                            (_, false, _) => st.remove_member(&p.note_id, &p.member)?,
                            _ => {}
                        }
                        match &rest {
                            Some(bytes) => st.set_meta(PENDING_SHARES, bytes)?,
                            None => st.delete_meta(PENDING_SHARES)?,
                        }
                        if let Some(key) = &seen {
                            st.raise_meta_u32(key, key_version)?;
                        }
                        Ok(())
                    })?;
                    s.changes.tree = true;
                    s.changes.errors.push(
                        "the note's key changed on another of your devices while you were sharing it; share it again once it has synced"
                            .into(),
                    );
                }
                Ok(vec![])
            }
            ServerMsg::EnvelopeStale {
                nonce,
                key_version,
                member,
                ..
            } => {
                let mut pending = self.pending_shares()?;
                let Some(i) = pending.iter().position(|p| nonce != 0 && p.nonce == nonce) else {
                    return Ok(vec![]);
                };
                if member {
                    // Granted under a key that another device of ours has
                    // since replaced: the envelope goes again, sealed under
                    // the new key, as soon as that key is here (it is in the
                    // note's log, which this device follows).
                    let note_id = pending[i].note_id.clone();
                    pending[i].reseal_for = Some(key_version);
                    self.put_pending_shares(&pending)?;
                    self.raise_epoch_seen(&note_id, key_version)?;
                    return self.sync_poll(s);
                }
                // Removed meanwhile (by another device of ours): no key
                // goes to them, and they leave our list too.
                let p = pending.remove(i);
                let rest = (!pending.is_empty())
                    .then(|| serde_json::to_vec(&pending))
                    .transpose()?;
                self.store.transaction(|st| {
                    st.remove_member(&p.note_id, &p.member)?;
                    match &rest {
                        Some(bytes) => st.set_meta(PENDING_SHARES, bytes),
                        None => st.delete_meta(PENDING_SHARES),
                    }
                })?;
                s.changes.tree = true;
                s.changes.errors.push(
                    "that person was removed from the note on another of your devices before the invitation reached them; share it again if you meant to"
                        .into(),
                );
                Ok(vec![])
            }
            ServerMsg::EpochStale {
                update,
                key_version,
                ..
            } => {
                // Another device of ours changed the note's key first. Ours
                // is dropped with every epoch of ours queued after it, the
                // key it made is forgotten (nothing was sealed under it:
                // the note's edits wait behind its epoch), and the removals
                // waiting on it wait for the winner's key, then change the
                // key again on top of it.
                s.in_flight.remove(&update.0);
                if let Some((note_id, announced)) = s.epochs_in_flight.remove(&update.0) {
                    // Unless it announced a key we already held to a server
                    // whose log, brought back from a backup, stops a few
                    // keys short: the keys in between go first, and it
                    // goes again after them (see `restore.rs`).
                    if !self.climb_epochs(&note_id, announced, key_version)? {
                        self.abandon_epochs(&note_id, key_version)?;
                    }
                }
                self.sync_poll(s)
            }
            ServerMsg::Deleted { doc, receipt } => {
                // Our deletion went through (or one of our other devices
                // deleted a note this device still lists). Either way the
                // document is no longer followed here; a note itself goes
                // when the manifest says so, or when the deleting device's
                // receipt proves it, never on the server's word alone.
                s.deleting.remove(&doc);
                if let Some(receipt) = receipt {
                    self.deletion_proven(s, doc, &receipt)?;
                }
                // Space came free on the document owner's account: what
                // waited for it may go again (the day's allowance did not
                // change).
                let owner = self.ceiling_owner(s, doc);
                if s.quota_pauses.remove(&PauseFor::Owner(owner)).is_some() {
                    self.save_quota_pauses(s);
                }
                self.deletion_confirmed(doc)?;
                s.targets.remove(&doc);
                s.caught_up.remove(&doc);
                s.subscribing.remove(&doc);
                s.parked.insert(doc);
                self.store.reset_cursor(&doc.0)?;
                Ok(vec![])
            }
            ServerMsg::Compacted { doc, seq } => {
                if doc == self.manifest_doc() {
                    self.manifest_folded(s, seq)?;
                    return Ok(vec![]);
                }
                // The base is ours, and the server does not send it back.
                if s.follows_note(doc) {
                    self.note_acked(doc, seq)?;
                }
                self.history_folded(s, doc)?;
                self.folded_shares_released(s, doc)
            }
            ServerMsg::KemCard { account, card } => self.card_received(s, account, card),
            // The answer to deleting the account comes only to the session
            // that asked for it, which reads it itself.
            ServerMsg::Header { .. }
            | ServerMsg::Pong
            | ServerMsg::AccountClosed
            | ServerMsg::KemCardStored => Ok(vec![]),
            // The answer to this session's own request: what the server
            // deleted. The connection ends after it.
            ServerMsg::AccountDeleted {
                docs,
                devices,
                envelopes,
            } => {
                if std::mem::take(&mut s.deleting_account) {
                    s.changes.account_deleted = Some(AccountDeleted {
                        deleted: Some(DeletedOnServer {
                            notes: docs,
                            devices,
                            invites: envelopes,
                        }),
                    });
                }
                Ok(vec![])
            }
        }
    }

    /// The server is the judge of what we may do; mirror it so the editor
    /// knows before we try.
    fn mirror_role(&mut self, s: &mut SyncSession, doc: DocId, writable: bool) -> Result<()> {
        if let Some(Target::Note(id)) = s.targets.get(&doc).cloned()
            && let Some((role, _)) = self.store.shared_access(&id)?
        {
            let now = if writable { "editor" } else { "reader" };
            if role != now {
                self.store.set_shared_role(&id, now)?;
                s.changes.tree = true;
            }
        }
        Ok(())
    }

    /// The account whose ceilings a change to `doc` counts against on the
    /// server: a shared note's owner, ours for everything else (our notes,
    /// our account index, our attached files).
    fn ceiling_owner(&self, s: &SyncSession, doc: DocId) -> [u8; 16] {
        match s.targets.get(&doc) {
            Some(Target::Note(id)) => {
                self.note_owner_account(id)
                    .unwrap_or_else(|_| self.account())
                    .0
            }
            _ => self.account().0,
        }
    }

    /// Whether a change of content of `len` bytes to `doc` waits for a
    /// pause (see [`SyncSession::quota_holds`]).
    fn quota_holds(&self, s: &SyncSession, doc: DocId, len: usize) -> bool {
        !s.quota_pauses.is_empty()
            && s.quota_holds(self.ceiling_owner(s, doc), doc == self.manifest_doc(), len)
    }

    /// The server turned change `update` to `doc` away for passing one of
    /// the ceilings of the document's owner, or this device's day
    /// (protocol 12). Nothing of it is lost: it stays queued here and goes
    /// again once there is room. A change of content pauses that owner's
    /// changes (large items first, all of them when even a small one did
    /// not fit); a fold pauses that owner's folds and stays owed (a history
    /// fold is not paid, so it goes again). The person is told at most once
    /// an hour, and the space used is asked for when a pause starts, so the
    /// sync screen can show it.
    fn over_quota(
        &mut self,
        s: &mut SyncSession,
        doc: DocId,
        update: Fixed<16>,
        limit: QuotaLimit,
    ) -> Vec<ClientMsg> {
        let ours = s.in_flight.contains(&update.0) || s.pieces.contains_key(&update.0);
        let fold = !ours
            && s.folds_in_flight
                .get(&doc)
                .is_some_and(|(id, _)| id == &update.0);
        // The fold of our account index has a claim of its own: cleared
        // here, or no other fold of the index would be built on this
        // connection. Its debt (`MANIFEST_FOLD`) stays in the store, so it
        // is built again once the pause ends.
        let manifest = !ours
            && s.manifest_fold
                .as_ref()
                .is_some_and(|(id, _)| id == &update.0);
        // An item of unknown size counts as small: pausing too much only
        // waits a while; pausing too little would knock again at once.
        let small = if fold || manifest {
            s.fold_sizes.get(&doc).is_none_or(|n| *n <= SMALL_ITEM)
        } else {
            s.push_sizes.get(&update.0).is_none_or(|n| *n <= SMALL_ITEM)
        };
        s.forget_push(&update.0);
        if fold {
            s.folds_in_flight.remove(&doc);
            s.folds_sent.remove(&doc);
        }
        if manifest {
            s.manifest_fold = None;
            // A fold for room the account's ceilings turned away: it
            // cannot shrink the log enough, so the deletions stop waiting
            // for the index (see `SyncSession::deletes_before_index`).
            if s.manifest_fold_carries.take().is_some() && limit != QuotaLimit::Daily {
                s.deletes_before_index = true;
            }
            // The fold for room did not fit either: the changes go one by
            // one again, and a refusal of one tries the fold again once
            // the folds' pause ends.
            s.manifest_full = false;
        } else if ours && doc == self.manifest_doc() && limit != QuotaLimit::Daily {
            s.manifest_full = true;
        }
        let key = match limit {
            QuotaLimit::Daily => PauseFor::Day,
            QuotaLimit::Storage | QuotaLimit::Items => PauseFor::Owner(self.ceiling_owner(s, doc)),
        };
        self.quota_pauses_loaded(s);
        let fresh = !s.quota_pauses.contains_key(&key);
        let pause = s.quota_pauses.entry(key).or_default();
        pause.until = now_ms().saturating_add(QUOTA_RETRY_MS);
        // For the day, a small item that does not fit means the small-item
        // room is used up: nothing else fits either, fold or change, of any
        // size. For an owner's ceilings a fold that frees space still goes,
        // so a refused change pauses only changes and a refused fold only
        // folds. Key epochs are never held (see `hold_for_quota`).
        let day_gone = limit == QuotaLimit::Daily && small;
        if fold || manifest {
            pause.folds = true;
            pause.all |= day_gone;
        } else if ours {
            pause.all |= small;
            pause.folds |= day_gone;
        }
        self.save_quota_pauses(s);
        if !std::mem::replace(&mut s.quota_said, true) && self.quota_say_now() {
            s.changes.errors.push(
                match limit {
                    QuotaLimit::Storage => {
                        "An account on the sync server is full: changes to its notes wait on this device until space is freed (deleting notes or attached files)."
                    }
                    QuotaLimit::Items => {
                        "An account on the sync server holds as many changes as it may: changes to its notes wait on this device until notes are deleted."
                    }
                    QuotaLimit::Daily => {
                        "You sent as much as the sync server takes in a day: new changes wait on this device and go as the day's allowance frees up."
                    }
                }
                .into(),
            );
        }
        if fresh {
            vec![ClientMsg::Usage]
        } else {
            vec![]
        }
    }

    /// Reads into `s`, once per connection, the pauses an earlier connection
    /// kept in the store ([`QUOTA_PAUSES`]): those for the server in use
    /// whose time is not up. None ends later than a fresh pause would
    /// (a clock set back cannot stretch one). A store that cannot be read
    /// starts without them: the server says again if it is still full.
    fn quota_pauses_loaded(&self, s: &mut SyncSession) {
        if std::mem::replace(&mut s.pauses_loaded, true) {
            return;
        }
        let saved = self
            .store
            .meta(QUOTA_PAUSES)
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_slice::<SavedPauses>(&v).ok());
        let server = self.configured_server().ok().flatten();
        let Some(saved) = saved.filter(|p| server.as_ref() == Some(&p.server)) else {
            return;
        };
        let now = now_ms();
        let latest = now.saturating_add(QUOTA_RETRY_MS);
        for (key, mut pause) in saved.pauses {
            if pause.until > now {
                pause.until = pause.until.min(latest);
                s.quota_pauses.entry(key).or_insert(pause);
            }
        }
    }

    /// Keeps `s`'s pauses in the store for the next connection (see
    /// [`Workspace::quota_pauses_loaded`]); none left: the key goes. A
    /// store that cannot be written only loses them for the next
    /// connection, which then knocks once and is told again.
    fn save_quota_pauses(&self, s: &SyncSession) {
        let result = match self.configured_server() {
            Ok(Some(server)) if !s.quota_pauses.is_empty() => {
                let saved = SavedPauses {
                    server,
                    pauses: s.quota_pauses.iter().map(|(k, p)| (*k, *p)).collect(),
                };
                serde_json::to_vec(&saved)
                    .map_err(CoreError::from)
                    .and_then(|v| Ok(self.store.set_meta(QUOTA_PAUSES, &v)?))
            }
            Ok(_) => self
                .store
                .delete_meta(QUOTA_PAUSES)
                .map_err(CoreError::from),
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            eprintln!("quark-notes: could not keep the sync pauses for the next connection: {e}");
        }
    }

    /// Whether to tell the person now that the server is full: at most once
    /// an hour across connections, kept in the store. A store that cannot be
    /// read or written still lets the message through, once per connection.
    fn quota_say_now(&mut self) -> bool {
        let now = now_ms();
        let last = self
            .store
            .meta(QUOTA_SAID_AT)
            .ok()
            .flatten()
            .and_then(|v| <[u8; 8]>::try_from(v.as_slice()).ok())
            .map(i64::from_le_bytes);
        if last.is_some_and(|t| now.saturating_sub(t) < QUOTA_SAID_EVERY_MS && t <= now) {
            return false;
        }
        if let Err(e) = self.store.set_meta(QUOTA_SAID_AT, &now.to_le_bytes()) {
            eprintln!(
                "quark-notes: could not note when the person was told of a full account: {e}"
            );
        }
        true
    }

    /// Holds back, until their pause ends, the changes of content and the
    /// folds in `out` that a [`QuotaPause`] stops, and gives them back to
    /// the session so a later poll offers them again (a history fold held
    /// here stays owed); records the size of every change of content that
    /// does go. Key changes are never held: the server takes them whatever
    /// the space, and taking a member out must not wait. Most of what a
    /// pause stops is never built (see [`Workspace::poll_into`]); this is
    /// the last, cheap check.
    fn hold_for_quota(&self, s: &mut SyncSession, out: &mut Vec<ClientMsg>) {
        let mut held = Vec::new();
        out.retain(|m| {
            let keep = match m {
                ClientMsg::Push {
                    doc,
                    update,
                    data,
                    kind: ItemKind::Data,
                } => {
                    let wait = self.quota_holds(s, *doc, data.len());
                    if !wait {
                        s.push_sizes.insert(update.0, data.len());
                    }
                    !wait
                }
                ClientMsg::Compact { doc, data, .. } => {
                    let wait =
                        !s.quota_pauses.is_empty() && s.folds_held(self.ceiling_owner(s, *doc));
                    if !wait {
                        s.fold_sizes.insert(*doc, data.len());
                    }
                    !wait
                }
                _ => true,
            };
            if !keep {
                held.push(m.clone());
            }
            keep
        });
        s.release(&held);
    }

    /// New subscriptions, pending answers to shares and local changes not
    /// yet on the server. Call after local edits and on a timer.
    pub fn sync_poll(&mut self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        let mut out = Vec::new();
        self.quota_pauses_loaded(s);
        s.end_quota_pauses(now_ms());
        match self.poll_into(s, &mut out) {
            Ok(()) => {
                self.hold_for_quota(s, &mut out);
                Ok(out)
            }
            Err(e) => {
                // Nothing built here is sent. What it claimed (a header's
                // generation, pushes on their way, documents followed) is
                // given back, so a later poll of this same connection sends
                // it: the command paths keep the connection after an error.
                s.release(&out);
                Err(e)
            }
        }
    }

    /// The work of [`Workspace::sync_poll`], adding to `out` as it goes so
    /// that a failure half way can give back what was claimed.
    fn poll_into(&mut self, s: &mut SyncSession, out: &mut Vec<ClientMsg>) -> Result<()> {
        if !s.is_ready() {
            return Ok(());
        }
        self.no_move_halfway()?;
        self.same_account(s)?;
        if !s.inbox_checked {
            s.inbox_checked = true;
            let files = self.finish_inbox(&mut s.changes.errors)?;
            s.changes.attachments.extend(files);
        }
        if std::mem::take(&mut self.unpark_wanted) {
            s.unpark();
        }
        // A projection of the manifest that failed earlier (a memory that
        // could not be read, a write that failed) is tried again on every
        // poll: the change is stored and the cursor past it, so it never
        // comes again. A failure waits for the next poll rather than
        // keeping the rest of the sync back.
        if matches!(self.store.meta(MANIFEST_PROJECT), Ok(Some(_)))
            && let Err(e) = self.project_manifest_change(s)
        {
            eprintln!("quark-notes: matching the folder list failed, tried again later: {e}");
        }
        // Conversations still owed a forgetting (a rewrite that failed
        // earlier) are tried again on every poll, before the local edits
        // go out: a sync that brings no change of the manifest would never
        // try them otherwise. With nothing owed this is one read.
        self.settle_chat_forgets_or_say();
        // Notes whose older keys just came in: followed again from the
        // start of their log (the cursor is already back in the vault).
        self.reread_owed()?;
        for doc in std::mem::take(&mut self.reread_wanted) {
            s.targets.remove(&doc);
            s.parked.remove(&doc);
            s.caught_up.remove(&doc);
            s.rereading.insert(doc);
        }
        // Removals whose key change is queued, not yet in the manifest. A
        // failed write does not hold up the rest of the poll (edits, grants,
        // key changes); the next poll writes them. Only the key repairs
        // below wait for it: they read who is in from the manifest, which
        // would still count the person just removed.
        let removals_recorded = match self.record_removals() {
            Ok(()) => true,
            Err(e) => {
                eprintln!("could not record removals in the manifest: {e}");
                false
            }
        };
        // A key that went to someone known only by an unanswered share of
        // ours is checked again once the server answered.
        self.shares_answered_recheck()?;
        // Removals whose epoch lost to another device's: the key changes
        // again, on top of the winner's, once that key is here.
        self.rotations_owed(s)?;
        // Key changes owed by role changes that failed or lost.
        self.role_rekeys_owed(s)?;
        // Our notes shared before signed edits move to a signed key.
        self.signing_owed(s)?;
        out.extend(self.reseal_envelopes(s)?);
        // People one of our key changes left out without our deciding it.
        if removals_recorded {
            out.extend(self.reshares_owed(s)?);
        }
        // Grants held back behind a key change of ours, now stored or
        // turned back.
        out.extend(self.grants_released(s)?);
        // Role changes held back behind a share to the same person, now
        // answered.
        out.extend(self.roles_released(s)?);
        // Our notes shared again with someone who changed their keys, once
        // their old identity's removal is through.
        out.extend(self.handovers_owed(s)?);
        // Invites that waited for their person's ML-KEM card, now pinned.
        out.extend(self.awaiting_owed(s)?);
        // The owners of notes shared with us, told of our change of keys.
        out.extend(self.notices_owed(s)?);
        // What this device brought from before another device changed the
        // vault's keys, merged as the new account's notes come in.
        if let Err(e) = self.carry_owed(s) {
            eprintln!(
                "Quark Notes: what this device kept from before the change of keys waits ({e})"
            );
        }
        // The header for linking devices, once the manifest is all on the
        // server.
        out.extend(self.header_owed(s)?);
        // Our notes' history on the server, folded to forget what the
        // notes no longer show, a few notes a poll.
        // Not while a fold of ours waits for space: it would be built only
        // to be held back.
        if !s.folds_held(self.account().0) {
            out.extend(self.history_folds_owed(s));
        }
        let mut subs = Vec::new();
        for (doc, target, salt, intent) in self.all_targets()? {
            if s.targets.contains_key(&doc) || s.parked.contains(&doc) {
                continue;
            }
            let sub_since = self.store.cursor(&doc.0)?;
            subs.push(Sub {
                doc,
                salt,
                since: sub_since,
                intent,
            });
            // Following it again means reading its log again first.
            s.caught_up.remove(&doc);
            s.subscribing
                .entry(doc)
                .or_default()
                .push_back(Subscribing {
                    unparks: s.unparks,
                    since: sub_since,
                    reread: s.rereading.contains(&doc),
                });
            s.targets.insert(doc, target);
        }
        if !subs.is_empty() {
            out.push(ClientMsg::Subscribe { docs: subs });
        }
        for share in self.store.incoming_shares()? {
            if share.answer.is_some() {
                out.push(ClientMsg::AckEnvelope { id: share.id });
                self.store.drop_incoming_share(share.id)?;
            }
        }
        // When the deletions go before the index changes, they go ahead of
        // them on the wire too: an index change sent first into a full
        // account would be refused, though the deletion behind it frees
        // the room (and the refusal would pause our changes).
        if s.deletes_before_index {
            out.extend(self.deletes_owed(s)?);
        }
        let manifest_doc = self.manifest_doc();
        let mk = self.mk.manifest_key();
        // While the index has no room, its changes go inside its fold.
        let index_changes = if s.manifest_full {
            Vec::new()
        } else {
            self.store.unsynced_manifest(PUSH_BATCH)?
        };
        for u in index_changes {
            let Some(id) = u.update_id else { continue };
            if self.quota_holds(s, manifest_doc, u.data.len()) || !s.in_flight.insert(id) {
                continue;
            }
            out.push(ClientMsg::Push {
                doc: manifest_doc,
                update: Fixed(id),
                data: ByteBuf::from(mk.seal(&Fixed(id), &u.data)?),
                kind: ItemKind::Data,
            });
        }
        // The server's copy of the manifest folded, once scrubbed here.
        self.manifest_fold_owed(s, out)?;
        // Notes and files erased here, deleted on the server once the
        // manifest that drops them is all there (or now, if the fold above
        // just found the index cannot make room). Each goes once a
        // connection, so the call above and this one never repeat one.
        out.extend(self.deletes_owed(s)?);
        // Our uploads whose pieces are all on the server, settled once the
        // index listing them is too (protocol 13).
        out.extend(self.settles_owed(s)?);
        // Removals owed to a server that came back from a backup, once
        // each note's log is read (see `restore.rs`).
        out.extend(self.restore_owed_removals(s)?);
        // Key epochs go first; a note with one still on its way holds its
        // edits back, so nothing is sealed under a key members lack.
        // One epoch per note on its way at a time: the next one builds on
        // it, and goes only once the server stored it (if the server turns
        // it back, the ones after it are dropped with it).
        let mut held = self.notes_held_for_key(s)?;
        let mut epoch_out: HashSet<String> = s
            .epochs_in_flight
            .values()
            .map(|(n, _)| n.clone())
            .collect();
        for (id, note_id, kind, data) in self.store.outbox()? {
            held.insert(note_id.clone());
            let (doc, _) = self.note_doc(&note_id)?;
            if !s.targets.contains_key(&doc) || s.in_flight.contains(&id) {
                continue;
            }
            if !epoch_out.insert(note_id.clone()) {
                continue;
            }
            s.in_flight.insert(id);
            let kind = ItemKind::from_code(kind as i16);
            // An epoch queued by an app from before entrega 8b2 still names
            // its note: it leaves in the wire form, without the id. The same
            // epoch, so its version and signatures do not change.
            let data = match kind {
                ItemKind::KeyEpoch => KeyEpoch::from_wire(&data, &note_id)
                    .and_then(|e| e.to_wire())
                    .unwrap_or(data),
                _ => data,
            };
            if kind == ItemKind::KeyEpoch
                && let Some(v) = qn_sync_proto::key_epoch_version(&data)
            {
                s.epochs_in_flight.insert(id, (note_id, v));
            }
            out.push(ClientMsg::Push {
                doc,
                update: Fixed(id),
                data: ByteBuf::from(data),
                kind,
            });
        }
        // Edits, oldest first, in pages. Rows that cannot go now (a note we
        // may only read, one held behind a key epoch, one not followed) do
        // not use up the batch, so they never block other notes' edits.
        // Edits already on their way do count: the batch is also the most
        // we keep in flight.
        let mut keys: HashMap<String, NoteKey> = HashMap::new();
        let mut writable: HashMap<String, bool> = HashMap::new();
        let mut budget = PUSH_BATCH;
        let mut after = 0i64;
        'pages: for _ in 0..MAX_PUSH_PAGES {
            let page = self.store.unsynced_after(after, PUSH_BATCH)?;
            let full = page.len() as u32 == PUSH_BATCH;
            for (note_id, u) in page {
                after = u.seq;
                if held.contains(&note_id) {
                    continue;
                }
                let can = match writable.get(&note_id) {
                    Some(&c) => c,
                    None => {
                        let c = self.is_writable(&note_id)?;
                        writable.insert(note_id.clone(), c);
                        c
                    }
                };
                if !can {
                    continue;
                }
                let (doc, _) = self.note_doc(&note_id)?;
                if !s.targets.contains_key(&doc) || !s.caught_up.contains(&doc) {
                    // Lost access to it, not followed yet, or its log not
                    // read yet (a key epoch may be waiting there): keep it
                    // local for now.
                    continue;
                }
                // Its owner's account is full: not signed and sealed only to
                // be held back (the sealed edit is a little larger, which
                // the last check catches).
                if self.quota_holds(s, doc, u.data.len()) {
                    continue;
                }
                if let Some(&wanted) = s.awaiting_key.get(&doc) {
                    if self.newest_key_version(&note_id)? < wanted {
                        // The server turned an edit back for a newer key
                        // that has not reached us yet.
                        continue;
                    }
                    s.awaiting_key.remove(&doc);
                }
                let id = match u.update_id {
                    Some(id) => id,
                    None => self.store.ensure_update_id(u.seq)?,
                };
                if !s.in_flight.contains(&id) {
                    if !keys.contains_key(&note_id) {
                        keys.insert(note_id.clone(), self.sealing_key(&note_id)?);
                    }
                    let key = &keys[&note_id];
                    // Signed by us; an editor's edit carries the owner's
                    // pass for this key, and waits here until it comes.
                    let Some(plain) =
                        self.sign_outgoing(&note_id, key.version, &Fixed(id), &u.data)?
                    else {
                        continue;
                    };
                    s.in_flight.insert(id);
                    out.push(ClientMsg::Push {
                        doc,
                        update: Fixed(id),
                        data: ByteBuf::from(crate::edits::seal_edit(
                            key,
                            &note_id,
                            &Fixed(id),
                            &plain,
                            u.data.len(),
                        )?),
                        kind: ItemKind::Data,
                    });
                }
                budget -= 1;
                if budget == 0 {
                    break 'pages;
                }
            }
            if !full {
                break;
            }
        }
        self.push_pieces(s, out)?;
        Ok(())
    }

    /// Sends the next pieces of attached files, oldest file first, keeping
    /// at most [`PIECES_IN_FLIGHT`] on their way. A piece's update id is a
    /// hash that takes a key, of the file and the place, so a piece sent
    /// again (after a lost connection) is the same update to the server.
    fn push_pieces(&mut self, s: &mut SyncSession, out: &mut Vec<ClientMsg>) -> Result<()> {
        // Pieces are large items of our own account: none is read and
        // sealed while a pause holds large items back.
        if s.pieces.len() >= PIECES_IN_FLIGHT
            || s.quota_holds(self.account().0, false, SMALL_ITEM + 1)
        {
            return Ok(());
        }
        let index = self.mk.asset_index();
        for (file, seq, total) in self.store.unpushed_pieces(PIECE_SCAN)? {
            if s.pieces.len() >= PIECES_IN_FLIGHT {
                break;
            }
            self.push_piece(
                s,
                out,
                &index,
                file,
                seq,
                total,
                qn_store::Store::attachment_piece,
            )?;
        }
        // Then the pieces of listed copies, the same way. A copy no longer
        // listed is dropped: its file was removed.
        for (file, seq, total) in self.store.copy_pieces(PIECE_SCAN)? {
            if s.pieces.len() >= PIECES_IN_FLIGHT {
                break;
            }
            if self.manifest.attachment(&file).is_none() {
                self.store.drop_copies(&file)?;
                continue;
            }
            self.push_piece(
                s,
                out,
                &index,
                file,
                seq,
                total,
                qn_store::Store::copy_piece,
            )?;
        }
        Ok(())
    }

    /// Sends piece `seq` of `total` of `file`, read with `read`, unless its
    /// document is not followed yet or the piece is already on its way (the
    /// piece is read only once it goes).
    #[allow(
        clippy::too_many_arguments,
        reason = "one piece's place and its reader"
    )]
    fn push_piece(
        &self,
        s: &mut SyncSession,
        out: &mut Vec<ClientMsg>,
        index: &qn_crypto::AssetIndex,
        file: String,
        seq: u32,
        total: u32,
        read: fn(&qn_store::Store, &str, u32) -> qn_store::Result<Vec<u8>>,
    ) -> Result<()> {
        let (doc, _) = self.asset_doc(&file);
        if !s.targets.contains_key(&doc) {
            return Ok(());
        }
        let id = index.piece_id(&file, seq);
        if s.pieces.contains_key(&id) {
            return Ok(());
        }
        let sealed = read(&self.store, &file, seq)?;
        s.pieces.insert(id, (file, seq));
        out.push(ClientMsg::Push {
            doc,
            update: Fixed(id),
            data: ByteBuf::from(piece_blob(seq, total, &sealed)),
            kind: ItemKind::Data,
        });
        Ok(())
    }

    /// Takes in what the server sent for one document after this device's
    /// cursor: note updates, manifest changes, file pieces and key epochs.
    fn receive(
        &mut self,
        s: &mut SyncSession,
        doc: DocId,
        target: &Target,
        items: Vec<Item>,
    ) -> Result<()> {
        let mut cursor = self.store.cursor(&doc.0)?;
        let mut manifest_changed = false;
        // For the manifest: the files on their way here before this read,
        // so the notes whose list of awaited files changes are told.
        let awaited_before = match target {
            Target::Manifest => Some(self.awaited_by_note()?),
            _ => None,
        };
        // For a file's pieces: the place of the last piece kept, which says
        // whether an upload emptied by the server is being sent again.
        let mut kept_up_to = 0;
        // For a file's pieces: what the manifest says of the file, read
        // once, and whether it is already kept here.
        let file = match target {
            // A listed copy whose pieces this device is sending holds the
            // whole file already (kept under another id).
            Target::Attachment(id) => Some((
                self.manifest.attachment(id),
                self.store.attachment(id).is_ok() || self.store.has_copies(id)?,
            )),
            _ => None,
        };
        for item in items {
            if item.seq <= cursor {
                continue;
            }
            match (target, item.kind) {
                (Target::Manifest, ItemKind::Data | ItemKind::Base) => {
                    let Ok(plain) = self.mk.manifest_key().open(&item.data) else {
                        s.changes.errors.push(
                            "a folder list update could not be opened and was skipped".into(),
                        );
                        cursor = item.seq;
                        continue;
                    };
                    let (_, id, _) = split_update(&item.data)?;
                    // A change held already (delivered again after its
                    // stored copy was folded away, or a base folded from
                    // changes all here) brings nothing and is not stored
                    // again: kept whole, it would hold what a scrub here
                    // forgot.
                    if self.manifest.import(&plain)? {
                        manifest_changed = true;
                        // Owed before the change is stored, so a crash
                        // between the two cannot leave it stored without
                        // the debt (loading does not look for removals).
                        if self.manifest.removal_pending() {
                            self.store.set_meta(MANIFEST_SCRUB, b"1")?;
                        }
                        // Likewise the projection: owed before the change
                        // is stored, paid once this device matches it.
                        self.store.set_meta(MANIFEST_PROJECT, b"1")?;
                        #[cfg(test)]
                        if std::mem::take(&mut self.fail_manifest_store) {
                            let _ = self.reload_manifest();
                            return Err(CoreError::Invalid("test: manifest store".into()));
                        }
                        if let Err(e) = self.store.append_manifest_update(&plain, true, &id.0) {
                            // Not stored: the copy in memory goes back to
                            // what the store holds, so the change is taken
                            // in again when it comes again.
                            let _ = self.reload_manifest();
                            return Err(e.into());
                        }
                    }
                }
                (Target::Note(note_id), ItemKind::KeyEpoch) => {
                    // Whose note it is comes from the vault; a read that
                    // fails is this device's failure, not the epoch's: the
                    // cursor stays before it and it is read again.
                    let rule = match self.epoch_rule(note_id) {
                        Ok(rule) => rule,
                        Err(e) => {
                            self.store.advance_cursor(&doc.0, cursor)?;
                            return Err(e);
                        }
                    };
                    match Self::check_epoch(note_id, &rule, &item.data) {
                        Err(e) => s
                            .changes
                            .errors
                            .push(format!("a key change for a note was refused: {e}")),
                        Ok(checked) => {
                            if let Err(e) = self.apply_epoch(s, note_id, &checked) {
                                // Not all of it was written down here (the
                                // vault refused a write): the cursor stays
                                // before it, and the next connection reads it
                                // again rather than going on without it.
                                self.store.advance_cursor(&doc.0, cursor)?;
                                return Err(e);
                            }
                            self.log_epoch(s, note_id, checked.epoch.version, item.seq)?;
                        }
                    }
                }
                (Target::Note(note_id), ItemKind::Data | ItemKind::Base) => {
                    let version = split_update(&item.data).ok().map(|(v, _, _)| v);
                    let newest = self.newest_key_version(note_id)?;
                    if let Some(v) = version
                        && v > newest
                        && v > self.epoch_seen(note_id)?.max(1)
                    {
                        // Sealed under a key no epoch in the note's log
                        // announced, and honest devices never seal ahead of
                        // one: someone who can write sent it to make us wait
                        // for a key that will never come. Skip it.
                        s.changes.errors.push(
                            "an update to a note named a key the note never announced and was skipped"
                                .into(),
                        );
                        cursor = item.seq;
                        continue;
                    }
                    if let Some(v) = version
                        && v > newest
                    {
                        // Sealed under a key we do not have yet (it travels
                        // in the manifest or a key epoch): stop here, keep
                        // the cursor, and come back when it arrives. Until
                        // then the note lacks that update: an export names
                        // it as maybe incomplete, and the catch-up that reads
                        // past it clears that.
                        self.store.set_note_awaiting(note_id)?;
                        s.parked.insert(doc);
                        s.targets.remove(&doc);
                        s.caught_up.remove(&doc);
                        break;
                    }
                    let opened = split_update(&item.data).ok().and_then(|(version, id, _)| {
                        let key = self.note_key_version(note_id, version).ok()?;
                        let plain = key.open_update(note_id, &item.data).ok()?;
                        Some((version, id, plain))
                    });
                    let Some((version, id, plain)) = opened else {
                        s.changes
                            .errors
                            .push("an update to a note could not be opened and was skipped".into());
                        // Part of the note is not here: reading its log to
                        // the end does not make it whole, so an export names
                        // it as maybe incomplete until a key that opens it
                        // has the log read again from the start.
                        self.store.set_note_missing(note_id)?;
                        cursor = item.seq;
                        continue;
                    };
                    // Taken only from the owner or someone holding the
                    // owner's pass for this key, once the note takes only
                    // signed edits.
                    let data = match self.check_incoming(note_id, version, &id, &plain)? {
                        Ok(data) => data,
                        Err(why) => {
                            s.changes.errors.push(why.into());
                            cursor = item.seq;
                            continue;
                        }
                    };
                    let changed = match self.import_remote(note_id, data, id.0) {
                        Ok(changed) => changed,
                        // Changes held here too, under the same ids, that
                        // differ by more than a scrub: two devices under one
                        // peer id, or a fold this version cannot merge.
                        // Skipped, the changes it folded in would never come
                        // again, and stopping the whole sync would hold
                        // every other note: this note alone stops here, its
                        // cursor kept, and is read again on the next
                        // connection (or when a key arrives).
                        Err(e) if crate::scrub_merge::is_refusal(&e) => {
                            s.changes.errors.push(
                                "an update to a note did not match the copy here; that note waits for the next sync"
                                    .into(),
                            );
                            // The note lacks that update until then.
                            self.store.set_note_awaiting(note_id)?;
                            s.parked.insert(doc);
                            s.targets.remove(&doc);
                            s.caught_up.remove(&doc);
                            break;
                        }
                        Err(e) => return Err(e),
                    };
                    if changed {
                        s.changes.notes.insert(note_id.clone());
                        s.changes.tree = true;
                    }
                    // A fold: what it forgot is still in the copy here.
                    if item.kind == ItemKind::Base {
                        self.folded_elsewhere(note_id)?;
                    }
                }
                (Target::Attachment(_), ItemKind::Data) => {
                    if let Some((Some(entry), false)) = &file {
                        if self.take_piece(entry, &item.data)? {
                            // The window shows how much of it came.
                            s.changes.incoming.insert(entry.note.clone());
                            kept_up_to = item.seq;
                        } else {
                            s.changes.errors.push(
                                "a piece of an attached file was not what it should be and was skipped"
                                    .into(),
                            );
                        }
                    }
                }
                (Target::Manifest, ItemKind::KeyEpoch)
                | (Target::Attachment(_), ItemKind::KeyEpoch | ItemKind::Base) => {}
            }
            cursor = item.seq;
        }
        // A piece kept from past where the server emptied an unfinished
        // upload: the sending device is sending it again. A skipped piece
        // moves the cursor but says nothing of that. The cursor and the mark
        // move in one transaction, so a stop between them cannot leave the
        // notice up for a piece that already came (the cursor would be past
        // it, and nothing would read it again).
        let resumed = match target {
            Target::Attachment(id) => self
                .store
                .upload_interrupted(id)?
                .is_some_and(|head| kept_up_to > head)
                .then_some(id),
            _ => None,
        };
        if let Some(id) = resumed {
            self.store.transaction(|st| {
                st.advance_cursor(&doc.0, cursor)?;
                st.clear_upload_interrupted(id)
            })?;
            if let Some((Some(entry), _)) = &file {
                s.changes.incoming.insert(entry.note.clone());
            }
        } else {
            self.store.advance_cursor(&doc.0, cursor)?;
        }
        // Changes of ours may lie right after what was just read.
        match target {
            Target::Manifest => self.manifest_skip_own()?,
            Target::Note(_) => self.note_skip_own(doc)?,
            Target::Attachment(_) => {}
        }
        if let Some((Some(entry), false)) = &file
            && let Some(note) = self.finish_received(entry, &mut s.changes.errors)?
        {
            s.changes.attachments.insert(note);
        }
        if manifest_changed {
            // An entry gone here through another device: the values it held
            // are in what was just stored, until the scrub forgets them (the
            // debt was stored with the change). A failed scrub stays owed
            // and is tried again later.
            if self.manifest.take_removed() {
                let _ = self.maybe_compact_manifest(true);
            }
            // A file added to a note (before its first piece) or taken off
            // it before it came: that note's list of files on their way
            // changed. Told before the projection, which a failure can stop
            // (it is tried again later, and the files it keeps are told as
            // `attachments`).
            if let Some(before) = awaited_before {
                let after = self.awaited_by_note()?;
                s.changes.incoming.extend(changed_notes(&before, &after));
            }
            self.project_manifest_change(s)?;
        }
        Ok(())
    }

    /// Makes this device match the manifest stored from another device:
    /// the notes it erased, who has our notes, the files. Pays the debt in
    /// [`MANIFEST_PROJECT`] only once all of it is done, so a step that
    /// fails is tried again whole by the next poll.
    fn project_manifest_change(&mut self, s: &mut SyncSession) -> Result<()> {
        // A note erased here takes its files with it, so the window
        // reads its list of files again too.
        let erased = self.project_manifest()?;
        s.changes.attachments.extend(erased);
        // Who has our notes, as the account's other devices decided.
        self.project_members()?;
        let files = self.project_attachments(&mut s.changes.errors)?;
        s.changes.attachments.extend(files);
        s.changes.tree = true;
        // New keys may have come with it.
        s.unpark();
        self.store.delete_meta(MANIFEST_PROJECT)?;
        Ok(())
    }

    /// Keeps one piece of a file on its way here. Returns `false` for a
    /// piece that does not fit the file the manifest describes (its place,
    /// its count or its size), which is not kept.
    fn take_piece(
        &mut self,
        entry: &crate::manifest::ManifestAttachment,
        blob: &[u8],
    ) -> Result<bool> {
        let Ok((index, total, sealed)) = split_piece(blob) else {
            return Ok(false);
        };
        if total != entry.pieces
            || !entry.fits()
            || sealed.len() > crate::attachment::MAX_SEALED_PIECE
        {
            return Ok(false);
        }
        self.store
            .put_inbox_piece(&entry.id, index, total, sealed)?;
        Ok(true)
    }

    /// The newest key version announced by a key epoch the server stored
    /// for this note (0 if none we know of).
    fn epoch_seen(&self, note_id: &str) -> Result<u32> {
        Ok(self
            .store
            .meta_u32(&format!("epoch_seen:{note_id}"))?
            .unwrap_or(0))
    }

    /// Only ever moves up, in one statement (see `raise_meta_u32`).
    fn raise_epoch_seen(&self, note_id: &str, version: u32) -> Result<()> {
        Ok(self
            .store
            .raise_meta_u32(&format!("epoch_seen:{note_id}"), version)?)
    }

    /// The newest key epoch of this note that this device read from the
    /// note's log, or made itself and the server stored (0 if none). Unlike
    /// `epoch_seen`, never raised on the server's word alone: a key change
    /// made here must build on the members the newest epoch kept (see
    /// [`Workspace::drop_members_left_out`]).
    fn epoch_read(&self, note_id: &str) -> Result<u32> {
        Ok(self
            .store
            .meta_u32(&format!("{EPOCH_READ}{note_id}"))?
            .unwrap_or(0))
    }

    /// Records the newest key epoch read for a note; never goes back.
    fn raise_epoch_read(&self, note_id: &str, version: u32) -> Result<()> {
        Ok(self
            .store
            .raise_meta_u32(&format!("{EPOCH_READ}{note_id}"), version)?)
    }

    /// An epoch for `version` of `note_id` was read from its log, or one of
    /// ours stored: a turned-back announcement at that version or before
    /// no longer holds the note's edits (see [`EPOCH_TURNED_BACK`]).
    fn clear_turned_back(&self, note_id: &str, version: u32) -> Result<()> {
        let key = format!("{EPOCH_TURNED_BACK}{note_id}");
        if self.store.meta_u32(&key)?.is_some_and(|v| v <= version) {
            self.store.delete_meta(&key)?;
        }
        Ok(())
    }

    /// Remembers that the log of `note_id` holds its key epoch for
    /// `version` at `seq`, in this connection and in the vault, keeping the
    /// newest version. Stored before the cursor moves past the epoch: a
    /// connection cut after that would not read it again, and a removal
    /// owed after a restore waits for this position (CodeRabbit on PR 100).
    ///
    /// > Analogy: noting in the ledger's margin on which page the last
    /// > change of locks was written, so the next shift need not reread the
    /// > whole book to find it.
    fn log_epoch(&self, s: &mut SyncSession, note_id: &str, version: u32, seq: u64) -> Result<()> {
        s.epoch_logged(note_id, version, seq);
        self.store.set_meta(
            &format!("{EPOCH_LOGGED}{note_id}:{version:08x}"),
            &seq.to_be_bytes(),
        )?;
        Ok(())
    }

    /// Where the log of `note_id` holds each key epoch seen here, as
    /// version -> position, from this connection or an earlier one with
    /// the same server (see [`Workspace::log_epoch`]).
    fn stored_epochs(&self, note_id: &str) -> Result<BTreeMap<u32, u64>> {
        let prefix = format!("{EPOCH_LOGGED}{note_id}:");
        Ok(self
            .store
            .meta_prefixed(&prefix)?
            .into_iter()
            .filter_map(|(k, v)| {
                let version = u32::from_str_radix(k.strip_prefix(&prefix)?, 16).ok()?;
                let seq = u64::from_be_bytes(v.as_slice().try_into().ok()?);
                Some((version, seq))
            })
            .collect())
    }

    /// Where the log of `note_id` holds each key epoch, what an earlier
    /// connection stored completed by what this connection read.
    pub(super) fn epoch_positions(
        &self,
        s: &SyncSession,
        note_id: &str,
    ) -> Result<BTreeMap<u32, u64>> {
        let mut all = self.stored_epochs(note_id)?;
        if let Some(live) = s.epochs_logged.get(note_id) {
            all.extend(live);
        }
        Ok(all)
    }

    /// The queued epochs of `note_id` that announce, on a new server (or
    /// one that came back from a backup), keys this device already held:
    /// each mark's meta key and the epoch's outbox id. The newest key's
    /// announcement is marked at [`EPOCH_REUSED`] and the steps below it,
    /// if any, at [`REUSED_STEP`] and their version.
    fn reused_marks(&self, note_id: &str) -> Result<Vec<(String, [u8; 16])>> {
        let top = format!("{EPOCH_REUSED}{note_id}");
        let steps = self.store.meta_prefixed(&format!("{top}{REUSED_STEP}"))?;
        Ok(self
            .store
            .meta(&top)?
            .map(|v| (top.clone(), v))
            .into_iter()
            .chain(steps)
            .filter_map(|(k, v)| Some((k, <[u8; 16]>::try_from(v.as_slice()).ok()?)))
            .collect())
    }

    /// The outbox ids of [`Workspace::reused_marks`].
    fn reused_epochs(&self, note_id: &str) -> Result<HashSet<[u8; 16]>> {
        Ok(self
            .reused_marks(note_id)?
            .into_iter()
            .map(|(_, id)| id)
            .collect())
    }

    /// The lowest key version of `note_id` the server has not confirmed: a
    /// key change of ours still queued, and not yet acked or read back. The
    /// manifest leaves it and every later version out (see
    /// [`Workspace::manifest_note`]): another device that took such a key
    /// from the manifest could seal under a key the server then turns back
    /// in favour of another device's, and nobody else could read those
    /// edits. The announcement of a key we already held (after a move to
    /// another server) does not count: that key is in use already.
    pub(crate) fn unconfirmed_key_from(&self, note_id: &str) -> Result<Option<u32>> {
        let read = self.epoch_read(note_id)?;
        let reused = self.reused_epochs(note_id)?;
        Ok(self
            .store
            .outbox()?
            .into_iter()
            .filter(|(id, n, kind, _)| {
                n == note_id
                    && ItemKind::from_code(*kind as i16) == ItemKind::KeyEpoch
                    && !reused.contains(id)
            })
            .filter_map(|(_, _, _, data)| qn_sync_proto::key_epoch_version(&data))
            .filter(|v| *v > read)
            .min())
    }

    /// A key epoch of one of our notes, made on another device of this
    /// account, leaves out people this device counts in: that device took
    /// them off (its removal perhaps still on its way here) or did not know
    /// of them yet (a share made on a third device). Either way they do not
    /// hold the note's newest key, and a key change made here must not hand
    /// it back to them, so they leave this device's list, with any share to
    /// them still on its way, and stay out here until a share hands them
    /// this key or a newer one (see `members_left_out`). This counts both
    /// the people listed here and those the manifest counts in and this
    /// device has not listed yet. Only people listed, or shared, before
    /// that key count: someone shared under it or later came after the
    /// epoch was made. Our own epochs, read back from the log, change
    /// nothing: whom they left out without our deciding it is owed their
    /// key (see `project_members`). Replaying an epoch changes nothing more.
    fn drop_members_left_out(
        &mut self,
        s: &mut SyncSession,
        note_id: &str,
        epoch: &KeyEpoch,
    ) -> Result<()> {
        if self.epochs_made(note_id)?.contains(&epoch.version) {
            return Ok(());
        }
        // One of ours that the server stored, whose answer this device has
        // not read yet (lost with the connection): it is still queued here.
        // Read back before the answer, it is ours all the same, and the
        // answer owes its key to whoever was listed after it was built
        // (see `owe_missed_by_epoch`).
        if self.epoch_still_queued(note_id, epoch)? {
            return Ok(());
        }
        let kept: HashSet<[u8; 32]> = epoch.envelopes.iter().map(|e| e.recipient_x25519).collect();
        let left_out = |code: &str| parse_share_code(code).is_ok_and(|p| !kept.contains(&p.x25519));
        let gone: Vec<[u8; 16]> = self
            .store
            .members_since(note_id)?
            .into_iter()
            .filter(|(_, code, since)| *since < epoch.version && left_out(code))
            .map(|(account, _, _)| account)
            .collect();
        let mut out = gone.clone();
        for ((note, account), d) in self.decided_members() {
            if note == note_id
                && d.active()
                && d.added.is_some_and(|v| v < epoch.version)
                && left_out(&d.code)
                && !out.contains(&account)
            {
                out.push(account);
            }
        }
        // Who this epoch handed its key to is kept too: someone whose share
        // under an older key is read here only later, and who is missing
        // from it, is left out of it as well (see `epoch_kept`).
        let (kept_key, kept_meta) = self.epochs_kept_with(note_id, epoch.version, &kept)?;
        if out.is_empty() {
            self.store.set_meta(&kept_key, &kept_meta)?;
            return Ok(());
        }
        let people: Vec<([u8; 16], u32)> = out.iter().map(|a| (*a, epoch.version)).collect();
        let (meta_key, meta) = self.left_out_with(note_id, &people)?;
        let (doc, _) = self.note_doc(note_id)?;
        let mut shares = self.pending_shares()?;
        let before = shares.len();
        shares.retain(|p| !(p.doc == doc.0 && gone.contains(&p.member)));
        let shares_changed = shares.len() != before;
        let shares = (!shares.is_empty())
            .then(|| serde_json::to_vec(&shares))
            .transpose()?;
        self.store.transaction(|st| {
            for account in &gone {
                st.remove_member(note_id, account)?;
            }
            st.set_meta(&meta_key, &meta)?;
            st.set_meta(&kept_key, &kept_meta)?;
            if shares_changed {
                match &shares {
                    Some(bytes) => st.set_meta(PENDING_SHARES, bytes)?,
                    None => st.delete_meta(PENDING_SHARES)?,
                }
            }
            Ok(())
        })?;
        if !gone.is_empty() {
            s.changes.tree = true;
            s.changes.errors.push(
                "a key change made on another of your devices left people out of a shared note; they were taken off it here too (share it with them again if they should keep it)"
                    .into(),
            );
        }
        Ok(())
    }

    /// Whether `epoch` is one of ours still in the outbox (same version and
    /// signature).
    fn epoch_still_queued(&self, note_id: &str, epoch: &KeyEpoch) -> Result<bool> {
        Ok(self.store.outbox()?.into_iter().any(|(_, n, kind, data)| {
            n == note_id
                && ItemKind::from_code(kind as i16) == ItemKind::KeyEpoch
                && KeyEpoch::from_wire(&data, note_id)
                    .is_ok_and(|q| q.version == epoch.version && q.signature == epoch.signature)
        }))
    }

    /// The key to seal edits under: the newest one whose epoch the server
    /// already stored (version 1 needs none). A key that only reached us
    /// through this account's manifest, before its epoch is in the log,
    /// waits; the server would refuse it, and the other members could not
    /// open it yet. With no key that old (a member who joined later), the
    /// oldest key we hold, which an epoch in the log did announce.
    pub(crate) fn sealing_key(&self, note_id: &str) -> Result<NoteKey> {
        let cap = self.epoch_seen(note_id)?.max(1);
        let keys = self.store.note_keys(note_id)?;
        let version = keys
            .iter()
            .rev()
            .find(|(v, _)| *v <= cap)
            .or_else(|| keys.first())
            .map(|(v, _)| *v)
            .ok_or_else(|| CoreError::NotFound(format!("key for note {note_id}")))?;
        self.note_key_version(note_id, version)
    }

    /// The key a share hands over: the newest the server stored (see
    /// [`Workspace::sealing_key`]), and only once its epoch was read here
    /// (or is our own, acked). Until then this device's member list may
    /// still name someone that epoch left out, and handing them the key
    /// would undo the removal another device of ours made. Reading the
    /// epoch takes them off (see [`Workspace::drop_members_left_out`]).
    fn share_key(&self, note_id: &str) -> Result<NoteKey> {
        let key = self.sealing_key(note_id)?;
        if key.version >= 2 && self.epoch_read(note_id)? < key.version {
            return Err(CoreError::Invalid(
                "this note's newest key, made on another of your devices, is still on its way here; share it again once it has synced"
                    .into(),
            ));
        }
        Ok(key)
    }

    /// The newest key version this vault holds for a note, or 0 for none.
    fn newest_key_version(&self, note_id: &str) -> Result<u32> {
        Ok(self
            .store
            .note_keys(note_id)?
            .last()
            .map(|(v, _)| *v)
            .unwrap_or(0))
    }

    /// A signed key change from the note's owner: take our new key, or learn
    /// that we were removed.
    #[cfg(test)]
    fn accept_epoch(&mut self, s: &mut SyncSession, note_id: &str, data: &[u8]) -> Result<()> {
        let rule = self.epoch_rule(note_id)?;
        let checked = Self::check_epoch(note_id, &rule, data)?;
        self.apply_epoch(s, note_id, &checked)
    }

    /// What a key epoch of `note_id` must show to be taken, read from the
    /// vault (an error here is this device's failure, not the epoch's).
    fn epoch_rule(&self, note_id: &str) -> Result<EpochRule> {
        let owner = self.note_owner_account(note_id)?;
        Ok(EpochRule {
            dsa: self.account_dsa(&owner)?,
            pq_seen: self.epoch_pq_seen(note_id)?,
            owner,
        })
    }

    /// A key epoch of `note_id` that its owner signed, under `rule` (see
    /// [`EpochRule`]). An error here means the epoch itself is not one to
    /// take; it reads nothing from the vault (no `self`), so a failed read is
    /// never taken for a bad epoch. The note's id comes from the log the
    /// epoch was read from: one that names another note, or was moved here
    /// from another note's log, is refused.
    fn check_epoch(note_id: &str, rule: &EpochRule, data: &[u8]) -> Result<CheckedEpoch> {
        let epoch = KeyEpoch::from_wire(data, note_id)?;
        if account_of(&epoch.owner) != rule.owner {
            return Err(CoreError::Invalid("it is not from the note's owner".into()));
        }
        // The owner's ML-DSA key is put to work when the epoch carries an
        // ML-DSA signature (it must then hold) or when this version must
        // carry one; otherwise the epoch is from before the owner updated,
        // and Ed25519 alone is checked, as an older app checks it.
        let required = rule.pq_seen > 0 && epoch.version >= rule.pq_seen;
        let dsa = rule
            .dsa
            .as_ref()
            .filter(|_| required || !epoch.pq_signature.is_empty());
        epoch.verify(Signatory {
            identity: &epoch.owner,
            dsa,
        })?;
        Ok(CheckedEpoch {
            pq_checked: dsa.is_some(),
            epoch,
        })
    }

    /// The earliest version of this note's key epochs this device took
    /// with the owner's ML-DSA signature checked, or made itself (0 if
    /// none): from it on, every epoch must carry one (see [`EpochRule`]).
    fn epoch_pq_seen(&self, note_id: &str) -> Result<u32> {
        Ok(self
            .store
            .meta_u32(&format!("epoch_pq:{note_id}"))?
            .unwrap_or(0))
    }

    /// Marks `version` as double-sealed for this note: the boundary only
    /// ever moves down, so an epoch once required to carry the ML-DSA
    /// signature stays required (a later, newer one never frees it).
    fn lower_epoch_pq(&self, note_id: &str, version: u32) -> Result<()> {
        Ok(self
            .store
            .lower_meta_u32(&format!("epoch_pq:{note_id}"), version)?)
    }

    /// Whether a key epoch this device sent carries an ML-DSA signature that
    /// holds under our own key: one queued before the update to v0.9.51 has
    /// none, and an epoch sealed for another account is not ours to vouch for.
    fn signed_with_our_dsa(&self, epoch: &KeyEpoch) -> bool {
        let me = self.identity.public();
        let dsa = self.identity.dsa_key();
        !epoch.pq_signature.is_empty()
            && epoch.owner == me
            && epoch
                .verify(Signatory {
                    identity: &me,
                    dsa: Some(&dsa),
                })
                .is_ok()
    }

    /// A key epoch read from one of our notes' logs that hands the key to
    /// someone removed here, at or after the key their removal left them
    /// out of (a server restored from a copy older than the removal can
    /// make another device's epoch the winner): the key changes again, on
    /// top of it, leaving them out, and the note's edits wait for that new
    /// key. Like a lock changed at the same time by two locksmiths, one of
    /// whom still had the old list of key holders: the door gets one more
    /// new lock before anything goes into the room. Only an epoch as new as
    /// our newest key counts: an older one read again after that new lock
    /// changes nothing. A removal already waiting on a key change for that
    /// person, or on one of ours still on its way, is enough on its own.
    /// Someone removed whose share code no
    /// device recorded (listed before the shared list, and removed before
    /// this device handed its list over) cannot be told apart in the
    /// epoch: any key handed to someone this device does not know then
    /// counts as handed to them, and the key changes again all the same
    /// (one lock too many costs a key change; one too few, the room).
    fn owe_rotation_for_removed(
        &mut self,
        note_id: &str,
        version: u32,
        kept: &HashSet<[u8; 32]>,
        newest: u32,
    ) -> Result<()> {
        if version < newest {
            return Ok(());
        }
        let decided: Vec<([u8; 16], Decided)> = self
            .decided_members()
            .into_iter()
            .filter(|((note, _), _)| note == note_id)
            .map(|((_, account), d)| (account, d))
            .collect();
        let removed_by = |d: &Decided| !d.active() && d.removed.is_some_and(|r| r <= version);
        let x25519_of = |code: &str| parse_share_code(code).ok().map(|p| p.x25519);
        let mut handed: Vec<[u8; 16]> = decided
            .iter()
            .filter(|(_, d)| removed_by(d) && x25519_of(&d.code).is_some_and(|x| kept.contains(&x)))
            .map(|(account, _)| *account)
            .collect();
        // Everyone this device can name in an epoch: us, whoever is listed
        // here, and whoever the manifest records a share code for.
        let codeless: Vec<[u8; 16]> = decided
            .iter()
            .filter(|(_, d)| removed_by(d) && x25519_of(&d.code).is_none())
            .map(|(account, _)| *account)
            .collect();
        // Someone listed here only by a share of ours the server has not
        // answered yet is not vouched for: a refusal takes them off again.
        let mut awaits_share = false;
        if !codeless.is_empty() {
            let mut known: HashSet<[u8; 32]> = HashSet::from([self.identity.public().x25519]);
            known.extend(decided.iter().filter_map(|(_, d)| x25519_of(&d.code)));
            let unanswered = self.unanswered_share_keys(note_id)?;
            let mut listed = HashSet::new();
            for (_, code) in self.store.members(note_id)? {
                listed.extend(x25519_of(&code));
            }
            let vouched: HashSet<[u8; 32]> = known
                .iter()
                .chain(listed.difference(&unanswered))
                .copied()
                .collect();
            known.extend(listed);
            if kept.iter().any(|x| !known.contains(x)) {
                handed.extend(codeless);
            } else {
                awaits_share = kept.iter().any(|x| !vouched.contains(x));
            }
        }
        let mut pending = self.pending_revokes()?;
        let before = pending.len();
        if !handed.is_empty() {
            let (doc, _) = self.note_doc(note_id)?;
            for member in handed {
                // A key change already owed for them, or one of ours that
                // leaves them out and is still on its way (the note's edits
                // wait behind it, and if it loses, it owes the key change
                // itself; see `abandon_epochs`), is enough.
                let waiting = pending.iter().any(|p| {
                    p.doc == doc.0
                        && p.member == member
                        && (p.rotate_after.is_some() || !p.epoch_stored)
                });
                if !waiting {
                    pending.push(PendingRevoke {
                        epoch: [0; 16],
                        doc: doc.0,
                        member,
                        epoch_stored: false,
                        epoch_seq: None,
                        rotate_after: Some(version),
                    });
                }
            }
        }
        let revokes = (pending.len() != before)
            .then(|| serde_json::to_vec(&pending))
            .transpose()?;
        let mark = format!("{EPOCH_AWAITS_SHARE}{note_id}");
        let mark_value = awaits_share.then(|| awaits_share_bytes(version, kept));
        // One transaction: the key change owed and the hold on the note's
        // edits go together, so no stop between them lets an edit out
        // without either (CodeRabbit on PR 100).
        self.store.transaction(|st| {
            if let Some(bytes) = &revokes {
                st.set_meta(PENDING_REVOKES, bytes)?;
            }
            match &mark_value {
                Some(value) => st.set_meta(&mark, value)?,
                None => st.delete_meta(&mark)?,
            }
            Ok(())
        })?;
        Ok(())
    }

    /// The notes whose edits and folds wait for the key itself, before any
    /// epoch of theirs is queued: one owed a key change that leaves a
    /// removed member out (its earlier epoch lost, or another device's
    /// epoch handed them the key), until that change is queued; one whose
    /// key announcement was turned back, until the log's epoch for that
    /// version is read; and one whose key went to someone known here only
    /// by a share still waiting on the server's answer. Under the key in
    /// use now, someone removed could read them.
    ///
    /// > Analogy: the door of a room whose lock is in doubt stays shut to
    /// > deliveries, whether a letter or the whole archive, until the
    /// > locksmith has been.
    fn notes_held_for_key(&self, s: &SyncSession) -> Result<HashSet<String>> {
        let mut held = HashSet::new();
        for p in self
            .pending_revokes()?
            .iter()
            .filter(|p| p.rotate_after.is_some())
        {
            if let Some(Target::Note(note_id)) = s.targets.get(&Fixed(p.doc)) {
                held.insert(note_id.clone());
            }
        }
        for prefix in [EPOCH_TURNED_BACK, EPOCH_AWAITS_SHARE] {
            for (key, _) in self.store.meta_prefixed(prefix)? {
                if let Some(note_id) = key.strip_prefix(prefix) {
                    held.insert(note_id.to_owned());
                }
            }
        }
        Ok(held)
    }

    /// The X25519 keys of the people `note_id` is shared with by a share of
    /// ours the server has not answered yet, who were not members before
    /// it: listed here, but not vouched for until it is granted.
    fn unanswered_share_keys(&self, note_id: &str) -> Result<HashSet<[u8; 32]>> {
        Ok(self
            .pending_shares()?
            .iter()
            .filter(|p| p.note_id == note_id && !p.granted && !p.was_member)
            .filter_map(|p| parse_share_code(&p.code).ok().map(|c| c.x25519))
            .collect())
    }

    /// Runs again the check of [`Workspace::owe_rotation_for_removed`] for
    /// each note that waited on a share of ours (see [`EPOCH_AWAITS_SHARE`])
    /// once no unanswered share is left for it: the server's answer now
    /// says whether the key went to someone vouched for.
    ///
    /// > Analogy: a new key handed to a guest whose invitation is still in
    /// > the post; once the reply comes, either they are expected, or the
    /// > lock is changed.
    fn shares_answered_recheck(&mut self) -> Result<()> {
        for (key, value) in self.store.meta_prefixed(EPOCH_AWAITS_SHARE)? {
            let Some(note_id) = key.strip_prefix(EPOCH_AWAITS_SHARE) else {
                continue;
            };
            if !self.unanswered_share_keys(note_id)?.is_empty() {
                continue;
            }
            // The mark goes only with the check's outcome (see
            // `owe_rotation_for_removed`). A newer key alone settles
            // nothing: it may have come through the manifest, its epoch
            // (and who it hands the key to) not read yet. Like a cheque
            // that arrived before its remittance slip, it waits until the
            // slip says who was paid; reading that epoch redoes this check
            // for its own recipients (CodeRabbit on PR 100).
            let newest = self.newest_key_version(note_id)?;
            match awaits_share_parts(&value) {
                Some((version, kept)) if version >= newest => {
                    self.owe_rotation_for_removed(note_id, version, &kept, newest)?;
                }
                Some(_) if self.epoch_read(note_id)? < newest => {}
                _ => self.store.delete_meta(&key)?,
            }
        }
        Ok(())
    }

    /// Takes in a checked key epoch. An error here is this device failing
    /// to write it down: the epoch is read again later.
    fn apply_epoch(
        &mut self,
        s: &mut SyncSession,
        note_id: &str,
        checked: &CheckedEpoch,
    ) -> Result<()> {
        let epoch = &checked.epoch;
        // Announced in the note's log, whether or not the key is for us.
        self.raise_epoch_seen(note_id, epoch.version)?;
        self.clear_turned_back(note_id, epoch.version)?;
        if checked.pq_checked {
            self.lower_epoch_pq(note_id, epoch.version)?;
        }
        let newest = self.newest_key_version(note_id)?;
        if self.store.note_owner(note_id)?.is_none() {
            self.drop_members_left_out(s, note_id, epoch)?;
            let kept = epoch.envelopes.iter().map(|e| e.recipient_x25519).collect();
            self.owe_rotation_for_removed(note_id, epoch.version, &kept, newest)?;
            self.raise_epoch_read(note_id, epoch.version)?;
        }
        let key = match epoch.key_for(&self.identity) {
            Ok(key) => key,
            Err(e) => {
                s.changes
                    .errors
                    .push(format!("a key change for a note was refused: {e}"));
                return Ok(());
            }
        };
        // Signed by the owner with the rest of the epoch: from this key on,
        // the note takes only signed edits, and here is our pass if we may
        // edit under it.
        let mut learned = false;
        if epoch.signed {
            learned |= self.lower_signed_from(note_id, epoch.version)?;
        }
        // Signed with it too: from this key on, edits carry both
        // signatures (ML-DSA part c3). Before the passes, which must then
        // be hybrid.
        if epoch.edits_pq {
            learned |= self.lower_edits_pq_from(note_id, epoch.version)?;
        }
        if let Some(key) = &key {
            let me = self.identity.public();
            match epoch.editor_passes(key) {
                Ok(passes) => {
                    for (editor, pass) in passes {
                        if editor == me {
                            learned |= self.keep_editor_pass(note_id, epoch.version, &pass)?;
                        }
                    }
                }
                Err(e) => s.changes.errors.push(format!(
                    "the editors' passes in a key change were refused: {e}"
                )),
            }
        }
        // On every read of a signed epoch, not only when something was
        // learned now: a read cut short after saving these but before the
        // manifest was written learns nothing the second time, and the
        // other devices would never hear of them. Writing the same entry
        // again changes nothing in the manifest.
        if (learned || epoch.signed) && self.store.note(note_id).is_ok() {
            self.mirror_note(note_id)?;
        }
        match key {
            Some(key) if key.version <= newest => {
                // Ours, a replay, or a version we hold a different key for:
                // one of our own epochs that lost to this one (the server
                // keeps one epoch per version, so the log is the authority).
                // Nothing was sealed under ours; take the winner's.
                if self.note_key_version(note_id, key.version).ok().as_ref() != Some(&key) {
                    self.store_note_key(note_id, &key)?;
                    s.unpark();
                }
            }
            Some(key) => {
                self.store_note_key(note_id, &key)?;
                s.unpark();
            }
            None if epoch.version <= newest => {}
            None => {
                if self.store.note_owner(note_id)?.is_some() {
                    self.store.set_shared_revoked(note_id, true)?;
                    s.changes.tree = true;
                }
            }
        }
        Ok(())
    }

    /// One version of a note's key, opened with the Master Key.
    fn note_key_version(&self, note_id: &str, version: u32) -> Result<NoteKey> {
        let raw = self
            .store
            .note_keys(note_id)?
            .into_iter()
            .find(|(v, _)| *v == version)
            .map(|(_, raw)| raw)
            .ok_or_else(|| CoreError::NotFound(format!("key {version} for note {note_id}")))?;
        let wrapped: WrappedNoteKey = serde_json::from_slice(&raw)?;
        Ok(wrapped.unwrap(&self.mk)?)
    }

    // ---------------------------------------------------------------- sharing

    /// Sharing decisions are taken on what this device has read of the
    /// account's list (the manifest): a share, role change or removal
    /// made before another device's decision was read here could be
    /// ordered before it (its `seq` is one more than the highest read), and
    /// lose to a decision it means to replace.
    fn members_read(&self, s: &SyncSession) -> Result<()> {
        if !s.caught_up.contains(&self.manifest_doc()) {
            return Err(CoreError::Invalid(
                "the list of people on your notes is still syncing; try again in a moment".into(),
            ));
        }
        Ok(())
    }

    /// Shares one of our notes with the person whose share code this is.
    /// Returns the messages to send now (sharing needs a connection, since
    /// the server must know the person).
    pub fn share_note(
        &mut self,
        s: &mut SyncSession,
        note_id: &str,
        code: &str,
        role: Role,
    ) -> Result<Vec<ClientMsg>> {
        s.connected_to("share")?;
        self.same_account(s)?;
        let recipient = parse_share_code(code)?;
        if recipient == self.identity.public() {
            return Err(CoreError::Invalid("that is your own share code".into()));
        }
        let (doc, ours) = self.note_doc(note_id)?;
        if !ours {
            return Err(CoreError::Invalid(
                "only the owner can share this note".into(),
            ));
        }
        self.members_read(s)?;
        // A removal the server has not confirmed would land after this
        // grant and undo it, and its new key may not be stored yet.
        if self.pending_revokes()?.iter().any(|p| p.doc == doc.0) {
            return Err(CoreError::Invalid(
                "a removal from this note is still on its way to the server; share it again in a moment"
                    .into(),
            ));
        }
        let row = self.store.note(note_id)?;
        if !row.kind.is_note() {
            return Err(CoreError::Invalid(
                "conversations and memories are not shared".into(),
            ));
        }
        // An invite is sealed only in the hybrid suite (entrega 8b): one to
        // someone whose card is not pinned yet waits for it. Someone already
        // on the note holds its key anyway, so sharing with them again (a
        // new role, maybe with a key change) goes out now, in the classic
        // suite as a key change would: waiting could leave an editor's
        // rights in place for as long as they keep the old app.
        if !self.has_card(&recipient)? && !self.is_member(note_id, &account_of(&recipient))? {
            return self.await_card(note_id, &recipient, role);
        }
        // The newest key the server stored, whose epoch was read here: a
        // newer one that only reached us through the manifest would be
        // turned back, or could hand the key to someone that epoch left out.
        let key = self.share_key(note_id)?;
        let member = account_of(&recipient);
        // A removal of this person decided on another of our devices may
        // name a key whose epoch has not reached the server yet (that
        // device sends one key change at a time). A share under an older
        // key counts for nothing against it (see `members`), so it would
        // be lost without a word: it waits for that key instead.
        if self
            .decided_members()
            .get(&(note_id.to_owned(), member.0))
            .and_then(|d| d.removed)
            .is_some_and(|removed| removed > key.version)
        {
            return Err(CoreError::Invalid(
                "this person's removal, made on another of your devices, is still on its way here; share it again once it has synced"
                    .into(),
            ));
        }
        // Sharing again as a reader with someone who may hold an editor's
        // pass (this device lists them as an editor, maybe from a share
        // still on its way) changes the key, as a role change does: their
        // pass is for one key, and the new key's epoch gives them none.
        let rekey = role == Role::Reader
            && self
                .store
                .members_with_roles(note_id)?
                .into_iter()
                .any(|(a, _, r)| a == member.0 && role_of(&r) == Role::Editor);
        if rekey && !self.members_settled(note_id)? {
            return Err(CoreError::Invalid(
                "this note's newest key, made on another of your devices, is still on its way here; try again once it has synced"
                    .into(),
            ));
        }
        let rekeys = rekey.then(|| self.role_rekeys_owing(note_id)).transpose()?;
        let (payload, left_out) = self.share_payload_full(note_id, &recipient, role, &key)?;
        let code = share_code(&recipient);
        let mut pending = self.pending_shares()?;
        // What the server last confirmed for them: a share to them still
        // waiting for its grant already changed the local row, so its own
        // record of their role before it is the one to restore on refusal.
        let earlier = pending
            .iter()
            .find(|p| p.doc == doc.0 && p.member == member.0);
        let (prev_role, was_member) = match earlier.filter(|p| !p.granted) {
            Some(earlier) => (earlier.prev_role, earlier.was_member),
            None => {
                let prev_role = self
                    .store
                    .members_with_roles(note_id)?
                    .into_iter()
                    .find(|(a, _, _)| *a == member.0)
                    .map(|(_, _, r)| role_of(&r));
                (prev_role, prev_role.is_some())
            }
        };
        // Whether they hold the note's keys already. A share to them still
        // on the list, granted or not, has not handed its envelope over
        // (a share leaves the list on `Sent`), so its own answer carries
        // over: the server listing them does not mean they hold the keys.
        let keys_held = earlier.map_or(was_member, PendingShare::holds_keys);
        // A share to the same person still on its way is replaced. Its
        // grant, if not answered yet, is kept on the new share: the server
        // may yet grant it, and then holds them with that role.
        let mut superseded = Vec::new();
        for p in pending
            .iter()
            .filter(|p| p.doc == doc.0 && p.member == member.0 && !p.granted)
        {
            superseded.extend(p.superseded.iter().cloned());
            superseded.push(Superseded {
                nonce: p.nonce,
                role: p.role,
                key_version: p.key_version,
            });
        }
        pending.retain(|p| !(p.doc == doc.0 && p.member == member.0));
        let mut share = PendingShare {
            doc: doc.0,
            member: member.0,
            note_id: note_id.to_owned(),
            role,
            key_version: key.version,
            payload,
            was_member,
            granted: false,
            nonce: share_nonce()?,
            prev_role,
            code: code.clone(),
            reseal_for: None,
            superseded,
            recorded: None,
            recorded_seq: None,
            fold: false,
            keys_held: Some(keys_held),
        };
        // An invite that could not carry every older key (a note whose key
        // changed a hundred times or more) would leave the person unable to
        // read edits made under the keys left out, maybe the note's whole
        // text. The note's history on the server is folded first into one
        // snapshot under the key this invite hands over, so they read the
        // note as it is now, with all its history inside the snapshot.
        // Someone who already holds the note's keys needs none of it. A fold that cannot
        // be made yet (the note still syncing) stops the share, before
        // anything is written: sharing again in a moment works. The grant
        // waits for the server's `Compacted` (`folded_shares_released`);
        // the share remembers the fold on disk, so a refusal or a lost
        // answer folds again on the next connection before any grant.
        // An invite that waited here for this person's card is replaced by
        // this share, in the same write: its older role never goes out
        // after it.
        let awaiting = self.awaiting_without(note_id, &code)?;
        let roles = match self.roles_after_share(doc.0, member.0)? {
            Some(r) if r.is_empty() => Some(None),
            Some(r) => Some(Some(serde_json::to_vec(&r)?)),
            None => None,
        };
        // The fold, last before the write: it goes in the session's folds
        // on their way (see `SyncSession::folds_in_flight`), and once on
        // this connection, so the poll does not send it a second time
        // (`fold_ready`). A write that fails gives it back (see below).
        let fold = if left_out && !keys_held {
            self.compact_note(s, note_id)?
        } else {
            Vec::new()
        };
        share.fold = !fold.is_empty();
        let first = if share.fold {
            s.folds_sent.insert(doc);
            fold
        } else {
            vec![grant_msg(&share)]
        };
        let folding = share.fold;
        pending.push(share);
        let stored = serde_json::to_vec(&pending)
            .map_err(CoreError::from)
            .and_then(|pending| {
                Ok(self.store.transaction(|st| {
                    // The removal's record stays until the grant goes
                    // through (see the `Granted`): a grant turned back
                    // must leave it, or a server that comes back from a
                    // backup is never told again (CodeRabbit on PR 100).
                    st.add_member_since(note_id, &member.0, &code, role_name(role), key.version)?;
                    st.remember_contact(&member.0, &code, now_ms())?;
                    st.set_meta(PENDING_SHARES, &pending)?;
                    if let Some(left) = &awaiting {
                        left.save(st)?;
                    }
                    if let Some(bytes) = &rekeys {
                        st.set_meta(ROLE_REKEYS, bytes)?;
                    }
                    match &roles {
                        Some(Some(bytes)) => st.set_meta(members::PENDING_ROLES, bytes),
                        Some(None) => st.delete_meta(members::PENDING_ROLES),
                        None => Ok(()),
                    }
                })?)
            });
        if let Err(e) = stored {
            // Nothing written, so the fold does not go.
            if folding {
                s.release(&first);
            }
            return Err(e);
        }
        // The key change is owed (saved above): if it fails now, the next
        // poll makes it (`role_rekeys_owed`).
        if rekey && let Err(e) = self.rotate(note_id, None) {
            eprintln!("could not change the key after a role change, will try again: {e}");
        }
        // Either the grant, or the fold whose confirmation lets it go.
        Ok(first)
    }

    /// The role a share still on its way is sealed with when it goes again
    /// under a newer key: never more than the person's role here now. A
    /// change to reader made after the share made that newer key, and its
    /// epoch gave them no pass; sealing the share's own older role would
    /// hand them one for it. The grant keeps the share's role, so the
    /// server applies the share and then the change, in that order.
    fn sealing_role(&self, p: &PendingShare) -> Result<Role> {
        if p.role == Role::Reader {
            return Ok(Role::Reader);
        }
        let now = self
            .store
            .members_with_roles(&p.note_id)?
            .into_iter()
            .find(|(a, _, _)| *a == p.member)
            .map(|(_, _, r)| role_of(&r));
        Ok(if now == Some(Role::Reader) {
            Role::Reader
        } else {
            p.role
        })
    }

    /// Seals share `p` again for `recipient` under `key`, in the role it
    /// may be sealed in now, and gives it `key`'s version and a fresh nonce
    /// (a late reply to the old envelope then matches nothing).
    fn seal_share_again(
        &self,
        p: &mut PendingShare,
        recipient: &PublicIdentity,
        key: &NoteKey,
    ) -> Result<()> {
        let role = self.sealing_role(p)?;
        let (payload, left_out) = self.share_payload_full(&p.note_id, recipient, role, key)?;
        p.payload = payload;
        // Sealed under a newer key, the invite may now leave older keys
        // out too: a grant still to go folds the history first.
        p.fold |= left_out && !p.holds_keys();
        p.key_version = key.version;
        p.nonce = share_nonce()?;
        Ok(())
    }

    /// The envelope that hands `key` to `recipient`, with the note's kind
    /// and title sealed under that same key. The note id and the context
    /// (role, time, editor pass, handover) go in the envelope's hidden part
    /// (entrega 8b2): the stored invite shows none of them.
    fn share_payload(
        &self,
        note_id: &str,
        recipient: &PublicIdentity,
        role: Role,
        key: &NoteKey,
    ) -> Result<Vec<u8>> {
        Ok(self.share_payload_full(note_id, recipient, role, key)?.0)
    }

    /// [`Self::share_payload`], and whether some older key was left out
    /// for want of room: the person then cannot read the edits made under
    /// it, and `share_note` folds the note's history on the server first
    /// (see there).
    fn share_payload_full(
        &self,
        note_id: &str,
        recipient: &PublicIdentity,
        role: Role,
        key: &NoteKey,
    ) -> Result<(Vec<u8>, bool)> {
        let row = self.store.note(note_id)?;
        let envelope_id: [u8; 16] = qn_crypto::random_bytes()?;
        let pass = match role {
            Role::Editor => {
                let dsa = self.signer_dsa(recipient)?;
                let pass = EditorPass::issue_hybrid(
                    &self.identity,
                    note_id,
                    key.version,
                    recipient,
                    dsa.as_ref(),
                )?;
                Some(to_hex(&pass.to_bytes()))
            }
            _ => None,
        };
        let context = serde_json::to_vec(&ShareContext {
            role: role_name(role).into(),
            envelope_id: Fixed(envelope_id).to_hex(),
            issued_at: now_ms(),
            signed_from: self.signed_from(note_id)?,
            edits_pq_from: self.edits_pq_from(note_id)?,
            pass,
            handover: self.own_handover()?,
        })?;
        // Hybrid with the person's pinned card. A share sealed before
        // entrega 8b and sealed again now, for someone with no card yet,
        // stays classic as it was.
        let inside = InviteInside {
            note_id,
            context: &context,
        };
        let envelope = seal_invite(&self.identity, &self.recipient_for(recipient)?, key, inside)?;
        // The title with its links unread: the invite never carries the
        // title of a linked note the person may not be given.
        let meta = serde_json::to_vec(&ShareMeta {
            kind: row.kind.as_str().into(),
            title: self.share_title(&row)?,
        })?;
        let mut payload = SharePayload {
            envelope,
            meta: key.encrypt(note_id, ContentKind::Meta, &meta)?,
            older: Vec::new(),
        };
        // The older keys go newest first, as many as fit under the
        // server's limit for an envelope: past it the server turns the
        // envelope back after the grant, and the person would be in without
        // a key. A note that changed key a few hundred times hands over its
        // most recent history and leaves out the oldest.
        let mut size = serde_json::to_vec(&payload)?.len();
        let mut held = self.store.note_keys(note_id)?;
        held.reverse();
        let mut left_out = false;
        for (version, raw) in held {
            if version >= key.version {
                continue;
            }
            let wrapped: WrappedNoteKey = serde_json::from_slice(&raw)?;
            let entry = OlderKey {
                version,
                sealed: key.seal_older(note_id, &wrapped.unwrap(&self.mk)?)?,
            };
            // The entry and the comma before it (or the field's name and
            // brackets, for the first).
            let grows = serde_json::to_vec(&entry)?.len()
                + if payload.older.is_empty() {
                    OLDER_FIELD
                } else {
                    1
                };
            if size + grows > MAX_SMALL_BLOB {
                left_out = true;
                break;
            }
            size += grows;
            payload.older.push(entry);
        }
        let bytes = serde_json::to_vec(&payload)?;
        debug_assert!(bytes.len() == size || payload.older.is_empty());
        Ok((bytes, left_out))
    }

    /// The older keys an invite carries, opened under the key it hands
    /// over. Any one that does not open, a version at or above that key,
    /// a version twice or too many of them refuse the whole invite: the
    /// owner's app seals every one of them, so a failure here is a payload
    /// someone changed on the way.
    fn open_older_keys(p: &SharePayload, key: &NoteKey) -> Result<Vec<NoteKey>> {
        if p.older.len() > MAX_OLDER_KEYS {
            return Err(CoreError::Invalid(
                "the invite carries too many keys".into(),
            ));
        }
        let mut seen = HashSet::new();
        let mut out = Vec::with_capacity(p.older.len());
        for o in &p.older {
            if !seen.insert(o.version) {
                return Err(CoreError::Invalid(
                    "the invite carries a key version twice".into(),
                ));
            }
            let older = key
                .open_older(&p.envelope.note_id, o.version, &o.sealed)
                .map_err(|_| {
                    CoreError::Invalid("one of the invite's older keys does not open".into())
                })?;
            out.push(older);
        }
        Ok(out)
    }

    /// The shares not yet delivered (see [`PENDING_SHARES`]).
    fn pending_shares(&self) -> Result<Vec<PendingShare>> {
        match self.store.meta(PENDING_SHARES)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Vec::new()),
        }
    }

    /// Saves the shares not yet delivered, removing the entry when none are left.
    fn put_pending_shares(&self, pending: &[PendingShare]) -> Result<()> {
        if pending.is_empty() {
            self.store.delete_meta(PENDING_SHARES)
        } else {
            self.store
                .set_meta(PENDING_SHARES, &serde_json::to_vec(pending)?)
        }
        .map_err(Into::into)
    }

    /// What every share still on its way needs next: the grant, or, once
    /// granted, the envelope. A share whose envelope waits for a newer key
    /// (`reseal_for`) is left to [`Workspace::reseal_envelopes`]. A share
    /// written before shares carried a nonce gets one now, kept on disk, so
    /// its replies find it.
    fn shares_owed(&mut self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        let mut pending = self.pending_shares()?;
        let mut changed = false;
        for p in pending.iter_mut().filter(|p| p.nonce == 0) {
            p.nonce = share_nonce()?;
            changed = true;
        }
        let queued = self.queued_key_changes()?;
        let mut out = Vec::new();
        for p in pending.iter_mut().filter(|p| p.reseal_for.is_none()) {
            self.share_step(s, p, &queued, &mut out, &mut changed)?;
        }
        if changed {
            self.put_pending_shares(&pending)?;
        }
        Ok(out)
    }

    /// [`Self::grant_or_fold`] for a share outside
    /// [`Self::grants_released`]: one that waits is held for it, and a
    /// failure gives back what was built in `out` before returning, so
    /// nothing of it goes: its grants are held for a later poll and its
    /// folds may go again (`SyncSession::release`).
    fn share_step(
        &mut self,
        s: &mut SyncSession,
        p: &mut PendingShare,
        queued: &HashSet<String>,
        out: &mut Vec<ClientMsg>,
        changed: &mut bool,
    ) -> Result<()> {
        match self.grant_or_fold(s, p, queued, out, changed) {
            Ok(true) => Ok(()),
            Ok(false) => {
                s.grants_held.insert(p.nonce);
                Ok(())
            }
            Err(e) => {
                s.release(out);
                Err(e)
            }
        }
    }

    /// The next step of a share not delivered yet: `true` when its grants
    /// (or, once granted, its envelope) were pushed to `out`. It waits
    /// (`false`) while [`Self::grant_ready`] holds a grant, and while the
    /// note's history is still to be folded for it ([`Self::fold_ready`]),
    /// whose fold may be pushed meanwhile: also after the grant, when an
    /// envelope turned back was sealed again and leaves older keys out
    /// ([`Self::reseal_envelopes`]). `changed` is set when the share
    /// changed and must be saved.
    fn grant_or_fold(
        &mut self,
        s: &mut SyncSession,
        p: &mut PendingShare,
        queued: &HashSet<String>,
        out: &mut Vec<ClientMsg>,
        changed: &mut bool,
    ) -> Result<bool> {
        if p.granted {
            if !self.fold_ready(s, p, out, changed)? {
                return Ok(false);
            }
            out.push(envelope_msg(p));
            return Ok(true);
        }
        let Some(sealed_again) = self.grant_ready(p, queued)? else {
            return Ok(false);
        };
        *changed |= sealed_again;
        if !self.fold_ready(s, p, out, changed)? {
            return Ok(false);
        }
        out.extend(grants_of(p));
        Ok(true)
    }

    /// Whether share `p` needs no fold before its grant (see
    /// `PendingShare::fold`). If it does, the fold goes once per
    /// connection, when the note is caught up and no key change of ours is
    /// queued for it ([`Self::compact_note`]); the grant then waits for
    /// `Compacted` ([`Self::folded_shares_released`]). Nothing on the
    /// server to fold (an empty log) needs no fold.
    fn fold_ready(
        &mut self,
        s: &mut SyncSession,
        p: &mut PendingShare,
        out: &mut Vec<ClientMsg>,
        changed: &mut bool,
    ) -> Result<bool> {
        if !p.fold {
            return Ok(true);
        }
        let doc = Fixed(p.doc);
        if s.folds_sent.contains(&doc) || s.folds_in_flight.contains_key(&doc) {
            return Ok(false);
        }
        if matches!(
            self.store.note(&p.note_id),
            Err(qn_store::StoreError::NotFound(_))
        ) {
            // The note is gone here (erased, its document owed a deletion):
            // there is no history of ours to fold. The grant goes as it is
            // and the server answers it, as `grant_ready` lets a grant for
            // a note without a key go; waiting would fail every poll.
            p.fold = false;
            *changed = true;
            return Ok(true);
        }
        match self.compact_note(s, &p.note_id) {
            Ok(fold) if fold.is_empty() => {
                p.fold = false;
                *changed = true;
                Ok(true)
            }
            Ok(fold) => {
                s.folds_sent.insert(doc);
                out.extend(fold);
                Ok(false)
            }
            // Not yet (the note still syncing, a new key on its way): the
            // next poll asks again.
            Err(CoreError::Invalid(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The server folded note `doc`'s history (`Compacted`): the shares
    /// that waited for a fold of it no longer need one, and their grants
    /// (or envelopes, once granted) go now (or wait on
    /// [`Self::grant_ready`] as any other). The server
    /// takes a fold only under the note's newest key, so the base is
    /// readable with the key each grant hands over, or the grant is
    /// turned back and sealed again.
    fn folded_shares_released(
        &mut self,
        s: &mut SyncSession,
        doc: DocId,
    ) -> Result<Vec<ClientMsg>> {
        s.folds_sent.remove(&doc);
        let mut pending = self.pending_shares()?;
        let mut released = false;
        for p in pending
            .iter_mut()
            .filter(|p| Fixed(p.doc) == doc && p.fold && p.reseal_for.is_none())
        {
            p.fold = false;
            // Handed to `grants_released`, which sends it or holds it.
            s.grants_held.insert(p.nonce);
            released = true;
        }
        if !released {
            return Ok(vec![]);
        }
        self.put_pending_shares(&pending)?;
        self.grants_released(s)
    }

    /// Every key epoch waiting in the outbox, as its update id and note,
    /// reused ones included (unlike [`Self::queued_key_changes`]).
    fn outbox_epochs(&self) -> Result<Vec<([u8; 16], String)>> {
        Ok(self
            .store
            .outbox()?
            .into_iter()
            .filter(|(_, _, kind, _)| ItemKind::from_code(*kind as i16) == ItemKind::KeyEpoch)
            .map(|(id, n, _, _)| (id, n))
            .collect())
    }

    /// The notes with a key change of ours queued: an epoch that makes a
    /// new key, not the announcement, on a new server, of a key we already
    /// held (that one goes out before any grant on the same connection,
    /// and the server already took that key once).
    fn queued_key_changes(&self) -> Result<HashSet<String>> {
        let mut out = HashSet::new();
        for (id, n, kind, _) in self.store.outbox()? {
            if ItemKind::from_code(kind as i16) == ItemKind::KeyEpoch
                && !self.reused_epochs(&n)?.contains(&id)
            {
                out.insert(n);
            }
        }
        Ok(out)
    }

    /// Whether the grant of share `p` can go now (`None`: it waits). It
    /// waits while a key change of ours is queued for the note: once the
    /// server stores that change it turns back a grant under the older
    /// key, and the change may itself be turned back, for another
    /// device's; and while a removal of ours waits to change the key again
    /// on top of the winner's (`rotate_after`). It waits, too, while a newer
    /// key's epoch is not read here (`share_key`): that epoch may leave the
    /// person out, and reading it drops this share. When a newer key's epoch was stored or read since
    /// the share was made, the share is sealed again under that key, with
    /// a fresh nonce (`Some(true)`); its older grant joins `superseded`, in
    /// case it went through before the key changed.
    fn grant_ready(&self, p: &mut PendingShare, queued: &HashSet<String>) -> Result<Option<bool>> {
        if queued.contains(&p.note_id)
            || self
                .pending_revokes()?
                .iter()
                .any(|r| r.doc == p.doc && r.rotate_after.is_some())
        {
            return Ok(None);
        }
        let key = match self.share_key(&p.note_id) {
            Ok(key) => key,
            Err(CoreError::Invalid(_)) => return Ok(None),
            // No key here at all (the note is gone): the grant goes as it
            // is, and the server answers it.
            Err(_) => return Ok(Some(false)),
        };
        if key.version <= p.key_version {
            return Ok(Some(false));
        }
        let Ok(recipient) = parse_share_code(&p.code) else {
            // Kept from before shares kept the code: it goes as it is.
            return Ok(Some(false));
        };
        p.superseded.push(Superseded {
            nonce: p.nonce,
            role: p.role,
            key_version: p.key_version,
        });
        self.seal_share_again(p, &recipient, &key)?;
        Ok(Some(true))
    }

    /// The grants this session held back that can go now (see
    /// [`Workspace::grant_ready`]).
    fn grants_released(&mut self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        if s.grants_held.is_empty() {
            return Ok(vec![]);
        }
        let mut pending = self.pending_shares()?;
        let queued = self.queued_key_changes()?;
        let mut out = Vec::new();
        let mut held = HashSet::new();
        let mut changed = false;
        let waiting = std::mem::take(&mut s.grants_held);
        for p in pending.iter_mut() {
            if p.reseal_for.is_some() || !waiting.contains(&p.nonce) {
                continue;
            }
            match self.grant_or_fold(s, p, &queued, &mut out, &mut changed) {
                Ok(true) => {}
                Ok(false) => {
                    held.insert(p.nonce);
                }
                Err(e) => {
                    // Every share that waited still waits, those not
                    // reached yet included, and what was built here is
                    // given back (`release`), so a later poll of this
                    // connection tries them all again.
                    s.grants_held = waiting;
                    s.release(&out);
                    return Err(e);
                }
            }
        }
        s.grants_held = held;
        if changed {
            self.put_pending_shares(&pending)?;
        }
        Ok(out)
    }

    /// Seals again, under the newer key, the envelopes the server turned
    /// back because another device of ours changed the note's key after the
    /// grant, once that key is here and its epoch stored. Each goes with a
    /// new nonce: a late reply to the old envelope matches nothing. One
    /// sealed again with older keys left out waits for the note's fold, as
    /// a grant does ([`Self::grant_or_fold`]).
    fn reseal_envelopes(&mut self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        let mut pending = self.pending_shares()?;
        let mut out = Vec::new();
        let mut changed = false;
        let mut dropped = Vec::new();
        for (i, p) in pending.iter_mut().enumerate() {
            let Some(wanted) = p.reseal_for else { continue };
            // Waits for the new key's epoch to be read here, not only for
            // the key: that epoch may leave this person out, and reading it
            // drops this share (see `drop_members_left_out`).
            let Ok(key) = self.share_key(&p.note_id) else {
                continue;
            };
            if key.version < wanted {
                continue; // The key, or its epoch, is not here yet.
            }
            let Ok(recipient) = parse_share_code(&p.code) else {
                // No code to seal for (a share kept from before codes were
                // kept): it cannot go again; the owner shares again.
                dropped.push(i);
                continue;
            };
            self.seal_share_again(p, &recipient, &key)?;
            p.reseal_for = None;
            p.granted = true;
            changed = true;
            // On a failure the envelope is sealed again on the next poll.
            self.share_step(s, p, &HashSet::new(), &mut out, &mut changed)?;
        }
        for i in dropped.into_iter().rev() {
            pending.remove(i);
            changed = true;
        }
        if changed {
            self.put_pending_shares(&pending)?;
        }
        Ok(out)
    }

    /// Changes what a member may do (reader or editor).
    pub fn set_member_role(
        &mut self,
        s: &mut SyncSession,
        note_id: &str,
        code: &str,
        role: Role,
    ) -> Result<Vec<ClientMsg>> {
        s.connected_to("change sharing")?;
        self.same_account(s)?;
        let member = account_of(&parse_share_code(code)?);
        let (doc, ours) = self.note_doc(note_id)?;
        if !ours {
            return Err(CoreError::Invalid(
                "only the owner can change who has this note".into(),
            ));
        }
        self.members_read(s)?;
        let Some((code_before, role_before)) = self
            .store
            .members_with_roles(note_id)?
            .into_iter()
            .find(|(a, _, _)| *a == member.0)
            .map(|(_, c, r)| (c, r))
        else {
            // An invite waiting for their card goes out with the new role.
            if self.set_awaiting_role(note_id, code, role)? {
                return Ok(vec![]);
            }
            return Err(CoreError::NotFound("that person is not a member".into()));
        };
        let before = role_of(&role_before);
        // A new role changes the key too (below): an editor's pass is for
        // one key, so a new editor needs one and someone made a reader
        // must be left with none for the key in use. Checked first, so a
        // role is never queued without its key change.
        if before != role && !self.members_settled(note_id)? {
            return Err(CoreError::Invalid(
                "this note's newest key, made on another of your devices, is still on its way here; try again once it has synced"
                    .into(),
            ));
        }
        // A role change hands over no key, so it names no version, and the
        // server only changes the role of someone already a member. It
        // stays queued, and goes again on every connection, until the
        // server applies it; only then does the manifest record it, so the
        // other devices never show a role the server does not hold. While
        // a share to them waits for its grant's answer (a grant held back
        // behind a key change goes later, and would put the share's role
        // back), the change waits for that answer.
        // The list shows the new role in the same transaction that queues
        // its grant.
        let code = code.trim();
        let queued_before = self.store.meta(members::PENDING_ROLES)?;
        let rekeys_before = self.store.meta(ROLE_REKEYS)?;
        let rekeys = (before != role)
            .then(|| self.role_rekeys_owing(note_id))
            .transpose()?;
        let msg = self.queue_role_with(doc.0, note_id, member.0, role, |st| {
            st.add_member_with_role(note_id, &member.0, code, role_name(role))?;
            match &rekeys {
                Some(bytes) => st.set_meta(ROLE_REKEYS, bytes),
                None => Ok(()),
            }
        })?;
        if before != role
            && let Err(e) = self.rotate(note_id, None)
        {
            // The key change saves nothing when it fails (one transaction),
            // so the role goes back as it was, with the queue: a role shown
            // and sent without its key change would leave a new editor
            // without a pass, or a new reader still holding one.
            self.store.transaction(|st| {
                st.add_member_with_role(note_id, &member.0, &code_before, &role_before)?;
                match &rekeys_before {
                    Some(bytes) => st.set_meta(ROLE_REKEYS, bytes)?,
                    None => st.delete_meta(ROLE_REKEYS)?,
                }
                match &queued_before {
                    Some(bytes) => st.set_meta(members::PENDING_ROLES, bytes),
                    None => st.delete_meta(members::PENDING_ROLES),
                }
            })?;
            return Err(e);
        }
        if self.share_on_its_way(doc.0, member.0)? {
            if let ClientMsg::Grant { nonce, .. } = &msg {
                s.roles_held.insert(*nonce);
            }
            return Ok(vec![]);
        }
        Ok(vec![msg])
    }

    /// Removes someone from a note: the server stops serving it to them, and
    /// the note gets a new key that only the remaining members receive (in a
    /// key epoch signed by us). They keep what they already downloaded, but
    /// cannot read anything written from now on.
    pub fn unshare_note(&mut self, s: &SyncSession, note_id: &str, code: &str) -> Result<()> {
        s.connected_to("stop sharing")?;
        self.same_account(s)?;
        let member = account_of(&parse_share_code(code)?);
        let (_, ours) = self.note_doc(note_id)?;
        if !ours {
            return Err(CoreError::Invalid(
                "only the owner can change who has this note".into(),
            ));
        }
        // The new key goes to everyone on the list, so the list must hold
        // what the account's other devices decided: someone shared there
        // and not yet read here would be left without it. Read first, so
        // that a person another device already added is not taken for
        // someone only waiting here.
        self.members_read(s)?;
        // An invite still waiting for their card never reached the server:
        // dropping it is all there is to do, unless they are also on the
        // note already (added from another device meanwhile).
        if self.cancel_awaiting(note_id, code)? && !self.is_member(note_id, &member)? {
            return Ok(());
        }
        // The removal itself waits for the server to store the new key
        // epoch (see `PendingRevoke`); the next poll sends that epoch.
        self.remove_and_rotate(note_id, &member.0)
    }

    /// The server documents still to delete (see [`PENDING_DELETES`]).
    pub(crate) fn pending_deletes(&self) -> Result<Vec<PendingDelete>> {
        match self.store.meta(PENDING_DELETES)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Vec::new()),
        }
    }

    /// The server this vault is set up for, whether sync is on or paused.
    fn configured_server(&self) -> Result<Option<String>> {
        Ok(self
            .store
            .meta("sync_server")?
            .map(|v| String::from_utf8_lossy(&v).into_owned()))
    }

    /// The deletions owed with `docs` added, as they go into `meta` (see
    /// [`PENDING_DELETES`]), for the caller to store with the change that
    /// owes them. `None` when nothing is owed: no documents, or a vault
    /// never set up to sync, which has nothing on a server. A vault whose
    /// sync is only paused keeps its server, and owes the deletion there.
    pub(crate) fn server_deletes_queued(
        &self,
        docs: &[DocId],
        behind_index: bool,
    ) -> Result<Option<Vec<u8>>> {
        let Some(server) = self.configured_server()? else {
            return Ok(None);
        };
        if docs.is_empty() {
            return Ok(None);
        }
        let mut pending = self.pending_deletes()?;
        for d in docs {
            if !pending.iter().any(|p| p.doc == d.0 && p.server == server) {
                pending.push(PendingDelete {
                    doc: d.0,
                    server: server.clone(),
                    behind_index,
                });
            }
        }
        Ok(Some(serde_json::to_vec(&pending)?))
    }

    /// Drops a deletion the server in use answered (or one no longer owed:
    /// a removal undone).
    pub(crate) fn forget_pending_delete(&self, doc: DocId) -> Result<()> {
        if let Some(left) = self.server_deletes_without(doc)? {
            store_pending_deletes(&self.store, left.as_deref())?;
        }
        Ok(())
    }

    /// The deletions owed with `doc` taken out (on the server in use), for
    /// the caller to store with the change that cancels it: `None` when
    /// it was not owed, `Some(None)` when nothing is left owed. See
    /// [`store_pending_deletes`].
    pub(crate) fn server_deletes_without(&self, doc: DocId) -> Result<Option<Option<Vec<u8>>>> {
        let server = self.configured_server()?;
        let mut pending = self.pending_deletes()?;
        let before = pending.len();
        pending.retain(|p| !(p.doc == doc.0 && Some(&p.server) == server.as_ref()));
        if pending.len() == before {
            return Ok(None);
        }
        Ok(Some(if pending.is_empty() {
            None
        } else {
            Some(serde_json::to_vec(&pending)?)
        }))
    }

    /// The settles our uploads are owed (protocol 13): each file whose
    /// pieces are all on the server, once the index changes listing it are
    /// there too (a document settled before its listing would be kept for
    /// good with nobody knowing what it is, if this device then stopped).
    /// Each goes once a connection; none while the vault moves.
    ///
    /// > Analogy: the coat check keeps a ticket "pending" until you come
    /// > back with every piece and say "that's all": only then does the
    /// > coat stay on its hook for good.
    fn settles_owed(&self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        if !self.store.unsynced_manifest(1)?.is_empty()
            || self.store.meta(ACCOUNT_MOVING)?.is_some()
            || self.store.meta(SYNC_MOVING)?.is_some()
        {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        // Those already sent on this connection are looked past, and at
        // most `SETTLE_SCAN` new ones go at a time.
        let scan = SETTLE_SCAN.saturating_add(s.settling.len() as u32);
        for (file, reaped_seen) in self.store.settles_ready(scan)? {
            if out.len() >= SETTLE_SCAN as usize {
                break;
            }
            let (doc, _) = self.asset_doc(&file);
            if s.settling.contains_key(&doc) {
                continue;
            }
            s.settling.insert(doc, (file, reaped_seen));
            out.push(ClientMsg::Settle { doc, reaped_seen });
        }
        Ok(out)
    }

    /// The server emptied one of our documents at `head` (protocol 13),
    /// said when it was followed, while followed, or in answer to a
    /// settle. A file kept here sends all its pieces again, a listed copy
    /// is sealed and queued again, and the settle owed names that head. A
    /// file this device does not hold only remembers it: its pieces were
    /// gone before they reached here.
    fn document_reaped(&mut self, s: &mut SyncSession, doc: DocId, head: u64) -> Result<()> {
        let seen = s.reaped.entry(doc).or_insert(0);
        *seen = (*seen).max(head);
        // A late notice of an emptying a settle already answered for.
        if s.settled.get(&doc).is_some_and(|h| *h >= head) {
            return Ok(());
        }
        let file = match s.settling.get(&doc) {
            Some((file, _)) => Some(file.clone()),
            None => match s.targets.get(&doc) {
                Some(Target::Attachment(id)) => Some(id.clone()),
                _ => None,
            },
        };
        let Some(file) = file else {
            return Ok(());
        };
        // Said again (each time an upload is followed, until it is
        // settled): the pieces already went again after that emptying.
        if self
            .store
            .unsettled_reaped_seen(&file)?
            .is_some_and(|seen| seen >= head)
        {
            return Ok(());
        }
        // A settle on its way was answered with this: it goes again once
        // the pieces are there again.
        s.settling.remove(&doc);
        if self.store.attachment(&file).is_ok() || self.queue_copy(&file)? {
            self.store.reaped(&file, head)?;
        } else {
            // Neither kept nor a copy any more: nothing of it to send, and
            // no settle to owe (an empty document stays emptied).
            self.store.drop_copies(&file)?;
            // A file this device waits for: its upload was left unfinished,
            // and it comes only if the sending device sends it again. The
            // window says so until a piece past the emptying comes; a
            // notice said again after one came changes nothing.
            if let Some(entry) = self.manifest.attachment(&file)
                && self.store.cursor(&doc.0)? <= head
            {
                self.store.mark_upload_interrupted(&file, head)?;
                s.changes.incoming.insert(entry.note);
            }
        }
        Ok(())
    }

    /// The deletions to send now, to the server in use. They wait until
    /// every manifest change is on that server, so the removal is stored
    /// there before the document goes (a device of ours that comes online
    /// later reads it there, and drops the note), and while the vault moves
    /// to another account or server (the ids belong to the account they
    /// were made for). The wait for the manifest is lifted when the index
    /// is full and cannot be folded ([`SyncSession::deletes_before_index`]).
    fn deletes_owed(&self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        let index_waits = !self.store.unsynced_manifest(1)?.is_empty();
        if (!s.deletes_before_index && index_waits)
            || self.store.meta(ACCOUNT_MOVING)?.is_some()
            || self.store.meta(SYNC_MOVING)?.is_some()
        {
            return Ok(Vec::new());
        }
        let Some(server) = self.configured_server()? else {
            return Ok(Vec::new());
        };
        self.pending_deletes()?
            .into_iter()
            .filter(|p| p.server == server && !(index_waits && p.behind_index))
            .map(|p| Fixed(p.doc))
            .filter(|d| s.deleting.insert(*d))
            .map(|doc| {
                // The receipt lets our other devices drop the note even if
                // this one never sends the manifest change (see
                // `Workspace::deletion_proven`).
                let receipt = self.mk.manifest_key().seal_receipt(&doc)?;
                Ok(ClientMsg::DeleteDoc {
                    doc,
                    receipt: Some(ByteBuf::from(receipt)),
                })
            })
            .collect()
    }

    /// A deletion one of our devices proved with its receipt
    /// ([`ClientMsg::DeleteDoc`]): a note of ours that this device still
    /// lists goes here now, with the manifest change that drops it, as if
    /// it had been erased here. Without this, a note deleted on a device
    /// that then never came back would stay listed here for ever when its
    /// manifest change could not go first (a full index:
    /// [`SyncSession::deletes_before_index`]). A receipt that does not open
    /// under this account's key, or a note shared with us, changes nothing:
    /// the server alone never makes a note go.
    fn deletion_proven(&mut self, s: &mut SyncSession, doc: DocId, receipt: &[u8]) -> Result<()> {
        if !self.mk.manifest_key().opens_receipt(&doc, receipt) {
            return Ok(());
        }
        let account = self.account();
        let Some(note) = self.store.all_note_ids()?.into_iter().find(|n| {
            doc_id(&account, &doc_salt(n)) == doc
                && self.store.note_owner(n).is_ok_and(|owner| owner.is_none())
        }) else {
            return Ok(());
        };
        self.erase_note(&note)?;
        // Its files went with it.
        s.changes.attachments.insert(note);
        s.changes.tree = true;
        Ok(())
    }

    /// The removals still owed to the server (see [`PENDING_REVOKES`]).
    fn pending_revokes(&self) -> Result<Vec<PendingRevoke>> {
        match self.store.meta(PENDING_REVOKES)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Vec::new()),
        }
    }

    /// Saves the removals still owed, removing the entry when none are left.
    fn put_pending_revokes(&self, pending: &[PendingRevoke]) -> Result<()> {
        if pending.is_empty() {
            self.store.delete_meta(PENDING_REVOKES)
        } else {
            self.store
                .set_meta(PENDING_REVOKES, &serde_json::to_vec(pending)?)
        }
        .map_err(Into::into)
    }

    /// The removals whose epoch the server already stored, to send (again).
    fn revokes_owed(&self) -> Result<Vec<ClientMsg>> {
        Ok(self
            .pending_revokes()?
            .into_iter()
            .filter(|p| p.epoch_stored)
            .map(|p| ClientMsg::Revoke {
                doc: Fixed(p.doc),
                member: Fixed(p.member),
                before: p.epoch_seq,
            })
            .collect())
    }

    /// Takes `removed` off one of our notes and gives the note a new key
    /// (see [`Workspace::rotate`]).
    fn remove_and_rotate(&mut self, note_id: &str, removed: &[u8; 16]) -> Result<()> {
        self.rotate(note_id, Some(removed))
    }

    /// Gives one of our notes a new key, one version above the newest we
    /// hold, and queues the signed key epoch that hands it to us and to
    /// every member (`removed` taken off first). Removals whose earlier
    /// epoch the server turned back (`rotate_after`) wait on this one now.
    /// The removal, the new key and the queued epoch are written in one
    /// transaction: if any part fails, the old key stays in use and the
    /// owner can simply try again.
    ///
    /// The key reaches this account's other devices through the manifest
    /// only once the server stored the epoch (see the `Ack`): an epoch the
    /// server turns back leaves no copy of its key behind.
    fn rotate(&mut self, note_id: &str, removed: Option<&[u8; 16]>) -> Result<()> {
        if !self.members_settled(note_id)? {
            return Err(CoreError::Invalid(
                "this note's newest key, made on another of your devices, is still on its way here; try again once it has synced"
                    .into(),
            ));
        }
        let old = self.note_key(note_id)?;
        let new = old.rotate()?;
        // Each member with their pinned card; one with none yet (they have
        // not opened the updated app) gets this key in the classic suite,
        // so a removal changes the key at once (entrega 8b). Their card,
        // once it arrives, makes the key change again, hybrid for them
        // (see `owe_rekeys_for_member`).
        let mut recipients = vec![self.identity.recipient()];
        let mut listed = HashSet::new();
        for (account, code) in self.store.members(note_id)? {
            if Some(&account) == removed {
                continue;
            }
            listed.insert(account);
            if let Ok(p) = parse_share_code(&code) {
                recipients.push(self.recipient_for(&p)?);
            }
        }
        // Removals whose earlier epoch lost wait on this one. Someone
        // shared again since, on another device, and listed here now, gets
        // this key: that share came after the removal, and this epoch
        // carries no removal for them. Anyone else is left out of this key
        // too, which the manifest says for the other devices.
        let (doc, _) = self.note_doc(note_id)?;
        let mut pending = self.pending_revokes()?;
        pending.retain(|p| {
            !(p.doc == doc.0 && p.rotate_after.is_some() && listed.contains(&p.member))
        });
        // The removals go into the manifest, for the account's other
        // devices, only together with the key change that carries them: a
        // list of them is saved in the same transaction, and written into
        // the manifest right after (or on a later poll). A key change that
        // fails leaves no removal behind for the other devices to apply.
        let mut to_record = self.removals_to_record()?;
        to_record.extend(
            removed
                .into_iter()
                .copied()
                .chain(
                    pending
                        .iter()
                        .filter(|p| p.doc == doc.0 && p.rotate_after.is_some())
                        .map(|p| p.member),
                )
                .map(|member| (note_id.to_owned(), member, new.version)),
        );
        let to_record = serde_json::to_vec(&to_record)?;
        // A pass for every editor who keeps the note: someone removed, or
        // made a reader, gets none for the new key.
        let editors: Vec<qn_crypto::PassFor> = self
            .note_editors(note_id)?
            .into_iter()
            .filter(|(e, _)| Some(&account_of(e).0) != removed)
            .collect();
        let epoch =
            KeyEpoch::create_signed(&self.identity, note_id, &old, &new, &recipients, &editors)?
                .to_wire()?;
        let wrapped = new.wrap(&self.mk, note_id)?;
        let wrapped_bytes = serde_json::to_vec(&wrapped)?;
        let mut row = self.store.note(note_id)?;
        let id: [u8; 16] = qn_crypto::random_bytes()?;
        // Any key change made now gives passes from the roles saved now, so
        // it does what a role change owed (see `ROLE_REKEYS`).
        let mut rekeys = self.role_rekeys()?;
        let mut rekey_owed = false;
        for r in rekeys.iter_mut().filter(|r| r.note_id == note_id) {
            r.epoch = Some(id);
            r.after = None;
            rekey_owed = true;
        }
        let rekeys = rekey_owed
            .then(|| serde_json::to_vec(&rekeys))
            .transpose()?;
        for p in pending
            .iter_mut()
            .filter(|p| p.doc == doc.0 && p.rotate_after.is_some())
        {
            p.epoch = id;
            p.epoch_stored = false;
            p.epoch_seq = None;
            p.rotate_after = None;
        }
        if let Some(removed) = removed {
            pending.push(PendingRevoke {
                epoch: id,
                doc: doc.0,
                member: *removed,
                epoch_stored: false,
                epoch_seq: None,
                rotate_after: None,
            });
        }
        let pending = (!pending.is_empty())
            .then(|| serde_json::to_vec(&pending))
            .transpose()?;
        // A share to the person being removed, still on its way, is dropped:
        // its key must not reach them.
        let mut shares = self.pending_shares()?;
        shares.retain(|p| !(p.doc == doc.0 && Some(&p.member) == removed));
        let shares = (!shares.is_empty())
            .then(|| serde_json::to_vec(&shares))
            .transpose()?;
        self.store.transaction(|st| {
            if let Some(removed) = removed {
                st.remove_member(note_id, removed)?;
            }
            match &pending {
                Some(bytes) => st.set_meta(PENDING_REVOKES, bytes)?,
                None => st.delete_meta(PENDING_REVOKES)?,
            }
            match &shares {
                Some(bytes) => st.set_meta(PENDING_SHARES, bytes)?,
                None => st.delete_meta(PENDING_SHARES)?,
            }
            st.put_outbox(
                &id,
                note_id,
                ItemKind::KeyEpoch.code() as i64,
                &epoch,
                now_ms(),
            )?;
            st.put_note_key(note_id, wrapped.version, &wrapped_bytes)?;
            if wrapped.version > row.key_version {
                row.key_version = wrapped.version;
                st.put_note(&row)?;
            }
            st.set_meta(members::REMOVALS_TO_RECORD, &to_record)?;
            if let Some(bytes) = &rekeys {
                st.set_meta(ROLE_REKEYS, bytes)?;
            }
            Ok(())
        })?;
        // The key change is saved, with the removals still to record: if
        // writing them fails now, the next poll (or reading the manifest)
        // writes them, and the owner is not asked to remove them again.
        let _ = self.record_removals();
        Ok(())
    }

    /// The server turned back one of our key epochs for `note_id`: another
    /// device of ours stored one for that version first, and `newest` is
    /// the note's newest version now. Every epoch of ours still queued for
    /// the note goes (each builds on the one turned back), with the keys
    /// they made, unless the key held for that version is no longer ours
    /// (the winner's epoch, read from the log, already replaced it).
    /// Nothing was sealed under those keys: a note's edits wait behind its
    /// queued epochs, and sealing waits for the server to store the epoch.
    /// The removals that waited on them wait for the winner's key now, then
    /// change the key again on top of it (see `rotations_owed`).
    fn abandon_epochs(&mut self, note_id: &str, newest: u32) -> Result<()> {
        let mine: Vec<([u8; 16], Vec<u8>)> = self
            .store
            .outbox()?
            .into_iter()
            .filter(|(_, n, kind, _)| {
                n == note_id && ItemKind::from_code(*kind as i16) == ItemKind::KeyEpoch
            })
            .map(|(id, _, _, data)| (id, data))
            .collect();
        let reused = self.reused_marks(note_id)?;
        let mut forget = Vec::new();
        let mut turned_back = None;
        for (id, data) in &mine {
            // The announcement of a key we already held made no key: the
            // one it names stays, but the edits wait until the log's epoch
            // for that version is read (see [`EPOCH_TURNED_BACK`]).
            if reused.iter().any(|(_, r)| r == id) {
                turned_back = turned_back.max(qn_sync_proto::key_epoch_version(data));
                continue;
            }
            let Ok(epoch) = KeyEpoch::from_wire(data, note_id) else {
                continue;
            };
            if let Ok(Some(key)) = epoch.key_for(&self.identity)
                && self.note_key_version(note_id, key.version).ok().as_ref() == Some(&key)
            {
                forget.push(key.version);
            }
        }
        let ids: HashSet<[u8; 16]> = mine.iter().map(|(id, _)| *id).collect();
        let mut pending = self.pending_revokes()?;
        for p in pending.iter_mut().filter(|p| ids.contains(&p.epoch)) {
            p.epoch_stored = false;
            p.epoch_seq = None;
            p.rotate_after = Some(newest);
        }
        let pending = (!pending.is_empty())
            .then(|| serde_json::to_vec(&pending))
            .transpose()?;
        // A key change owed by a role change whose epoch lost is owed again,
        // on top of the winner's key: that epoch may still hold the old
        // editor's pass.
        let mut rekeys = self.role_rekeys()?;
        let mut reopened = false;
        for r in rekeys
            .iter_mut()
            .filter(|r| r.epoch.is_some_and(|e| ids.contains(&e)))
        {
            r.epoch = None;
            r.after = Some(newest);
            reopened = true;
        }
        let rekeys = reopened.then(|| serde_json::to_vec(&rekeys)).transpose()?;
        let seen = format!("epoch_seen:{note_id}");
        self.store.transaction(|st| {
            for id in &ids {
                st.drop_outbox(id)?;
            }
            if let Some(bytes) = &rekeys {
                st.set_meta(ROLE_REKEYS, bytes)?;
            }
            for (mark, _) in reused.iter().filter(|(_, r)| ids.contains(r)) {
                st.delete_meta(mark)?;
            }
            for v in &forget {
                st.delete_note_key(note_id, *v)?;
            }
            match &pending {
                Some(bytes) => st.set_meta(PENDING_REVOKES, bytes)?,
                None => st.delete_meta(PENDING_REVOKES)?,
            }
            st.raise_meta_u32(&seen, newest)?;
            if let Some(v) = turned_back {
                st.raise_meta_u32(&format!("{EPOCH_TURNED_BACK}{note_id}"), v)?;
            }
            // The note's row names the newest key we hold, in the same
            // transaction, so a failure never leaves it naming a key that
            // was just forgotten.
            let newest_held = st.note_keys(note_id)?.last().map_or(0, |(v, _)| *v);
            let mut row = st.note(note_id)?;
            if row.key_version != newest_held {
                row.key_version = newest_held;
                st.put_note(&row)?;
            }
            Ok(())
        })?;
        Ok(())
    }

    /// Whether this device's member list is up to date with the note's
    /// newest key, so a key change made here may hand the new key to the
    /// people it lists: the newest key we hold is ours from the start, or
    /// its epoch was read here (and the people it left out taken off, see
    /// [`Workspace::drop_members_left_out`]), or an epoch of ours for it is
    /// still queued (made here, on a list that was up to date). A key that
    /// came through the manifest before its epoch did is not enough: that
    /// epoch may leave out someone this device still lists.
    fn members_settled(&self, note_id: &str) -> Result<bool> {
        let newest = self.newest_key_version(note_id)?;
        if newest < 2 || self.epoch_read(note_id)? >= newest {
            return Ok(true);
        }
        Ok(self.store.outbox()?.into_iter().any(|(_, n, kind, _)| {
            n == note_id && ItemKind::from_code(kind as i16) == ItemKind::KeyEpoch
        }))
    }

    /// Changes the key again for removals whose epoch lost to another
    /// device's, once the winner's key is here, so the removal takes effect
    /// on top of it: the winner's epoch, made on a device that may not have
    /// known of the removal, may hand the key to the removed person.
    fn rotations_owed(&mut self, s: &SyncSession) -> Result<()> {
        let waiting: Vec<([u8; 16], u32)> = self
            .pending_revokes()?
            .iter()
            .filter_map(|p| p.rotate_after.map(|v| (p.doc, v)))
            .collect();
        if waiting.is_empty() {
            return Ok(());
        }
        let queued: HashSet<String> = self.outbox_epochs()?.into_iter().map(|(_, n)| n).collect();
        let mut done: HashSet<[u8; 16]> = HashSet::new();
        for (doc, wanted) in waiting {
            if done.contains(&doc) {
                continue;
            }
            let Some(Target::Note(note_id)) = s.targets.get(&Fixed(doc)).cloned() else {
                continue; // Not followed yet: its log has not been read.
            };
            // The winner's epoch must have been read here, not only its
            // key come through the manifest: the people it left out leave
            // this device's list first. So must any newer key's epoch, or
            // `rotate` refuses, and that refusal would stop every poll
            // (subscriptions, the manifest, edits) until it is read.
            if queued.contains(&note_id)
                || self.newest_key_version(&note_id)? < wanted
                || self.epoch_read(&note_id)? < wanted
                || !self.members_settled(&note_id)?
            {
                continue;
            }
            done.insert(doc);
            self.rotate(&note_id, None)?;
        }
        Ok(())
    }

    /// The vault's header, sealed for linking another device with the
    /// recovery phrase, once per session for each generation. The server says nothing back when
    /// it stores it, so a header lost with a dropped connection goes again
    /// on the next one: after a change of keys, the other devices can join
    /// only by finding it. It stops for this generation once the server
    /// says it holds a newer one, from another device of the account
    /// (`HEADER_SUPERSEDED`). It waits until the
    /// manifest is read to its end and all of this device's manifest
    /// changes are on the server, and no move is under way: a device that
    /// links, or an older device joining after a change of keys
    /// (`Workspace::relink`), takes what the manifest lists as all the
    /// account has, and would bring back as missing a note only not sent
    /// yet.
    fn header_owed(&mut self, s: &mut SyncSession) -> Result<Option<ClientMsg>> {
        let Some(link) = Vault::link_secret(&self.header, &self.mk)? else {
            return Ok(None);
        };
        let gen_bytes = self.header.generation.to_be_bytes();
        if s.headers_unanswered.contains(&self.header.generation)
            || self.store.meta(HEADER_SUPERSEDED)?.as_deref() == Some(&gen_bytes[..])
            || !s.caught_up.contains(&self.manifest_doc())
            || self.store.meta(ACCOUNT_MOVING)?.is_some()
            || self.store.meta(SYNC_MOVING)?.is_some()
            || !self.store.unsynced_manifest(1)?.is_empty()
        {
            return Ok(None);
        }
        // Sealed before the generation is claimed: a seal that fails leaves
        // nothing claimed, and the next poll tries again.
        #[cfg(test)]
        if FAIL_HEADER_SEAL.with(std::cell::Cell::get) {
            return Err(qn_crypto::CryptoError::Format("header seal (test)").into());
        }
        let blob = ByteBuf::from(link.seal_header(&self.header)?);
        s.headers_unanswered.push_back(self.header.generation);
        Ok(Some(ClientMsg::PutHeader {
            lookup: Fixed(link.lookup()),
            blob,
            generation: self.header.generation,
        }))
    }

    /// Moves each of our notes that is shared and does not yet take only
    /// edits signed with both keys (made by an older version of the app) to
    /// a new key whose epoch is marked signed and `edits_pq`, with a hybrid
    /// pass for each editor. Once that epoch is read back here and by the
    /// members, the note takes only such edits from the new key on (and a
    /// note from before signed edits takes only signed ones). Waits for the
    /// same things a removal's key change waits for, so it never stops a
    /// poll.
    fn signing_owed(&mut self, s: &SyncSession) -> Result<()> {
        // The passes come from the roles listed here, which another device
        // may have changed in the manifest not read yet: a pass given now
        // to someone made a reader there would let them keep editing.
        if !s.caught_up.contains(&self.manifest_doc()) {
            return Ok(());
        }
        let queued: HashSet<String> = self.outbox_epochs()?.into_iter().map(|(_, n)| n).collect();
        let revoking: HashSet<[u8; 16]> = self.pending_revokes()?.iter().map(|p| p.doc).collect();
        let notes: Vec<(DocId, String)> = s
            .targets
            .iter()
            .filter_map(|(doc, t)| match t {
                Target::Note(n) if s.caught_up.contains(doc) => Some((*doc, n.clone())),
                _ => None,
            })
            .collect();
        for (doc, note_id) in notes {
            if self.store.note_owner(&note_id)?.is_some()
                || self.edits_pq_from(&note_id)?.is_some()
                || queued.contains(&note_id)
                || revoking.contains(&doc.0)
                || self.store.members(&note_id)?.is_empty()
                || !self.members_settled(&note_id)?
            {
                continue;
            }
            let newest = self.newest_key_version(&note_id)?;
            if newest >= 2 && self.epoch_read(&note_id)? < newest {
                continue;
            }
            // One note's failure must not stop the poll: the note stays
            // unsigned and the next poll tries again.
            if let Err(e) = self.rotate(&note_id, None) {
                eprintln!("could not move a shared note to a signed key, will try again: {e}");
            }
        }
        Ok(())
    }

    /// The key changes still owed after role changes (see [`ROLE_REKEYS`]).
    fn role_rekeys(&self) -> Result<Vec<RoleRekey>> {
        Ok(match self.store.meta(ROLE_REKEYS)? {
            Some(bytes) => serde_json::from_slice(&bytes)?,
            None => Vec::new(),
        })
    }

    /// The list of owed key changes with `note_id` owing one (no epoch
    /// yet), to save in the same transaction as the role change.
    fn role_rekeys_owing(&self, note_id: &str) -> Result<Vec<u8>> {
        let all = with_rekeys_owed(self.role_rekeys()?, [note_id.to_owned()]);
        Ok(serde_json::to_vec(&all)?)
    }

    /// Makes the key changes that role changes still owe (see
    /// [`ROLE_REKEYS`]): one that failed when the role changed, or whose
    /// epoch lost to another device's. Waits for what any key change here
    /// waits for (the list read, the newest key's epoch read, no key change
    /// of ours queued), so it never stops a poll.
    fn role_rekeys_owed(&mut self, s: &SyncSession) -> Result<()> {
        let owed = self.role_rekeys()?;
        if owed.is_empty() || !s.caught_up.contains(&self.manifest_doc()) {
            return Ok(());
        }
        let epochs = self.outbox_epochs()?;
        let mut gone = Vec::new();
        for r in owed {
            if r.epoch
                .is_some_and(|e| epochs.iter().any(|(id, _)| *id == e))
            {
                continue; // On its way.
            }
            // A note no longer here, or not ours, owes nothing.
            if self.store.note(&r.note_id).is_err() || self.store.note_owner(&r.note_id)?.is_some()
            {
                gone.push(r.note_id);
                continue;
            }
            let (doc, _) = self.note_doc(&r.note_id)?;
            if let Some(winner) = r.after
                && (self.newest_key_version(&r.note_id)? < winner
                    || self.epoch_read(&r.note_id)? < winner)
            {
                continue; // The winner's epoch is not read here yet.
            }
            if !s.caught_up.contains(&doc)
                || epochs.iter().any(|(_, n)| *n == r.note_id)
                || !self.members_settled(&r.note_id)?
            {
                continue;
            }
            // One note's failure must not stop the poll for the others:
            // the entry stays owed and the next poll tries again.
            if let Err(e) = self.rotate(&r.note_id, None) {
                eprintln!("could not change a note's key after a role change, will try again: {e}");
            }
        }
        if !gone.is_empty() {
            let mut all = self.role_rekeys()?;
            all.retain(|r| !gone.contains(&r.note_id));
            self.store
                .set_meta(ROLE_REKEYS, &serde_json::to_vec(&all)?)?;
        }
        Ok(())
    }

    /// Whether a removal or a turned-back envelope waits on a newer key of
    /// the note behind `doc`.
    fn waits_on_key(&self, doc: &DocId) -> Result<bool> {
        Ok(self
            .pending_revokes()?
            .iter()
            .any(|p| p.doc == doc.0 && p.rotate_after.is_some())
            || self
                .pending_shares()?
                .iter()
                .any(|p| p.doc == doc.0 && p.reseal_for.is_some()))
    }

    // ---------------------------------------------------------------- history

    /// Where in the manifest's log the server put our newest change, as
    /// [`MANIFEST_PUSHED`] holds it; 0 when it holds none for this document.
    fn manifest_pushed_seq(&self, doc: &DocId) -> Result<u64> {
        Ok(match self.store.meta(MANIFEST_PUSHED)? {
            Some(v) if v.len() == 24 && v[..16] == doc.0 => {
                v[16..].try_into().map(u64::from_be_bytes).unwrap_or(0)
            }
            _ => 0,
        })
    }

    /// The server stored a manifest change of ours as `seq`. When nothing
    /// unread lies before it in the log, the cursor moves past it (the
    /// server does not send a device its own changes back while it is
    /// connected), which lets a fold take them in (see
    /// `Workspace::manifest_fold_owed`).
    fn manifest_acked(&mut self, seq: u64) -> Result<()> {
        let doc = self.manifest_doc();
        if seq > self.manifest_pushed_seq(&doc)? {
            let mut v = doc.0.to_vec();
            v.extend_from_slice(&seq.to_be_bytes());
            self.store.set_meta(MANIFEST_PUSHED, &v)?;
        }
        self.manifest_own_place(seq)
    }

    /// Notes `seq` as the place of a change of ours in the account index
    /// (a change or a fold's base) and moves the cursor over our changes
    /// right after it: one that waits behind an unread change of another
    /// device is passed once that change is read (see `skip_own_places`).
    fn manifest_own_place(&mut self, seq: u64) -> Result<()> {
        let doc = self.manifest_doc();
        let mut own = self.manifest_own(&doc)?;
        if add_own_place(&mut own, seq, self.store.cursor(&doc.0)?) {
            self.set_manifest_own(&doc, &own)?;
        }
        self.manifest_skip_own()
    }

    /// The places of our own manifest changes past the cursor, as
    /// [`MANIFEST_OWN`] holds them for `doc`; none for another document.
    fn manifest_own(&self, doc: &DocId) -> Result<Vec<u64>> {
        Ok(match self.store.meta(MANIFEST_OWN)? {
            Some(v) if v.len() >= 16 && v[..16] == doc.0 => v[16..]
                .as_chunks::<8>()
                .0
                .iter()
                .map(|c| u64::from_be_bytes(*c))
                .collect(),
            _ => Vec::new(),
        })
    }

    /// Stores `own` as [`MANIFEST_OWN`] for `doc` (nothing left: none).
    fn set_manifest_own(&mut self, doc: &DocId, own: &[u64]) -> Result<()> {
        if own.is_empty() {
            self.store.delete_meta(MANIFEST_OWN)?;
            return Ok(());
        }
        let mut v = doc.0.to_vec();
        for seq in own {
            v.extend_from_slice(&seq.to_be_bytes());
        }
        self.store.set_meta(MANIFEST_OWN, &v)?;
        Ok(())
    }

    /// Moves the manifest's cursor over our own changes right after it
    /// (see [`skip_own_places`]).
    fn manifest_skip_own(&mut self) -> Result<()> {
        let doc = self.manifest_doc();
        let own = self.manifest_own(&doc)?;
        if own.is_empty() {
            return Ok(());
        }
        let cursor = self.store.cursor(&doc.0)?;
        let (to, left) = skip_own_places(cursor, &own);
        if to > cursor {
            self.store.advance_cursor(&doc.0, to)?;
        }
        self.set_manifest_own(&doc, &left)
    }

    /// The fold of the server's copy of the manifest, owed since its
    /// history was scrubbed here ([`MANIFEST_FOLD`]): one base, sealed like
    /// any manifest change, in place of all of the log this device has read
    /// (finding 4: the server then keeps no copy of what the entries no
    /// longer show either). It waits until the log is read to its end and
    /// every change of ours is on the server and read past, so the base
    /// takes them in too and nothing another device sent is lost: what lies
    /// after the cursor stays in the log. One per connection until answered.
    ///
    /// Also built, owed or not, when the index has no room left for a
    /// change of ours ([`SyncSession::manifest_full`]). That fold carries
    /// the changes still queued here (the base is the index as it stands
    /// here, them included) instead of waiting for them, since they would
    /// never fit: the server takes a fold that shrinks the log whatever the
    /// account holds, and the answer marks them as sent, so a deletion
    /// waiting for them goes after the index that drops the note is there.
    fn manifest_fold_owed(&mut self, s: &mut SyncSession, out: &mut Vec<ClientMsg>) -> Result<()> {
        let token = self.store.meta(MANIFEST_FOLD)?;
        if token.is_none() && !s.manifest_full {
            return Ok(());
        }
        let doc = self.manifest_doc();
        // Already found too large on this connection: not sealed again. A
        // full index it cannot help lets the deletions go first.
        if s.manifest_fold_oversize {
            if std::mem::take(&mut s.manifest_full) {
                s.deletes_before_index = true;
            }
            return Ok(());
        }
        // Not while a fold of ours waits for space or for the day: it would
        // be built (and its snapshot sealed) on every poll only to be held
        // back. The debt stays owed.
        if s.manifest_fold.is_some()
            || s.folds_held(self.account().0)
            || !s.caught_up.contains(&doc)
        {
            return Ok(());
        }
        let queued = self.store.unsynced_manifest(u32::MAX)?;
        let carries = if s.manifest_full {
            // None of them may still be on its way: the server could store
            // it after the fold, and its answer would come for a change the
            // fold already marked as sent.
            if queued
                .iter()
                .any(|u| u.update_id.is_some_and(|id| s.in_flight.contains(&id)))
            {
                return Ok(());
            }
            match queued.last() {
                Some(u) => Some(u.seq),
                None => {
                    // Nothing waits for room any more.
                    s.manifest_full = false;
                    if token.is_none() {
                        return Ok(());
                    }
                    None
                }
            }
        } else if queued.is_empty() {
            None
        } else {
            return Ok(());
        };
        let covers = self.store.cursor(&doc.0)?;
        if covers < self.manifest_pushed_seq(&doc)? {
            return Ok(());
        }
        if covers == 0 {
            // Read to its end and empty: nothing on the server to fold.
            if token.is_some() {
                self.store.delete_meta(MANIFEST_FOLD)?;
            }
            s.manifest_full = false;
            return Ok(());
        }
        let id: [u8; 16] = qn_crypto::random_bytes()?;
        let data = self
            .mk
            .manifest_key()
            .seal(&Fixed(id), &self.manifest.scrubbed_snapshot()?)?;
        if data.len() > s.fold_base_cap {
            // Held for this connection; the history stays as it is there,
            // and the changes go one by one again. A fold for room that
            // cannot go lets the deletions go first instead, or they would
            // wait for ever (see `SyncSession::deletes_before_index`), and
            // so does a full index found later on this connection.
            eprintln!("Quark Notes: the note index is too large to fold on the server");
            s.manifest_fold_oversize = true;
            if std::mem::take(&mut s.manifest_full) {
                s.deletes_before_index = true;
            }
            return Ok(());
        }
        // A fold for room alone pays no debt: its token matches none.
        s.manifest_fold = Some((id, token.unwrap_or_default()));
        s.manifest_fold_carries = carries;
        out.push(ClientMsg::Compact {
            doc,
            covers,
            update: Fixed(id),
            data: ByteBuf::from(data),
        });
        Ok(())
    }

    /// The server folded the manifest's log into our base as `seq`. The
    /// fold owed is paid unless a newer one became owed meanwhile, and the
    /// cursor moves past the base when nothing unread lies before it (it
    /// holds nothing this device lacks).
    fn manifest_folded(&mut self, s: &mut SyncSession, seq: u64) -> Result<()> {
        let Some((_, token)) = s.manifest_fold.take() else {
            return Ok(());
        };
        if let Some(through) = s.manifest_fold_carries.take() {
            // The base holds the changes that waited for room: they are on
            // the server now, and the deletions waiting for them can go.
            self.store.mark_manifest_synced_through(through)?;
            s.poll_wanted = true;
        }
        // The log the fold replaced no longer takes room.
        s.manifest_full = false;
        // The base is a change of ours like any other: when an earlier
        // change of another device is still unread, its place waits with
        // our others, so reading that change moves the cursor past the base
        // too (otherwise the next fold, which covers only what lies before
        // the cursor, would leave this base behind in the log).
        self.manifest_own_place(seq)?;
        if self.store.meta(MANIFEST_FOLD)?.as_deref() == Some(token.as_slice()) {
            self.store.delete_meta(MANIFEST_FOLD)?;
        }
        Ok(())
    }

    /// Replaces the server's copy of one of our notes' history with a single
    /// sealed snapshot (the base), which forgets what the note no longer
    /// shows, as the copy here does from now on. Edits after our cursor
    /// stay. Returns the message to send; nothing if there is nothing to
    /// fold yet.
    pub fn compact_note(&mut self, s: &mut SyncSession, note_id: &str) -> Result<Vec<ClientMsg>> {
        self.compact_note_paying(s, note_id, None)
    }

    /// [`Workspace::compact_note`], with the history fold request it pays
    /// (`debt`, see [`crate::history`]): the fold goes in the session's
    /// folds on their way with it, so only the server's answer to this
    /// fold pays it. Refused while another fold of the note is on its way.
    pub(crate) fn compact_note_paying(
        &mut self,
        s: &mut SyncSession,
        note_id: &str,
        debt: Option<(String, u64)>,
    ) -> Result<Vec<ClientMsg>> {
        s.connected_to("fold the history")?;
        self.same_account(s)?;
        self.store.note(note_id)?;
        let (doc, ours) = self.note_doc(note_id)?;
        if !ours {
            return Err(CoreError::Invalid(
                "only the owner can fold this note's history".into(),
            ));
        }
        if !s.targets.contains_key(&doc) || !s.caught_up.contains(&doc) {
            // Another device of ours may have changed the key; its epoch
            // is in the log this session has not read yet (or the log
            // stopped at an update under a key not here yet).
            return Err(CoreError::Invalid(
                "this note is still syncing; fold its history in a moment".into(),
            ));
        }
        // A fold turned back for space (or for the day) pauses the owner's
        // folds: one asked for directly is refused during the pause, before
        // anything is scrubbed or sealed, and is not queued: it must be
        // asked for again once the pause ends.
        self.quota_pauses_loaded(s);
        s.end_quota_pauses(now_ms());
        if !s.quota_pauses.is_empty() && s.folds_held(self.ceiling_owner(s, doc)) {
            return Err(CoreError::Invalid(
                "the sync server has no room for this fold right now; fold it again once there is room"
                    .into(),
            ));
        }
        if s.folds_in_flight.contains_key(&doc) {
            // The server's answer names no fold: a second one now could
            // take the first one's answer for its own.
            return Err(CoreError::Invalid(
                "a fold of this note's history is still on its way; fold it again in a moment"
                    .into(),
            ));
        }
        if self.store.outbox()?.iter().any(|(_, n, kind, _)| {
            n == note_id && ItemKind::from_code(*kind as i16) == ItemKind::KeyEpoch
        }) || self.notes_held_for_key(s)?.contains(note_id)
        {
            // A new key of ours is not stored yet (or one is owed, or the
            // key in use is in doubt; see `notes_held_for_key`): a fold now
            // would be sealed under a key someone removed may hold, and
            // would carry the edits made since.
            return Err(CoreError::Invalid(
                "the note's new key is still on its way to the server; fold its history in a moment"
                    .into(),
            ));
        }
        let covers = self.store.cursor(&doc.0)?;
        if covers == 0 {
            return Ok(vec![]);
        }
        // The copy here forgets first what the note no longer shows, and
        // the base is made from it: the server's history forgets the same
        // (see `crate::history`).
        self.scrub_note_history(note_id, false)?;
        let snapshot = self.note_snapshot(note_id)?;
        let key = self.sealing_key(note_id)?;
        let id: [u8; 16] = qn_crypto::random_bytes()?;
        // Ours, so always signed and never held back.
        let signed = self
            .sign_outgoing(note_id, key.version, &Fixed(id), &snapshot)?
            .ok_or_else(|| CoreError::Invalid("the owner's fold could not be signed".into()))?;
        let data = crate::edits::seal_edit(&key, note_id, &Fixed(id), &signed, snapshot.len())?;
        s.folds_in_flight.insert(doc, (id, debt));
        // Its size, measured as `hold_for_quota` measures the folds a poll
        // builds: a fold asked for by a command goes out without passing
        // there, and a refusal for the day must tell a large fold from a
        // small one (see `Workspace::over_quota`).
        s.fold_sizes.insert(doc, data.len());
        Ok(vec![ClientMsg::Compact {
            doc,
            covers,
            update: Fixed(id),
            data: ByteBuf::from(data),
        }])
    }

    // ---------------------------------------------------------------- devices

    /// Asks the server how much of this account's room is used (protocol
    /// 12); the answer comes as [`SyncChanges::usage`]. Needs a ready session.
    pub fn sync_usage(&self, s: &SyncSession) -> Result<Vec<ClientMsg>> {
        s.connected_to("see the space used")?;
        self.same_account(s)?;
        Ok(vec![ClientMsg::Usage])
    }

    /// Asks the server for this account's devices; needs a ready session.
    pub fn list_devices(&self, s: &SyncSession) -> Result<Vec<ClientMsg>> {
        s.connected_to("see your devices")?;
        self.same_account(s)?;
        Ok(vec![ClientMsg::ListDevices])
    }

    /// Revokes another device of this account (a lost laptop). The request
    /// is signed with the account's identity key; the server ends the
    /// device's sessions and refuses its logins from now on.
    pub fn revoke_device(&self, s: &SyncSession, device_hex: &str) -> Result<Vec<ClientMsg>> {
        s.connected_to("revoke a device")?;
        self.same_account(s)?;
        let device = Fixed::<32>::from_hex(device_hex.trim())
            .ok_or_else(|| CoreError::Invalid("not a device id".into()))?;
        if device.0 == self.device_key()?.public() {
            return Err(CoreError::Invalid(
                "revoke this device from another one".into(),
            ));
        }
        Ok(vec![ClientMsg::RevokeDevice {
            device,
            signature: Fixed(self.identity.sign_device_revoke(&device.0)),
            pq_signature: ByteBuf::from(self.identity.sign_device_revoke_pq(&device.0)?),
        }])
    }

    /// Asks the server to delete this account and what it keeps of it
    /// (protocol 23), signed with both of the account's identity keys. The
    /// answer comes as [`SyncChanges::account_deleted`], or as
    /// [`SyncChanges::account_delete_refused`]; until then nothing is
    /// deleted here. Needs a ready session.
    ///
    /// > Analogy: closing a bank account in person: the signature goes
    /// > first, and the drawer is emptied only once the bank says it is done.
    pub fn delete_account(&self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        s.connected_to("delete the account")?;
        self.same_account(s)?;
        let msg = ClientMsg::DeleteAccount {
            signature: Fixed(self.identity.sign_account_delete()),
            pq_signature: ByteBuf::from(self.identity.sign_account_delete_pq()?),
        };
        s.deleting_account = true;
        Ok(vec![msg])
    }

    // --------------------------------------------------------------- contacts

    /// The saved contacts, each with the fingerprint of its share code.
    pub fn contacts(&self) -> Result<Vec<Contact>> {
        Ok(self
            .store
            .contacts()?
            .into_iter()
            .map(|c| Contact {
                fingerprint: parse_share_code(&c.code)
                    .map(|p| p.fingerprint())
                    .unwrap_or_default(),
                code: c.code,
                first_seen: c.first_seen,
                verified: c.verified,
                name: c.name,
            })
            .collect())
    }

    /// Gives a person a name of the user's choosing ("Bia", "Caio do
    /// laboratório"). It stays in this vault and is never sent; an empty
    /// name clears it. Remembers the person first if they are new.
    pub fn name_contact(&mut self, code: &str, name: &str) -> Result<()> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.chars().count() > MAX_CONTACT_NAME {
            return Err(CoreError::Invalid(format!(
                "a contact name has at most {MAX_CONTACT_NAME} characters"
            )));
        }
        let p = parse_share_code(code)?;
        let account = account_of(&p);
        self.store
            .remember_contact(&account.0, &share_code(&p), now_ms())?;
        Ok(self.store.set_contact_name(&account.0, &name)?)
    }

    /// The name given to the contact behind a share code, or empty.
    fn contact_name(&self, code: &str) -> Result<String> {
        let Ok(p) = parse_share_code(code) else {
            return Ok(String::new());
        };
        Ok(self
            .store
            .contact(&account_of(&p).0)?
            .map(|c| c.name)
            .unwrap_or_default())
    }

    /// Marks a person as verified, after comparing fingerprints with them
    /// out of band. Remembers them first if they are new.
    pub fn verify_contact(&mut self, code: &str, verified: bool) -> Result<()> {
        let p = parse_share_code(code)?;
        let account = account_of(&p);
        self.store
            .remember_contact(&account.0, &share_code(&p), now_ms())?;
        Ok(self.store.set_contact_verified(&account.0, verified)?)
    }

    /// The people on a note, with their role, name and fingerprint.
    pub fn members(&self, note_id: &str) -> Result<Vec<Member>> {
        let mut out = Vec::new();
        for (_, code, role) in self.store.members_with_roles(note_id)? {
            let fingerprint = parse_share_code(&code)
                .map(|p| p.fingerprint())
                .unwrap_or_default();
            out.push(Member {
                name: self.contact_name(&code)?,
                code,
                fingerprint,
                role,
                waiting: false,
            });
        }
        // A waiting invite for someone already listed (added from another
        // device meanwhile) is not shown twice; it is dropped on the next poll.
        for w in self.awaiting_members(note_id)? {
            if !out.iter().any(|m| m.code == w.code) {
                out.push(w);
            }
        }
        Ok(out)
    }

    /// Opens a share someone sent: checks the sender the server names is the
    /// one who signed it, opens the key, its note's kind and title, and the
    /// signed context (an older invite without one grants editing). The
    /// returned envelope's `note_id` holds the note id the invite
    /// authenticated, hidden or (in an invite from before entrega 8b2) in
    /// clear, so every caller reads it from one place.
    fn open_payload(&self, sender: &[u8; 16], payload: &[u8]) -> Result<OpenedShare> {
        self.try_open_payload(sender, payload)?
    }

    /// [`Workspace::open_payload`] with its two kinds of failure kept apart:
    /// the outer error is this device failing to read its own vault (the
    /// sender's pinned card), which says nothing about the invite; the inner
    /// one is the invite's own fault (malformed, or a signature that does
    /// not check).
    fn try_open_payload(&self, sender: &[u8; 16], payload: &[u8]) -> Result<Result<OpenedShare>> {
        let p: SharePayload = match serde_json::from_slice(payload) {
            Ok(p) => p,
            Err(e) => return Ok(Err(e.into())),
        };
        // Once the sender's ML-DSA key is known (their card carries it), the
        // invite must carry their ML-DSA signature too. One sealed before
        // they updated is then refused like any invite that does not check:
        // they send it again, from an updated device (see the threat model,
        // finding 7).
        let dsa = self.signer_dsa(&p.envelope.sender)?;
        Ok(self.open_parsed(sender, p, dsa.as_ref()))
    }

    /// The checks of [`Workspace::open_payload`] once the sender's ML-DSA
    /// key was looked up. It reads nothing from the vault, so an error here
    /// is always the invite's own.
    fn open_parsed(
        &self,
        sender: &[u8; 16],
        mut p: SharePayload,
        dsa: Option<&qn_crypto::DsaKey>,
    ) -> Result<OpenedShare> {
        // The server says who sent it; the envelope must agree, and its
        // signature proves the sender holds that identity.
        if account_of(&p.envelope.sender).0 != *sender {
            return Err(CoreError::Invalid(
                "the share's sender does not match".into(),
            ));
        }
        let sender = Signatory {
            identity: &p.envelope.sender,
            dsa,
        };
        let opened = open_invite(&self.identity, &p.envelope, sender)?;
        let key = opened.key;
        p.envelope.note_id = opened.note_id;
        let meta: ShareMeta = serde_json::from_slice(&key.decrypt(
            &p.envelope.note_id,
            ContentKind::Meta,
            &p.meta,
        )?)?;
        // Signed with the envelope. An invite without one (an older app)
        // grants editing, as before.
        let context = if opened.context.is_empty() {
            ShareContext {
                role: "editor".into(),
                envelope_id: String::new(),
                issued_at: 0,
                signed_from: None,
                edits_pq_from: None,
                pass: None,
                handover: None,
            }
        } else {
            serde_json::from_slice(&opened.context)?
        };
        Ok((p, key, meta, context))
    }

    /// Shares waiting for an answer. Ones that cannot be opened are dropped.
    pub fn incoming_shares(&self) -> Result<Vec<IncomingShare>> {
        let mut out = Vec::new();
        for row in self.store.incoming_shares()? {
            if row.answer.is_some() || is_notice(&row.payload) {
                continue;
            }
            // A failed read of this vault stops the listing with an error
            // and answers nothing: the invite waits for the next look. Only
            // the invite's own fault (inner error) declines it.
            match self.try_open_payload(&row.sender, &row.payload)? {
                Ok((_, _, _, ctx))
                    if !ctx.envelope_id.is_empty()
                        && self.store.share_seen(ctx.envelope_id.as_bytes())? =>
                {
                    // Answered before: the same invite sent again.
                    self.store.answer_incoming_share(row.id, "decline")?;
                }
                Ok((p, _, meta, ctx)) => {
                    let contact = self.store.contact(&row.sender)?;
                    let moved =
                        self.move_in_invite(&p.envelope.note_id, &p.envelope.sender, &ctx)?;
                    let move_disputed = match &moved {
                        Some(h) => self.move_disputed(h, row.id)?,
                        None => false,
                    };
                    let moved_from_name = match &moved {
                        Some(h) => self
                            .store
                            .contact(&account_of(&h.old).0)?
                            .map(|c| c.name)
                            .unwrap_or_default(),
                        None => String::new(),
                    };
                    out.push(IncomingShare {
                        id: row.id,
                        title: meta.title,
                        kind: meta.kind,
                        from_code: share_code(&p.envelope.sender),
                        from_fingerprint: p.envelope.sender.fingerprint(),
                        role: role_name(role_of(&ctx.role)).into(),
                        known_sender: contact.is_some(),
                        verified_sender: contact.as_ref().is_some_and(|c| c.verified),
                        from_name: contact.map(|c| c.name).unwrap_or_default(),
                        moved_from_code: moved.as_ref().map(|h| share_code(&h.old)),
                        moved_from_name,
                        move_disputed,
                    })
                }
                Err(_) => {
                    self.store.answer_incoming_share(row.id, "decline")?;
                }
            }
        }
        Ok(out)
    }

    /// Adds a shared note to this vault (and, through the manifest, to the
    /// account's other devices). The server is told on the next poll.
    pub fn accept_share(&mut self, id: u64) -> Result<String> {
        let row = self
            .store
            .incoming_shares()?
            .into_iter()
            .find(|r| r.id == id && r.answer.is_none())
            .ok_or_else(|| CoreError::NotFound(format!("share {id}")))?;
        let (p, key, meta, ctx) = self.open_payload(&row.sender, &row.payload)?;
        // Every older key is checked before anything is written.
        let older = Self::open_older_keys(&p, &key)?;
        // Only look here; the invite is marked answered at the end, so a
        // write that fails halfway leaves it open to try again.
        if !ctx.envelope_id.is_empty() && self.store.share_seen(ctx.envelope_id.as_bytes())? {
            self.store.answer_incoming_share(id, "decline")?;
            return Err(CoreError::Invalid(
                "this invite was already answered".into(),
            ));
        }
        let note_id = p.envelope.note_id.clone();
        // From the owner's new identity, after they changed their keys: the
        // old identity's handover lets the note follow them. Two invites
        // that move the same identity to different places (one was made
        // with a stolen key) wait for the user to turn the wrong one down.
        let moved = self.move_in_invite(&note_id, &p.envelope.sender, &ctx)?;
        if let Some(h) = &moved
            && self.move_disputed(h, id)?
        {
            return Err(CoreError::Invalid(
                "another invite says this person moved to a different identity: compare fingerprints with them and decline the wrong invite first"
                    .into(),
            ));
        }
        // An invite to a note this vault already has counts only from that
        // note's owner. Anyone else who holds its key (a member) could
        // otherwise hand over keys of their making, or say the note takes
        // only signed edits from an earlier key, and the note's real
        // history would be left out. Our own notes take no invite.
        if moved.is_none()
            && self.store.note(&note_id).is_ok()
            && self.store.note_owner(&note_id)? != Some(row.sender)
        {
            self.store.answer_incoming_share(id, "decline")?;
            return Err(CoreError::Invalid(
                "this invite names a note that belongs to someone else, so it was turned down"
                    .into(),
            ));
        }
        // A note this vault already follows has its role from the server
        // (`Subscribed` and `Access`), which knows of every role change
        // made after this envelope was sealed: the owner may have shared it
        // again and then made them a reader. The envelope's role only
        // stands in until the server says, for a new note or one they were
        // taken off.
        // A note that moved is followed anew, at the new account: the
        // envelope's role stands in there too until the server says.
        let following =
            moved.is_none() && matches!(self.store.shared_access(&note_id)?, Some((_, false)));
        if let Some(h) = &moved {
            self.take_move(&note_id, h)?;
            if key.version > self.newest_key_version(&note_id)? {
                self.store_note_key(&note_id, &key)?;
            }
            self.unpark_wanted = true;
        } else if self.store.note(&note_id).is_err() {
            // Only kinds a person writes can be shared; anything else (or a
            // kind from a newer version) reads as a text note.
            let kind = Some(qn_store::NoteKind::parse(&meta.kind))
                .filter(|k| k.is_note())
                .unwrap_or(qn_store::NoteKind::Doc);
            self.add_shared_note(&note_id, kind, &key, &row.sender, &meta.title)?;
        } else if key.version > self.newest_key_version(&note_id)? {
            // Invited again (after a removal): a newer key. The note may be
            // parked, waiting for it: the next poll follows it again.
            self.store_note_key(&note_id, &key)?;
            self.unpark_wanted = true;
        } else {
            // A retry after a failure past the note's rows: the manifest
            // entry may be the part that never got written.
            self.mirror_note(&note_id)?;
        }
        // The note's history, written under keys from before the one handed
        // over. A version this vault already holds keeps its key: the
        // invite only fills in what is missing.
        let held: HashSet<u32> = self
            .store
            .note_keys(&note_id)?
            .into_iter()
            .map(|(v, _)| v)
            .collect();
        let missing: Vec<&NoteKey> = older
            .iter()
            .filter(|k| !held.contains(&k.version))
            .collect();
        if !missing.is_empty() || moved.is_some() {
            // A note that moved is read from the start at its new place.
            // Edits under those keys may already have gone by: an invite
            // from an older app brought only the newest key, and the log was
            // read past what did not open. The note's log is read again
            // from the start (edits already here are taken once). The cursor
            // goes back in the vault before any key is written, so a fill
            // cut short (the invite stays open and the retry finds a key
            // still missing) or a session that ends before the next poll
            // still starts over.
            let (doc, _) = self.note_doc(&note_id)?;
            self.store.reset_cursor(&doc.0)?;
            // What did not open may open now: read to its end again, the
            // note's content counts as here.
            self.store.retry_note_content(&note_id)?;
            self.reread_wanted.insert(doc);
        }
        for k in missing {
            self.store_note_key(&note_id, k)?;
        }
        // Both signed with the envelope, by the note's owner.
        let mut learned = false;
        if let Some(v) = ctx.signed_from {
            learned |= self.lower_signed_from(&note_id, v)?;
        }
        // Before the pass: a classic one is no use where the note needs
        // hybrid passes (see `keep_editor_pass`).
        if let Some(v) = ctx.edits_pq_from {
            learned |= self.lower_edits_pq_from(&note_id, v)?;
        }
        if role_of(&ctx.role) == Role::Editor
            && let Some(pass) = ctx.pass.as_deref().and_then(crate::edits::parse_pass_hex)
        {
            learned |= self.keep_editor_pass(&note_id, key.version, &pass)?;
        }
        // A move reaches the account's other devices through the manifest,
        // which names the note's new owner.
        if learned || moved.is_some() {
            self.mirror_note(&note_id)?;
        }
        if !following {
            self.store
                .set_shared_role(&note_id, role_name(role_of(&ctx.role)))?;
        }
        self.store.set_shared_revoked(&note_id, false)?;
        self.store
            .remember_contact(&row.sender, &share_code(&p.envelope.sender), now_ms())?;
        let envelope_id = ctx.envelope_id;
        self.store.transaction(|st| {
            if !envelope_id.is_empty() {
                st.mark_share_seen(envelope_id.as_bytes(), now_ms())?;
            }
            st.answer_incoming_share(id, "accept")
        })?;
        Ok(note_id)
    }

    /// Turns a share down, and remembers its invite so the same one sent
    /// again is declined too.
    pub fn decline_share(&mut self, id: u64) -> Result<()> {
        if let Some(row) = self
            .store
            .incoming_shares()?
            .into_iter()
            .find(|r| r.id == id)
            && let Ok((_, _, _, ctx)) = self.open_payload(&row.sender, &row.payload)
            && !ctx.envelope_id.is_empty()
        {
            self.store
                .mark_share_seen(ctx.envelope_id.as_bytes(), now_ms())?;
        }
        Ok(self.store.answer_incoming_share(id, "decline")?)
    }

    // --------------------------------------------------------- device linking

    /// The lookup a new device sends (before logging in) to find this
    /// account's vault header, from the recovery phrase alone.
    pub fn link_lookup(phrase: &str) -> Result<[u8; 32]> {
        let phrase = RecoveryPhrase::parse(phrase).map_err(|_| CoreError::WrongRecoveryPhrase)?;
        Ok(phrase.link_secret()?.lookup())
    }

    /// Opens the header the server returned for [`Workspace::link_lookup`].
    pub fn open_linked_header(phrase: &str, blob: &[u8]) -> Result<VaultHeader> {
        let phrase = RecoveryPhrase::parse(phrase).map_err(|_| CoreError::WrongRecoveryPhrase)?;
        phrase
            .link_secret()?
            .open_header(blob)
            .map_err(|_| CoreError::WrongRecoveryPhrase)
    }
}

/// What the app shows of one device, marking the one in use.
fn device_view(d: &DeviceInfo, me: &[u8; 32]) -> DeviceView {
    DeviceView {
        id: d.device.to_hex(),
        created_at: d.created_at,
        last_seen: d.last_seen,
        revoked: d.revoked,
        this_device: &d.device.0 == me,
        on_server: true,
    }
}

/// Checks a sync server address. `wss://` is required, except on this
/// computer or a private network, where plain `ws://` is allowed: there the
/// lookup and the traffic's metadata do not cross the internet in clear.
/// (The content is always end-to-end encrypted either way.)
pub fn check_server_url(url: &str) -> Result<String> {
    let url = url.trim();
    let bad = || {
        CoreError::Invalid(
            "the server address must start with wss:// (ws:// only on this computer or a private network)"
                .into(),
        )
    };
    let (secure, rest) = if let Some(r) = url.strip_prefix("wss://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("ws://") {
        (false, r)
    } else {
        return Err(bad());
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || url.chars().any(char::is_whitespace) {
        return Err(bad());
    }
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        authority.rsplit_once(':').map_or(authority, |(h, _)| h)
    };
    if host.is_empty() {
        return Err(bad());
    }
    if !secure && !is_private_host(host) {
        return Err(bad());
    }
    Ok(url.to_owned())
}

/// Whether a host is on this machine or a private network (loopback,
/// private or link-local addresses, `localhost`, `.local`), the only
/// places a plain `ws://` server is allowed.
fn is_private_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local") {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip)) => {
            ip.is_loopback()
                || (ip.segments()[0] & 0xfe00) == 0xfc00
                || (ip.segments()[0] & 0xffc0) == 0xfe80
        }
        Err(_) => false,
    }
}

/// The notes whose list of awaited files differs between two readings
/// (file id to note): a file added, a file gone, or one moved to another
/// note (both notes).
fn changed_notes(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> BTreeSet<String> {
    let mut notes = BTreeSet::new();
    for (id, note) in before {
        if after.get(id) != Some(note) {
            notes.insert(note.clone());
        }
    }
    for (id, note) in after {
        if before.get(id) != Some(note) {
            notes.insert(note.clone());
        }
    }
    notes
}

/// Adds `seq`, the place the server gave a change of ours, to `own`, the
/// places of our changes past the cursor, kept in order: a place at or
/// before `cursor` is read already, and one held already stays once.
/// `true` when `own` changed.
fn add_own_place(own: &mut Vec<u64>, seq: u64, cursor: u64) -> bool {
    if seq <= cursor || own.contains(&seq) {
        return false;
    }
    own.push(seq);
    own.sort_unstable();
    if own.len() > OWN_PLACES_MAX {
        own.remove(0);
    }
    true
}

/// Where the cursor moves over our own changes in `own` right after it,
/// and the places left past it. Places in a log are never given twice, so
/// one of ours right after the cursor means nothing else is unread before
/// it; the server never sends it back, so nothing else would move the
/// cursor past it.
fn skip_own_places(cursor: u64, own: &[u64]) -> (u64, Vec<u64>) {
    let mut to = cursor;
    for &seq in own {
        if seq == to + 1 {
            to = seq;
        } else if seq > to {
            break;
        }
    }
    (to, own.iter().copied().filter(|&seq| seq > to).collect())
}

#[cfg(test)]
mod url_tests {
    use super::check_server_url;

    #[test]
    fn plain_ws_only_stays_on_private_networks() {
        for ok in [
            "wss://sync.exemplo.com/v1/sync",
            "wss://sync.exemplo.com:8443/v1/sync",
            "ws://127.0.0.1:8080/v1/sync",
            "ws://localhost/v1/sync",
            "ws://192.168.0.10/v1/sync",
            "ws://10.1.2.3:9000/v1/sync",
            "ws://[::1]:8080/v1/sync",
            "ws://nas.local/v1/sync",
            "  wss://a.b/v1/sync ",
        ] {
            assert!(check_server_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "ws://sync.exemplo.com/v1/sync",
            "ws://8.8.8.8/v1/sync",
            "http://exemplo.com",
            "wss://",
            "wss://user@host/v1/sync",
            "ws://127.0.0.1.exemplo.com/v1/sync",
            "",
        ] {
            assert!(check_server_url(bad).is_err(), "{bad}");
        }
    }
}

#[cfg(test)]
mod stale_tests {
    use super::*;
    use crate::edits::{BAD_SIGNATURE, NOT_AN_EDITOR, PQ_MISSING, UNSIGNED_REFUSED};
    use crate::{KdfParams, NoteKind};
    use qn_crypto::{Signed, open_signed, seal_share, sign_edit, sign_edit_hybrid};
    use qn_sync_proto::OTHER_ACCOUNT_CLOSED;

    /// A deletion queued by a version before `behind_index` reads as
    /// waiting for the index change: it may be a shared note's file,
    /// which must not go before the change that tells the other devices.
    #[test]
    fn a_deletion_queued_by_an_older_version_waits_for_the_index() {
        let doc = r#""doc":[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16],"server":"wss://s""#;
        let old: Vec<PendingDelete> = serde_json::from_str(&format!("[{{{doc}}}]")).unwrap();
        assert!(old[0].behind_index);
        let new: Vec<PendingDelete> =
            serde_json::from_str(&format!(r#"[{{{doc},"behind_index":false}}]"#)).unwrap();
        assert!(!new[0].behind_index);
    }

    const PASSWORD: &str = "senha-de-teste-longa";

    /// The account's manifest has been read on this connection, as the
    /// server says by following it: only then may a key change name who
    /// stays. The server's log ends where this device already read up to
    /// (a log ending before it is a server back from a backup).
    fn manifest_caught_up(w: &mut Workspace, s: &mut SyncSession) {
        let doc = w.manifest_doc();
        assert!(s.targets.contains_key(&doc), "the manifest is followed");
        let head = w.store.cursor(&doc.0).unwrap();
        w.sync_handle(
            s,
            ServerMsg::Subscribed {
                doc,
                head,
                writable: true,
            },
        )
        .unwrap();
    }

    pub(in crate::sync) fn edits(out: &[ClientMsg], doc: DocId) -> Vec<([u8; 16], u32)> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::Push {
                    doc: d,
                    update,
                    data,
                    kind: ItemKind::Data,
                } if *d == doc => Some((update.0, split_update(data).unwrap().0)),
                _ => None,
            })
            .collect()
    }

    /// The largest context an invite carries (an editor's pass and an
    /// identity handover, with an old UUIDv7 note id) fits under the hidden
    /// part's floor, so every invite the app writes has the same size and
    /// its length never tells the role or a move (entrega 8b2).
    #[test]
    fn the_largest_invite_context_fits_under_the_hidden_floor() {
        let id = || qn_crypto::Identity::from_master(&qn_crypto::MasterKey::generate().unwrap());
        let (owner, old, editor) = (id(), id(), id());
        let note_id = "0190f3c2-7d1e-7a00-8000-123456789abc";
        // A hybrid pass vouching for the editor's ML-DSA key (v0.9.55), the
        // largest kind.
        let pass = EditorPass::issue_hybrid(
            &owner,
            note_id,
            u32::MAX,
            &editor.public(),
            Some(&editor.dsa_key()),
        )
        .unwrap();
        let context = serde_json::to_vec(&ShareContext {
            role: role_name(Role::Editor).into(),
            envelope_id: Fixed([0xff; 16]).to_hex(),
            issued_at: i64::MAX,
            signed_from: Some(u32::MAX),
            edits_pq_from: Some(u32::MAX),
            pass: Some(to_hex(&pass.to_bytes())),
            handover: Some(IdentityHandover::create(&old, &owner).unwrap()),
        })
        .unwrap();
        // Two length prefixes of 4 bytes, the note id, the context and the
        // padding's marker byte.
        let framed = 4 + note_id.len() + 4 + context.len() + 1;
        assert!(
            framed <= qn_crypto::HIDDEN_FLOOR,
            "{framed} bytes do not fit under {}",
            qn_crypto::HIDDEN_FLOOR
        );
    }

    /// A document read to its end asks for a poll soon, once: what waited
    /// for it then goes out without waiting for the client's timer. A
    /// second answer for the same document, or one for a document not
    /// followed, asks for nothing.
    #[test]
    fn a_document_read_to_its_end_asks_for_a_poll_once() {
        let d = tempfile::tempdir().unwrap();
        let (mut w, _) = Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast()).unwrap();
        let mut s = SyncSession::ready_for_tests();
        w.sync_poll(&mut s).unwrap();
        assert!(!s.take_poll_wanted(), "nothing read yet");
        manifest_caught_up(&mut w, &mut s);
        assert!(s.take_poll_wanted());
        assert!(!s.take_poll_wanted(), "taken once");
        manifest_caught_up(&mut w, &mut s);
        assert!(!s.take_poll_wanted(), "already read to its end");
        w.sync_handle(
            &mut s,
            ServerMsg::Subscribed {
                doc: Fixed([7; 16]),
                head: 0,
                writable: true,
            },
        )
        .unwrap();
        assert!(!s.take_poll_wanted(), "not followed");
    }

    /// A note the manifest brings from another device waits for its
    /// content until its document is read to its end here (phase 20, 8d):
    /// until then "Exportar tudo" names it as not read instead of writing
    /// it out empty. A note made here never waits, and an empty one that
    /// arrived is here as it is.
    #[test]
    fn a_note_from_another_device_waits_for_its_content_until_read() {
        let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut a, mut b) = (workspace(&da), workspace(&db));
        let mine = b.create_note(None, NoteKind::Doc).unwrap().id;
        let note = a.create_note(None, NoteKind::Doc).unwrap().id;
        b.manifest
            .import(&a.manifest.export_all().unwrap())
            .unwrap();
        b.project_manifest().unwrap();
        assert!(b.store.note_awaiting(&note).unwrap());
        assert!(!b.store.note_awaiting(&mine).unwrap());
        assert!(b.portable_note(&note).unwrap().incomplete);
        assert!(!b.portable_note(&mine).unwrap().incomplete);
        // Projected again, the row is not new: it does not wait again.
        b.store.clear_note_awaiting(&note).unwrap();
        b.project_manifest().unwrap();
        assert!(!b.store.note_awaiting(&note).unwrap());
        b.store.set_note_awaiting(&note).unwrap();

        let mut s = SyncSession::ready_for_tests();
        let (doc, _) = b.note_doc(&note).unwrap();
        // A document not followed says nothing of the note.
        b.sync_handle(
            &mut s,
            ServerMsg::Subscribed {
                doc,
                head: 0,
                writable: true,
            },
        )
        .unwrap();
        assert!(b.store.note_awaiting(&note).unwrap());
        s.targets.insert(doc, Target::Note(note.clone()));
        b.sync_handle(
            &mut s,
            ServerMsg::Subscribed {
                doc,
                head: 0,
                writable: true,
            },
        )
        .unwrap();
        assert!(!b.store.note_awaiting(&note).unwrap());
        let whole = b.portable_note(&note).unwrap();
        assert_eq!(whole.text, Some(("md", String::new())));
        assert!(!whole.incomplete);
    }

    /// A vault with one note whose first edit the server took, and someone
    /// else's share code: the two folders, the vault, the session, the
    /// note, its document and the code.
    fn edit_acked_and_someone() -> (
        (tempfile::TempDir, tempfile::TempDir),
        Workspace,
        SyncSession,
        String,
        DocId,
        String,
    ) {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let code = share_code(&workspace(&other).identity.public());
        let (s, note_id, doc) = one_edit_acked(&mut w);
        ((d, other), w, s, note_id, doc, code)
    }

    /// A vault with sync turned on (its folder returned so it lives as long
    /// as the test) and one note as [`one_edit_acked`] leaves it.
    pub(in crate::sync) fn synced_edit_acked()
    -> (tempfile::TempDir, Workspace, SyncSession, String, DocId) {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let (s, note_id, doc) = one_edit_acked(&mut w);
        (d, w, s, note_id, doc)
    }

    /// Two test folders kept alive as long as the vaults in them.
    type TwoFolders = (tempfile::TempDir, tempfile::TempDir);

    /// The vault of [`synced_edit_acked`] sharing its note with Bia as an
    /// editor: both folders, the vault, Bia's vault, the session, the
    /// note, its document and what the share sent.
    fn synced_and_shared_with_bia() -> (
        TwoFolders,
        Workspace,
        Workspace,
        SyncSession,
        String,
        DocId,
        Vec<ClientMsg>,
    ) {
        let (d, mut w, mut s, note_id, doc) = synced_edit_acked();
        let other = tempfile::tempdir().unwrap();
        let bia_ws = workspace(&other);
        let out = share_as_editor(&mut w, &mut s, &note_id, &bia_ws);
        ((d, other), w, bia_ws, s, note_id, doc, out)
    }

    /// Shares the note of [`edit_acked_and_someone`] as a reader, then
    /// again as an editor before the server answered the first: the
    /// setup, the session and what each share sent.
    fn shared_then_replaced() -> (
        TwoFolders,
        Workspace,
        SyncSession,
        String,
        DocId,
        Vec<ClientMsg>,
        Vec<ClientMsg>,
    ) {
        let (dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let first = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        let second = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        (dirs, w, s, note_id, doc, first, second)
    }

    /// A note followed and caught up, whose one edit, sent under key 1,
    /// the server has acknowledged.
    pub(in crate::sync) fn one_edit_acked(w: &mut Workspace) -> (SyncSession, String, DocId) {
        let (mut s, note_id, doc, first) = one_edit_on_its_way(w);
        w.sync_handle(&mut s, ack(doc, first, 1)).unwrap();
        (s, note_id, doc)
    }

    /// [`one_edit_acked`] on a first server, then Bia removed and the new
    /// key 2 acknowledged there: a note whose key in use is not its first,
    /// with history under it, ready to move to another server.
    pub(in crate::sync) fn on_its_second_key(w: &mut Workspace) -> (String, DocId) {
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let (mut s, note_id, doc) = one_edit_acked(w);
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (e, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(&mut s, ack(doc, e, 2)).unwrap();
        (note_id, doc)
    }

    /// A note followed and caught up, with one edit sent under key 1.
    fn one_edit_on_its_way(w: &mut Workspace) -> (SyncSession, String, DocId, [u8; 16]) {
        let note = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&note.id, "antes da troca").unwrap();
        let (doc, _) = w.note_doc(&note.id).unwrap();
        let mut s = SyncSession::ready_for_tests();
        w.sync_poll(&mut s).unwrap();
        manifest_caught_up(w, &mut s);
        w.sync_handle(
            &mut s,
            ServerMsg::Subscribed {
                doc,
                head: 0,
                writable: true,
            },
        )
        .unwrap();
        let sent = edits(&w.sync_poll(&mut s).unwrap(), doc);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].1, 1);
        (s, note.id, doc, sent[0].0)
    }

    /// Hands the workspace the server's `AccountClosed` error with `message`.
    fn told_closed(w: &mut Workspace, s: &mut SyncSession, message: &str) {
        told_with(w, s, ErrorCode::AccountClosed, message);
    }

    /// Hands the workspace an error from the server about no note.
    fn told_with(w: &mut Workspace, s: &mut SyncSession, code: ErrorCode, message: &str) {
        w.sync_handle(
            s,
            ServerMsg::Error {
                code,
                message: message.into(),
                doc: None,
            },
        )
        .unwrap();
    }

    /// Only the server's words about this vault's own account mark it as
    /// closed by a change of keys; the same code about a contact does not.
    /// Nor does an account deleted from another device (protocol 23): it is
    /// not one moved to new keys, so this device is not marked as waiting
    /// to join one (which would also hold its own key changes for ever),
    /// and the words say it was deleted (CodeRabbit on PR 169).
    #[test]
    fn only_our_own_closed_account_marks_this_device_closed() {
        let d = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0;
        let mut s = SyncSession::ready_for_tests();
        // An envelope for a contact who changed keys: their account, not ours.
        told_closed(&mut w, &mut s, OTHER_ACCOUNT_CLOSED);
        assert!(!w.account_closed_here().unwrap());
        let said = s.changes.errors.last().unwrap();
        assert!(!said.contains(ACCOUNT_CLOSED_TEXT), "{said}");
        told_closed(&mut w, &mut s, OWN_ACCOUNT_DELETED);
        assert!(!w.account_closed_here().unwrap());
        assert!(!s.changes.account_closed);
        // Deleted before (from here or elsewhere): said, with no counts.
        assert_eq!(
            s.changes.account_deleted,
            Some(AccountDeleted { deleted: None })
        );
        let said = s.changes.errors.last().unwrap();
        assert!(said.contains(ACCOUNT_DELETED_TEXT), "{said}");
        assert!(!said.contains(ACCOUNT_CLOSED_TEXT), "{said}");
        assert!(!said.contains("changed their keys"), "{said}");
        told_closed(&mut w, &mut s, OWN_ACCOUNT_CLOSED);
        assert!(w.account_closed_here().unwrap());
        assert!(
            s.changes
                .errors
                .last()
                .unwrap()
                .contains(ACCOUNT_CLOSED_TEXT)
        );
    }

    /// Deleting the account (protocol 23): asked only on a ready session,
    /// signed over the deletion's own bytes (never the close's); the
    /// server's answer says what it deleted, a refused signature says why,
    /// and an answer or a refusal nobody asked for is no deletion.
    #[test]
    fn deleting_the_account_is_asked_once_and_its_answer_heard() {
        let d = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0;
        assert!(w.delete_account(&mut SyncSession::new()).is_err());
        let mut s = SyncSession::ready_for_tests();
        let unasked = ServerMsg::AccountDeleted {
            docs: 9,
            devices: 9,
            envelopes: 9,
        };
        w.sync_handle(&mut s, unasked.clone()).unwrap();
        told_with(&mut w, &mut s, ErrorCode::AuthFailed, "not signed");
        assert_eq!(s.changes.account_deleted, None);
        assert_eq!(s.changes.account_delete_refused, None);

        let sent = w.delete_account(&mut s).unwrap();
        let [
            ClientMsg::DeleteAccount {
                signature,
                pq_signature,
            },
        ] = sent.as_slice()
        else {
            panic!("{sent:?}")
        };
        assert_eq!(signature.0, w.identity.sign_account_delete());
        assert_ne!(signature.0, w.identity.sign_account_close());
        assert!(!pq_signature.is_empty());
        w.sync_handle(
            &mut s,
            ServerMsg::AccountDeleted {
                docs: 3,
                devices: 2,
                envelopes: 1,
            },
        )
        .unwrap();
        assert_eq!(
            s.changes.account_deleted,
            Some(AccountDeleted {
                deleted: Some(DeletedOnServer {
                    notes: 3,
                    devices: 2,
                    invites: 1,
                }),
            })
        );
        // Answered: a second answer is nobody's.
        s.changes = SyncChanges::default();
        w.sync_handle(&mut s, unasked).unwrap();
        assert_eq!(s.changes.account_deleted, None);

        let mut s = SyncSession::ready_for_tests();
        w.delete_account(&mut s).unwrap();
        told_with(&mut w, &mut s, ErrorCode::AuthFailed, "deletion not signed");
        assert_eq!(s.changes.account_deleted, None);
        let why = s.changes.account_delete_refused.clone().unwrap();
        assert!(why.contains("deletion not signed"), "{why}");
        assert!(!s.changes.is_empty());
    }

    /// A removal that cannot be written into the manifest does not stop
    /// the poll: edits still go out, and the next poll writes it.
    #[test]
    fn a_removal_that_cannot_be_recorded_does_not_hold_up_the_poll() {
        let d = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0;
        let (mut s, note, doc, _) = one_edit_on_its_way(&mut w);
        // Unreadable: writing it into the manifest fails.
        w.store
            .set_meta(members::REMOVALS_TO_RECORD, b"not json")
            .unwrap();
        w.set_note_text(&note, "depois da falha").unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        assert_eq!(edits(&out, doc).len(), 1, "the new edit still goes out");
        assert!(w.store.meta(members::REMOVALS_TO_RECORD).unwrap().is_some());
    }

    #[test]
    fn an_edit_turned_back_as_stale_waits_for_the_new_key_and_goes_again_under_it() {
        let d = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0;
        let (mut s, note_id, doc, update) = one_edit_on_its_way(&mut w);

        // The server had a newer key for the note: nothing was stored.
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::Stale {
                    doc,
                    update: Fixed(update),
                    key_version: 2,
                },
            )
            .unwrap();
        // Not sent again under key 1, now or on the next poll.
        assert!(edits(&out, doc).is_empty());
        assert!(edits(&w.sync_poll(&mut s).unwrap(), doc).is_empty());
        assert!(s.awaiting_key.contains_key(&doc));

        // The new key arrives (here: this account rotates it; another
        // device's epoch lands the same way, through the note's log).
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        assert_eq!(w.newest_key_version(&note_id).unwrap(), 2);
        let out = w.sync_poll(&mut s).unwrap();
        let epoch = out
            .iter()
            .find_map(|m| match m {
                ClientMsg::Push {
                    update,
                    kind: ItemKind::KeyEpoch,
                    ..
                } => Some(update.0),
                _ => None,
            })
            .expect("the epoch goes first");
        assert!(edits(&out, doc).is_empty(), "edits wait behind the epoch");
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::Ack {
                    doc,
                    update: Fixed(epoch),
                    seq: 1,
                    duplicate: false,
                },
            )
            .unwrap();
        // The same edit, sealed again under key 2.
        assert_eq!(edits(&out, doc), vec![(update, 2)]);
        assert!(!s.awaiting_key.contains_key(&doc));
    }

    fn revokes(out: &[ClientMsg]) -> Vec<(DocId, AccountId)> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::Revoke { doc, member, .. } => Some((*doc, *member)),
                _ => None,
            })
            .collect()
    }

    fn revoke_marks(out: &[ClientMsg]) -> Vec<Option<u64>> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::Revoke { before, .. } => Some(*before),
                _ => None,
            })
            .collect()
    }

    fn epoch_push(out: &[ClientMsg]) -> Option<[u8; 16]> {
        out.iter().find_map(|m| match m {
            ClientMsg::Push {
                update,
                kind: ItemKind::KeyEpoch,
                ..
            } => Some(update.0),
            _ => None,
        })
    }

    /// A login on a fresh connection, welcomed by a server that names the
    /// log `generation` (protocol 14), or none as before it.
    pub(in crate::sync) fn welcomed(
        w: &mut Workspace,
        generation: Option<Fixed<16>>,
    ) -> (SyncSession, Result<Vec<ClientMsg>>) {
        let mut s = SyncSession::ready_for_tests();
        s.phase = Phase::AwaitWelcome;
        let account = w.account();
        let out = w.sync_handle(
            &mut s,
            ServerMsg::Welcome {
                account,
                generation,
            },
        );
        (s, out)
    }

    fn reconnect(w: &mut Workspace) -> (SyncSession, Vec<ClientMsg>) {
        let (s, out) = welcomed(w, None);
        (s, out.unwrap())
    }

    #[test]
    fn a_removal_goes_only_after_the_server_stores_the_new_key_and_until_it_confirms() {
        let d = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0;
        let (mut s, note_id, doc, _) = one_edit_on_its_way(&mut w);
        let bia = Fixed([9u8; 16]);
        w.remove_and_rotate(&note_id, &bia.0).unwrap();

        // The poll sends the epoch, never the removal with it.
        let out = w.sync_poll(&mut s).unwrap();
        let epoch = epoch_push(&out).expect("the epoch goes out");
        assert!(revokes(&out).is_empty());

        // The server refuses the epoch: still no removal, now or later in
        // this connection.
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::Error {
                    code: ErrorCode::BadRequest,
                    message: "no".into(),
                    doc: Some(doc),
                },
            )
            .unwrap();
        assert!(revokes(&out).is_empty());
        assert!(revokes(&w.sync_poll(&mut s).unwrap()).is_empty());

        // A new connection: the epoch goes again, the removal still waits.
        let (mut s, out) = reconnect(&mut w);
        assert_eq!(epoch_push(&out), Some(epoch), "the same epoch, same id");
        assert!(revokes(&out).is_empty());

        // Stored: now, and only now, the removal goes.
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::Ack {
                    doc,
                    update: Fixed(epoch),
                    seq: 7,
                    duplicate: false,
                },
            )
            .unwrap();
        assert_eq!(revokes(&out), vec![(doc, bia)]);
        // It carries where the epoch sits in the log, so the server keeps a
        // share made after it from another device of ours.
        assert_eq!(revoke_marks(&out), vec![Some(7)]);

        // The connection drops before the server confirms: it goes again,
        // with the same mark, read back from disk.
        let (mut s, out) = reconnect(&mut w);
        assert_eq!(revokes(&out), vec![(doc, bia)]);
        assert_eq!(revoke_marks(&out), vec![Some(7)]);

        // Confirmed: it is never sent again.
        w.sync_handle(&mut s, ServerMsg::Revoked { doc, member: bia })
            .unwrap();
        let (_, out) = reconnect(&mut w);
        assert!(revokes(&out).is_empty());
        assert!(w.store.meta(PENDING_REVOKES).unwrap().is_none());
    }

    #[test]
    fn a_removal_waits_for_its_epoch_on_a_note_not_caught_up() {
        let d = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0;
        let note = w.create_note(None, NoteKind::Doc).unwrap();
        w.remove_and_rotate(&note.id, &[9; 16]).unwrap();
        // Connected, but the note's log is not read to the top yet: the
        // removal does not go, on this connection or the next, until the
        // server has stored the epoch.
        let mut s = SyncSession::ready_for_tests();
        assert!(revokes(&w.sync_poll(&mut s).unwrap()).is_empty());
        let (mut s, out) = reconnect(&mut w);
        assert!(revokes(&out).is_empty());
        assert!(revokes(&w.sync_poll(&mut s).unwrap()).is_empty());
        assert_eq!(w.pending_revokes().unwrap().len(), 1);
    }

    #[test]
    fn a_removal_on_a_parked_note_waits_for_its_epoch() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        // An update under a key that an epoch announced but that is not
        // here yet parks the note.
        w.raise_epoch_seen(&note_id, 3).unwrap();
        let mut sealed = 3u32.to_be_bytes().to_vec();
        sealed.extend_from_slice(&[7; 16]);
        sealed.extend_from_slice(b"not openable here yet");
        w.sync_handle(
            &mut s,
            ServerMsg::Updates {
                doc,
                items: vec![Item {
                    seq: 2,
                    data: ByteBuf::from(sealed),
                    kind: ItemKind::Data,
                }],
                live: true,
            },
        )
        .unwrap();
        assert!(s.parked.contains(&doc));

        // A removal on the parked note: no Revoke goes, from the poll or
        // from a new connection, while the epoch is not stored.
        let bia = Fixed([9u8; 16]);
        w.remove_and_rotate(&note_id, &bia.0).unwrap();
        let epoch = w.pending_revokes().unwrap()[0].epoch;
        let out = w.sync_poll(&mut s).unwrap();
        assert!(revokes(&out).is_empty(), "{out:?}");
        let (mut s, out) = reconnect(&mut w);
        assert!(revokes(&out).is_empty(), "{out:?}");
        assert!(revokes(&w.sync_poll(&mut s).unwrap()).is_empty());

        // The server stores the epoch: now the removal goes.
        let out = w.sync_handle(&mut s, ack(doc, epoch, 3)).unwrap();
        assert_eq!(revokes(&out), vec![(doc, bia)]);
    }

    #[test]
    fn a_fold_turned_back_as_stale_is_reported() {
        let d = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0;
        let (mut s, _, doc, _) = one_edit_on_its_way(&mut w);
        w.sync_handle(
            &mut s,
            ServerMsg::Stale {
                doc,
                update: Fixed([7; 16]),
                key_version: 2,
            },
        )
        .unwrap();
        let errors = s.take_changes().errors;
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("fold it again"), "{errors:?}");
    }

    /// A workspace in folder `d` that syncs with a first server.
    fn synced_workspace(d: &tempfile::TempDir) -> Workspace {
        let mut w = workspace(d);
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        w
    }

    /// Changes the vault's keys (new phrase, confirmed) and gives back the
    /// new account: like changing the locks and getting the new key ring.
    fn change_keys(w: &mut Workspace) -> AccountId {
        let phrase = w.begin_master_rotation(PASSWORD).unwrap();
        w.confirm_master_rotation(phrase.expose()).unwrap();
        w.account()
    }

    /// Someone else's workspace, with the folder that keeps it alive (the
    /// folder is removed when it is dropped).
    fn someone_else() -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let w = workspace(&d);
        (d, w)
    }

    pub(in crate::sync) fn workspace(d: &tempfile::TempDir) -> Workspace {
        Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0
    }

    /// Two fresh vaults, the owner's and Bia's, each in its own folder
    /// (returned so it lives as long as the test), and a new document of
    /// the owner's: the cast most sharing tests start from.
    fn owner_bia_and_note() -> (
        tempfile::TempDir,
        Workspace,
        tempfile::TempDir,
        Workspace,
        crate::NoteSummary,
    ) {
        let d = tempfile::tempdir().unwrap();
        let mut owner = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia = workspace(&other);
        let note = owner.create_note(None, NoteKind::Doc).unwrap();
        (d, owner, other, bia, note)
    }

    /// The invite `owner` sends `to` for the note `note_id` as `role`, under
    /// the note's newest key, as it goes to the server.
    fn invite_payload(owner: &Workspace, note_id: &str, to: &Workspace, role: Role) -> Vec<u8> {
        let key = owner.note_key(note_id).unwrap();
        owner
            .share_payload(note_id, &to.identity.public(), role, &key)
            .unwrap()
    }

    /// Leaves in `to`'s inbox the invite numbered `id` that `owner` sends
    /// for the note `note_id` as `role`, under the note's newest key, as
    /// the server hands it over.
    fn invite(owner: &Workspace, note_id: &str, id: u64, to: &Workspace, role: Role) {
        let payload = invite_payload(owner, note_id, to, role);
        to.store
            .put_incoming_share(id, &owner.account().0, &payload, now_ms())
            .unwrap();
    }

    pub(in crate::sync) fn ack(doc: DocId, update: [u8; 16], seq: u64) -> ServerMsg {
        ServerMsg::Ack {
            doc,
            update: Fixed(update),
            seq,
            duplicate: false,
        }
    }

    #[test]
    fn a_new_key_is_used_only_once_the_server_stored_its_epoch() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        assert_eq!(w.newest_key_version(&note_id).unwrap(), 2);

        // Held here, not yet announced in the log: edits and folds keep
        // to key 1, and nothing goes out under key 2 before the epoch.
        assert_eq!(w.sealing_key(&note_id).unwrap().version, 1);
        w.set_note_text(&note_id, "depois da troca").unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        let epoch = epoch_push(&out).expect("the epoch goes out");
        assert!(edits(&out, doc).is_empty(), "edits wait behind the epoch");
        let fold = w.compact_note(&mut s, &note_id).unwrap_err().to_string();
        assert!(fold.contains("new key is still on its way"), "{fold}");

        // Stored: from now on, key 2.
        let out = w.sync_handle(&mut s, ack(doc, epoch, 2)).unwrap();
        assert_eq!(w.sealing_key(&note_id).unwrap().version, 2);
        let sent = edits(&out, doc);
        assert!(!sent.is_empty());
        assert!(sent.iter().all(|(_, v)| *v == 2), "{sent:?}");
        assert!(w.compact_note(&mut s, &note_id).is_ok());
    }

    #[test]
    fn a_key_known_from_the_manifest_waits_for_its_epoch_in_the_log() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        // Another device of ours changed the key: it reached this device
        // through the manifest, its epoch not in the log yet (here: our
        // own epoch, taken out of the outbox as if it were another's).
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        for (id, n, _, _) in w.store.outbox().unwrap() {
            if n == note_id {
                w.store.drop_outbox(&id).unwrap();
            }
        }
        w.set_note_text(&note_id, "da outra janela").unwrap();
        let sent = edits(&w.sync_poll(&mut s).unwrap(), doc);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].1, 1, "sealed under the key the log announced");
        let pending = sent[0].0;

        // The server stored that epoch and turns the edit back: the epoch
        // counts as announced, and the edit goes again under key 2.
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::Stale {
                    doc,
                    update: Fixed(pending),
                    key_version: 2,
                },
            )
            .unwrap();
        let again: Vec<_> = edits(&out, doc)
            .into_iter()
            .chain(edits(&w.sync_poll(&mut s).unwrap(), doc))
            .collect();
        assert_eq!(again, vec![(pending, 2)]);
    }

    #[test]
    fn an_update_under_a_key_never_announced_is_skipped_not_waited_for() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let invented = |v: u32| {
            let mut b = v.to_be_bytes().to_vec();
            b.extend_from_slice(&[7; 16]);
            b.extend_from_slice(b"nothing anyone can open");
            b
        };
        let updates = |seq: u64, data: Vec<u8>| ServerMsg::Updates {
            doc,
            items: vec![Item {
                seq,
                data: ByteBuf::from(data),
                kind: ItemKind::Data,
            }],
            live: true,
        };

        // Key 5, which no epoch in the log announced: skipped, the note
        // keeps syncing and the cursor moves past it.
        w.sync_handle(&mut s, updates(2, invented(5))).unwrap();
        let errors = s.take_changes().errors;
        assert!(
            errors.iter().any(|e| e.contains("never announced")),
            "{errors:?}"
        );
        assert!(s.caught_up.contains(&doc) && !s.parked.contains(&doc));
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 2);

        // Once an epoch announced key 5 but the key is not here yet, the
        // same kind of update waits for it instead.
        assert!(!w.store.note_awaiting(&note_id).unwrap());
        w.raise_epoch_seen(&note_id, 5).unwrap();
        w.sync_handle(&mut s, updates(3, invented(5))).unwrap();
        assert!(s.parked.contains(&doc));
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 2);
        // Parked, the note lacks that update: an export says it may be
        // incomplete.
        assert!(w.store.note_awaiting(&note_id).unwrap());
    }

    /// An update that cannot be opened leaves its note missing part of its
    /// content: reading the log to its end does not make it whole, and an
    /// export names it as maybe incomplete.
    #[test]
    fn a_note_with_an_update_that_did_not_open_stays_incomplete() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let mut garbled = 1u32.to_be_bytes().to_vec();
        garbled.extend_from_slice(&[7; 16]);
        garbled.extend_from_slice(b"nothing anyone can open");
        let item = ServerMsg::Updates {
            doc,
            items: vec![Item {
                seq: 2,
                data: ByteBuf::from(garbled),
                kind: ItemKind::Data,
            }],
            live: false,
        };
        w.sync_handle(&mut s, item).unwrap();
        assert!(w.store.note_awaiting(&note_id).unwrap());
        assert!(s.targets.contains_key(&doc));
        let subscribed = ServerMsg::Subscribed {
            doc,
            head: 2,
            writable: true,
        };
        w.sync_handle(&mut s, subscribed).unwrap();
        assert!(w.store.note_awaiting(&note_id).unwrap());
        assert!(w.portable_note(&note_id).unwrap().incomplete);
    }

    /// A shared note from before this version owes a reading from the
    /// start: the next poll puts its cursor back and follows it from there,
    /// and only that reading's answer clears it.
    #[test]
    fn a_note_owing_a_reading_from_the_start_is_read_from_the_start() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.store.advance_cursor(&doc.0, 5).unwrap();
        w.store
            .run_sql_for_tests(&format!(
                "INSERT INTO notes_awaiting (note_id, missing) VALUES ('{note_id}', 2)"
            ))
            .unwrap();
        w.sync_poll(&mut s).unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 0);
        assert!(w.store.notes_owing_reread().unwrap().is_empty());
        assert!(w.store.note_awaiting(&note_id).unwrap());
        assert!(s.subscribing.contains_key(&doc));
        w.sync_handle(
            &mut s,
            ServerMsg::Subscribed {
                doc,
                head: 5,
                writable: true,
            },
        )
        .unwrap();
        assert!(!w.store.note_awaiting(&note_id).unwrap());
    }

    /// A note with an update that did not open, whose log is put back to
    /// be read again from the start, as an invite bringing older keys does.
    fn owe_reading_from_the_start(w: &mut Workspace, note_id: &str, doc: DocId) {
        w.store.set_note_missing(note_id).unwrap();
        w.store.reset_cursor(&doc.0).unwrap();
        w.store.retry_note_content(note_id).unwrap();
        w.reread_wanted.insert(doc);
    }

    /// A live update at `seq` for `doc`, with a body that does not open.
    fn live_update(doc: DocId, seq: u64) -> ServerMsg {
        ServerMsg::Updates {
            doc,
            items: vec![Item {
                seq,
                data: ByteBuf::from(b"x".to_vec()),
                kind: ItemKind::Data,
            }],
            live: true,
        }
    }

    /// Older keys came in and the log is to be read again from the start:
    /// what the subscription from before still brings (its updates, its
    /// answer) moves neither the cursor nor the note's mark, so the
    /// reading from the start finds what did not open.
    #[test]
    fn the_old_subscription_does_not_step_over_a_reading_from_the_start() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        owe_reading_from_the_start(&mut w, &note_id, doc);
        let late = Item {
            seq: 5,
            data: ByteBuf::from(b"x".to_vec()),
            kind: ItemKind::Data,
        };
        let updates = ServerMsg::Updates {
            doc,
            items: vec![late],
            live: true,
        };
        w.sync_handle(&mut s, updates).unwrap();
        let subscribed = ServerMsg::Subscribed {
            doc,
            head: 9,
            writable: true,
        };
        w.sync_handle(&mut s, subscribed.clone()).unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 0);
        assert!(w.store.note_awaiting(&note_id).unwrap());
        // The poll follows it again from the start; a live update the
        // server had queued for the subscription before still comes first,
        // and is left for the new catch-up.
        w.sync_poll(&mut s).unwrap();
        assert!(s.subscribing.contains_key(&doc));
        w.sync_handle(&mut s, live_update(doc, 7)).unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 0);
        // Its answer counts, and live updates after it do too.
        w.sync_handle(&mut s, subscribed).unwrap();
        assert!(!w.store.note_awaiting(&note_id).unwrap());
        w.sync_handle(&mut s, live_update(doc, 12)).unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 12);
    }

    /// The subscription that reads a log again from the start is taken
    /// back unsent (a share code typed wrong, say) while the one before it
    /// is still unanswered: that older answer neither ends the reading nor
    /// clears the note's mark, and a live update queued for it still waits
    /// for the next reading from the start (CodeRabbit on PR 167).
    #[test]
    fn taking_back_a_reading_from_the_start_keeps_it_owed() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        // The subscription from before, still on its way.
        s.subscribing
            .entry(doc)
            .or_default()
            .push_back(Subscribing {
                unparks: s.unparks,
                since: 3,
                reread: false,
            });
        owe_reading_from_the_start(&mut w, &note_id, doc);
        let out = w.sync_poll(&mut s).unwrap();
        let subscribe: Vec<ClientMsg> = out
            .into_iter()
            .filter(
                |m| matches!(m, ClientMsg::Subscribe { docs } if docs.iter().any(|d| d.doc == doc)),
            )
            .collect();
        assert_eq!(subscribe.len(), 1);
        s.release(&subscribe);
        let old = ServerMsg::Subscribed {
            doc,
            head: 9,
            writable: true,
        };
        w.sync_handle(&mut s, old).unwrap();
        assert!(s.rereading.contains(&doc));
        assert!(w.store.note_awaiting(&note_id).unwrap());
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 0);
        // The next poll reads it from the start again; what was queued for
        // the old subscription is left for that catch-up.
        w.sync_poll(&mut s).unwrap();
        w.sync_handle(&mut s, live_update(doc, 7)).unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 0);
        assert!(w.store.note_awaiting(&note_id).unwrap());
        // Its own answer ends the reading.
        let answer = ServerMsg::Subscribed {
            doc,
            head: 9,
            writable: true,
        };
        w.sync_handle(&mut s, answer).unwrap();
        assert!(!s.rereading.contains(&doc));
        assert!(!w.store.note_awaiting(&note_id).unwrap());
    }

    #[test]
    fn sharing_again_waits_for_the_key_of_a_removal_made_on_another_device() {
        // The desk removed Bia under key 3, and its manifest says so, but
        // key 3's epoch has not reached the server: here the newest key is
        // still 1. A share now would hand over key 1, older than the
        // removal, and count for nothing: it is refused, not lost.
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia = workspace(&other).identity.public();
        let code = share_code(&bia);
        let (mut s, note_id, _) = one_edit_acked(&mut w);
        w.record_member_removed(&note_id, &account_of(&bia).0, 3)
            .unwrap();
        let refused = w
            .share_note(&mut s, &note_id, &code, Role::Editor)
            .unwrap_err()
            .to_string();
        assert!(refused.contains("removal"), "{refused}");
        assert!(refused.contains("still on its way"), "{refused}");
        // Someone else is shared as before.
        let third = tempfile::tempdir().unwrap();
        let carol = share_code(&workspace(&third).identity.public());
        assert!(w.share_note(&mut s, &note_id, &carol, Role::Reader).is_ok());
    }

    #[test]
    fn sharing_waits_until_a_removal_is_confirmed() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let bia = Fixed([9u8; 16]);
        w.remove_and_rotate(&note_id, &bia.0).unwrap();

        let refused = w
            .share_note(&mut s, &note_id, &code, Role::Editor)
            .unwrap_err()
            .to_string();
        assert!(refused.contains("still on its way"), "{refused}");

        let epoch = epoch_push(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(&mut s, ack(doc, epoch, 2)).unwrap();
        // The epoch is stored but the removal is not confirmed yet.
        assert!(w.share_note(&mut s, &note_id, &code, Role::Editor).is_err());
        w.sync_handle(&mut s, ServerMsg::Revoked { doc, member: bia })
            .unwrap();
        assert!(w.share_note(&mut s, &note_id, &code, Role::Editor).is_ok());
    }

    fn envelopes(out: &[ClientMsg]) -> Vec<AccountId> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::SendEnvelope { to, .. } => Some(*to),
                _ => None,
            })
            .collect()
    }

    pub(in crate::sync) fn grants(out: &[ClientMsg]) -> Vec<(AccountId, Option<u32>)> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::Grant {
                    member,
                    key_version,
                    ..
                } => Some((*member, *key_version)),
                _ => None,
            })
            .collect()
    }

    /// The nonce of the first grant in `out`.
    /// The server's word that `member` now holds `role` on `doc`, for the
    /// grant `nonce`, taken in; what this device sends back.
    pub(in crate::sync) fn granted(
        w: &mut Workspace,
        s: &mut SyncSession,
        doc: DocId,
        member: AccountId,
        role: Role,
        nonce: u64,
    ) -> Vec<ClientMsg> {
        w.sync_handle(
            s,
            ServerMsg::Granted {
                doc,
                member,
                role,
                nonce,
            },
        )
        .unwrap()
    }

    /// What `w` sends to share `note_id` with the owner of `person` as an
    /// editor.
    fn share_as_editor(
        w: &mut Workspace,
        s: &mut SyncSession,
        note_id: &str,
        person: &Workspace,
    ) -> Vec<ClientMsg> {
        let code = share_code(&person.identity.public());
        w.share_note(s, note_id, &code, Role::Editor).unwrap()
    }

    pub(in crate::sync) fn grant_nonce(out: &[ClientMsg]) -> u64 {
        out.iter()
            .find_map(|m| match m {
                ClientMsg::Grant { nonce, .. } => Some(*nonce),
                _ => None,
            })
            .expect("a grant")
    }

    /// A share replaces a role change to the same person still waiting
    /// for the server: the share carries its own, newer role, and the old
    /// change must not be sent after it and undo it.
    #[test]
    fn a_share_replaces_a_role_change_still_on_its_way() {
        let (_dirs, mut w, mut s, note_id, _, code) = edit_acked_and_someone();
        w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        w.set_member_role(&mut s, &note_id, &code, Role::Reader)
            .unwrap();
        assert_eq!(w.pending_roles().unwrap().len(), 1);
        w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        assert!(w.pending_roles().unwrap().is_empty());
    }

    /// Kody on PR 56: the role is saved and queued before the key change
    /// it needs. If that key change fails, the role goes back as it was,
    /// nothing is queued for the server, and the key stays the same.
    #[test]
    fn a_role_change_whose_key_change_fails_is_undone() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        let bia = grants(&out)[0].0;
        granted(&mut w, &mut s, doc, bia, Role::Reader, grant_nonce(&out));
        let keys_before = w.store.note_keys(&note_id).unwrap().len();
        let queued_before = w.pending_roles().unwrap().len();
        w.store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_keys BEFORE INSERT ON note_keys \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        assert!(
            w.set_member_role(&mut s, &note_id, &code, Role::Editor)
                .is_err()
        );
        let role = w
            .store
            .members_with_roles(&note_id)
            .unwrap()
            .into_iter()
            .find(|(a, _, _)| *a == bia.0)
            .map(|(_, _, r)| r);
        assert_eq!(role.as_deref(), Some("reader"));
        assert_eq!(w.pending_roles().unwrap().len(), queued_before);
        assert_eq!(w.store.note_keys(&note_id).unwrap().len(), keys_before);
        // Once the key can change again, the role change goes through.
        w.store.run_sql_for_tests("DROP TRIGGER fail_keys").unwrap();
        w.set_member_role(&mut s, &note_id, &code, Role::Editor)
            .unwrap();
        assert_eq!(w.store.note_keys(&note_id).unwrap().len(), keys_before + 1);
    }

    /// CodeRabbit on PR 56: sharing again as a reader with someone who
    /// edits changes the key, as a role change does. Their pass is for one
    /// key; the new key's epoch gives them none. The key change is owed
    /// until the server stores it.
    #[test]
    fn sharing_again_as_a_reader_with_an_editor_changes_the_key() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_ws = workspace(&other);
        let bia_id = bia_ws.identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        let before = w.newest_key_version(&note_id).unwrap();
        let mut out = w
            .share_note(&mut s, &note_id, &share_code(&bia_id), Role::Reader)
            .unwrap();
        out.extend(w.sync_poll(&mut s).unwrap());
        let (eid, epoch) = pushed_epoch_of(&out, &note_id).expect("the key changes");
        assert_eq!(epoch.version, before + 1);
        let key = w.note_key_version(&note_id, epoch.version).unwrap();
        assert!(
            epoch
                .editor_passes(&key)
                .unwrap()
                .iter()
                .all(|(who, _)| *who != bia_id),
            "no pass for her under the new key"
        );
        assert!(
            epoch.key_for(&bia_ws.identity).unwrap().is_some(),
            "she still reads"
        );
        assert_eq!(w.role_rekeys().unwrap()[0].epoch, Some(eid));
        w.sync_handle(&mut s, ack(doc, eid, 2)).unwrap();
        assert!(w.role_rekeys().unwrap().is_empty(), "done once stored");
    }

    /// CodeRabbit on PR 56: the key change of a role change loses to
    /// another device of ours, whose epoch (made before it knew of the
    /// change) still gives the old editor a pass. The change is owed again
    /// and waits for the winner's epoch; then the key changes on top of it,
    /// with no pass for her, and only that epoch, once stored, settles it.
    #[test]
    fn a_role_change_whose_key_change_lost_changes_the_key_again() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_id = workspace(&other).identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        let old = w.note_key(&note_id).unwrap();
        let won = old.rotate().unwrap();
        let winner = KeyEpoch::create_signed(
            &w.identity,
            &note_id,
            &old,
            &won,
            &[w.identity.public().into(), bia_id.into()],
            &[(bia_id, None)],
        )
        .unwrap();
        let mut out = w
            .set_member_role(&mut s, &note_id, &share_code(&bia_id), Role::Reader)
            .unwrap();
        out.extend(w.sync_poll(&mut s).unwrap());
        let (ours, _) = pushed_epoch(&out).expect("the role change moves the key");
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::EpochStale {
                    doc,
                    update: Fixed(ours),
                    key_version: won.version,
                },
            )
            .unwrap();
        // Owed again, and not tried under the version that just lost.
        assert!(pushed_epoch(&out).is_none(), "{out:?}");
        let owed = w.role_rekeys().unwrap();
        assert_eq!(owed[0].epoch, None);
        assert_eq!(owed[0].after, Some(won.version));
        let mut out = w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        out.extend(w.sync_poll(&mut s).unwrap());
        let (again_id, again) = pushed_epoch(&out).expect("the key changes again");
        assert_eq!(again.version, won.version + 1);
        let key = w.note_key_version(&note_id, again.version).unwrap();
        assert!(
            again
                .editor_passes(&key)
                .unwrap()
                .iter()
                .all(|(who, _)| *who != bia_id)
        );
        w.sync_handle(&mut s, ack(doc, again_id, 3)).unwrap();
        assert!(w.role_rekeys().unwrap().is_empty());
    }

    /// Kody on PR 56: an owed key change that fails leaves the poll going
    /// (the rest of the poll still runs) and stays owed until it works.
    #[test]
    fn an_owed_key_change_that_fails_does_not_stop_the_poll() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_id = workspace(&other).identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        let owed = w.role_rekeys_owing(&note_id).unwrap();
        w.store.set_meta(ROLE_REKEYS, &owed).unwrap();
        w.store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_keys BEFORE INSERT ON note_keys \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        let out = w.sync_poll(&mut s).expect("the poll goes on");
        assert!(pushed_epoch(&out).is_none());
        assert_eq!(w.role_rekeys().unwrap()[0].epoch, None, "still owed");
        w.store.run_sql_for_tests("DROP TRIGGER fail_keys").unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        let (eid, _) = pushed_epoch(&out).expect("tried again");
        assert_eq!(w.role_rekeys().unwrap()[0].epoch, Some(eid));
    }

    /// CodeRabbit on PR 56: a note shared before signed edits moves to a
    /// signed key only once the account's list is read here: the passes
    /// come from the roles listed, which another device may have changed.
    #[test]
    fn moving_a_note_to_a_signed_key_waits_for_the_list() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let bia_id = workspace(&tempfile::tempdir().unwrap()).identity.public();
        let (mut s, note_id, _) = shared_with(&mut w, &bia_id);
        forget_marks(
            &w,
            &note_id,
            &[crate::edits::SIGNED_FROM, crate::edits::EDITS_PQ_FROM],
        );
        s.caught_up.remove(&w.manifest_doc());
        w.sync_poll(&mut s).unwrap();
        assert!(!w.queued_key_changes().unwrap().contains(&note_id));
        manifest_caught_up(&mut w, &mut s);
        w.sync_poll(&mut s).unwrap();
        assert!(w.queued_key_changes().unwrap().contains(&note_id));
    }

    /// Kody on PR 56: moving an old shared note to a signed key that fails
    /// leaves the poll going, and the next poll tries again.
    #[test]
    fn moving_a_note_to_a_signed_key_that_fails_does_not_stop_the_poll() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let bia_id = workspace(&tempfile::tempdir().unwrap()).identity.public();
        let (mut s, note_id, _) = shared_with(&mut w, &bia_id);
        forget_marks(
            &w,
            &note_id,
            &[crate::edits::SIGNED_FROM, crate::edits::EDITS_PQ_FROM],
        );
        w.store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_keys BEFORE INSERT ON note_keys \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        w.sync_poll(&mut s).expect("the poll goes on");
        assert!(!w.queued_key_changes().unwrap().contains(&note_id));
        w.store.run_sql_for_tests("DROP TRIGGER fail_keys").unwrap();
        w.sync_poll(&mut s).unwrap();
        assert!(w.queued_key_changes().unwrap().contains(&note_id));
    }

    /// CodeRabbit on PR 56: an invite naming a note this vault already has
    /// counts only from that note's owner. A member holds the note's key
    /// and could hand over a key of her own making; our own notes take no
    /// invite at all.
    #[test]
    fn an_invite_to_a_note_here_counts_only_from_its_owner() {
        let d = tempfile::tempdir().unwrap();
        let mut ana = workspace(&d);
        let note = ana.create_note(None, NoteKind::Doc).unwrap();
        let key = ana.note_key(&note.id).unwrap();
        let cd = tempfile::tempdir().unwrap();
        let mut carla = workspace(&cd);
        let invite = ana
            .share_payload(&note.id, &carla.identity.public(), Role::Editor, &key)
            .unwrap();
        carla
            .store
            .put_incoming_share(1, &ana.account().0, &invite, now_ms())
            .unwrap();
        carla.accept_share(1).unwrap();
        // Accepted, its content follows: until then it waits (phase 20, 8d).
        assert!(carla.store.note_awaiting(&note.id).unwrap());
        assert!(!ana.store.note_awaiting(&note.id).unwrap());
        let md = tempfile::tempdir().unwrap();
        let mallory = workspace(&md);
        let forged = key.rotate().unwrap();
        let forge = |to: &PublicIdentity| {
            let ctx = serde_json::to_vec(&ShareContext {
                role: "editor".into(),
                envelope_id: Fixed(qn_crypto::random_bytes::<16>().unwrap()).to_hex(),
                issued_at: now_ms(),
                signed_from: Some(1),
                edits_pq_from: None,
                pass: None,
                handover: None,
            })
            .unwrap();
            let meta = serde_json::to_vec(&ShareMeta {
                kind: "doc".into(),
                title: "falsa".into(),
            })
            .unwrap();
            serde_json::to_vec(&SharePayload {
                envelope: seal_share(
                    &mallory.identity,
                    &qn_crypto::Recipient::classic(*to),
                    &note.id,
                    &forged,
                    &ctx,
                )
                .unwrap(),
                meta: forged.encrypt(&note.id, ContentKind::Meta, &meta).unwrap(),
                older: Vec::new(),
            })
            .unwrap()
        };
        let to_carla = forge(&carla.identity.public());
        carla
            .store
            .put_incoming_share(2, &mallory.account().0, &to_carla, now_ms())
            .unwrap();
        let refused = carla.accept_share(2).unwrap_err().to_string();
        assert!(refused.contains("belongs to someone else"), "{refused}");
        assert_eq!(
            carla.newest_key_version(&note.id).unwrap(),
            1,
            "no key of hers"
        );
        let to_ana = forge(&ana.identity.public());
        ana.store
            .put_incoming_share(3, &mallory.account().0, &to_ana, now_ms())
            .unwrap();
        assert!(ana.accept_share(3).is_err());
        assert_eq!(ana.newest_key_version(&note.id).unwrap(), 1);
        // The owner's own invites still count.
        let again = ana
            .share_payload(&note.id, &carla.identity.public(), Role::Editor, &key)
            .unwrap();
        carla
            .store
            .put_incoming_share(4, &ana.account().0, &again, now_ms())
            .unwrap();
        assert!(carla.accept_share(4).is_ok());
    }

    /// CodeRabbit on PR 56: a signed epoch read again after a read cut
    /// short (what it taught was saved, the manifest not written) still
    /// reaches the manifest, for the account's other devices.
    #[test]
    fn a_signed_epoch_read_again_still_reaches_the_manifest() {
        let d = tempfile::tempdir().unwrap();
        let mut ana = workspace(&d);
        let note = ana.create_note(None, NoteKind::Doc).unwrap();
        // A note from before signed edits: the invite says nothing of them.
        ana.store
            .run_sql_for_tests(&format!(
                "DELETE FROM meta WHERE key = '{}{}';",
                crate::edits::SIGNED_FROM,
                note.id
            ))
            .unwrap();
        let old = ana.note_key(&note.id).unwrap();
        let cd = tempfile::tempdir().unwrap();
        let mut carla = workspace(&cd);
        let invite = ana
            .share_payload(&note.id, &carla.identity.public(), Role::Reader, &old)
            .unwrap();
        carla
            .store
            .put_incoming_share(1, &ana.account().0, &invite, now_ms())
            .unwrap();
        carla.accept_share(1).unwrap();
        let signed_in_manifest = |c: &Workspace| {
            c.manifest
                .notes()
                .into_iter()
                .find(|n| n.id == note.id)
                .unwrap()
                .signed_from
        };
        assert_eq!(signed_in_manifest(&carla), None);
        let new = old.rotate().unwrap();
        let epoch = KeyEpoch::create_signed(
            &ana.identity,
            &note.id,
            &old,
            &new,
            &[ana.identity.public().into(), carla.identity.public().into()],
            &[],
        )
        .unwrap();
        // The first read stored the key and saved this, then stopped
        // before the manifest: read again, the key is already held.
        carla.store_note_key(&note.id, &new).unwrap();
        carla.lower_signed_from(&note.id, new.version).unwrap();
        assert_eq!(signed_in_manifest(&carla), None);
        let mut s = SyncSession::ready_for_tests();
        let checked = CheckedEpoch {
            epoch,
            pq_checked: false,
        };
        carla.apply_epoch(&mut s, &note.id, &checked).unwrap();
        assert_eq!(signed_in_manifest(&carla), Some(new.version));
    }

    /// A role change made after a share whose envelope is still on its way
    /// keeps waiting for the server, and goes again on the next connection
    /// (after that share), not dropped because a share is pending.
    #[test]
    fn a_role_change_after_a_granted_share_still_goes_on_reconnect() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);
        // The envelope has not gone through yet; a downgrade is queued.
        let out = w
            .set_member_role(&mut s, &note_id, &code, Role::Reader)
            .unwrap();
        let role_nonce = grant_nonce(&out);
        let (_s, out) = reconnect(&mut w);
        assert!(grants(&out).contains(&(bia, None)), "{out:?}");
        assert_eq!(w.pending_roles().unwrap().len(), 1);
        assert_eq!(w.pending_roles().unwrap()[0].nonce, role_nonce);
    }

    /// A role change made while a share to the same person waits for its
    /// grant's answer waits too, on this connection and the next. That
    /// grant may be held back behind a key change of ours and go after a
    /// role change sent first; the server would then put the share's role
    /// back on top of the newer one. The answer releases the change, after
    /// the envelope, so the server applies the two in the order decided.
    #[test]
    fn a_role_change_waits_for_a_share_still_on_its_way() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_ws = workspace(&other);
        let code = share_code(&bia_ws.identity.public());
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&out)[0].0;
        let out = w
            .set_member_role(&mut s, &note_id, &code, Role::Reader)
            .unwrap();
        assert!(out.is_empty(), "{out:?}");
        assert_eq!(w.pending_roles().unwrap().len(), 1);
        // The role change also gave the note a new key (an editor's pass is
        // for one key). The next connection sends that key first, then the
        // grant again, never the change.
        let (mut s, out) = reconnect(&mut w);
        let epoch = epoch_push(&out).expect("the new key goes out");
        assert!(grants(&out).is_empty(), "{out:?}");
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::Ack {
                    doc,
                    update: Fixed(epoch),
                    seq: 2,
                    duplicate: false,
                },
            )
            .unwrap();
        let mut sent = out;
        sent.extend(w.sync_poll(&mut s).unwrap());
        // The share is sealed again under the new key, as a reader's: the
        // change to reader made that key, and its epoch gave her no pass,
        // so the share sealed again must not give her one either
        // (CodeRabbit on PR 56).
        assert_eq!(grants(&sent), vec![(bia, Some(2))], "{sent:?}");
        let resealed = w
            .pending_shares()
            .unwrap()
            .into_iter()
            .find(|p| p.member == bia.0)
            .unwrap();
        let (_, _, _, ctx) = bia_ws
            .open_payload(&account_of(&w.identity.public()).0, &resealed.payload)
            .unwrap();
        assert!(ctx.pass.is_none(), "no pass for the key made by the change");
        assert_eq!(ctx.role, "reader");
        let out = w.sync_poll(&mut s).unwrap();
        assert!(!grants(&out).contains(&(bia, None)), "{out:?}");
        // The grant's answer: the envelope, then the change.
        let out = granted(&mut w, &mut s, doc, bia, Role::Editor, grant_nonce(&sent));
        assert_eq!(envelopes(&out).len(), 1, "{out:?}");
        assert_eq!(grants(&out), vec![(bia, None)], "{out:?}");
        let envelope_at = out
            .iter()
            .position(|m| matches!(m, ClientMsg::SendEnvelope { .. }))
            .unwrap();
        let role_at = out
            .iter()
            .position(|m| matches!(m, ClientMsg::Grant { .. }))
            .unwrap();
        assert!(envelope_at < role_at);
        granted(&mut w, &mut s, doc, bia, Role::Reader, grant_nonce(&out));
        assert!(w.pending_roles().unwrap().is_empty());
        let key = (note_id.clone(), bia.0);
        assert_eq!(w.decided_members()[&key].role, Role::Reader);
    }

    /// This device changed Bia's role twice (reader, then editor) and
    /// removed her before the server confirmed the second change. Its
    /// confirmation, arriving after the removal changed the key, still
    /// records the change under the key it was decided under. Another
    /// device of ours, which had read only her first share, shares her
    /// again as a reader under the new key, numbered below the editor
    /// change: once both lists meet, she is a reader, as on the server.
    #[test]
    fn a_role_confirmed_after_a_removal_keeps_the_key_it_was_decided_under() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_id = workspace(&other).identity.public();
        let code = share_code(&bia_id);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let bia = share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        manifest_caught_up(&mut w, &mut s);
        let key = (note_id.clone(), bia.0);
        let shared_seq = w.decided_members()[&key].seq;
        let out = w
            .set_member_role(&mut s, &note_id, &code, Role::Reader)
            .unwrap();
        granted(&mut w, &mut s, doc, bia, Role::Reader, grant_nonce(&out));
        let out = w
            .set_member_role(&mut s, &note_id, &code, Role::Editor)
            .unwrap();
        let editor_nonce = grant_nonce(&out);
        w.unshare_note(&s, &note_id, &code).unwrap();
        // Each role change gave the note a new key (an editor's pass is for
        // one key), and the removal another: 2, 3, then 4.
        assert_eq!(w.newest_key_version(&note_id).unwrap(), 4);
        granted(&mut w, &mut s, doc, bia, Role::Editor, editor_nonce);
        let entry = w
            .manifest
            .members()
            .into_iter()
            .find(|m| m.note == note_id && m.account == bia.to_hex())
            .unwrap();
        let editor = entry
            .roles
            .iter()
            .find(|(_, _, role, _)| role == "editor")
            .unwrap();
        // The reader change moved the note to key 2, so the editor change
        // was decided under it.
        assert_eq!(editor.0, 2, "decided under key 2: {entry:?}");
        // The removal, and the other device's share under the newest key.
        w.record_member_removed(&note_id, &bia.0, 4).unwrap();
        w.record_member_added_seq(&note_id, &code, 4, Some(shared_seq + 1), Role::Reader)
            .unwrap();
        let got = w.decided_members()[&key].clone();
        assert!(
            got.seq > shared_seq + 1,
            "the editor change is numbered higher"
        );
        assert!(got.active());
        assert_eq!((got.added, got.role), (Some(4), Role::Reader));
    }

    /// A share whose envelope went again under a newer key is recorded
    /// under that key with the share's own `seq`: a role change made since
    /// keeps its role. One from an older version of the app, with no record
    /// of its grant, is recorded too.
    #[test]
    fn an_envelope_under_a_newer_key_keeps_a_later_role_change() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);
        let out = w
            .set_member_role(&mut s, &note_id, &code, Role::Reader)
            .unwrap();
        granted(&mut w, &mut s, doc, bia, Role::Reader, grant_nonce(&out));
        let key = (note_id.clone(), bia.0);
        assert_eq!(w.decided_members()[&key].role, Role::Reader);
        // The envelope was sealed again under key 2 before it went.
        let mut pending = w.pending_shares().unwrap();
        pending[0].key_version = 2;
        w.put_pending_shares(&pending).unwrap();
        w.sync_handle(&mut s, ServerMsg::Sent { to: bia, nonce })
            .unwrap();
        let got = &w.decided_members()[&key];
        assert_eq!((got.added, got.role), (Some(2), Role::Reader));

        // The same, from a share granted by an older version of the app.
        let out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Reader, nonce);
        let mut pending = w.pending_shares().unwrap();
        pending[0].key_version = 3;
        pending[0].recorded = None;
        pending[0].recorded_seq = None;
        w.put_pending_shares(&pending).unwrap();
        w.sync_handle(&mut s, ServerMsg::Sent { to: bia, nonce })
            .unwrap();
        let got = &w.decided_members()[&key];
        assert_eq!((got.added, got.role), (Some(3), Role::Reader));
    }

    /// Another device of ours changed Bia's role, and this device shares
    /// with her again. Until this device has read the account's list, the
    /// share waits: its decision would be numbered without the other
    /// device's, and an earlier role could win over it. Once read, the
    /// share is numbered after that role change and its role holds.
    #[test]
    fn a_share_waits_for_the_list_and_then_outranks_another_devices_role_change() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_id = workspace(&other).identity.public();
        let code = share_code(&bia_id);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Reader, nonce);
        w.sync_handle(&mut s, ServerMsg::Sent { to: bia, nonce })
            .unwrap();
        // A new connection: the list is not read yet.
        let (mut s, _) = reconnect(&mut w);
        w.sync_poll(&mut s).unwrap();
        let err = w
            .share_note(&mut s, &note_id, &code, Role::Reader)
            .unwrap_err()
            .to_string();
        assert!(err.contains("still syncing"), "{err}");
        assert!(
            w.set_member_role(&mut s, &note_id, &code, Role::Reader)
                .unwrap_err()
                .to_string()
                .contains("still syncing")
        );
        // Meanwhile the other device made her an editor; its decision
        // arrives with the list.
        w.record_member_role(&note_id, &bia.0, Role::Editor)
            .unwrap();
        manifest_caught_up(&mut w, &mut s);
        let key = (note_id.clone(), bia.0);
        assert_eq!(w.decided_members()[&key].role, Role::Editor);
        let out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Reader, nonce);
        assert_eq!(w.decided_members()[&key].role, Role::Reader);
    }

    #[test]
    fn a_share_hands_over_its_key_only_after_the_server_grants_access() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();

        // First the grant, naming the key it will hand over; no key yet.
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        assert_ne!(nonce, 0);
        assert_eq!(grants(&out), vec![(bia, Some(1))]);
        assert!(envelopes(&out).is_empty());
        // The connection drops before the answer: the grant goes again,
        // with the same nonce.
        let (mut s, out) = reconnect(&mut w);
        assert_eq!(grants(&out), vec![(bia, Some(1))]);
        assert_eq!(grant_nonce(&out), nonce);
        assert!(envelopes(&out).is_empty());
        // A Granted with another nonce answers something else.
        let out = granted(&mut w, &mut s, doc, bia, Role::Editor, nonce ^ 1);
        assert!(envelopes(&out).is_empty());

        // Granted: now the key goes, and again on a new connection until
        // the server stored it.
        let out = granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);
        assert_eq!(envelopes(&out), vec![bia]);
        let (mut s, out) = reconnect(&mut w);
        assert_eq!(envelopes(&out), vec![bia]);
        assert!(grants(&out).is_empty());
        w.sync_handle(&mut s, ServerMsg::Sent { to: bia, nonce })
            .unwrap();
        let (_, out) = reconnect(&mut w);
        assert!(envelopes(&out).is_empty() && grants(&out).is_empty());
        assert!(w.pending_shares().unwrap().is_empty());
        assert!(
            w.store
                .members(&note_id)
                .unwrap()
                .iter()
                .any(|(a, _)| *a == bia.0)
        );
    }

    #[test]
    fn a_share_under_a_key_another_device_replaced_is_undone_not_delivered() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);

        // Another device of ours stored key 2 first: the grant is turned
        // back. No key goes, the person is taken off here, and we are told.
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::GrantStale {
                    doc,
                    member: bia,
                    key_version: 2,
                    nonce,
                    member_role: None,
                },
            )
            .unwrap();
        assert!(envelopes(&out).is_empty());
        assert!(w.pending_shares().unwrap().is_empty());
        assert!(
            !w.store
                .members(&note_id)
                .unwrap()
                .iter()
                .any(|(a, _)| *a == bia.0)
        );
        assert!(
            s.changes
                .errors
                .iter()
                .any(|e| e.contains("share it again"))
        );
        // A late Granted for it hands nothing over.
        let out = granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);
        assert!(envelopes(&out).is_empty());
    }

    #[test]
    fn removing_someone_drops_a_share_to_them_still_on_its_way() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        w.remove_and_rotate(&note_id, &bia.0).unwrap();
        let out = granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);
        assert!(
            envelopes(&out).is_empty(),
            "the old key must not reach them"
        );
        assert!(w.pending_shares().unwrap().is_empty());
    }

    // ------------------------------------------------ two devices, one note

    /// An epoch for `note_id` signed by this account, as another device of
    /// ours would make it: from the newest key held here to a fresh one,
    /// for `to`.
    fn rival_epoch(w: &Workspace, note_id: &str, to: &[PublicIdentity]) -> (KeyEpoch, NoteKey) {
        let old = w.note_key(note_id).unwrap();
        let new = old.rotate().unwrap();
        let epoch = KeyEpoch::create(
            &w.identity,
            note_id,
            &old,
            &new,
            &to.iter()
                .copied()
                .map(qn_crypto::Recipient::from)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        (epoch, new)
    }

    /// The vault cannot look up a note's owner while a key epoch arrives
    /// (a read fails): the epoch is not refused, and the cursor stays
    /// before it, so the next read takes it.
    #[test]
    fn an_epoch_whose_owner_lookup_fails_is_read_again() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let (epoch, key) = rival_epoch(&w, &note_id, &[w.identity.public()]);
        let before = w.store.cursor(&doc.0).unwrap();
        w.store
            .run_sql_for_tests("ALTER TABLE shared_notes RENAME TO shared_notes_away;")
            .unwrap();
        let got = w.sync_handle(&mut s, epoch_item(doc, 2, &epoch));
        w.store
            .run_sql_for_tests("ALTER TABLE shared_notes_away RENAME TO shared_notes;")
            .unwrap();
        assert!(got.is_err(), "a failed read is not a refusal");
        assert!(
            !s.changes.errors.iter().any(|e| e.contains("refused")),
            "{:?}",
            s.changes.errors
        );
        assert_eq!(w.store.cursor(&doc.0).unwrap(), before);
        assert_eq!(w.newest_key_version(&note_id).unwrap(), 1);
        w.sync_handle(&mut s, epoch_item(doc, 2, &epoch)).unwrap();
        assert_eq!(w.note_key_version(&note_id, 2).unwrap(), key);
        assert!(w.store.cursor(&doc.0).unwrap() >= 2);
    }

    fn epoch_item(doc: DocId, seq: u64, epoch: &KeyEpoch) -> ServerMsg {
        ServerMsg::Updates {
            doc,
            items: vec![Item {
                seq,
                data: ByteBuf::from(epoch.to_wire().unwrap()),
                kind: ItemKind::KeyEpoch,
            }],
            live: true,
        }
    }

    /// The id and bytes of the epoch pushed in `out`.
    fn pushed_epoch_bytes(out: &[ClientMsg]) -> Option<([u8; 16], &[u8])> {
        out.iter().find_map(|m| match m {
            ClientMsg::Push {
                update,
                data,
                kind: ItemKind::KeyEpoch,
                ..
            } => Some((update.0, data.as_slice())),
            _ => None,
        })
    }

    /// The epoch pushed in `out`, as the server reads it. Every pushed
    /// epoch goes through here, so each test also checks that the note's
    /// id stays off the wire (entrega 8b2), in the epoch and its envelopes.
    pub(in crate::sync) fn pushed_epoch(out: &[ClientMsg]) -> Option<([u8; 16], KeyEpoch)> {
        pushed_epoch_bytes(out).map(|(id, data)| {
            let epoch: KeyEpoch = serde_json::from_slice(data).unwrap();
            assert!(epoch.note_id.is_empty(), "the note id went in clear");
            assert!(epoch.envelopes.iter().all(|e| e.note_id.is_empty()));
            (id, epoch)
        })
    }

    /// The epoch pushed in `out`, read back as a member of `note_id` does,
    /// with the id filled in so its keys open.
    pub(in crate::sync) fn pushed_epoch_of(
        out: &[ClientMsg],
        note_id: &str,
    ) -> Option<([u8; 16], KeyEpoch)> {
        pushed_epoch(out)?;
        pushed_epoch_bytes(out).map(|(id, data)| (id, KeyEpoch::from_wire(data, note_id).unwrap()))
    }

    /// Removes each member of `steps` from `note_id` in turn, one key
    /// change each, and acks every new key at its `seq`, as the server
    /// would: a note that went through a few key changes.
    pub(in crate::sync) fn rotations_acked(
        w: &mut Workspace,
        s: &mut SyncSession,
        note_id: &str,
        doc: DocId,
        steps: &[([u8; 16], u64)],
    ) {
        for (who, seq) in steps {
            w.remove_and_rotate(note_id, who).unwrap();
            let (e, _) = pushed_epoch(&w.sync_poll(s).unwrap()).unwrap();
            w.sync_handle(s, ack(doc, e, *seq)).unwrap();
        }
    }

    fn manifest_key_version(w: &Workspace, note_id: &str) -> u32 {
        let n = w
            .manifest
            .notes()
            .into_iter()
            .find(|n| n.id == note_id)
            .unwrap();
        serde_json::from_str::<WrappedNoteKey>(&n.key)
            .unwrap()
            .version
    }

    /// Our removal changed the key to 2 while another device of ours, which
    /// did not know of the removal, stored its own key 2 first. The server
    /// turns ours back (before or after this device reads the winner's
    /// epoch from the log): our key 2 is forgotten, the winner's taken, and
    /// the key changes again, to 3, on top of it, leaving the person out.
    /// Only then does the removal go.
    #[test]
    fn a_removal_whose_epoch_lost_changes_the_key_again_on_top_of_the_winner() {
        for stale_first in [true, false] {
            let d = tempfile::tempdir().unwrap();
            let mut w = workspace(&d);
            let other = tempfile::tempdir().unwrap();
            let bia_ws = workspace(&other);
            let bia_id = bia_ws.identity.public();
            let bia = account_of(&bia_id);
            let (mut s, note_id, doc) = one_edit_acked(&mut w);
            w.store
                .add_member_with_role(&note_id, &bia.0, &share_code(&bia_id), "editor")
                .unwrap();
            let (winner, winner_key) = rival_epoch(&w, &note_id, &[w.identity.public(), bia_id]);
            w.remove_and_rotate(&note_id, &bia.0).unwrap();
            let ours = w.note_key_version(&note_id, 2).unwrap();
            assert_ne!(ours, winner_key);
            let (ours_id, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
            // Not in the manifest until the server stored it.
            assert_eq!(manifest_key_version(&w, &note_id), 1);

            let stale = ServerMsg::EpochStale {
                doc,
                update: Fixed(ours_id),
                key_version: 2,
            };
            let out = if stale_first {
                let out = w.sync_handle(&mut s, stale).unwrap();
                // Ours is gone, key and all; the removal waits.
                assert!(pushed_epoch(&out).is_none());
                assert_eq!(w.newest_key_version(&note_id).unwrap(), 1);
                assert_eq!(w.store.note(&note_id).unwrap().key_version, 1);
                assert!(w.store.outbox().unwrap().is_empty());
                assert_eq!(w.pending_revokes().unwrap()[0].rotate_after, Some(2));
                assert!(revokes(&out).is_empty());
                // The winner's epoch comes: take its key, change it again.
                w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap()
            } else {
                // The winner's epoch is read first: its key replaces ours.
                w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
                assert_eq!(w.note_key_version(&note_id, 2).unwrap(), winner_key);
                w.sync_handle(&mut s, stale).unwrap()
            };
            assert_eq!(
                w.note_key_version(&note_id, 2).unwrap(),
                winner_key,
                "{stale_first}"
            );
            let (again_id, again) = changed_again_without(&out, &note_id, &bia_ws);
            assert_eq!(
                again.key_for(&w.identity).unwrap().unwrap(),
                w.note_key(&note_id).unwrap()
            );
            assert!(revokes(&out).is_empty());
            assert_eq!(w.pending_revokes().unwrap()[0].epoch, again_id);

            // Stored: the removal goes, and the key reaches the manifest.
            let out = w.sync_handle(&mut s, ack(doc, again_id, 3)).unwrap();
            assert_eq!(revokes(&out), vec![(doc, bia)]);
            assert_eq!(revoke_marks(&out), vec![Some(3)]);
            assert_eq!(manifest_key_version(&w, &note_id), 3);
            assert_eq!(w.sealing_key(&note_id).unwrap().version, 3);
        }
    }

    /// One of our notes, one edit acknowledged, shared with Bia and
    /// delivered (`d` and `b` hold the two vaults): our workspace, Bia's,
    /// the session, the note, its document and Bia's account.
    fn shared_with_bia(
        d: &tempfile::TempDir,
        b: &tempfile::TempDir,
    ) -> (Workspace, Workspace, SyncSession, String, DocId, AccountId) {
        let mut w = workspace(d);
        let bia_ws = workspace(b);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let bia = share_delivered(&mut w, &mut s, &note_id, doc, &bia_ws.identity.public());
        (w, bia_ws, s, note_id, doc, bia)
    }

    /// The key epoch pushed in `out` for `note_id`: key 3, which `left_out`
    /// does not get (the key changed again, leaving them out).
    fn changed_again_without(
        out: &[ClientMsg],
        note_id: &str,
        left_out: &Workspace,
    ) -> ([u8; 16], KeyEpoch) {
        let (id, again) = pushed_epoch_of(out, note_id).expect("the key changes again");
        assert_eq!(again.version, 3);
        assert!(
            again.key_for(&left_out.identity).unwrap().is_none(),
            "left out"
        );
        (id, again)
    }

    /// Takes Bia off `w`'s note after another device of the account made a
    /// rival key 2 that still hands her the key (returned, with its key,
    /// for the restored server's log): our own key 2 is stored, her access
    /// revoked, and nothing is pending.
    fn removed_after_a_rival(
        w: &mut Workspace,
        s: &mut SyncSession,
        note_id: &str,
        doc: DocId,
        bia_ws: &Workspace,
        bia: AccountId,
    ) -> (KeyEpoch, NoteKey) {
        let bia_id = bia_ws.identity.public();
        manifest_caught_up(w, s);
        let rival = rival_epoch(w, note_id, &[w.identity.public(), bia_id]);
        w.unshare_note(s, note_id, &share_code(&bia_id)).unwrap();
        let (ours_id, _) = pushed_epoch(&w.sync_poll(s).unwrap()).unwrap();
        w.sync_handle(s, ack(doc, ours_id, 2)).unwrap();
        w.sync_handle(s, ServerMsg::Revoked { doc, member: bia })
            .unwrap();
        w.sync_poll(s).unwrap();
        assert!(w.pending_revokes().unwrap().is_empty());
        w.set_note_text(note_id, "depois da troca").unwrap();
        rival
    }

    /// Reads `winner` (another device's key 2, Bia in it) from the restored
    /// server's log: the key changes again, leaving Bia out, and the edit
    /// waits for that new key. Returns the new epoch's id.
    fn rival_wins_and_key_changes_again(
        w: &mut Workspace,
        s: &mut SyncSession,
        note_id: &str,
        doc: DocId,
        winner: &KeyEpoch,
        bia_ws: &Workspace,
    ) -> [u8; 16] {
        let out = w.sync_handle(s, epoch_item(doc, 3, winner)).unwrap();
        let (again_id, _) = changed_again_without(&out, note_id, bia_ws);
        assert!(edits(&out, doc).is_empty(), "the edit waits");
        assert!(revokes(&out).is_empty());
        again_id
    }

    /// A server restored from a copy older than a removal can make another
    /// device's key epoch the winner, one that still hands the key to the
    /// person removed here: the key changes again on top of it, leaving
    /// them out, and the note's edits wait for that new key. Read again
    /// afterwards, the old epoch owes nothing more.
    #[test]
    fn an_epoch_that_hands_the_key_to_someone_removed_changes_it_again() {
        let (d, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut w, bia_ws, mut s, note_id, doc, bia) = shared_with_bia(&d, &b);
        let (winner, winner_key) =
            removed_after_a_rival(&mut w, &mut s, &note_id, doc, &bia_ws, bia);
        let again_id =
            rival_wins_and_key_changes_again(&mut w, &mut s, &note_id, doc, &winner, &bia_ws);
        assert_eq!(w.note_key_version(&note_id, 2).unwrap(), winner_key);
        assert_eq!(w.pending_revokes().unwrap()[0].epoch, again_id);

        // Stored: the removal goes again, and the edit under key 3.
        let out = w.sync_handle(&mut s, ack(doc, again_id, 4)).unwrap();
        assert_eq!(revokes(&out), vec![(doc, bia)]);
        let sent = edits(&out, doc);
        assert!(!sent.is_empty(), "the edit goes");
        assert!(sent.iter().all(|(_, v)| *v == 3), "{sent:?}");
        w.sync_handle(&mut s, ServerMsg::Revoked { doc, member: bia })
            .unwrap();

        // The old epoch read again owes nothing.
        w.sync_handle(&mut s, epoch_item(doc, 3, &winner)).unwrap();
        assert!(w.pending_revokes().unwrap().is_empty());
    }

    /// The same, for someone whose removal is the only thing the manifest
    /// holds about them (no share code recorded: listed before the shared
    /// list, and removed before this device handed its list over). The
    /// epoch cannot name them, but it hands a key to someone this device
    /// does not know: the key changes again, leaving them out, and the
    /// edit waits for it.
    #[test]
    fn an_epoch_that_hands_the_key_to_someone_unknown_changes_it_again() {
        let (d, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut w, bia_ws, mut s, note_id, doc, bia) = shared_with_bia(&d, &b);
        let (winner, _) = removed_after_a_rival(&mut w, &mut s, &note_id, doc, &bia_ws, bia);
        bia_code_lost(&mut w, &note_id, bia);
        let again_id =
            rival_wins_and_key_changes_again(&mut w, &mut s, &note_id, doc, &winner, &bia_ws);
        let out = w.sync_handle(&mut s, ack(doc, again_id, 4)).unwrap();
        assert!(edits(&out, doc).iter().all(|(_, v)| *v == 3));
    }

    /// Spoils Bia's share code in `w`'s manifest, so that only her removal
    /// still counts for her there (as for someone listed before the shared
    /// list, and removed before this device handed its list over).
    fn bia_code_lost(w: &mut Workspace, note_id: &str, bia: AccountId) {
        let bia_hex = Fixed(bia.0).to_hex();
        let spoiled = base64::engine::general_purpose::STANDARD.encode(w.identity.sign_member(
            note_id,
            &bia.0,
            &qn_crypto::MemberEvent::Added {
                version: 1,
                seq: 1,
                role: "editor",
                code: "qn1:spoiled",
            },
        ));
        w.write_manifest(|_, m| {
            m.put_member_added(
                note_id,
                &bia_hex,
                "qn1:spoiled",
                1,
                1,
                "s",
                "editor",
                &spoiled,
            )
        })
        .unwrap();
        let got = w.decided_members()[&(note_id.to_owned(), bia.0)].clone();
        assert!(got.code.is_empty() && got.removed == Some(2), "{got:?}");
    }

    /// The whole sequence CodeRabbit asked for: a removal with no share
    /// code, confirmed under key 2; the server comes back from a backup
    /// that still holds key 1, and another device stored a different key
    /// 2 that still hands Bia the key. Our key 2, sent again, is turned
    /// back; the winner's key 2 is read; the key changes again, leaving
    /// her out, and the edit waits for that new key.
    #[test]
    fn a_codeless_removal_survives_a_restore_and_a_turned_back_key() {
        let (d, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut w, bia_ws, mut s, note_id, doc, bia) = shared_with_bia(&d, &b);
        let (winner, winner_key) =
            removed_after_a_rival(&mut w, &mut s, &note_id, doc, &bia_ws, bia);
        bia_code_lost(&mut w, &note_id, bia);

        // The server comes back from a backup: a new log generation.
        assert!(welcomed(&mut w, Some(Fixed([1; 16]))).1.is_ok());
        assert!(welcomed(&mut w, Some(Fixed([2; 16]))).1.is_err());
        let (mut s, out) = welcomed(&mut w, Some(Fixed([2; 16])));
        let out = out.unwrap();
        let (ours_again, again) = pushed_epoch_of(&out, &note_id).expect("our key 2 goes again");
        assert_eq!(again.version, 2);
        assert!(edits(&out, doc).is_empty(), "the edit waits behind it");
        // The note's subscription, asked at login, is answered: from here
        // on only the key changes hold the edit back.
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::Subscribed {
                    doc,
                    head: 0,
                    writable: true,
                },
            )
            .unwrap();
        assert!(edits(&out, doc).is_empty(), "still behind our key 2");

        // Turned back: another device's key 2 is in the restored log.
        let stale_out = w
            .sync_handle(
                &mut s,
                ServerMsg::EpochStale {
                    doc,
                    update: Fixed(ours_again),
                    key_version: 2,
                },
            )
            .unwrap();
        assert!(
            edits(&stale_out, doc).is_empty(),
            "nothing under our key 2 before the log's is read"
        );
        let again_id =
            rival_wins_and_key_changes_again(&mut w, &mut s, &note_id, doc, &winner, &bia_ws);
        assert_eq!(w.note_key_version(&note_id, 2).unwrap(), winner_key);
        let mut out = w.sync_handle(&mut s, ack(doc, again_id, 4)).unwrap();
        out.extend(w.sync_poll(&mut s).unwrap());
        let sent = edits(&out, doc);
        assert!(!sent.is_empty(), "the edit goes");
        assert!(sent.iter().all(|(_, v)| *v == 3), "{sent:?}");
        assert!(revokes(&out).contains(&(doc, bia)));
    }

    /// An epoch that hands the key only to people this device knows owes
    /// nothing for a removal with no share code: nothing changes again.
    #[test]
    fn a_codeless_removal_owes_nothing_for_an_epoch_of_known_people() {
        let (d, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut w, _bia_ws, mut s, note_id, doc, _bia) = shared_with_bia(&d, &b);
        manifest_caught_up(&mut w, &mut s);
        let c = tempfile::tempdir().unwrap();
        let caio = workspace(&c).identity.public();
        let caio_acc = account_of(&caio).0;
        w.record_member_removed(&note_id, &caio_acc, 1).unwrap();
        assert!(
            w.decided_members()[&(note_id.clone(), caio_acc)]
                .code
                .is_empty()
        );
        let (winner, _) = rival_epoch(&w, &note_id, &[w.identity.public()]);
        let out = w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        assert!(pushed_epoch_of(&out, &note_id).is_none(), "no new key");
        assert!(w.pending_revokes().unwrap().is_empty());
    }

    /// A codeless removal of Bia (see `bia_code_lost`), then Bia shared
    /// again from here, the server's answer still to come, while another
    /// device's key 2 that still hands her the key waits in the restored
    /// log. Returns the workspaces, the session, the note, its document,
    /// Bia's account, that key 2's epoch, and the new share's grant and
    /// refusal as the server would send them.
    #[allow(clippy::type_complexity)]
    fn awaiting_a_new_share(
        d: &tempfile::TempDir,
        b: &tempfile::TempDir,
    ) -> (
        Workspace,
        Workspace,
        SyncSession,
        String,
        DocId,
        AccountId,
        KeyEpoch,
        [ServerMsg; 2],
    ) {
        let (mut w, bia_ws, mut s, note_id, doc, bia) = shared_with_bia(d, b);
        let (winner, _) = removed_after_a_rival(&mut w, &mut s, &note_id, doc, &bia_ws, bia);
        bia_code_lost(&mut w, &note_id, bia);
        let out = w
            .share_note(
                &mut s,
                &note_id,
                &share_code(&bia_ws.identity.public()),
                Role::Editor,
            )
            .unwrap();
        let nonce = grant_nonce(&out);
        let answers = [
            ServerMsg::Granted {
                doc,
                member: bia,
                role: Role::Editor,
                nonce,
            },
            ServerMsg::GrantStale {
                doc,
                member: bia,
                key_version: 2,
                nonce,
                member_role: None,
            },
        ];
        (w, bia_ws, s, note_id, doc, bia, winner, answers)
    }

    /// Whether `w` refuses to fold `note_id`'s history because its key is
    /// not settled yet.
    fn fold_waits_for_key(w: &mut Workspace, s: &mut SyncSession, note_id: &str) -> bool {
        w.compact_note(s, note_id)
            .is_err_and(|e| e.to_string().contains("new key is still on its way"))
    }

    /// A codeless removal, then Bia shared again from here while another
    /// device's key 2 (Bia in it) waits in the log. Her key in that epoch
    /// is known only through the new share, still on its way. Whatever the
    /// order of the epoch and the server's answer: granted, she is back
    /// and nothing changes again; refused, the key changes again without
    /// her. The note's edits and folds wait until the answer settles it,
    /// and through the new key's acknowledgement (CodeRabbit on PR 100).
    #[test]
    fn a_codeless_removal_waits_on_a_new_share_before_trusting_its_key() {
        for (epoch_first, refused) in [(true, true), (false, true), (true, false)] {
            let case = format!("epoch_first={epoch_first} refused={refused}");
            let (d, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let (mut w, bia_ws, mut s, note_id, doc, _, winner, [grant, refusal]) =
                awaiting_a_new_share(&d, &b);
            let answer = if refused { refusal } else { grant };
            let mut out = Vec::new();
            if epoch_first {
                out.extend(w.sync_handle(&mut s, epoch_item(doc, 3, &winner)).unwrap());
                out.extend(w.sync_poll(&mut s).unwrap());
                assert!(pushed_epoch_of(&out, &note_id).is_none(), "{case}: not yet");
                assert!(
                    edits(&out, doc).is_empty(),
                    "{case}: the edit waits for the answer"
                );
                assert!(
                    fold_waits_for_key(&mut w, &mut s, &note_id),
                    "{case}: so does a fold"
                );
                out = w.sync_handle(&mut s, answer).unwrap();
            } else {
                w.sync_handle(&mut s, answer).unwrap();
                out.extend(w.sync_handle(&mut s, epoch_item(doc, 3, &winner)).unwrap());
            }
            out.extend(w.sync_poll(&mut s).unwrap());
            if !refused {
                assert!(
                    pushed_epoch_of(&out, &note_id).is_none(),
                    "{case}: she is back"
                );
                assert!(w.pending_revokes().unwrap().is_empty(), "{case}");
                let sent = edits(&out, doc);
                assert!(
                    !sent.is_empty() && sent.iter().all(|(_, v)| *v == 2),
                    "{case}: {sent:?}"
                );
                continue;
            }
            let (again_id, _) = changed_again_without(&out, &note_id, &bia_ws);
            assert!(
                edits(&out, doc).is_empty(),
                "{case}: the edit waits for key 3"
            );
            assert!(
                fold_waits_for_key(&mut w, &mut s, &note_id),
                "{case}: so does a fold"
            );
            let mut out = w.sync_handle(&mut s, ack(doc, again_id, 4)).unwrap();
            out.extend(w.sync_poll(&mut s).unwrap());
            let sent = edits(&out, doc);
            assert!(
                !sent.is_empty() && sent.iter().all(|(_, v)| *v == 3),
                "{case}: {sent:?}"
            );
            assert!(
                !fold_waits_for_key(&mut w, &mut s, &note_id),
                "{case}: key 3 is settled"
            );
        }
    }

    /// The vault fails to write down the key change a refused share owes:
    /// the hold on the note stays, nothing goes out under the old key, and
    /// the next poll owes the key change after all (CodeRabbit on PR 100).
    #[test]
    fn a_refused_share_that_fails_to_owe_its_key_change_keeps_the_hold() {
        let (d, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut w, bia_ws, mut s, note_id, doc, _, winner, [_, refusal]) =
            awaiting_a_new_share(&d, &b);
        w.sync_handle(&mut s, epoch_item(doc, 3, &winner)).unwrap();
        w.sync_poll(&mut s).unwrap();
        w.sync_handle(&mut s, refusal).unwrap();
        let mark = format!("{EPOCH_AWAITS_SHARE}{note_id}");
        w.store
            .run_sql_for_tests(
                "CREATE TRIGGER no_revokes BEFORE INSERT ON meta WHEN NEW.key = 'pending_revokes'
                 BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
            )
            .unwrap();
        assert!(w.sync_poll(&mut s).is_err());
        assert!(w.store.meta(&mark).unwrap().is_some(), "the hold stays");
        assert!(w.pending_revokes().unwrap().is_empty());
        w.store
            .run_sql_for_tests("DROP TRIGGER no_revokes;")
            .unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        changed_again_without(&out, &note_id, &bia_ws);
        assert!(edits(&out, doc).is_empty(), "the edit waits for key 3");
        assert!(w.store.meta(&mark).unwrap().is_none());
    }

    /// A newer key 3 reaches this device through the manifest before its
    /// epoch is in the log (another device of ours made it, Bia still in
    /// it), and the server refuses Bia's new share at that key. The hold on
    /// key 2 stays until key 3's epoch is read: a newer key alone does not
    /// show who it was handed to. Once read, the key changes again without
    /// her, and the edit waits for that key (CodeRabbit on PR 100).
    #[test]
    fn a_newer_key_from_the_manifest_keeps_the_hold_until_its_epoch_is_read() {
        let (d, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut w, bia_ws, mut s, note_id, doc, bia, winner, [_, refusal]) =
            awaiting_a_new_share(&d, &b);
        w.sync_handle(&mut s, epoch_item(doc, 3, &winner)).unwrap();
        assert!(edits(&w.sync_poll(&mut s).unwrap(), doc).is_empty());
        // Key 3, Bia in it, known here only from the manifest.
        let (third, third_key) = rival_epoch(
            &w,
            &note_id,
            &[w.identity.public(), bia_ws.identity.public()],
        );
        w.store_note_key(&note_id, &third_key).unwrap();
        let ServerMsg::GrantStale { nonce, .. } = refusal else {
            unreachable!()
        };
        let refusal = ServerMsg::GrantStale {
            doc,
            member: bia,
            key_version: 3,
            nonce,
            member_role: None,
        };
        let mut out = w.sync_handle(&mut s, refusal).unwrap();
        out.extend(w.sync_poll(&mut s).unwrap());
        assert!(edits(&out, doc).is_empty(), "nothing before key 3 is read");
        assert!(fold_waits_for_key(&mut w, &mut s, &note_id), "nor a fold");

        let mut out = w.sync_handle(&mut s, epoch_item(doc, 4, &third)).unwrap();
        out.extend(w.sync_poll(&mut s).unwrap());
        let (again_id, again) = pushed_epoch_of(&out, &note_id).expect("the key changes again");
        assert_eq!(again.version, 4);
        assert!(
            again.key_for(&bia_ws.identity).unwrap().is_none(),
            "left out"
        );
        assert!(edits(&out, doc).is_empty(), "the edit waits for key 4");
        let mut out = w.sync_handle(&mut s, ack(doc, again_id, 5)).unwrap();
        out.extend(w.sync_poll(&mut s).unwrap());
        let sent = edits(&out, doc);
        assert!(
            !sent.is_empty() && sent.iter().all(|(_, v)| *v == 4),
            "{sent:?}"
        );
    }

    /// Shares `w`'s note with `who` and walks it to delivered (granted,
    /// envelope sent).
    fn share_delivered(
        w: &mut Workspace,
        s: &mut SyncSession,
        note_id: &str,
        doc: DocId,
        who: &PublicIdentity,
    ) -> AccountId {
        let out = w
            .share_note(s, note_id, &share_code(who), Role::Editor)
            .unwrap();
        let member = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        let out = w
            .sync_handle(
                s,
                ServerMsg::Granted {
                    doc,
                    member,
                    role: Role::Editor,
                    nonce,
                },
            )
            .unwrap();
        assert_eq!(envelopes(&out), vec![member]);
        w.sync_handle(s, ServerMsg::Sent { to: member, nonce })
            .unwrap();
        assert!(w.pending_shares().unwrap().is_empty());
        member
    }

    /// Someone shared from another device of the account is on the list
    /// only once the manifest is read here. Until then a removal is
    /// refused, since its new key would skip them, and nothing changes.
    #[test]
    fn a_removal_waits_until_the_manifest_has_been_read() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let b = tempfile::tempdir().unwrap();
        let bia_id = workspace(&b).identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        // A new connection, before the manifest's catch-up.
        let (mut s, _) = reconnect(&mut w);
        w.sync_poll(&mut s).unwrap();
        let err = w
            .unshare_note(&s, &note_id, &share_code(&bia_id))
            .unwrap_err()
            .to_string();
        assert!(err.contains("still syncing"), "{err}");
        assert_eq!(w.store.members(&note_id).unwrap().len(), 1, "Bia");
        assert!(pushed_epoch(&w.sync_poll(&mut s).unwrap()).is_none());
        manifest_caught_up(&mut w, &mut s);
        w.unshare_note(&s, &note_id, &share_code(&bia_id)).unwrap();
        assert!(pushed_epoch(&w.sync_poll(&mut s).unwrap()).is_some());
    }

    /// Two devices of the owner take two different people off at once:
    /// the other device's epoch wins, taking Carol off and keeping Bia;
    /// ours, taking Bia off, lost. The key changes again on top of the
    /// winner, and that new key reaches neither: Carol, whom this device
    /// still listed, leaves its list when the winner's epoch is read, and
    /// nothing is changed before that epoch is read, even with its key
    /// already here through the manifest.
    #[test]
    fn two_devices_removing_two_people_hand_the_next_key_to_neither() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (bia_ws, carol_ws) = (workspace(&b), workspace(&c));
        let (bia_id, carol_id) = (bia_ws.identity.public(), carol_ws.identity.public());
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let bia = share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        let carol = share_delivered(&mut w, &mut s, &note_id, doc, &carol_id);
        // The other device's epoch: Carol off, Bia kept.
        let (winner, winner_key) = rival_epoch(&w, &note_id, &[w.identity.public(), bia_id]);
        manifest_caught_up(&mut w, &mut s);
        w.unshare_note(&s, &note_id, &share_code(&bia_id)).unwrap();
        let (ours_id, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(
            &mut s,
            ServerMsg::EpochStale {
                doc,
                update: Fixed(ours_id),
                key_version: 2,
            },
        )
        .unwrap();
        // The winner's key comes through the manifest first: no key change
        // yet, and none by hand either, since Carol may be left out.
        w.store_note_key(&note_id, &winner_key).unwrap();
        assert_eq!(w.newest_key_version(&note_id).unwrap(), 2);
        assert!(pushed_epoch(&w.sync_poll(&mut s).unwrap()).is_none());
        assert!(
            w.unshare_note(&s, &note_id, &share_code(&carol_id))
                .unwrap_err()
                .to_string()
                .contains("still on its way")
        );
        assert_eq!(w.store.members(&note_id).unwrap().len(), 1, "Carol");

        // The winner's epoch is read: Carol leaves the list, the key
        // changes again, and neither of them gets it.
        let out = w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        assert!(w.store.members(&note_id).unwrap().is_empty());
        assert!(
            s.changes
                .errors
                .iter()
                .any(|e| e.contains("left people out"))
        );
        let (again_id, again) = pushed_epoch_of(&out, &note_id).expect("the key changes again");
        assert_eq!(again.version, 3);
        assert!(again.key_for(&bia_ws.identity).unwrap().is_none(), "Bia");
        assert!(
            again.key_for(&carol_ws.identity).unwrap().is_none(),
            "Carol"
        );
        assert_eq!(again.envelopes.len(), 1, "only the owner");
        let out = w.sync_handle(&mut s, ack(doc, again_id, 3)).unwrap();
        assert_eq!(revokes(&out), vec![(doc, bia)]);
        let _ = carol;
    }

    /// Reading an epoch takes off only people listed before its key, and
    /// only those it left out: someone shared under it or later stays when
    /// it is read again, and so does someone it kept.
    #[test]
    fn an_epoch_takes_off_only_those_listed_before_it_and_left_out() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (bia_ws, dan_ws) = (workspace(&b), workspace(&c));
        let (bia_id, dan_id) = (bia_ws.identity.public(), dan_ws.identity.public());
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        let (winner, _) = rival_epoch(&w, &note_id, &[w.identity.public(), bia_id]);
        w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        assert!(s.changes.errors.is_empty(), "{:?}", s.changes.errors);
        // Dan is shared under key 2, after that epoch was made.
        let dan = share_delivered(&mut w, &mut s, &note_id, doc, &dan_id);
        // Read again (the log read from the start, say).
        w.accept_epoch(&mut s, &note_id, &serde_json::to_vec(&winner).unwrap())
            .unwrap();
        let members: Vec<_> = w
            .store
            .members(&note_id)
            .unwrap()
            .into_iter()
            .map(|(a, _)| a)
            .collect();
        assert_eq!(members.len(), 2);
        assert!(members.contains(&dan.0) && members.contains(&account_of(&bia_id).0));
        assert!(s.changes.errors.is_empty(), "{:?}", s.changes.errors);
        // Our own key change keeps both.
        manifest_caught_up(&mut w, &mut s);
        w.unshare_note(&s, &note_id, &share_code(&bia_id)).unwrap();
        let (_, ours) = pushed_epoch_of(&w.sync_poll(&mut s).unwrap(), &note_id).unwrap();
        assert!(ours.key_for(&dan_ws.identity).unwrap().is_some());
    }

    /// Another device's epoch that leaves people out takes them off here
    /// and keeps them out here, both those listed here and those the
    /// manifest counts in and this device had not listed yet, without
    /// writing a removal into the manifest: that device may only not have
    /// known of them, and a removal would outlive a later share.
    #[test]
    fn another_devices_epoch_keeps_people_out_here_without_a_manifest_removal() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (bia_id, carol_id) = (
            workspace(&b).identity.public(),
            workspace(&c).identity.public(),
        );
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let bia = share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        // Carol was shared on a third device under key 1; not listed here.
        w.record_member_added(&note_id, &share_code(&carol_id), 1, Role::Editor)
            .unwrap();
        let carol = account_of(&carol_id);
        let (winner, _) = rival_epoch(&w, &note_id, &[w.identity.public()]);
        w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        assert!(w.store.members(&note_id).unwrap().is_empty());
        let left_out = w.left_out(&note_id).unwrap();
        assert_eq!((left_out[&bia.0], left_out[&carol.0]), (2, 2));
        let decided = w.decided_members();
        assert!(decided[&(note_id.clone(), bia.0)].removed.is_none());
        assert!(!w.project_members().unwrap(), "Carol stays out");
        assert!(w.store.members(&note_id).unwrap().is_empty());
    }

    /// Another device's epoch read here before a share it leaves out (made
    /// on a third device under an older key) still keeps that person out
    /// once the share arrives: the order the two reach this device in does
    /// not change who gets the next key. A share under that epoch's key
    /// brings them in.
    #[test]
    fn another_devices_epoch_keeps_out_a_share_read_after_it() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let c = tempfile::tempdir().unwrap();
        let carol_id = workspace(&c).identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let (winner, _) = rival_epoch(&w, &note_id, &[w.identity.public()]);
        w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        assert!(s.changes.errors.is_empty(), "{:?}", s.changes.errors);
        // Carol's share under key 1, read only now.
        w.record_member_added(&note_id, &share_code(&carol_id), 1, Role::Editor)
            .unwrap();
        assert!(!w.project_members().unwrap(), "Carol stays out");
        assert!(w.store.members(&note_id).unwrap().is_empty());
        // Shared again under key 2: in.
        w.record_member_added(&note_id, &share_code(&carol_id), 2, Role::Editor)
            .unwrap();
        assert!(w.project_members().unwrap());
        assert_eq!(w.store.members(&note_id).unwrap().len(), 1);
    }

    /// Someone shared on another device under an older key, read here only
    /// after this device's own epoch left them out, is owed the newest
    /// key: reading that epoch back changes nothing, and the next poll
    /// shares the note with them again under it.
    #[test]
    fn someone_our_own_epoch_missed_gets_the_newest_key() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (bia_id, dan_ws) = (workspace(&b).identity.public(), workspace(&c));
        let dan_id = dan_ws.identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let bia = share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        manifest_caught_up(&mut w, &mut s);
        w.unshare_note(&s, &note_id, &share_code(&bia_id)).unwrap();
        let (ours_id, ours) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(&mut s, ack(doc, ours_id, 2)).unwrap();
        w.sync_handle(&mut s, ServerMsg::Revoked { doc, member: bia })
            .unwrap();
        assert_eq!(w.epochs_made(&note_id).unwrap(), vec![2]);
        // Dan, shared on another device under key 1, read only now.
        w.record_member_added(&note_id, &share_code(&dan_id), 1, Role::Reader)
            .unwrap();
        assert!(w.project_members().unwrap());
        let dan = account_of(&dan_id);
        // Our own epoch read back leaves Dan where he is.
        w.accept_epoch(&mut s, &note_id, &serde_json::to_vec(&ours).unwrap())
            .unwrap();
        assert_eq!(w.store.members(&note_id).unwrap().len(), 1, "Dan");
        let out = w.sync_poll(&mut s).unwrap();
        assert_eq!(grants(&out), vec![(dan, Some(2))]);
        assert!(w.reshares().unwrap().is_empty());
    }

    /// Someone shared on another device and listed here after our epoch
    /// was built, but before the server stored it, is not in it: the
    /// server's answer owes them the newest key.
    #[test]
    fn someone_listed_while_our_epoch_was_on_its_way_gets_its_key() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (bia_id, dan_ws) = (workspace(&b).identity.public(), workspace(&c));
        let dan_id = dan_ws.identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        manifest_caught_up(&mut w, &mut s);
        w.unshare_note(&s, &note_id, &share_code(&bia_id)).unwrap();
        let (ours_id, ours) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        assert!(ours.key_for(&dan_ws.identity).unwrap().is_none());
        // Dan, shared on another device under key 1, listed here now.
        w.record_member_added(&note_id, &share_code(&dan_id), 1, Role::Reader)
            .unwrap();
        assert!(w.project_members().unwrap());
        assert!(
            w.reshares().unwrap().is_empty(),
            "not owed before the answer"
        );
        let dan = account_of(&dan_id);
        let bia = account_of(&bia_id);
        w.sync_handle(&mut s, ack(doc, ours_id, 2)).unwrap();
        assert_eq!(w.reshares().unwrap().len(), 1, "Dan is owed key 2");
        // It goes once the removal it waits on is through.
        w.sync_handle(&mut s, ServerMsg::Revoked { doc, member: bia })
            .unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        assert_eq!(grants(&out), vec![(dan, Some(2))]);
        assert!(w.reshares().unwrap().is_empty());
    }

    /// A role change to someone owed the newest key, not yet confirmed by
    /// the server, holds back the share that hands it over: the manifest
    /// still names the old role, and a share now would carry it and take
    /// the change off the queue. Once the change is confirmed, the share
    /// goes with the new role.
    #[test]
    fn a_share_owed_by_our_epoch_waits_for_a_role_change_on_its_way() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (bia_id, dan_ws) = (workspace(&b).identity.public(), workspace(&c));
        let dan_id = dan_ws.identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        manifest_caught_up(&mut w, &mut s);
        w.unshare_note(&s, &note_id, &share_code(&bia_id)).unwrap();
        let (ours_id, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        // Dan, shared as an editor on another device under key 1.
        w.record_member_added(&note_id, &share_code(&dan_id), 1, Role::Editor)
            .unwrap();
        assert!(w.project_members().unwrap());
        let dan = account_of(&dan_id);
        let bia = account_of(&bia_id);
        // Made a reader here; the server has not confirmed it yet.
        let out = w
            .set_member_role(&mut s, &note_id, &share_code(&dan_id), Role::Reader)
            .unwrap();
        let role_nonce = grant_nonce(&out);
        w.sync_handle(&mut s, ack(doc, ours_id, 2)).unwrap();
        assert_eq!(w.reshares().unwrap().len(), 1, "Dan is owed key 2");
        w.sync_handle(&mut s, ServerMsg::Revoked { doc, member: bia })
            .unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        assert!(grants(&out).is_empty(), "the share waits: {out:?}");
        assert_eq!(w.reshares().unwrap().len(), 1);
        assert_eq!(w.pending_roles().unwrap().len(), 1, "the change stays");
        granted(&mut w, &mut s, doc, dan, Role::Reader, role_nonce);
        let out = w.sync_poll(&mut s).unwrap();
        let shared: Vec<_> = out
            .iter()
            .filter_map(|m| match m {
                ClientMsg::Grant {
                    member,
                    key_version,
                    role,
                    ..
                } => Some((*member, *key_version, *role)),
                _ => None,
            })
            .collect();
        assert_eq!(shared, vec![(dan, Some(2), Role::Reader)]);
        assert!(w.reshares().unwrap().is_empty());
    }

    /// Our own epoch read back from the log before the server's answer to
    /// it (the answer lost with the connection, the epoch sent again) is
    /// still ours: it takes no one off who was listed after it was built,
    /// and the answer then owes them its key.
    #[test]
    fn our_epoch_read_back_before_its_answer_takes_no_one_off() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (bia_id, dan_ws) = (workspace(&b).identity.public(), workspace(&c));
        let dan_id = dan_ws.identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        manifest_caught_up(&mut w, &mut s);
        w.unshare_note(&s, &note_id, &share_code(&bia_id)).unwrap();
        let (ours_id, ours) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        // Dan, shared on another device under key 1, listed here now.
        w.record_member_added(&note_id, &share_code(&dan_id), 1, Role::Reader)
            .unwrap();
        assert!(w.project_members().unwrap());
        let dan = account_of(&dan_id);
        // Our epoch, read back before its answer.
        w.accept_epoch(&mut s, &note_id, &serde_json::to_vec(&ours).unwrap())
            .unwrap();
        assert_eq!(w.store.members(&note_id).unwrap().len(), 1, "Dan stays");
        assert!(w.left_out(&note_id).unwrap().is_empty());
        assert!(s.changes.errors.is_empty(), "{:?}", s.changes.errors);
        // The answer owes Dan the new key.
        w.sync_handle(&mut s, ack(doc, ours_id, 2)).unwrap();
        assert_eq!(w.reshares().unwrap().len(), 1, "Dan is owed key 2");
        w.sync_handle(
            &mut s,
            ServerMsg::Revoked {
                doc,
                member: account_of(&bia_id),
            },
        )
        .unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        assert_eq!(grants(&out), vec![(dan, Some(2))]);
    }

    /// A removal of Dan on another note, still waiting for the server,
    /// says nothing about this one: listed here while this note's epoch
    /// was on its way, Dan is still owed its newest key.
    #[test]
    fn a_removal_on_another_note_does_not_leave_someone_out_of_this_one() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (bia_id, dan_ws) = (workspace(&b).identity.public(), workspace(&c));
        let dan_id = dan_ws.identity.public();
        let dan = account_of(&dan_id);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        manifest_caught_up(&mut w, &mut s);
        w.unshare_note(&s, &note_id, &share_code(&bia_id)).unwrap();
        let (ours_id, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        // Dan is being removed from another note.
        let mut revokes = w.pending_revokes().unwrap();
        revokes.push(PendingRevoke {
            epoch: [3; 16],
            doc: [0xEE; 16],
            member: dan.0,
            epoch_stored: false,
            epoch_seq: None,
            rotate_after: None,
        });
        w.put_pending_revokes(&revokes).unwrap();
        // Dan, shared on another device under key 1, listed here now.
        w.record_member_added(&note_id, &share_code(&dan_id), 1, Role::Reader)
            .unwrap();
        assert!(w.project_members().unwrap());
        w.sync_handle(&mut s, ack(doc, ours_id, 2)).unwrap();
        let owed = w.reshares().unwrap();
        assert_eq!(owed.len(), 1, "Dan is owed key 2 of this note");
    }

    /// A removal whose epoch lost, with the person shared again since on
    /// another device and listed here, carries no removal into the next
    /// key change: they get the new key, and no revoke goes for them.
    #[test]
    fn a_share_after_a_lost_removal_wins_over_its_retry() {
        let (d, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut w, bia_ws, mut s, note_id, doc, _) = shared_with_bia(&d, &b);
        let bia_id = bia_ws.identity.public();
        let (winner, winner_key) = rival_epoch(&w, &note_id, &[w.identity.public(), bia_id]);
        manifest_caught_up(&mut w, &mut s);
        w.unshare_note(&s, &note_id, &share_code(&bia_id)).unwrap();
        let (ours_id, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(
            &mut s,
            ServerMsg::EpochStale {
                doc,
                update: Fixed(ours_id),
                key_version: 2,
            },
        )
        .unwrap();
        w.store_note_key(&note_id, &winner_key).unwrap();
        // The other device shared Bia again, under the winning key.
        w.record_member_added(&note_id, &share_code(&bia_id), 2, Role::Editor)
            .unwrap();
        assert!(w.project_members().unwrap());
        let out = w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        let (again_id, again) = pushed_epoch_of(&out, &note_id).expect("the key changes again");
        assert!(again.key_for(&bia_ws.identity).unwrap().is_some(), "Bia");
        let out = w.sync_handle(&mut s, ack(doc, again_id, 3)).unwrap();
        assert!(revokes(&out).is_empty());
        assert!(w.decided_members()[&(note_id, account_of(&bia_id).0)].active());
    }

    /// A grant turned back by a server that is behind the key the share
    /// names (a server that lost what it stored: a share only names a key
    /// whose epoch the server confirmed) stays on its way, nothing
    /// granted, and asks again on the next connection.
    #[test]
    fn a_grant_turned_back_by_a_server_behind_the_key_waits() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_ws = workspace(&other);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (e, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(&mut s, ack(doc, e, 2)).unwrap();
        w.sync_handle(
            &mut s,
            ServerMsg::Revoked {
                doc,
                member: Fixed([9; 16]),
            },
        )
        .unwrap();
        let out = share_as_editor(&mut w, &mut s, &note_id, &bia_ws);
        let (bia, version) = grants(&out)[0];
        assert_eq!(version, Some(2));
        let nonce = grant_nonce(&out);
        w.sync_handle(
            &mut s,
            ServerMsg::GrantStale {
                doc,
                member: bia,
                key_version: 1,
                nonce,
                member_role: None,
            },
        )
        .unwrap();
        let pending = w.pending_shares().unwrap();
        assert_eq!(pending.len(), 1);
        assert!(!pending[0].granted);
        assert_eq!(w.store.members(&note_id).unwrap().len(), 1);
        assert!(s.changes.errors.is_empty(), "{:?}", s.changes.errors);
        let (mut s, out) = reconnect(&mut w);
        assert_eq!(grants(&out), vec![(bia, Some(2))]);
        // Key 2 is ours and stored: a key change here may build on it.
        manifest_caught_up(&mut w, &mut s);
        w.unshare_note(&s, &note_id, &share_code(&bia_ws.identity.public()))
            .unwrap();
        let (_, next) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        assert_eq!(next.version, 3);
    }

    /// Two key changes queued for one note go one at a time: the second
    /// builds on the first, so it waits until the server stored the first.
    #[test]
    fn one_key_epoch_per_note_on_its_way() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.remove_and_rotate(&note_id, &[8; 16]).unwrap();
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        let (e2, epoch) = pushed_epoch(&out).unwrap();
        assert_eq!(epoch.version, 2);
        assert_eq!(
            out.iter()
                .filter(|m| matches!(
                    m,
                    ClientMsg::Push {
                        kind: ItemKind::KeyEpoch,
                        ..
                    }
                ))
                .count(),
            1
        );
        assert!(pushed_epoch(&w.sync_poll(&mut s).unwrap()).is_none());
        let out = w.sync_handle(&mut s, ack(doc, e2, 2)).unwrap();
        let (_, next) = pushed_epoch(&out).expect("the next one goes once the first is stored");
        assert_eq!(next.version, 3);

        // Turned back, the second takes nothing else with it, and no key 3
        // stays behind.
        let (e3, _) = pushed_epoch(&out).unwrap();
        w.sync_handle(
            &mut s,
            ServerMsg::EpochStale {
                doc,
                update: Fixed(e3),
                key_version: 3,
            },
        )
        .unwrap();
        assert_eq!(w.newest_key_version(&note_id).unwrap(), 2);
        assert_eq!(
            w.pending_revokes()
                .unwrap()
                .iter()
                .filter(|p| p.rotate_after == Some(3))
                .count(),
            1
        );
    }

    /// A share that changes someone's role, turned back, leaves them with
    /// the role the server still enforces, not taken off.
    #[test]
    fn a_turned_back_share_to_a_member_keeps_their_role() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Reader, nonce);
        w.sync_handle(&mut s, ServerMsg::Sent { to: bia, nonce })
            .unwrap();
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let nonce = grant_nonce(&out);
        w.sync_handle(
            &mut s,
            ServerMsg::GrantStale {
                doc,
                member: bia,
                key_version: 2,
                nonce,
                member_role: Some(Role::Reader),
            },
        )
        .unwrap();
        let roles = w.store.members_with_roles(&note_id).unwrap();
        assert_eq!(roles.len(), 1);
        assert_eq!(roles[0].0, bia.0);
        assert_eq!(roles[0].2, "reader");
        assert!(w.pending_shares().unwrap().is_empty());
    }

    /// The same role change, but another device of ours removed them before
    /// the server turned the share back: the server says they hold no role,
    /// and they leave our list, not kept with the role written down when
    /// the share was made.
    #[test]
    fn a_turned_back_share_to_someone_removed_meanwhile_takes_them_off() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Reader, nonce);
        w.sync_handle(&mut s, ServerMsg::Sent { to: bia, nonce })
            .unwrap();
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        w.sync_handle(
            &mut s,
            ServerMsg::GrantStale {
                doc,
                member: bia,
                key_version: 2,
                nonce: grant_nonce(&out),
                member_role: None,
            },
        )
        .unwrap();
        assert!(
            !w.store
                .members(&note_id)
                .unwrap()
                .iter()
                .any(|(a, _)| *a == bia.0)
        );
        assert!(w.pending_shares().unwrap().is_empty());
    }

    /// The server turns an envelope back: another device of ours changed
    /// the key after the grant. The envelope goes again, sealed under the
    /// new key, once that key is here; if the person was removed meanwhile,
    /// no key goes and they leave our list.
    #[test]
    fn a_turned_back_envelope_goes_again_under_the_new_key_or_not_at_all() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_ws = workspace(&other);
        let code = share_code(&bia_ws.identity.public());
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        let out = granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);
        assert_eq!(envelopes(&out), vec![bia]);
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::EnvelopeStale {
                    to: bia,
                    nonce,
                    key_version: 2,
                    member: true,
                },
            )
            .unwrap();
        assert!(envelopes(&out).is_empty(), "key 2 is not here yet");
        let (_, out) = reconnect(&mut w);
        assert!(
            envelopes(&out).is_empty() && grants(&out).is_empty(),
            "{out:?}"
        );

        // Key 2 arrives (another device's epoch; that device lists them
        // too, so they are in it).
        let (winner, winner_key) = rival_epoch(
            &w,
            &note_id,
            &[w.identity.public(), bia_ws.identity.public()],
        );
        let out = w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        let sent: Vec<_> = out
            .iter()
            .filter_map(|m| match m {
                ClientMsg::SendEnvelope {
                    to,
                    payload,
                    nonce: n,
                    key_version,
                    ..
                } => Some((*to, payload.to_vec(), *n, *key_version)),
                _ => None,
            })
            .collect();
        assert_eq!(sent.len(), 1, "{out:?}");
        assert_eq!(sent[0].0, bia);
        assert_eq!(sent[0].3, Some(2));
        assert_ne!(sent[0].2, nonce, "a new nonce");
        // It hands them the new key.
        let (_, key, _, _) = bia_ws.open_payload(&w.account().0, &sent[0].1).unwrap();
        assert_eq!(key, winner_key);
        w.sync_handle(
            &mut s,
            ServerMsg::Sent {
                to: bia,
                nonce: sent[0].2,
            },
        )
        .unwrap();
        assert!(w.pending_shares().unwrap().is_empty());
        // The manifest records the key they actually got, not the grant's.
        let decided = w.decided_members();
        assert_eq!(decided[&(note_id.clone(), bia.0)].added, Some(2));

        // Removed on another device before the envelope landed.
        let out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Reader, nonce);
        w.sync_handle(
            &mut s,
            ServerMsg::EnvelopeStale {
                to: bia,
                nonce,
                key_version: 2,
                member: false,
            },
        )
        .unwrap();
        assert!(w.pending_shares().unwrap().is_empty());
        assert!(w.store.members(&note_id).unwrap().is_empty());
        assert!(
            s.changes
                .errors
                .iter()
                .any(|e| e.contains("removed from the note"))
        );
    }

    /// A turned-back envelope whose new key came while offline goes once on
    /// the next connection, sealed under that key, not also in its old form.
    #[test]
    fn a_resealed_envelope_goes_once_on_a_new_connection() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_ws = workspace(&other);
        let code = share_code(&bia_ws.identity.public());
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);
        w.sync_handle(
            &mut s,
            ServerMsg::EnvelopeStale {
                to: bia,
                nonce,
                key_version: 2,
                member: true,
            },
        )
        .unwrap();
        // Key 2 lands with the connection gone (read from the log as it
        // closed).
        let (winner, _) = rival_epoch(
            &w,
            &note_id,
            &[w.identity.public(), bia_ws.identity.public()],
        );
        let mut gone = SyncSession::new();
        gone.targets.insert(doc, Target::Note(note_id.clone()));
        w.accept_epoch(&mut gone, &note_id, &serde_json::to_vec(&winner).unwrap())
            .unwrap();
        let (_, out) = reconnect(&mut w);
        let sent: Vec<Option<u32>> = out
            .iter()
            .filter_map(|m| match m {
                ClientMsg::SendEnvelope { key_version, .. } => Some(*key_version),
                _ => None,
            })
            .collect();
        assert_eq!(sent, vec![Some(2)], "{out:?}");
    }

    /// CodeRabbit on PR 54: a second invite to a note already followed
    /// (the owner shared it again, then made them a reader) does not bring
    /// back the editor role sealed in it: the server's word stands. One
    /// after they were taken off does set the role, until the server says.
    #[test]
    fn an_invite_to_a_note_already_followed_keeps_the_role_the_server_gave() {
        let (_d, mut owner, _other, mut bia, note) = owner_bia_and_note();
        invite(&owner, &note.id, 1, &bia, Role::Editor);
        bia.accept_share(1).unwrap();
        assert!(bia.is_writable(&note.id).unwrap());
        // The server made her a reader (`Access`).
        bia.store.set_shared_role(&note.id, "reader").unwrap();
        owner.remove_and_rotate(&note.id, &[9; 16]).unwrap();
        invite(&owner, &note.id, 2, &bia, Role::Editor);
        bia.accept_share(2).unwrap();
        assert_eq!(bia.newest_key_version(&note.id).unwrap(), 2);
        assert!(!bia.is_writable(&note.id).unwrap());
        // Taken off, then invited again: the invite's role, until the
        // server says.
        bia.store.set_shared_revoked(&note.id, true).unwrap();
        owner.remove_and_rotate(&note.id, &[8; 16]).unwrap();
        invite(&owner, &note.id, 3, &bia, Role::Editor);
        bia.accept_share(3).unwrap();
        assert!(bia.is_writable(&note.id).unwrap());
    }
    /// CodeRabbit on PR 78: a note shared with us that its owner deleted
    /// while this device was away is answered "no such document" at the
    /// next subscription, not `Revoked`. Our copy goes read only all the
    /// same, and no error is shown.
    #[test]
    fn a_shared_note_deleted_while_away_stays_here_read_only() {
        let (_d, owner, _other, mut bia, note) = owner_bia_and_note();
        invite(&owner, &note.id, 1, &bia, Role::Editor);
        bia.accept_share(1).unwrap();
        assert!(bia.is_writable(&note.id).unwrap());
        bia.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let mut s = SyncSession::ready_for_tests();
        bia.sync_poll(&mut s).unwrap();
        let (doc, ours) = bia.note_doc(&note.id).unwrap();
        assert!(!ours);
        assert!(s.subscribing.contains_key(&doc), "the note is followed");

        bia.sync_handle(
            &mut s,
            ServerMsg::Error {
                code: ErrorCode::NotFound,
                message: "no such document".into(),
                doc: Some(doc),
            },
        )
        .unwrap();
        assert!(!bia.is_writable(&note.id).unwrap());
        assert!(bia.store.note(&note.id).is_ok(), "the copy stays");
        assert!(s.changes.errors.is_empty(), "{:?}", s.changes.errors);
    }

    /// What the server turns down reaches the window with a code, so it is
    /// told in the person's language and not in the server's English.
    #[test]
    fn a_request_the_server_turns_down_carries_its_code() {
        let d = tempfile::tempdir().unwrap();
        let mut ws = workspace(&d);
        ws.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let mut s = SyncSession::ready_for_tests();
        ws.sync_handle(
            &mut s,
            ServerMsg::Error {
                code: ErrorCode::NotFound,
                message: "no such account".into(),
                doc: None,
            },
        )
        .unwrap();
        let [refusal] = &s.changes.refusals[..] else {
            panic!("{:?}", s.changes.refusals);
        };
        assert_eq!(refusal.code, "not_found");
        assert_eq!(s.changes.errors, std::slice::from_ref(&refusal.text));
        // A closed account is one of three things, each with its phrase.
        let closed = |message| refusal_code(ErrorCode::AccountClosed, message);
        assert_eq!(closed(OWN_ACCOUNT_DELETED), "account_deleted");
        assert_eq!(closed(OWN_ACCOUNT_CLOSED), "account_closed");
        assert_eq!(closed("no such account"), "their_account_closed");
    }

    /// Someone shared after a key change is handed the older keys too,
    /// each sealed under the newest: what was written before the change is
    /// the note's history, and without it the note does not open at all.
    /// Someone invited again keeps the keys they held and gets the ones
    /// they missed while they were off the note.
    #[test]
    fn an_invite_after_a_key_change_hands_over_the_older_keys() {
        let d = tempfile::tempdir().unwrap();
        let mut owner = workspace(&d);
        let note = owner.create_note(None, NoteKind::Doc).unwrap();
        let versions = |w: &Workspace| -> Vec<u32> {
            w.store
                .note_keys(&note.id)
                .unwrap()
                .into_iter()
                .map(|(v, _)| v)
                .collect()
        };
        let other = tempfile::tempdir().unwrap();
        let mut bia = workspace(&other);
        invite(&owner, &note.id, 1, &bia, Role::Editor);
        bia.accept_share(1).unwrap();
        let first = owner.note_key_version(&note.id, 1).unwrap();
        let edit = first
            .encrypt(&note.id, ContentKind::Update, b"escrito antes")
            .unwrap();
        owner.remove_and_rotate(&note.id, &bia.account().0).unwrap();
        owner.remove_and_rotate(&note.id, &[9; 16]).unwrap();
        assert_eq!(versions(&owner), vec![1, 2, 3]);

        // A newcomer, shared under key 3, reads what key 1 sealed.
        let third = tempfile::tempdir().unwrap();
        let mut carla = workspace(&third);
        invite(&owner, &note.id, 1, &carla, Role::Editor);
        carla.accept_share(1).unwrap();
        assert_eq!(versions(&carla), vec![1, 2, 3]);
        assert_eq!(carla.newest_key_version(&note.id).unwrap(), 3);
        let held = carla.note_key_version(&note.id, 1).unwrap();
        assert_eq!(
            held.decrypt(&note.id, ContentKind::Update, &edit).unwrap(),
            b"escrito antes"
        );
        for v in [1, 2, 3] {
            assert_eq!(
                carla.note_key_version(&note.id, v).unwrap(),
                owner.note_key_version(&note.id, v).unwrap()
            );
        }

        // Bia, invited again, keeps her key 1 and gets key 2, which she
        // never held.
        let bias_first = bia.store.note_keys(&note.id).unwrap()[0].1.clone();
        invite(&owner, &note.id, 2, &bia, Role::Editor);
        bia.accept_share(2).unwrap();
        assert_eq!(versions(&bia), vec![1, 2, 3]);
        assert_eq!(bia.store.note_keys(&note.id).unwrap()[0].1, bias_first);
        assert_eq!(
            bia.note_key_version(&note.id, 2).unwrap(),
            owner.note_key_version(&note.id, 2).unwrap()
        );
    }

    /// An invite whose older keys someone changed on the way is refused
    /// whole and stays open, with nothing written: a key that does not open,
    /// one relabelled as another version, one at the version handed over,
    /// the same version twice, or more of them than any note could have.
    #[test]
    fn an_invite_whose_older_keys_were_changed_is_refused_and_stays_open() {
        let d = tempfile::tempdir().unwrap();
        let mut owner = workspace(&d);
        let note = owner.create_note(None, NoteKind::Doc).unwrap();
        owner.remove_and_rotate(&note.id, &[8; 16]).unwrap();
        owner.remove_and_rotate(&note.id, &[9; 16]).unwrap();
        let key = owner.note_key(&note.id).unwrap();
        let other = tempfile::tempdir().unwrap();
        let mut carla = workspace(&other);
        let good: serde_json::Value = serde_json::from_slice(
            &owner
                .share_payload(&note.id, &carla.identity.public(), Role::Editor, &key)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(good["older"].as_array().unwrap().len(), 2);
        let flipped = {
            let mut v = good.clone();
            let b = v["older"][0]["sealed"].as_array_mut().unwrap();
            let x = b[5].as_u64().unwrap() ^ 1;
            b[5] = x.into();
            v
        };
        let relabelled = {
            let mut v = good.clone();
            v["older"][0]["version"] = good["older"][1]["version"].clone();
            v["older"][1]["version"] = good["older"][0]["version"].clone();
            v
        };
        let at_the_top = {
            let mut v = good.clone();
            v["older"][1]["version"] = 3.into();
            v
        };
        let twice = {
            let mut v = good.clone();
            let first = v["older"][0].clone();
            v["older"].as_array_mut().unwrap().push(first);
            v
        };
        let too_many = {
            let mut v = good.clone();
            let first = v["older"][0].clone();
            v["older"] = serde_json::Value::Array(vec![first; MAX_OLDER_KEYS + 1]);
            v
        };
        for (id, bad) in [flipped, relabelled, at_the_top, twice, too_many]
            .into_iter()
            .enumerate()
        {
            let id = id as u64 + 1;
            carla
                .store
                .put_incoming_share(
                    id,
                    &owner.account().0,
                    &serde_json::to_vec(&bad).unwrap(),
                    now_ms(),
                )
                .unwrap();
            assert!(carla.accept_share(id).is_err(), "invite {id} was taken");
            assert!(
                carla.store.note(&note.id).is_err(),
                "invite {id} wrote the note"
            );
            assert!(
                carla
                    .store
                    .incoming_shares()
                    .unwrap()
                    .iter()
                    .any(|r| r.id == id && r.answer.is_none()),
                "invite {id} was closed"
            );
        }
        // The untouched invite still works.
        carla
            .store
            .put_incoming_share(
                99,
                &owner.account().0,
                &serde_json::to_vec(&good).unwrap(),
                now_ms(),
            )
            .unwrap();
        carla.accept_share(99).unwrap();
        assert_eq!(carla.store.note_keys(&note.id).unwrap().len(), 3);
    }

    /// An invite from an app made before invites carried older keys still
    /// opens, with the one key it hands over.
    #[test]
    fn an_invite_without_older_keys_still_opens() {
        let d = tempfile::tempdir().unwrap();
        let mut owner = workspace(&d);
        let note = owner.create_note(None, NoteKind::Doc).unwrap();
        owner.remove_and_rotate(&note.id, &[9; 16]).unwrap();
        let key = owner.note_key(&note.id).unwrap();
        let other = tempfile::tempdir().unwrap();
        let mut carla = workspace(&other);
        let mut v: serde_json::Value = serde_json::from_slice(
            &owner
                .share_payload(&note.id, &carla.identity.public(), Role::Editor, &key)
                .unwrap(),
        )
        .unwrap();
        v.as_object_mut().unwrap().remove("older");
        carla
            .store
            .put_incoming_share(
                1,
                &owner.account().0,
                &serde_json::to_vec(&v).unwrap(),
                now_ms(),
            )
            .unwrap();
        carla.accept_share(1).unwrap();
        assert_eq!(carla.newest_key_version(&note.id).unwrap(), 2);
        assert_eq!(carla.store.note_keys(&note.id).unwrap().len(), 1);
    }

    /// A note that changed key many times still fits its invite under the
    /// server's limit for an envelope: the most recent older keys go, the
    /// oldest stay out, and the person reads the recent history.
    #[test]
    fn an_invite_with_a_long_key_history_fits_the_envelope_limit() {
        let d = tempfile::tempdir().unwrap();
        let mut owner = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let mut carla = workspace(&other);
        let note = owner.create_note(None, NoteKind::Doc).unwrap();
        for _ in 0..600 {
            let next = owner.note_key(&note.id).unwrap().rotate().unwrap();
            owner.store_note_key(&note.id, &next).unwrap();
        }
        let key = owner.note_key(&note.id).unwrap();
        assert_eq!(key.version, 601);
        let payload = owner
            .share_payload(&note.id, &carla.identity.public(), Role::Editor, &key)
            .unwrap();
        assert!(payload.len() <= MAX_SMALL_BLOB, "{}", payload.len());
        let p: SharePayload = serde_json::from_slice(&payload).unwrap();
        let carried: Vec<u32> = p.older.iter().map(|o| o.version).collect();
        assert!(
            carried.len() > 100 && carried.len() < 600,
            "{}",
            carried.len()
        );
        let expected: Vec<u32> = (601 - carried.len() as u32..601).rev().collect();
        assert_eq!(carried, expected, "the newest older keys, newest first");
        carla
            .store
            .put_incoming_share(1, &owner.account().0, &payload, now_ms())
            .unwrap();
        carla.accept_share(1).unwrap();
        let held = carla.store.note_keys(&note.id).unwrap();
        assert_eq!(held.len(), carried.len() + 1);
        assert_eq!(held.first().unwrap().0, 601 - carried.len() as u32);
        assert_eq!(held.last().unwrap().0, 601);
    }

    /// A note whose key changed so often that an invite cannot carry every
    /// older key: before letting someone new in, the owner folds the
    /// note's history on the server into one snapshot under the key the
    /// invite hands over, so they read the note as it is (its edits under
    /// keys left out included). A note with a short key history is shared
    /// without a fold, and so is one shared again with someone already on
    /// it, who holds the older keys.
    #[test]
    fn an_invite_that_leaves_older_keys_out_folds_the_history_first() {
        let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let mut w = workspace(&dirs[0]);
        let bia = workspace(&dirs[1]);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        // The log read back up to that edit, as a caught-up session has.
        w.store.advance_cursor(&doc.0, 1).unwrap();
        stale_tests::pin_card_of(&w, &bia);
        let code = share_code(&bia.identity.public());
        let rotate = |w: &mut Workspace, times: u32| {
            for _ in 0..times {
                let next = w.note_key(&note_id).unwrap().rotate().unwrap();
                w.store_note_key(&note_id, &next).unwrap();
            }
            let newest = w.newest_key_version(&note_id).unwrap();
            w.raise_epoch_seen(&note_id, newest).unwrap();
            w.raise_epoch_read(&note_id, newest).unwrap();
            newest
        };
        let folds = |out: &[ClientMsg]| {
            out.iter()
                .filter(|m| matches!(m, ClientMsg::Compact { .. }))
                .count()
        };

        // A few key changes: every older key fits, no fold.
        rotate(&mut w, 3);
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        assert_eq!(folds(&out), 0, "{out:?}");
        assert!(matches!(out.last(), Some(ClientMsg::Grant { .. })));
        w.put_pending_shares(&[]).unwrap();
        w.store.remove_member(&note_id, &bia.account().0).unwrap();

        // Six hundred: the invite leaves some out. Only the fold goes; the
        // grant waits for the server to confirm it.
        let newest = rotate(&mut w, 600);
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let [
            ClientMsg::Compact {
                doc: folded, data, ..
            },
        ] = out.as_slice()
        else {
            panic!("only the fold goes, the grant waits: {out:?}");
        };
        assert_eq!(*folded, doc);
        // The snapshot opens under the key the invite hands over.
        let key = w.note_key_version(&note_id, newest).unwrap();
        assert!(key.open_update(&note_id, data).is_ok());
        let pending = w.pending_shares().unwrap();
        let carried: SharePayload = serde_json::from_slice(&pending[0].payload).unwrap();
        assert_eq!(pending[0].key_version, newest);
        assert!(pending[0].fold, "the fold is remembered on disk");
        assert!(
            carried.older.len() < newest as usize - 1,
            "keys were left out"
        );
        let grants = |out: &[ClientMsg]| {
            out.iter()
                .filter(|m| matches!(m, ClientMsg::Grant { .. }))
                .count()
        };

        // The server turns the fold down: no grant goes alone.
        let refused = w
            .sync_handle(
                &mut s,
                ServerMsg::Error {
                    code: ErrorCode::TooLarge,
                    message: "base too large".into(),
                    doc: Some(doc),
                },
            )
            .unwrap();
        assert_eq!(grants(&refused), 0, "{refused:?}");
        assert!(w.pending_shares().unwrap()[0].fold);
        assert!(
            s.changes
                .errors
                .iter()
                .any(|e| e.contains("too large to fold")),
            "{:?}",
            s.changes.errors
        );

        // The connection drops; on the next one, caught up, the fold goes
        // again before any grant, once.
        let mut s2 = SyncSession::ready_for_tests();
        w.sync_poll(&mut s2).unwrap();
        manifest_caught_up(&mut w, &mut s2);
        w.sync_handle(
            &mut s2,
            ServerMsg::Subscribed {
                doc,
                head: 1,
                writable: true,
            },
        )
        .unwrap();
        let mut again = w.shares_owed(&mut s2).unwrap();
        again.extend(w.sync_poll(&mut s2).unwrap());
        assert_eq!(folds(&again), 1, "{again:?}");
        assert_eq!(grants(&again), 0, "{again:?}");
        let more = w.sync_poll(&mut s2).unwrap();
        assert_eq!(folds(&more) + grants(&more), 0, "{more:?}");

        // A fold built and then not sent (the connection closed first) is
        // given back, and a later poll of the same connection sends it.
        s2.release(&again);
        let resent = w.sync_poll(&mut s2).unwrap();
        assert_eq!(folds(&resent), 1, "{resent:?}");
        assert_eq!(grants(&resent), 0, "{resent:?}");
        // A failure half way through the held grants keeps the share held
        // and gives back what was built: once it passes, the fold goes.
        s2.release(&resent);
        let nonce = w.pending_shares().unwrap()[0].nonce;
        w.store.set_meta(PENDING_REVOKES, b"not json").unwrap();
        assert!(w.grants_released(&mut s2).is_err());
        assert!(s2.grants_held.contains(&nonce), "the share was let go");
        assert!(!s2.folds_sent.contains(&doc));
        w.store.delete_meta(PENDING_REVOKES).unwrap();
        let retried = w.sync_poll(&mut s2).unwrap();
        assert_eq!(folds(&retried), 1, "{retried:?}");
        assert_eq!(grants(&retried), 0, "{retried:?}");

        // The server folds it: now the grant goes, and no fold is owed.
        let released = w
            .sync_handle(&mut s2, ServerMsg::Compacted { doc, seq: 2 })
            .unwrap();
        assert_eq!(grants(&released), 1, "{released:?}");
        assert!(!w.pending_shares().unwrap()[0].fold);
        let after = w.sync_poll(&mut s2).unwrap();
        assert_eq!(folds(&after) + grants(&after), 0, "{after:?}");

        // The grant went through, but another device of ours changed the
        // key before the envelope: the server turns it back. Sealed again
        // under the newer key, it still leaves older keys out, so the
        // envelope waits for a new fold, and goes once the server confirms.
        let envelopes = |out: &[ClientMsg]| {
            out.iter()
                .filter(|m| matches!(m, ClientMsg::SendEnvelope { .. }))
                .count()
        };
        let mut pending = w.pending_shares().unwrap();
        pending[0].granted = true;
        w.put_pending_shares(&pending).unwrap();
        let stale_nonce = pending[0].nonce;
        let newer = rotate(&mut w, 1);
        let turned = w
            .sync_handle(
                &mut s2,
                ServerMsg::EnvelopeStale {
                    to: Fixed(bia.account().0),
                    nonce: stale_nonce,
                    key_version: newer,
                    member: true,
                },
            )
            .unwrap();
        assert_eq!(folds(&turned), 1, "{turned:?}");
        assert_eq!(envelopes(&turned), 0, "the envelope went before the fold");
        let resealed = w.pending_shares().unwrap();
        assert_eq!(resealed[0].key_version, newer);
        assert!(resealed[0].fold && resealed[0].granted);
        let waiting = w.sync_poll(&mut s2).unwrap();
        assert_eq!(folds(&waiting) + envelopes(&waiting), 0, "{waiting:?}");
        let delivered = w
            .sync_handle(&mut s2, ServerMsg::Compacted { doc, seq: 3 })
            .unwrap();
        assert_eq!(envelopes(&delivered), 1, "{delivered:?}");
        assert_eq!(grants(&delivered), 0, "{delivered:?}");
        assert!(!w.pending_shares().unwrap()[0].fold);

        // Shared again before the server confirmed that envelope (`Sent`):
        // the grant let her in, but the keys may not have reached her yet,
        // so the new invite, which leaves older keys out, folds again.
        let early = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        assert_eq!(folds(&early), 1, "{early:?}");
        assert_eq!(grants(&early), 0, "{early:?}");
        let first = w.pending_shares().unwrap();
        assert!(first[0].fold && !first[0].holds_keys());
        // Only one fold of a note is on its way at a time (the server's
        // answer names no update): shared again before the server folds,
        // the share is refused rather than racing the first fold.
        assert!(w.share_note(&mut s, &note_id, &code, Role::Editor).is_err());
        let folded = w
            .sync_handle(&mut s, ServerMsg::Compacted { doc, seq: 4 })
            .unwrap();
        assert_eq!(grants(&folded), 1, "{folded:?}");
        // Replaced in turn while its grant is on its way, and that grant
        // goes through: the server lists her, but no envelope reached her,
        // so the share still knows she lacks the keys.
        let replaced = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        assert_eq!(folds(&replaced), 1, "{replaced:?}");
        w.sync_handle(
            &mut s2,
            ServerMsg::Granted {
                doc,
                member: Fixed(bia.account().0),
                role: Role::Editor,
                nonce: first[0].nonce,
            },
        )
        .unwrap();
        let after_grant = w.pending_shares().unwrap();
        assert!(after_grant[0].was_member && !after_grant[0].holds_keys());

        // Shared again with Bia once the server let her in (her share is
        // through): she holds the older keys now, no second fold.
        w.put_pending_shares(&[]).unwrap();
        let again = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        assert_eq!(folds(&again), 0, "{again:?}");

        // The note erased while a fold is still owed: nothing is left to
        // fold, so the grant goes as it is (the server answers it) rather
        // than every poll failing on the missing note.
        let mut pending = w.pending_shares().unwrap();
        pending[0].fold = true;
        w.put_pending_shares(&pending).unwrap();
        w.trash_note(&note_id).unwrap();
        w.purge_note(&note_id).unwrap();
        let gone = w.shares_owed(&mut s2).unwrap();
        assert_eq!(folds(&gone), 0, "{gone:?}");
        assert_eq!(grants(&gone), 1, "{gone:?}");
        assert!(!w.pending_shares().unwrap()[0].fold);
    }

    /// Someone who took an invite from an older app (only the newest key)
    /// read the log past the edits under older keys. A later invite that
    /// brings those keys sends the note's log back to the start, on the
    /// next poll and in the vault, so that history is read after all.
    #[test]
    fn older_keys_from_a_later_invite_read_the_log_again() {
        let (_d, mut owner, _other, mut bia, note) = owner_bia_and_note();
        owner.remove_and_rotate(&note.id, &[9; 16]).unwrap();
        let full = invite_payload(&owner, &note.id, &bia, Role::Editor);
        let mut legacy: serde_json::Value = serde_json::from_slice(&full).unwrap();
        assert!(legacy.as_object_mut().unwrap().remove("older").is_some());
        bia.store
            .put_incoming_share(
                1,
                &owner.account().0,
                &serde_json::to_vec(&legacy).unwrap(),
                now_ms(),
            )
            .unwrap();
        bia.accept_share(1).unwrap();
        assert_eq!(bia.store.note_keys(&note.id).unwrap().len(), 1);
        assert!(bia.reread_wanted.is_empty());

        let (doc, _) = bia.note_doc(&note.id).unwrap();
        let mut s = SyncSession::ready_for_tests();
        bia.sync_poll(&mut s).unwrap();
        assert!(s.targets.contains_key(&doc));
        s.caught_up.insert(doc);
        bia.store.advance_cursor(&doc.0, 7).unwrap();
        // Read past: nothing asks for the note again.
        assert!(
            !bia.sync_poll(&mut s)
                .unwrap()
                .iter()
                .any(|m| matches!(m, ClientMsg::Subscribe { .. }))
        );

        let full = invite_payload(&owner, &note.id, &bia, Role::Editor);
        bia.store
            .put_incoming_share(2, &owner.account().0, &full, now_ms())
            .unwrap();
        bia.accept_share(2).unwrap();
        assert_eq!(bia.store.note_keys(&note.id).unwrap().len(), 2);
        assert_eq!(bia.store.cursor(&doc.0).unwrap(), 0);
        let out = bia.sync_poll(&mut s).unwrap();
        assert!(
            out.iter().any(|m| matches!(
                m,
                ClientMsg::Subscribe { docs } if docs.iter().any(|d| d.doc == doc && d.since == 0)
            )),
            "{out:?}"
        );
        assert!(!s.caught_up.contains(&doc));
        assert!(bia.reread_wanted.is_empty());

        // A fill cut short halfway: the cursor already went back, and the
        // retry, with a key still missing, sends it back again.
        let third = tempfile::tempdir().unwrap();
        let mut carla = workspace(&third);
        owner.remove_and_rotate(&note.id, &[8; 16]).unwrap();
        let key3 = owner.note_key(&note.id).unwrap();
        let legacy = {
            let full = owner
                .share_payload(&note.id, &carla.identity.public(), Role::Editor, &key3)
                .unwrap();
            let mut v: serde_json::Value = serde_json::from_slice(&full).unwrap();
            v.as_object_mut().unwrap().remove("older");
            serde_json::to_vec(&v).unwrap()
        };
        carla
            .store
            .put_incoming_share(1, &owner.account().0, &legacy, now_ms())
            .unwrap();
        carla.accept_share(1).unwrap();
        let (cdoc, _) = carla.note_doc(&note.id).unwrap();
        carla.store.advance_cursor(&cdoc.0, 7).unwrap();
        let full = owner
            .share_payload(&note.id, &carla.identity.public(), Role::Editor, &key3)
            .unwrap();
        carla
            .store
            .put_incoming_share(2, &owner.account().0, &full, now_ms())
            .unwrap();
        // The newest older key (2) goes in first; the oldest (1) fails.
        carla
            .store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_key BEFORE INSERT ON note_keys \
                 WHEN NEW.version = 1 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        assert!(carla.accept_share(2).is_err());
        assert_eq!(carla.store.cursor(&cdoc.0).unwrap(), 0);
        carla
            .store
            .run_sql_for_tests("DROP TRIGGER fail_key;")
            .unwrap();
        // A poll in between reads the log past again.
        carla.reread_wanted.clear();
        carla.store.advance_cursor(&cdoc.0, 7).unwrap();
        // The edits that did not open under the newest key alone made the
        // note miss part of its content; read again, it may be whole.
        carla.store.set_note_missing(&note.id).unwrap();
        carla.accept_share(2).unwrap();
        carla.store.clear_note_awaiting(&note.id).unwrap();
        assert!(!carla.store.note_awaiting(&note.id).unwrap());
        assert_eq!(carla.store.note_keys(&note.id).unwrap().len(), 3);
        assert_eq!(carla.store.cursor(&cdoc.0).unwrap(), 0);
        assert!(carla.reread_wanted.contains(&cdoc));

        // An invite that brings nothing new leaves the cursor alone.
        bia.store.advance_cursor(&doc.0, 9).unwrap();
        let again = invite_payload(&owner, &note.id, &bia, Role::Editor);
        bia.store
            .put_incoming_share(3, &owner.account().0, &again, now_ms())
            .unwrap();
        bia.accept_share(3).unwrap();
        assert_eq!(bia.store.cursor(&doc.0).unwrap(), 9);
        assert!(bia.reread_wanted.is_empty());
    }

    /// Taken off a note, a device may ask to follow it again before it is
    /// let back in; the server turns that down. An invite that lets it back
    /// in afterwards, with a newer key, follows the note again, whether the
    /// refusal came before the invite or after it.
    #[test]
    fn a_refused_subscription_is_followed_again_after_an_invite() {
        for refusal_after_invite in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let mut owner = workspace(&d);
            let other = tempfile::tempdir().unwrap();
            let mut bia = workspace(&other);
            let note = owner.create_note(None, NoteKind::Doc).unwrap();
            invite(&owner, &note.id, 1, &bia, Role::Editor);
            bia.accept_share(1).unwrap();
            let (doc, _) = bia.note_doc(&note.id).unwrap();
            let subscribes = |out: &[ClientMsg]| {
                out.iter().any(|m| {
                    matches!(m, ClientMsg::Subscribe { docs } if docs.iter().any(|x| x.doc == doc))
                })
            };
            let mut s = SyncSession::ready_for_tests();
            assert!(subscribes(&bia.sync_poll(&mut s).unwrap()));
            bia.sync_handle(
                &mut s,
                ServerMsg::Subscribed {
                    doc,
                    head: 0,
                    writable: true,
                },
            )
            .unwrap();
            bia.sync_handle(
                &mut s,
                ServerMsg::Revoked {
                    doc,
                    member: bia.account(),
                },
            )
            .unwrap();
            // Taken off: the next poll asks again, and the server says no.
            assert!(subscribes(&bia.sync_poll(&mut s).unwrap()));
            let refusal = ServerMsg::Error {
                code: ErrorCode::Forbidden,
                message: "not allowed on this document".into(),
                doc: Some(doc),
            };
            owner.remove_and_rotate(&note.id, &[9; 16]).unwrap();
            invite(&owner, &note.id, 2, &bia, Role::Editor);
            if refusal_after_invite {
                bia.accept_share(2).unwrap();
                bia.sync_poll(&mut s).unwrap();
                bia.sync_handle(&mut s, refusal).unwrap();
            } else {
                bia.sync_handle(&mut s, refusal).unwrap();
                // Not asked again while nothing changed.
                assert!(!subscribes(&bia.sync_poll(&mut s).unwrap()));
                bia.accept_share(2).unwrap();
            }
            // Expected after a removal: no error to show.
            let errors = s.take_changes().errors;
            assert!(
                errors.is_empty(),
                "refusal after invite {refusal_after_invite}: {errors:?}"
            );
            let out = bia.sync_poll(&mut s).unwrap();
            assert!(
                subscribes(&out),
                "refusal after invite {refusal_after_invite}: {out:?}"
            );
        }
    }

    /// A newer key that arrives with an accepted invite follows a note that
    /// was waiting for it again on the next poll.
    #[test]
    fn an_invite_with_a_newer_key_follows_a_parked_note_again() {
        let (_d, mut owner, _other, mut bia, note) = owner_bia_and_note();
        invite(&owner, &note.id, 1, &bia, Role::Editor);
        bia.accept_share(1).unwrap();
        assert!(!bia.unpark_wanted);
        owner.remove_and_rotate(&note.id, &[9; 16]).unwrap();
        invite(&owner, &note.id, 2, &bia, Role::Editor);

        let (doc, _) = bia.note_doc(&note.id).unwrap();
        let mut s = SyncSession::ready_for_tests();
        bia.sync_poll(&mut s).unwrap();
        s.targets.remove(&doc);
        s.parked.insert(doc);
        assert!(
            !bia.sync_poll(&mut s)
                .unwrap()
                .iter()
                .any(|m| matches!(m, ClientMsg::Subscribe { .. }))
        );
        bia.accept_share(2).unwrap();
        assert_eq!(bia.newest_key_version(&note.id).unwrap(), 2);
        let out = bia.sync_poll(&mut s).unwrap();
        assert!(
            out.iter().any(|m| matches!(
                m,
                ClientMsg::Subscribe { docs } if docs.iter().any(|d| d.doc == doc)
            )),
            "{out:?}"
        );
    }

    /// A move to another server cut short after the new address was saved
    /// (here, the new log fails to start) is finished before any session
    /// on the new server reads or sends anything, and again by the next
    /// call with the same address: the share on its way starts over from
    /// the grant, never kept as granted by the old server.
    #[test]
    fn a_server_move_cut_short_is_finished_before_anything_talks_to_it() {
        const FAIL_SEED: &str = "CREATE TEMP TRIGGER fail_seed BEFORE INSERT ON note_updates \
            BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;";
        for by_call in [true, false] {
            let (_dirs, mut w, _, mut s, _, doc, out) = synced_and_shared_with_bia();
            let bia = grants(&out)[0].0;
            let nonce = grant_nonce(&out);
            granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);

            w.store.run_sql_for_tests(FAIL_SEED).unwrap();
            assert!(w.enable_sync("ws://127.0.0.1:2/v1/sync").is_err());
            assert_eq!(
                w.store.meta("sync_server").unwrap().as_deref(),
                Some(b"ws://127.0.0.1:2/v1/sync".as_slice())
            );
            assert!(w.store.meta(SYNC_MOVING).unwrap().is_some());
            assert!(w.pending_shares().unwrap()[0].granted, "not restarted yet");
            // Nothing talks to the new server while the move cannot finish:
            // not even the answer to its first message.
            let challenge = || ServerMsg::Challenge {
                protocol: PROTOCOL_VERSION,
                server_name: "novo".into(),
                nonce: Fixed([7; 32]),
            };
            assert!(w.sync_handle(&mut SyncSession::new(), challenge()).is_err());
            assert!(w.sync_poll(&mut SyncSession::ready_for_tests()).is_err());
            assert!(w.pending_shares().unwrap()[0].granted);

            w.store.run_sql_for_tests("DROP TRIGGER fail_seed").unwrap();
            if by_call {
                w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
            } else {
                let e = w
                    .sync_handle(&mut SyncSession::new(), challenge())
                    .unwrap_err();
                assert!(e.to_string().contains("connecting again"), "{e}");
            }
            assert!(w.store.meta(SYNC_MOVING).unwrap().is_none(), "{by_call}");
            let pending = w.pending_shares().unwrap();
            assert!(!pending[0].granted, "{by_call}");
            assert_ne!(pending[0].nonce, nonce);
            let (_, out) = reconnect(&mut w);
            assert_eq!(grants(&out), vec![(bia, Some(1))], "{by_call}");
        }
    }

    /// On a new server, a note whose key changed is announced there with
    /// the key we hold before any edit goes, so nothing is sealed under the
    /// first key, which a person removed earlier still holds. A share on
    /// its way starts over from the grant.
    /// An epoch an app from before entrega 8b2 left in the outbox, with its
    /// note id in clear, goes out without it (`pushed_epoch` checks).
    #[test]
    fn an_epoch_queued_before_the_update_leaves_without_its_note_id() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, _doc) = one_edit_acked(&mut w);
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (id, _, kind, data) = w.store.outbox().unwrap().remove(0);
        let old = serde_json::to_vec(&KeyEpoch::from_wire(&data, &note_id).unwrap()).unwrap();
        assert!(old.windows(note_id.len()).any(|b| b == note_id.as_bytes()));
        w.store.drop_outbox(&id).unwrap();
        w.store.put_outbox(&id, &note_id, kind, &old, 0).unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        let (sent, epoch) = pushed_epoch_of(&out, &note_id).expect("the epoch goes");
        assert_eq!(sent, id);
        assert_eq!(epoch, KeyEpoch::from_wire(&old, &note_id).unwrap());
    }

    #[test]
    fn a_new_server_hears_the_newest_key_before_any_edit() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let other = tempfile::tempdir().unwrap();
        let bia_ws = workspace(&other);
        let code = share_code(&bia_ws.identity.public());
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (e, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(&mut s, ack(doc, e, 2)).unwrap();
        w.sync_handle(
            &mut s,
            ServerMsg::Revoked {
                doc,
                member: Fixed([9; 16]),
            },
        )
        .unwrap();
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);

        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        let pending = w.pending_shares().unwrap();
        assert_eq!(pending.len(), 1);
        assert!(!pending[0].granted);
        assert_ne!(pending[0].nonce, nonce);

        let (mut s, out) = reconnect(&mut w);
        assert_eq!(grants(&out), vec![(bia, Some(2))]);
        let (e, epoch) = pushed_epoch_of(&out, &note_id).expect("the key we hold is announced");
        assert_eq!(epoch.version, 2);
        assert!(epoch.key_for(&bia_ws.identity).unwrap().is_some());
        // The epoch goes before the grant that names its key.
        let at = |f: &dyn Fn(&ClientMsg) -> bool| out.iter().position(f).unwrap();
        assert!(
            at(&|m| matches!(
                m,
                ClientMsg::Push {
                    kind: ItemKind::KeyEpoch,
                    ..
                }
            )) < at(&|m| matches!(m, ClientMsg::Grant { .. }))
        );
        w.sync_handle(
            &mut s,
            ServerMsg::Subscribed {
                doc,
                head: 0,
                writable: true,
            },
        )
        .unwrap();
        assert!(
            edits(&w.sync_poll(&mut s).unwrap(), doc).is_empty(),
            "edits wait behind it"
        );
        let out = w.sync_handle(&mut s, ack(doc, e, 1)).unwrap();
        let sent = edits(&out, doc);
        assert!(!sent.is_empty());
        assert!(sent.iter().all(|(_, v)| *v == 2), "{sent:?}");
    }

    /// CodeRabbit on PR 88: a new server hears again the key a note
    /// already uses, with history under it; the epoch carries only the
    /// marks the note held from that key on, so that history, unsigned or
    /// signed with Ed25519 alone, is not refused by those who read it.
    #[test]
    fn a_key_announced_again_carries_only_the_marks_the_note_had() {
        for (signed, pq) in [(false, false), (true, false), (true, true)] {
            let d = tempfile::tempdir().unwrap();
            let mut w = workspace(&d);
            let (note_id, _) = on_its_second_key(&mut w);
            // As a note from before signed edits, or before both signatures.
            forget_marks(
                &w,
                &note_id,
                &[crate::edits::SIGNED_FROM, crate::edits::EDITS_PQ_FROM],
            );
            if signed {
                w.lower_signed_from(&note_id, 2).unwrap();
            }
            if pq {
                w.lower_edits_pq_from(&note_id, 2).unwrap();
            }
            w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
            let (_, out) = reconnect(&mut w);
            let (_, epoch) = pushed_epoch_of(&out, &note_id).expect("the key is announced");
            assert_eq!(
                (epoch.version, epoch.signed, epoch.edits_pq),
                (2, signed, pq)
            );
        }
    }

    /// Two key changes of ours queued at once (2, then 3): the manifest,
    /// which this account's other devices read, gets each key only once
    /// the server stored its epoch. A change to the note while both wait
    /// (here a pin) publishes neither; the Ack for 2 publishes 2, not 3.
    #[test]
    fn the_manifest_holds_only_keys_the_server_confirmed() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        w.remove_and_rotate(&note_id, &[8; 16]).unwrap();
        assert_eq!(w.newest_key_version(&note_id).unwrap(), 3);
        w.set_pinned(&note_id, true).unwrap();
        assert_eq!(manifest_key_version(&w, &note_id), 1, "neither yet");
        let later_keys = |w: &Workspace| {
            let n = w
                .manifest
                .notes()
                .into_iter()
                .find(|n| n.id == note_id)
                .unwrap();
            n.old_keys
                .iter()
                .filter(|k| serde_json::from_str::<WrappedNoteKey>(k).unwrap().version > 1)
                .count()
        };
        assert_eq!(later_keys(&w), 0, "nor among the old keys");
        let (e2, epoch) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        assert_eq!(epoch.version, 2);
        let out = w.sync_handle(&mut s, ack(doc, e2, 2)).unwrap();
        assert_eq!(manifest_key_version(&w, &note_id), 2, "2, not 3");
        assert_eq!(later_keys(&w), 0);
        let (e3, epoch) = pushed_epoch(&out).unwrap();
        assert_eq!(epoch.version, 3);
        w.sync_handle(&mut s, ack(doc, e3, 3)).unwrap();
        assert_eq!(manifest_key_version(&w, &note_id), 3);
    }

    /// After a move to another server, the key a note already uses is
    /// announced there. If that server turns the announcement back (it
    /// already holds that version), the key stays: it is not a key change
    /// on its way, it is the note's key, with edits sealed under it.
    #[test]
    fn a_refused_announcement_of_a_key_held_keeps_it() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (note_id, doc) = on_its_second_key(&mut w);
        let key = w.note_key_version(&note_id, 2).unwrap();

        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        // While the announcement waits, the manifest keeps the key in use.
        assert_eq!(manifest_key_version(&w, &note_id), 2);
        let (mut s, out) = reconnect(&mut w);
        let (announced, epoch) = pushed_epoch(&out).expect("the key we hold is announced");
        assert_eq!(epoch.version, 2);
        w.sync_handle(
            &mut s,
            ServerMsg::EpochStale {
                doc,
                update: Fixed(announced),
                key_version: 2,
            },
        )
        .unwrap();
        assert_eq!(w.note_key_version(&note_id, 2).unwrap(), key);
        assert_eq!(w.newest_key_version(&note_id).unwrap(), 2);
        assert_eq!(w.store.note(&note_id).unwrap().key_version, 2);
        assert_eq!(manifest_key_version(&w, &note_id), 2);
        assert!(
            w.store
                .meta(&format!("{EPOCH_REUSED}{note_id}"))
                .unwrap()
                .is_none()
        );
    }

    /// A share whose envelope the server turned back for a newer key, made
    /// on another device of ours, is sealed again only once that key's
    /// epoch is read here, not as soon as the key arrives through the
    /// manifest: the epoch may leave the person out, and then the share
    /// goes with no key handed over. A new share waits the same way.
    #[test]
    fn a_share_waits_for_its_key_epoch_to_be_read() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (bia_ws, carol_ws) = (workspace(&b), workspace(&c));
        let carol = share_code(&carol_ws.identity.public());
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let out = share_as_editor(&mut w, &mut s, &note_id, &bia_ws);
        let bia = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);
        // The other device took Bia off with key 2 before her envelope got
        // there; its Revoke has not reached us, so she is still a member.
        let (winner, winner_key) = rival_epoch(&w, &note_id, &[w.identity.public()]);
        w.sync_handle(
            &mut s,
            ServerMsg::EnvelopeStale {
                to: bia,
                nonce,
                key_version: 2,
                member: true,
            },
        )
        .unwrap();
        // Key 2 arrives through the manifest first: nothing is sealed yet.
        w.store_note_key(&note_id, &winner_key).unwrap();
        assert!(envelopes(&w.sync_poll(&mut s).unwrap()).is_empty(), "waits");
        let (_, out) = reconnect(&mut w);
        assert!(envelopes(&out).is_empty(), "{out:?}");
        let (mut s, _) = reconnect(&mut w);
        w.sync_poll(&mut s).unwrap();
        manifest_caught_up(&mut w, &mut s);
        let err = w
            .share_note(&mut s, &note_id, &carol, Role::Editor)
            .unwrap_err()
            .to_string();
        assert!(err.contains("still on its way"), "{err}");
        // The epoch is read: it left Bia out, so her share goes, unsent.
        let out = w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        assert!(envelopes(&out).is_empty(), "{out:?}");
        assert!(envelopes(&w.sync_poll(&mut s).unwrap()).is_empty());
        assert!(w.pending_shares().unwrap().is_empty());
        assert!(
            !w.store
                .members(&note_id)
                .unwrap()
                .iter()
                .any(|(a, _)| *a == bia.0)
        );
        // Now a new share goes, under key 2.
        let out = w
            .share_note(&mut s, &note_id, &carol, Role::Editor)
            .unwrap();
        assert_eq!(grants(&out)[0].1, Some(2));
    }

    /// A share made under the first key, still waiting for its grant when
    /// the key changed and the vault moved to another server, goes to the
    /// new server sealed under the key announced there, so it is not
    /// turned back and lost.
    #[test]
    fn a_share_on_its_way_moves_to_the_new_server_under_the_newest_key() {
        let (_dirs, mut w, bia_ws, mut s, note_id, doc, out) = synced_and_shared_with_bia();
        let bia = grants(&out)[0].0;
        assert_eq!(grants(&out)[0].1, Some(1));
        // The key changes (someone else removed) before the grant's answer.
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (e, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(&mut s, ack(doc, e, 2)).unwrap();

        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        let pending = w.pending_shares().unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].key_version, 2);
        let (_, opened, _, _) = bia_ws
            .open_payload(&w.account().0, &pending[0].payload)
            .unwrap();
        assert_eq!(
            opened,
            w.note_key_version(&note_id, 2).unwrap(),
            "sealed under the key announced there"
        );
        let (_, out) = reconnect(&mut w);
        assert_eq!(grants(&out), vec![(bia, Some(2))]);
    }

    /// A share on its way under key 1 when a removal of someone else
    /// queues key 2: on a new connection, here or on a new server, its
    /// grant waits behind that key change, which the server will store
    /// first, and then goes sealed under key 2, so it is not turned back
    /// and the person, whom key 2 already names, keeps the note.
    #[test]
    fn a_share_waits_behind_a_queued_key_change_and_goes_under_its_key() {
        for moved in [false, true] {
            let (_dirs, mut w, bia_ws, _, note_id, doc, out) = synced_and_shared_with_bia();
            let bia = grants(&out)[0].0;
            let old_nonce = grant_nonce(&out);
            w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
            if moved {
                w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
            }

            let (mut s, out) = reconnect(&mut w);
            let (e, epoch) = pushed_epoch_of(&out, &note_id).expect("the key change goes");
            assert_eq!(epoch.version, 2);
            assert!(epoch.key_for(&bia_ws.identity).unwrap().is_some());
            assert!(grants(&out).is_empty(), "{moved}: the grant waits");
            assert!(grants(&w.sync_poll(&mut s).unwrap()).is_empty(), "{moved}");

            // Stored: the grant goes, sealed under key 2.
            let out = w.sync_handle(&mut s, ack(doc, e, 2)).unwrap();
            assert_eq!(grants(&out), vec![(bia, Some(2))], "{moved}");
            let pending = w.pending_shares().unwrap();
            assert_eq!(pending[0].key_version, 2);
            assert_ne!(pending[0].nonce, old_nonce);
            let (_, opened, _, _) = bia_ws
                .open_payload(&w.account().0, &pending[0].payload)
                .unwrap();
            assert_eq!(opened, w.note_key_version(&note_id, 2).unwrap());
            // Once, not on every poll.
            assert!(grants(&w.sync_poll(&mut s).unwrap()).is_empty());
            let nonce = pending[0].nonce;
            let out = granted(&mut w, &mut s, doc, bia, Role::Editor, nonce);
            assert_eq!(envelopes(&out), vec![bia], "{moved}");
        }
    }

    /// The same share, when our key change is turned back for another
    /// device's: the grant waits for the winner's epoch and the key change
    /// made again on top of it, and goes under that key, or not at all if
    /// the winner left the person out (they leave the list, with a word).
    #[test]
    fn a_share_behind_a_key_change_that_lost_follows_the_winner() {
        for kept_by_winner in [true, false] {
            let d = tempfile::tempdir().unwrap();
            let mut w = workspace(&d);
            let other = tempfile::tempdir().unwrap();
            let bia_ws = workspace(&other);
            let bia_id = bia_ws.identity.public();
            let (mut s, note_id, doc) = one_edit_acked(&mut w);
            let out = w
                .share_note(&mut s, &note_id, &share_code(&bia_id), Role::Editor)
                .unwrap();
            let bia = grants(&out)[0].0;
            let to: Vec<PublicIdentity> = if kept_by_winner {
                vec![w.identity.public(), bia_id]
            } else {
                vec![w.identity.public()]
            };
            let (winner, _) = rival_epoch(&w, &note_id, &to);
            w.remove_and_rotate(&note_id, &[9; 16]).unwrap();

            let (mut s, out) = reconnect(&mut w);
            let (ours, _) = pushed_epoch(&out).unwrap();
            assert!(grants(&out).is_empty());
            let out = w
                .sync_handle(
                    &mut s,
                    ServerMsg::EpochStale {
                        doc,
                        update: Fixed(ours),
                        key_version: 2,
                    },
                )
                .unwrap();
            assert!(
                grants(&out).is_empty(),
                "the winner's epoch is not read yet"
            );
            let out = w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
            assert!(grants(&out).is_empty(), "{kept_by_winner}");
            if !kept_by_winner {
                assert!(w.pending_shares().unwrap().is_empty());
                assert!(w.store.members(&note_id).unwrap().is_empty());
                continue;
            }
            // The removal changes the key again, to 3; the grant waits
            // for it and then goes under it.
            let (again, epoch) = pushed_epoch_of(&out, &note_id).expect("the key changes again");
            assert_eq!(epoch.version, 3);
            assert!(epoch.key_for(&bia_ws.identity).unwrap().is_some());
            let out = w.sync_handle(&mut s, ack(doc, again, 3)).unwrap();
            assert_eq!(grants(&out), vec![(bia, Some(3))]);
        }
    }

    /// Removals waiting on key 2 whose epoch is read while the manifest
    /// already brought key 3, not read yet: the poll goes on (it is not
    /// stopped by a key change that must wait), and the key changes again
    /// once key 3's epoch is read, leaving the person out.
    #[test]
    fn a_waiting_removal_does_not_stop_the_poll_while_a_newer_epoch_is_unread() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_ws = workspace(&other);
        let bia_id = bia_ws.identity.public();
        let bia = account_of(&bia_id);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.store
            .add_member_with_role(&note_id, &bia.0, &share_code(&bia_id), "editor")
            .unwrap();
        let (winner, winner_key) = rival_epoch(&w, &note_id, &[w.identity.public(), bia_id]);
        w.remove_and_rotate(&note_id, &bia.0).unwrap();
        let (ours, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(
            &mut s,
            ServerMsg::EpochStale {
                doc,
                update: Fixed(ours),
                key_version: 2,
            },
        )
        .unwrap();
        // Key 3, made on the other device on top of the winner, comes
        // through the manifest before its epoch.
        let third = winner_key.rotate().unwrap();
        w.store_note_key(&note_id, &third).unwrap();
        let out = w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        assert!(
            pushed_epoch(&out).is_none(),
            "key 3's epoch is not read yet"
        );
        w.set_note_text(&note_id, "outra linha").unwrap();
        w.sync_poll(&mut s).expect("the poll goes on");

        let next = KeyEpoch::create(
            &w.identity,
            &note_id,
            &winner_key,
            &third,
            &[w.identity.public().into(), bia_id.into()],
        )
        .unwrap();
        let out = w.sync_handle(&mut s, epoch_item(doc, 3, &next)).unwrap();
        let (_, again) = pushed_epoch(&out).expect("the key changes again");
        assert_eq!(again.version, 4);
        assert!(again.key_for(&bia_ws.identity).unwrap().is_none());
    }

    /// A share to someone, replaced by another before the server answered
    /// the first: when the first is granted and the second turned back,
    /// they stay with the role the server granted, not off the list.
    #[test]
    fn a_granted_share_that_was_replaced_survives_the_replacement_refused() {
        let (_dirs, mut w, mut s, note_id, doc, first_out, second_out) = shared_then_replaced();
        let bia = grants(&first_out)[0].0;
        let out = granted(
            &mut w,
            &mut s,
            doc,
            bia,
            Role::Reader,
            grant_nonce(&first_out),
        );
        assert!(
            envelopes(&out).is_empty(),
            "the replacement hands the key over"
        );
        w.sync_handle(
            &mut s,
            ServerMsg::GrantStale {
                doc,
                member: bia,
                key_version: 2,
                nonce: grant_nonce(&second_out),
                member_role: Some(Role::Reader),
            },
        )
        .unwrap();
        let roles = w.store.members_with_roles(&note_id).unwrap();
        assert_eq!(roles.len(), 1);
        assert_eq!(roles[0].0, bia.0);
        assert_eq!(roles[0].2, "reader");
        assert!(w.pending_shares().unwrap().is_empty());
    }

    /// The same two shares, the replaced one still unanswered when the
    /// connection drops: a new connection asks the server about it again,
    /// before the replacement, and both answers count.
    #[test]
    fn a_replaced_grant_unanswered_is_asked_again_on_a_new_connection() {
        let (_dirs, mut w, _, _, doc, first_out, second_out) = shared_then_replaced();
        let bia = grants(&first_out)[0].0;
        let (mut s, out) = reconnect(&mut w);
        let nonces: Vec<u64> = out
            .iter()
            .filter_map(|m| match m {
                ClientMsg::Grant { nonce, .. } => Some(*nonce),
                _ => None,
            })
            .collect();
        assert_eq!(
            nonces,
            vec![grant_nonce(&first_out), grant_nonce(&second_out)]
        );
        granted(&mut w, &mut s, doc, bia, Role::Reader, nonces[0]);
        let out = granted(&mut w, &mut s, doc, bia, Role::Editor, nonces[1]);
        assert_eq!(envelopes(&out), vec![bia]);
        assert!(w.pending_shares().unwrap()[0].superseded.is_empty());
    }

    /// The same two shares, the first granted but its reply lost with the
    /// connection, and another device changes the key (keeping them) before
    /// this one reconnects: both retries are turned back as stale, and the
    /// server says they hold the first role. They stay on the list with it.
    #[test]
    fn a_granted_share_whose_reply_was_lost_survives_both_retries_refused() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let first_out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&first_out)[0].0;
        let (mut s, out) = reconnect(&mut w);
        let nonces: Vec<u64> = out
            .iter()
            .filter_map(|m| match m {
                ClientMsg::Grant { nonce, .. } => Some(*nonce),
                _ => None,
            })
            .collect();
        assert_eq!(nonces.len(), 2);
        for nonce in nonces {
            w.sync_handle(
                &mut s,
                ServerMsg::GrantStale {
                    doc,
                    member: bia,
                    key_version: 2,
                    nonce,
                    member_role: Some(Role::Reader),
                },
            )
            .unwrap();
        }
        let roles = w.store.members_with_roles(&note_id).unwrap();
        assert_eq!(roles.len(), 1);
        assert_eq!(roles[0].0, bia.0);
        assert_eq!(roles[0].2, "reader");
        assert!(w.pending_shares().unwrap().is_empty());
    }

    /// The replaced grant's retry is turned back while they still hold it,
    /// then a removal on another device goes through before the
    /// replacement's retry is turned back: the last answer counts, and they
    /// leave our list.
    #[test]
    fn a_removal_between_two_refused_retries_takes_them_off() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let first_out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&first_out)[0].0;
        let (mut s, out) = reconnect(&mut w);
        let nonces: Vec<u64> = out
            .iter()
            .filter_map(|m| match m {
                ClientMsg::Grant { nonce, .. } => Some(*nonce),
                _ => None,
            })
            .collect();
        assert_eq!(nonces.len(), 2);
        for (nonce, member_role) in nonces.into_iter().zip([Some(Role::Reader), None]) {
            w.sync_handle(
                &mut s,
                ServerMsg::GrantStale {
                    doc,
                    member: bia,
                    key_version: 2,
                    nonce,
                    member_role,
                },
            )
            .unwrap();
        }
        assert!(
            !w.store
                .members(&note_id)
                .unwrap()
                .iter()
                .any(|(a, _)| *a == bia.0)
        );
        assert!(w.pending_shares().unwrap().is_empty());
    }

    /// A share to someone not yet a member turned back while the server
    /// says they hold no role: they are left off, as before.
    #[test]
    fn a_refused_share_the_server_says_left_no_role_leaves_them_off() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&out)[0].0;
        w.sync_handle(
            &mut s,
            ServerMsg::GrantStale {
                doc,
                member: bia,
                key_version: 2,
                nonce: grant_nonce(&out),
                member_role: None,
            },
        )
        .unwrap();
        assert!(w.store.members(&note_id).unwrap().is_empty());
        assert!(w.pending_shares().unwrap().is_empty());
    }

    /// Two shares to someone who is not a member, one after the other,
    /// both turned back: they are left off, not kept with the role the
    /// first share wrote down before the server answered it.
    #[test]
    fn two_refused_shares_to_a_newcomer_leave_them_off() {
        let (_dirs, mut w, mut s, note_id, doc, code) = edit_acked_and_someone();
        let first_out = w.share_note(&mut s, &note_id, &code, Role::Reader).unwrap();
        let second_out = w.share_note(&mut s, &note_id, &code, Role::Editor).unwrap();
        let bia = grants(&first_out)[0].0;
        for out in [&first_out, &second_out] {
            w.sync_handle(
                &mut s,
                ServerMsg::GrantStale {
                    doc,
                    member: bia,
                    key_version: 2,
                    nonce: grant_nonce(out),
                    member_role: None,
                },
            )
            .unwrap();
        }
        assert!(w.pending_shares().unwrap().is_empty());
        assert!(
            !w.store
                .members(&note_id)
                .unwrap()
                .iter()
                .any(|(a, _)| *a == bia.0)
        );
    }

    /// Brings `w`'s note to key 2 (a removal of someone else, stored) and
    /// moves the vault to another server without the new server's answer to
    /// the announcement of key 2. Returns the note, its doc and the key.
    fn key_two_then_moved(w: &mut Workspace) -> (String, DocId, NoteKey) {
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let (mut s, note_id, doc, first) = one_edit_on_its_way(w);
        w.sync_handle(&mut s, ack(doc, first, 1)).unwrap();
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (e, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(&mut s, ack(doc, e, 2)).unwrap();
        let key = w.note_key_version(&note_id, 2).unwrap();
        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        let (_, out) = reconnect(w);
        assert_eq!(pushed_epoch(&out).expect("announced").1.version, 2);
        (note_id, doc, key)
    }

    /// The announcement of a key we hold is turned back by the server it
    /// went to; the key stays, and so does the manifest's copy.
    fn refusal_keeps_the_key(w: &mut Workspace, note_id: &str, doc: DocId, key: &NoteKey) {
        let (mut s, out) = reconnect(w);
        let (announced, epoch) = pushed_epoch(&out).expect("still announced");
        assert_eq!(epoch.version, 2);
        w.sync_handle(
            &mut s,
            ServerMsg::EpochStale {
                doc,
                update: Fixed(announced),
                key_version: 2,
            },
        )
        .unwrap();
        assert_eq!(&w.note_key_version(note_id, 2).unwrap(), key);
        assert_eq!(w.store.note(note_id).unwrap().key_version, 2);
        assert_eq!(manifest_key_version(w, note_id), 2);
    }

    /// The vault moves to another server and back before the first one
    /// answered the announcement of a key we hold: the announcement still
    /// queued goes to the server we came back to, and a refusal there keeps
    /// the key in use.
    #[test]
    fn moving_back_before_the_announcement_is_stored_keeps_the_key() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (note_id, doc, key) = key_two_then_moved(&mut w);
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        assert!(!w.reused_epochs(&note_id).unwrap().is_empty());
        refusal_keeps_the_key(&mut w, &note_id, doc, &key);
    }

    /// The app stops while handling the new server's Ack of an announcement,
    /// before the epoch leaves the outbox, and the vault moves back to the
    /// first server: the mark is still there with its epoch, so a refusal
    /// there keeps the key in use.
    #[test]
    fn a_stop_while_storing_the_announcement_ack_keeps_the_mark() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (note_id, doc, key) = key_two_then_moved(&mut w);
        let (mut s, out) = reconnect(&mut w);
        let (announced, _) = pushed_epoch(&out).expect("announced");
        w.store
            .run_sql_for_tests(
                "CREATE TRIGGER stop_here BEFORE DELETE ON outbox \
                 BEGIN SELECT RAISE(ABORT, 'stopped'); END;",
            )
            .unwrap();
        assert!(w.sync_handle(&mut s, ack(doc, announced, 3)).is_err());
        w.store
            .run_sql_for_tests("DROP TRIGGER stop_here;")
            .unwrap();
        assert!(w.reused_epochs(&note_id).unwrap().contains(&announced));
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        refusal_keeps_the_key(&mut w, &note_id, doc, &key);
    }

    /// A move cut short and finished again (forgetting the old server's
    /// state once more) keeps the mark of an announcement still queued.
    #[test]
    fn a_move_finished_again_keeps_the_announcement_mark() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (note_id, doc, key) = key_two_then_moved(&mut w);
        w.store.set_meta(SYNC_MOVING, b"1").unwrap();
        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        assert!(w.store.meta(SYNC_MOVING).unwrap().is_none());
        assert!(!w.reused_epochs(&note_id).unwrap().is_empty());
        refusal_keeps_the_key(&mut w, &note_id, doc, &key);
    }

    /// Key 2 of our note, made on another device of ours that took Bia
    /// off, reached this device through the manifest before its epoch did,
    /// and the vault moves to another server. The new server will never
    /// show that epoch, so Bia leaves the list before the key is announced
    /// there (fail closed), her share on its way goes with her, and the
    /// person is told at the next connection. Carol, shared with after key
    /// 2, stays.
    #[test]
    fn a_move_with_an_unread_epoch_takes_off_whoever_it_may_have_left_out() {
        unread_epoch_leaves_out(|w| w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap());
    }

    /// The same when the server comes back from a backup: its log may no
    /// longer show that epoch, and key 2 is announced there again
    /// (CodeRabbit on PR 100).
    #[test]
    fn a_restore_with_an_unread_epoch_takes_off_whoever_it_may_have_left_out() {
        unread_epoch_leaves_out(|w| {
            assert!(welcomed(w, Some(Fixed([1; 16]))).1.is_ok());
            assert!(welcomed(w, Some(Fixed([2; 16]))).1.is_err(), "restored");
        });
    }

    /// Key 2 of our note, without Bia, reaches this device by the manifest
    /// before its epoch; Carol is listed from key 2. After `leave` (the
    /// server's state forgotten), Bia is off with her share, Carol stays,
    /// key 2 is announced to Carol alone, and the person is told once.
    fn unread_epoch_leaves_out(leave: impl FnOnce(&mut Workspace)) {
        let d = tempfile::tempdir().unwrap();
        let mut w = synced_workspace(&d);
        let (b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (bia_ws, carol_ws) = (workspace(&b), workspace(&c));
        let (bia_id, carol_id) = (bia_ws.identity.public(), carol_ws.identity.public());
        let (mut s, note_id, _) = one_edit_acked(&mut w);
        let out = w
            .share_note(&mut s, &note_id, &share_code(&bia_id), Role::Editor)
            .unwrap();
        let bia = grants(&out)[0].0;
        // The other device's key 2, without Bia, arrives by the manifest.
        let (_, winner_key) = rival_epoch(&w, &note_id, &[w.identity.public()]);
        w.store_note_key(&note_id, &winner_key).unwrap();
        // Carol came after key 2 (the share helper would wait for the
        // epoch; she is listed as of key 2 directly).
        let carol = account_of(&carol_id);
        w.store
            .add_member_since(&note_id, &carol.0, &share_code(&carol_id), "editor", 2)
            .unwrap();
        assert_eq!(w.pending_shares().unwrap().len(), 1);

        leave(&mut w);
        let members: Vec<[u8; 16]> = w
            .store
            .members(&note_id)
            .unwrap()
            .into_iter()
            .map(|(a, _)| a)
            .collect();
        assert!(!members.contains(&bia.0), "{members:?}");
        assert!(members.contains(&carol.0), "{members:?}");
        assert!(
            w.pending_shares()
                .unwrap()
                .iter()
                .all(|p| p.member != bia.0)
        );
        let (s, out) = reconnect(&mut w);
        let (_, epoch) = pushed_epoch_of(&out, &note_id).expect("key 2 is announced");
        assert_eq!(epoch.version, 2);
        assert!(
            epoch.key_for(&bia_ws.identity).unwrap().is_none(),
            "left out"
        );
        assert!(epoch.key_for(&carol_ws.identity).unwrap().is_some());
        assert!(grants(&out).iter().all(|g| g.0 != bia), "{out:?}");
        assert_eq!(s.changes.errors.len(), 1, "{:?}", s.changes.errors);
        assert!(s.changes.errors[0].contains("took people off"));
        // Told once.
        let (s, _) = reconnect(&mut w);
        assert!(s.changes.errors.is_empty(), "{:?}", s.changes.errors);
    }

    /// A key step announced again (after a restore, or on a new server)
    /// goes only to the members who held that key: Carol, shared with at
    /// key 3, gets no key 2 and so no history written before she joined,
    /// while Bia, there from the start, does; both get key 3 (local review
    /// of v0.9.67).
    #[test]
    fn a_step_announced_again_skips_members_who_came_later() {
        let d = tempfile::tempdir().unwrap();
        let mut w = synced_workspace(&d);
        let ((_b, bia_ws), (_c, carol_ws)) = (someone_else(), someone_else());
        let (bia_id, carol_id) = (bia_ws.identity.public(), carol_ws.identity.public());
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        rotations_acked(
            &mut w,
            &mut s,
            &note_id,
            doc,
            &[([9u8; 16], 2), ([8u8; 16], 3)],
        );
        let newest = w.newest_key_version(&note_id).unwrap();
        assert!(newest >= 3, "{newest}");
        let carol = account_of(&carol_id);
        w.store
            .add_member_since(&note_id, &carol.0, &share_code(&carol_id), "editor", newest)
            .unwrap();
        let step = |w: &Workspace, version| {
            let wire = w.reannounce_epoch(&note_id, version).unwrap().unwrap();
            KeyEpoch::from_wire(&wire, &note_id).unwrap()
        };
        let before = step(&w, newest - 1);
        assert!(before.key_for(&bia_ws.identity).unwrap().is_some());
        assert!(
            before.key_for(&carol_ws.identity).unwrap().is_none(),
            "came later"
        );
        let last = step(&w, newest);
        assert!(last.key_for(&bia_ws.identity).unwrap().is_some());
        assert!(last.key_for(&carol_ws.identity).unwrap().is_some());
    }

    /// Sharing a note again with someone taken off it forgets the removal,
    /// so a server that comes back from a backup is not told to take them
    /// off again (local review of v0.9.67), once the grant went through.
    #[test]
    fn sharing_again_forgets_the_removal() {
        let d = tempfile::tempdir().unwrap();
        let mut w = synced_workspace(&d);
        let (_other, bia_ws) = someone_else();
        let bia_id = bia_ws.identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let bia = account_of(&bia_id);
        w.removal_confirmed(doc, bia).unwrap();
        let removals = |w: &Workspace| {
            w.store
                .meta_prefixed("restore_done:removal:")
                .unwrap()
                .len()
        };
        assert_eq!(removals(&w), 1);
        // A share turned back (another device of ours took them off
        // meanwhile) leaves the removal kept (CodeRabbit on PR 100).
        let out = w
            .share_note(&mut s, &note_id, &share_code(&bia_id), Role::Editor)
            .unwrap();
        assert_eq!(removals(&w), 1, "kept while the grant is on its way");
        w.sync_handle(
            &mut s,
            ServerMsg::GrantStale {
                doc,
                member: account_of(&bia_id),
                key_version: 2,
                nonce: grant_nonce(&out),
                member_role: None,
            },
        )
        .unwrap();
        assert_eq!(removals(&w), 1, "a grant turned back undoes nothing");
        // One that goes through forgets it.
        share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        assert_eq!(removals(&w), 0);
    }

    /// A move of a vault whose keys' epochs were all read here takes no one
    /// off and says nothing.
    #[test]
    fn a_move_with_every_epoch_read_keeps_the_members() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let other = tempfile::tempdir().unwrap();
        let bia_id = workspace(&other).identity.public();
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        let bia = share_delivered(&mut w, &mut s, &note_id, doc, &bia_id);
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (e, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(&mut s, ack(doc, e, 2)).unwrap();
        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        assert!(
            w.store
                .members(&note_id)
                .unwrap()
                .iter()
                .any(|(a, _)| *a == bia.0)
        );
        let (s, _) = reconnect(&mut w);
        assert!(s.changes.errors.is_empty(), "{:?}", s.changes.errors);
    }

    /// Finding 15's window, pinned: our removal of Bia changes the key to
    /// 2, but another device of ours, which still listed her, stores its
    /// own key 2 first. Until our change on top of it (key 3) is stored,
    /// Bia holds key 2 and can read what that other device seals under it;
    /// this device seals nothing under key 2 meanwhile (its edits wait
    /// behind key 3) and key 3 leaves her out.
    #[test]
    fn a_removal_that_lost_leaves_a_window_until_the_key_changes_again() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let other = tempfile::tempdir().unwrap();
        let bia_ws = workspace(&other);
        let bia_id = bia_ws.identity.public();
        let bia = account_of(&bia_id);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.store
            .add_member_with_role(&note_id, &bia.0, &share_code(&bia_id), "editor")
            .unwrap();
        let (winner, winner_key) = rival_epoch(&w, &note_id, &[w.identity.public(), bia_id]);
        w.remove_and_rotate(&note_id, &bia.0).unwrap();
        let (ours_id, _) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        w.sync_handle(&mut s, epoch_item(doc, 2, &winner)).unwrap();
        let out = w
            .sync_handle(
                &mut s,
                ServerMsg::EpochStale {
                    doc,
                    update: Fixed(ours_id),
                    key_version: 2,
                },
            )
            .unwrap();
        // The window: the winner's key opens for Bia.
        assert_eq!(
            winner.key_for(&bia_ws.identity).unwrap().unwrap(),
            winner_key
        );
        let (again_id, again) = pushed_epoch(&out).expect("the key changes again");
        assert_eq!(again.version, 3);
        assert!(again.key_for(&bia_ws.identity).unwrap().is_none());
        // An edit made in the window waits for key 3.
        w.set_note_text(&note_id, "no meio da janela").unwrap();
        assert!(edits(&w.sync_poll(&mut s).unwrap(), doc).is_empty());
        let mut sent = edits(&w.sync_handle(&mut s, ack(doc, again_id, 3)).unwrap(), doc);
        sent.extend(edits(&w.sync_poll(&mut s).unwrap(), doc));
        assert!(!sent.is_empty(), "the edit goes once key 3 is stored");
        assert!(sent.iter().all(|(_, v)| *v == 3), "{sent:?}");
    }

    // ---- Signed edits (finding 1 of the threat model) ----

    /// Bia's CRDT bytes: a real edit made on her own device.
    fn edit_by(d: &tempfile::TempDir, text: &str) -> (Workspace, Vec<u8>) {
        let mut w = workspace(d);
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&n.id, text).unwrap();
        let bytes = w.doc(&n.id).unwrap().export_all().unwrap();
        (w, bytes)
    }

    fn one_update(doc: DocId, seq: u64, blob: Vec<u8>) -> ServerMsg {
        ServerMsg::Updates {
            doc,
            items: vec![Item {
                seq,
                data: ByteBuf::from(blob),
                kind: ItemKind::Data,
            }],
            live: true,
        }
    }

    /// The pushed data of every edit in `out`.
    fn pushed_data(out: &[ClientMsg], doc: DocId) -> Vec<Vec<u8>> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::Push {
                    doc: d,
                    data,
                    kind: ItemKind::Data,
                    ..
                } if *d == doc => Some(data.to_vec()),
                _ => None,
            })
            .collect()
    }

    /// An edit by `editor` on key 1 of `note_id`, signed with both keys,
    /// under a hybrid pass from `owner` that vouches for `vouched` as the
    /// editor's ML-DSA key.
    fn hybrid_edit(
        owner: &qn_crypto::Identity,
        editor: &qn_crypto::Identity,
        note_id: &str,
        id: [u8; 16],
        vouched: &qn_crypto::DsaKey,
        data: &[u8],
    ) -> Vec<u8> {
        let pass =
            EditorPass::issue_hybrid(owner, note_id, 1, &editor.public(), Some(vouched)).unwrap();
        sign_edit_hybrid(editor, note_id, 1, &Fixed(id), Some(&pass), data).unwrap()
    }

    /// Clears the marks of where `note_id` starts taking only signed edits
    /// (`keys` among `SIGNED_FROM` and `EDITS_PQ_FROM`), as a vault from an
    /// older version has them.
    fn forget_marks(w: &Workspace, note_id: &str, keys: &[&str]) {
        let list: Vec<String> = keys.iter().map(|k| format!("'{k}{note_id}'")).collect();
        w.store
            .run_sql_for_tests(&format!(
                "DELETE FROM meta WHERE key IN ({});",
                list.join(", ")
            ))
            .unwrap();
    }

    /// A note of `w`'s with one edit the server took, shared with `who`
    /// and the invite delivered.
    fn shared_with(w: &mut Workspace, who: &PublicIdentity) -> (SyncSession, String, DocId) {
        let (mut s, note_id, doc) = one_edit_acked(w);
        share_delivered(w, &mut s, &note_id, doc, who);
        (s, note_id, doc)
    }

    /// The next sync moves `note_id` to a new key marked for edits signed
    /// with both keys; once the server takes it, no second move follows.
    /// Returns the new epoch.
    fn moves_once_to_a_pq_key(
        w: &mut Workspace,
        s: &mut SyncSession,
        note_id: &str,
        doc: DocId,
    ) -> KeyEpoch {
        let (eid, epoch) =
            pushed_epoch_of(&w.sync_poll(s).unwrap(), note_id).expect("moved to a new key");
        assert!(epoch.signed && epoch.edits_pq);
        // The server's seq for it: the note's one edit took 1.
        w.sync_handle(s, ack(doc, eid, 2)).unwrap();
        assert!(pushed_epoch(&w.sync_poll(s).unwrap()).is_none());
        epoch
    }

    /// Changes that reuse the ids of changes held here and differ by more
    /// than a scrub (characters turned into others) are not merged:
    /// that note alone stops, parked with its cursor kept so it is read
    /// again later, and the rest of the sync goes on.
    #[test]
    fn an_update_that_does_not_match_the_copy_here_parks_only_its_note() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.set_note_text(&note_id, "Plano unico").unwrap();
        let held = loro::LoroDoc::new();
        held.import(&w.doc(&note_id).unwrap().export_all().unwrap())
            .unwrap();
        let json = held
            .export_json_updates_without_peer_compression(
                &loro::VersionVector::default(),
                &held.oplog_vv(),
            )
            .unwrap();
        let text =
            serde_json::to_string(&json)
                .unwrap()
                .replacen("antes da troca", "ANTES da troca", 1);
        assert!(text.contains("ANTES"), "the forgery took");
        let forged = loro::LoroDoc::new();
        forged.import_json_updates(text.as_str()).unwrap();
        let crdt = forged.export(loro::ExportMode::Snapshot).unwrap();
        let key = w.note_key_version(&note_id, 1).unwrap();
        let id = [7; 16];
        let plain = sign_edit_hybrid(&w.identity, &note_id, 1, &Fixed(id), None, &crdt).unwrap();
        let blob = key.seal_update(&note_id, &Fixed(id), &plain).unwrap();

        let before = w.store.cursor(&doc.0).unwrap();
        w.sync_handle(&mut s, one_update(doc, before + 1, blob))
            .unwrap();
        let errors = s.take_changes().errors;
        assert!(
            errors.iter().any(|e| e.contains("did not match")),
            "{errors:?}"
        );
        assert!(s.parked.contains(&doc) && !s.targets.contains_key(&doc));
        assert_eq!(w.store.cursor(&doc.0).unwrap(), before, "read again later");
        assert_eq!(w.read_note(&note_id).unwrap().body, "Plano unico");
        assert!(w.store.note_awaiting(&note_id).unwrap(), "maybe incomplete");
        assert!(
            s.targets.contains_key(&w.manifest_doc()),
            "the rest goes on"
        );
    }

    /// A note parked during its catch-up and followed again before the
    /// first subscription's answer came: that answer is for the replaced
    /// subscription, and its head must not step the cursor over what the
    /// newer one still has to bring. Only the newer one's answer counts.
    #[test]
    fn an_answer_to_a_replaced_subscription_leaves_the_cursor() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, _note_id, doc) = one_edit_acked(&mut w);
        let before = w.store.cursor(&doc.0).unwrap();
        // Followed again (a first subscription) ...
        s.targets.remove(&doc);
        s.caught_up.remove(&doc);
        w.sync_poll(&mut s).unwrap();
        // ... parked on an update its catch-up brought, then followed
        // again once a key came (a second subscription).
        s.targets.remove(&doc);
        s.parked.insert(doc);
        s.unpark();
        w.sync_poll(&mut s).unwrap();
        assert_eq!(s.subscribing[&doc].len(), 2);
        // The replaced one's catch-up does not step the cursor either: the
        // newer one brings it again.
        let stale = ServerMsg::Updates {
            doc,
            items: vec![Item {
                seq: before + 2,
                data: ByteBuf::from(b"x".to_vec()),
                kind: ItemKind::Data,
            }],
            live: false,
        };
        w.sync_handle(&mut s, stale).unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), before, "not stepped");

        let subscribed = ServerMsg::Subscribed {
            doc,
            head: before + 3,
            writable: true,
        };
        w.sync_handle(&mut s, subscribed.clone()).unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), before, "not stepped");
        assert!(!s.caught_up.contains(&doc));
        w.sync_handle(&mut s, subscribed).unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), before + 3);
        assert!(s.caught_up.contains(&doc));
        assert!(!s.subscribing.contains_key(&doc));
    }

    /// A note made now signs its own edits and, from its first key on,
    /// takes an edit only from its owner or from someone holding the
    /// owner's pass for that key. A reader holds the same key, and a
    /// dishonest server can hand on whatever it likes: neither can slip in
    /// an unsigned update, an edit with no pass, a pass they wrote
    /// themselves, or a tampered edit. Each is skipped and the note goes
    /// on syncing past it.
    #[test]
    fn a_note_made_now_takes_only_edits_its_owner_allowed() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        assert_eq!(w.signed_from(&note_id).unwrap(), Some(1));
        assert_eq!(w.edits_pq_from(&note_id).unwrap(), Some(1));
        let key = w.note_key_version(&note_id, 1).unwrap();

        // Our own edit goes signed by us with both keys, with no pass.
        w.set_note_text(&note_id, "minha").unwrap();
        let sent = pushed_data(&w.sync_poll(&mut s).unwrap(), doc);
        assert_eq!(sent.len(), 1);
        let (_, id, _) = split_update(&sent[0]).unwrap();
        let plain = key.open_update(&note_id, &sent[0]).unwrap();
        match open_signed(&note_id, 1, &id, &plain).unwrap() {
            Signed::Edit {
                author, pass, pq, ..
            } => {
                assert_eq!(author, w.identity.public());
                assert!(pass.is_none());
                pq.expect("signed with ML-DSA too")
                    .verify(&w.identity.dsa_key())
                    .unwrap();
            }
            Signed::Legacy(_) => panic!("our edit went unsigned"),
        }

        let bd = tempfile::tempdir().unwrap();
        let (bia, crdt) = edit_by(&bd, "escrito pela Bia");
        let md = tempfile::tempdir().unwrap();
        let mallory = workspace(&md);
        let mut seq = 1;
        let mut send = |w: &mut Workspace, s: &mut SyncSession, plain: Vec<u8>, id: [u8; 16]| {
            seq += 1;
            let blob = key.seal_update(&note_id, &Fixed(id), &plain).unwrap();
            w.sync_handle(s, one_update(doc, seq, blob)).unwrap();
            assert_eq!(w.store.cursor(&doc.0).unwrap(), seq, "it moves past");
            s.take_changes().errors
        };
        let body = |w: &mut Workspace| w.read_note(&note_id).unwrap().body;
        // Sends one edit and expects it skipped for `why`.
        let mut refused = |w: &mut Workspace, s: &mut SyncSession, plain, id, why: &str| {
            let errors = send(w, s, plain, id);
            assert!(errors.contains(&why.to_string()), "{errors:?}");
        };

        // Unsigned, as an older app (or anyone with the key) would seal it.
        refused(&mut w, &mut s, crdt.clone(), [1; 16], UNSIGNED_REFUSED);
        // Signed by Bia, with no pass.
        let id = [2; 16];
        let plain = sign_edit(&bia.identity, &note_id, 1, &Fixed(id), None, &crdt);
        refused(&mut w, &mut s, plain, id, NOT_AN_EDITOR);
        // With a pass Mallory wrote for her.
        let id = [3; 16];
        let forged = EditorPass::issue(&mallory.identity, &note_id, 1, &bia.identity.public());
        let plain = sign_edit(&bia.identity, &note_id, 1, &Fixed(id), Some(&forged), &crdt);
        refused(&mut w, &mut s, plain, id, NOT_AN_EDITOR);
        // A real pass, but the edit tampered with on the way.
        let id = [4; 16];
        let pass = EditorPass::issue(&w.identity, &note_id, 1, &bia.identity.public());
        let mut plain = sign_edit(&bia.identity, &note_id, 1, &Fixed(id), Some(&pass), &crdt);
        let last = plain.len() - 1;
        plain[last] ^= 1;
        refused(&mut w, &mut s, plain, id, BAD_SIGNATURE);
        assert!(!body(&mut w).contains("Bia"), "none of it got in");

        // The owner's classic pass on a classic edit, as v0.9.54 wrote
        // them: the note takes both signatures from its first key on.
        let id = [5; 16];
        let plain = sign_edit(&bia.identity, &note_id, 1, &Fixed(id), Some(&pass), &crdt);
        refused(&mut w, &mut s, plain, id, PQ_MISSING);
        // The classic pass on a hybrid edit: the pass lacks the owner's
        // ML-DSA signature, so a forger of Ed25519 alone could have cut it.
        let id = [6; 16];
        let plain =
            sign_edit_hybrid(&bia.identity, &note_id, 1, &Fixed(id), Some(&pass), &crdt).unwrap();
        refused(&mut w, &mut s, plain, id, PQ_MISSING);
        // A hybrid pass of the owner's vouching for someone else's ML-DSA
        // key: Bia's second signature does not hold under it.
        let id = [7; 16];
        let wrong = mallory.identity.dsa_key();
        let plain = hybrid_edit(&w.identity, &bia.identity, &note_id, id, &wrong, &crdt);
        refused(&mut w, &mut s, plain, id, BAD_SIGNATURE);
        // CodeRabbit on PR 88: with the mark for signed edits missing (it
        // is learned apart from the one for both signatures), an unsigned
        // edit is still refused where both signatures are required.
        forget_marks(&w, &note_id, &[crate::edits::SIGNED_FROM]);
        refused(&mut w, &mut s, crdt.clone(), [9; 16], PQ_MISSING);
        assert!(!body(&mut w).contains("Bia"), "none of it got in");

        // The owner's hybrid pass on a hybrid edit: taken.
        let id = [8; 16];
        let hers = bia.identity.dsa_key();
        let plain = hybrid_edit(&w.identity, &bia.identity, &note_id, id, &hers, &crdt);
        let errors = send(&mut w, &mut s, plain, id);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(body(&mut w).contains("escrito pela Bia"));
        assert!(s.caught_up.contains(&doc) && !s.parked.contains(&doc));
    }

    /// A note from before this version takes unsigned updates under the
    /// keys it had then (its history), and only signed ones from the key
    /// it moved to on.
    #[test]
    fn unsigned_updates_are_taken_only_under_keys_from_before_the_switch() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        // As a note made by an older app.
        forget_marks(
            &w,
            &note_id,
            &[crate::edits::SIGNED_FROM, crate::edits::EDITS_PQ_FROM],
        );
        assert_eq!(w.signed_from(&note_id).unwrap(), None);
        let bd = tempfile::tempdir().unwrap();
        let (_, crdt) = edit_by(&bd, "historia antiga");
        let k1 = w.note_key_version(&note_id, 1).unwrap();
        let blob = k1.seal_update(&note_id, &Fixed([1; 16]), &crdt).unwrap();
        w.sync_handle(&mut s, one_update(doc, 2, blob)).unwrap();
        assert!(s.take_changes().errors.is_empty());
        assert!(
            w.read_note(&note_id)
                .unwrap()
                .body
                .contains("historia antiga")
        );

        // The key changes, marked signed: key 2 on takes only signed edits,
        // key 1 still takes its history.
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (eid, epoch) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        assert!(epoch.signed);
        w.sync_handle(&mut s, ack(doc, eid, 3)).unwrap();
        assert_eq!(w.signed_from(&note_id).unwrap(), Some(2));
        let bd2 = tempfile::tempdir().unwrap();
        let (_, more) = edit_by(&bd2, "mais historia");
        let blob = k1.seal_update(&note_id, &Fixed([2; 16]), &more).unwrap();
        w.sync_handle(&mut s, one_update(doc, 4, blob)).unwrap();
        assert!(s.take_changes().errors.is_empty());
        let bd3 = tempfile::tempdir().unwrap();
        let (_, late) = edit_by(&bd3, "tarde demais");
        let k2 = w.note_key_version(&note_id, 2).unwrap();
        let blob = k2.seal_update(&note_id, &Fixed([3; 16]), &late).unwrap();
        w.sync_handle(&mut s, one_update(doc, 5, blob)).unwrap();
        assert!(
            s.take_changes()
                .errors
                .contains(&UNSIGNED_REFUSED.to_string())
        );
        let body = w.read_note(&note_id).unwrap().body;
        assert!(body.contains("mais historia") && !body.contains("tarde demais"));
    }

    /// A note shared before this version moves to a signed key the first
    /// time its owner's device syncs it, once the member list is read,
    /// and only once. The new key carries a pass for each editor and none
    /// for a reader; a later downgrade leaves the next key without one.
    #[test]
    fn a_shared_note_from_before_moves_to_a_signed_key_with_passes_for_editors_only() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        // Only their public identities are needed: their vaults can go.
        let bia = workspace(&tempfile::tempdir().unwrap()).identity.public();
        let carla = workspace(&tempfile::tempdir().unwrap()).identity.public();
        let (mut s, note_id, doc) = shared_with(&mut w, &bia);
        let out = w
            .share_note(&mut s, &note_id, &share_code(&carla), Role::Reader)
            .unwrap();
        let carla_acc = grants(&out)[0].0;
        let nonce = grant_nonce(&out);
        granted(&mut w, &mut s, doc, carla_acc, Role::Reader, nonce);
        w.sync_handle(
            &mut s,
            ServerMsg::Sent {
                to: carla_acc,
                nonce,
            },
        )
        .unwrap();
        manifest_caught_up(&mut w, &mut s);
        forget_marks(
            &w,
            &note_id,
            &[crate::edits::SIGNED_FROM, crate::edits::EDITS_PQ_FROM],
        );

        // Only once, and from key 2 on this device takes only signed edits,
        // signed with both keys.
        let epoch = moves_once_to_a_pq_key(&mut w, &mut s, &note_id, doc);
        assert_eq!(epoch.version, 2);
        assert_eq!(w.signed_from(&note_id).unwrap(), Some(2));
        assert_eq!(w.edits_pq_from(&note_id).unwrap(), Some(2));
        let k2 = w.note_key_version(&note_id, 2).unwrap();
        let passes = epoch.editor_passes(&k2).unwrap();
        let holders: Vec<PublicIdentity> = passes.iter().map(|(who, _)| *who).collect();
        assert_eq!(holders, vec![bia], "Bia edits, Carla only reads");
        assert!(passes[0].1.verify(&note_id, 2, &bia).is_ok());
        let dsa = w.identity.dsa_key();
        assert!(passes[0].1.verify_pq(&note_id, 2, &bia, &dsa).is_ok());

        // Bia made a reader: the next key leaves her pass out.
        let out = w
            .set_member_role(&mut s, &note_id, &share_code(&bia), Role::Reader)
            .unwrap();
        let mut sent = out;
        sent.extend(w.sync_poll(&mut s).unwrap());
        let (_, next) = pushed_epoch(&sent).expect("the role change moves the key");
        let k3 = w.note_key_version(&note_id, 3).unwrap();
        assert!(next.signed);
        assert!(next.editor_passes(&k3).unwrap().is_empty());
    }

    /// ML-DSA part c3: a note shared by v0.9.54, already signed but not with
    /// both keys, also moves to a new key once, marked `edits_pq`, and from
    /// it on takes only edits signed with both keys; where its signed edits
    /// start stays as it was.
    #[test]
    fn a_signed_note_from_v0_9_54_moves_to_a_key_for_edits_with_both_signatures() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let bia = workspace(&tempfile::tempdir().unwrap()).identity.public();
        let (mut s, note_id, doc) = shared_with(&mut w, &bia);
        manifest_caught_up(&mut w, &mut s);
        forget_marks(&w, &note_id, &[crate::edits::EDITS_PQ_FROM]);
        moves_once_to_a_pq_key(&mut w, &mut s, &note_id, doc);
        assert_eq!(w.signed_from(&note_id).unwrap(), Some(1));
        assert_eq!(w.edits_pq_from(&note_id).unwrap(), Some(2));
        // The manifest carries it to the account's other devices.
        let mn = w.manifest_note(&note_id).unwrap();
        assert_eq!((mn.signed_from, mn.edits_pq_from), (Some(1), Some(2)));
    }

    /// Pins `who`'s card in `w`'s vault, as a checked card from the server
    /// would be (ML-DSA part b tests).
    pub(in crate::sync) fn pin_card_of(w: &Workspace, who: &Workspace) {
        let account = who.account().0;
        let card = serde_json::to_vec(&who.identity.kem_card().unwrap()).unwrap();
        w.store
            .remember_contact(&account, &share_code(&who.identity.public()), 1)
            .unwrap();
        w.store.pin_contact_card(&account, &card).unwrap();
    }

    /// ML-DSA part b, key epochs: while the owner's ML-DSA key is unknown,
    /// Ed25519 alone is checked. Once it is known, an epoch from before the
    /// owner updated still passes until the first one carrying their ML-DSA
    /// signature is taken; from that version on, an epoch without the
    /// signature, or with one that does not hold, is refused. An older
    /// version without it (stale anyway) still passes.
    #[test]
    fn an_epoch_must_carry_the_ml_dsa_signature_once_one_was_taken() {
        let (_d, owner, _other, mut bia, note) = owner_bia_and_note();
        invite(&owner, &note.id, 1, &bia, Role::Reader);
        bia.accept_share(1).unwrap();
        let members = [owner.identity.public().into(), bia.identity.public().into()];
        let mut key = owner.note_key(&note.id).unwrap();
        // Epochs 2 to 6 in a chain, each in two forms: as the owner signs it
        // now, and stripped of its ML-DSA signature (as an app from before
        // the update signed it).
        let mut chain = Vec::new();
        for _ in 2..=6 {
            let new = key.rotate().unwrap();
            let epoch =
                KeyEpoch::create_signed(&owner.identity, &note.id, &key, &new, &members, &[])
                    .unwrap();
            let mut stripped = epoch.clone();
            stripped.pq_signature.clear();
            chain.push((
                serde_json::to_vec(&epoch).unwrap(),
                serde_json::to_vec(&stripped).unwrap(),
            ));
            key = new;
        }
        let mut s = SyncSession::new();
        let (bdoc, _) = bia.note_doc(&note.id).unwrap();
        s.targets.insert(bdoc, Target::Note(note.id.clone()));
        let take = |bia: &mut Workspace, s: &mut SyncSession, data: &[u8]| {
            bia.accept_epoch(s, &note.id, data)
        };

        // The owner's ML-DSA key unknown: Ed25519 alone.
        take(&mut bia, &mut s, &chain[0].1).unwrap();
        assert_eq!(bia.epoch_pq_seen(&note.id).unwrap(), 0);

        // Known now, but no epoch with the signature taken yet: one from
        // before the owner updated still passes.
        pin_card_of(&bia, &owner);
        take(&mut bia, &mut s, &chain[1].1).unwrap();
        assert_eq!(bia.epoch_pq_seen(&note.id).unwrap(), 0);

        // The first signed one sets the mark.
        take(&mut bia, &mut s, &chain[2].0).unwrap();
        assert_eq!(bia.epoch_pq_seen(&note.id).unwrap(), 4);
        assert_eq!(bia.newest_key_version(&note.id).unwrap(), 4);

        // From there on, the signature is required and must hold.
        let refused = take(&mut bia, &mut s, &chain[3].1).unwrap_err().to_string();
        assert!(refused.contains("signature"), "{refused}");
        let mut swapped: KeyEpoch = serde_json::from_slice(&chain[3].0).unwrap();
        let other: KeyEpoch = serde_json::from_slice(&chain[4].0).unwrap();
        swapped.pq_signature = other.pq_signature;
        assert!(take(&mut bia, &mut s, &serde_json::to_vec(&swapped).unwrap()).is_err());
        assert_eq!(bia.newest_key_version(&note.id).unwrap(), 4);
        take(&mut bia, &mut s, &chain[3].0).unwrap();
        // The mark keeps the earliest double-sealed version: a newer one
        // taken later does not free version 4 from the rule.
        assert_eq!(bia.epoch_pq_seen(&note.id).unwrap(), 4);
        let refused = take(&mut bia, &mut s, &chain[2].1).unwrap_err().to_string();
        assert!(refused.contains("signature"), "{refused}");

        // An older version without it is stale and still passes.
        take(&mut bia, &mut s, &chain[1].1).unwrap();
        assert_eq!(bia.newest_key_version(&note.id).unwrap(), 5);
    }

    /// A failed read of the vault while an invite is judged (here, the
    /// sender's pinned card) is this device's failure: the listing fails and
    /// the invite is left unanswered, to show again on the next look, never
    /// declined as if it were forged.
    #[test]
    fn a_failed_read_of_the_vault_leaves_an_invite_unanswered() {
        let (_d, owner, _other, bia, note) = owner_bia_and_note();
        pin_card_of(&bia, &owner);
        invite(&owner, &note.id, 1, &bia, Role::Editor);
        bia.store
            .run_sql_for_tests("ALTER TABLE contacts RENAME TO contacts_away;")
            .unwrap();
        assert!(bia.incoming_shares().is_err());
        bia.store
            .run_sql_for_tests("ALTER TABLE contacts_away RENAME TO contacts;")
            .unwrap();
        assert_eq!(bia.incoming_shares().unwrap().len(), 1, "still waiting");
    }

    /// ML-DSA part b, the owner's own device: the first key change it makes
    /// sets the note's ML-DSA boundary as soon as the server stores it, so
    /// the same epoch with its second seal torn off is refused here before
    /// the log is ever read back.
    #[test]
    fn our_own_key_change_sets_the_ml_dsa_boundary_once_the_server_stores_it() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (ours_id, ours) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        assert_eq!(w.epoch_pq_seen(&note_id).unwrap(), 0, "not stored yet");
        w.sync_handle(&mut s, ack(doc, ours_id, 2)).unwrap();
        assert_eq!(w.epoch_pq_seen(&note_id).unwrap(), 2);
        let mut stripped = ours.clone();
        stripped.pq_signature.clear();
        let stripped = serde_json::to_vec(&stripped).unwrap();
        assert!(w.accept_epoch(&mut s, &note_id, &stripped).is_err());
        w.accept_epoch(&mut s, &note_id, &serde_json::to_vec(&ours).unwrap())
            .unwrap();
    }

    /// ML-DSA part b, an epoch queued before the update: one this device
    /// put in its outbox under v0.9.50 or earlier carries no ML-DSA
    /// signature, and the server storing it must not set the note's boundary
    /// (it would refuse that very epoch, and its stripped copies, once the
    /// log is read back).
    #[test]
    fn an_old_queued_key_change_leaves_the_ml_dsa_boundary_alone() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (mut s, note_id, doc) = one_edit_acked(&mut w);
        w.remove_and_rotate(&note_id, &[9; 16]).unwrap();
        let (ours_id, mut old) = pushed_epoch(&w.sync_poll(&mut s).unwrap()).unwrap();
        old.pq_signature.clear();
        let old = serde_json::to_vec(&old).unwrap();
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        w.store()
            .run_sql_for_tests(&format!(
                "UPDATE outbox SET data = x'{}' WHERE id = x'{}'",
                hex(&old),
                hex(&ours_id)
            ))
            .unwrap();
        w.sync_handle(&mut s, ack(doc, ours_id, 2)).unwrap();
        assert_eq!(w.epoch_pq_seen(&note_id).unwrap(), 0, "no second seal");
        w.accept_epoch(&mut s, &note_id, &old).unwrap();
    }

    /// ML-DSA part b, invites: once the sender's card carries their ML-DSA
    /// key, an invite without their ML-DSA signature is refused (one sealed
    /// before they updated is sent again); with no card known, Ed25519 alone
    /// is checked, as before.
    #[test]
    fn an_invite_must_carry_the_ml_dsa_signature_once_the_senders_card_is_known() {
        let (_d, owner, _other, bia, note) = owner_bia_and_note();
        let full = invite_payload(&owner, &note.id, &bia, Role::Editor);
        let mut p: SharePayload = serde_json::from_slice(&full).unwrap();
        p.envelope.pq_signature.clear();
        let stripped = serde_json::to_vec(&p).unwrap();
        let sender = owner.account().0;

        assert!(bia.open_payload(&sender, &stripped).is_ok());
        pin_card_of(&bia, &owner);
        let refused = bia
            .open_payload(&sender, &stripped)
            .err()
            .expect("refused")
            .to_string();
        assert!(refused.contains("signature"), "{refused}");
        assert!(bia.open_payload(&sender, &full).is_ok());
    }

    /// ML-DSA part c3, an invited editor: the invite says, inside the
    /// owner's signature, that the note takes edits signed with both keys
    /// from its first key on, and hands over the owner's hybrid pass, which
    /// vouches for Bia's ML-DSA key when the owner knows it. Her edits
    /// carry both signatures, and a broken second one is refused wherever
    /// her key is known (from the pass or a card); with neither, Ed25519
    /// alone is checked, the known limit. On Bia's side, the owner's
    /// classic edit is taken while she cannot check a second signature
    /// anyway, and refused once she knows the owner's ML-DSA key.
    #[test]
    fn an_invited_editor_signs_with_both_keys_under_a_hybrid_pass() {
        let (_d, owner, _other, mut bia, note) = owner_bia_and_note();
        pin_card_of(&owner, &bia);
        invite(&owner, &note.id, 1, &bia, Role::Editor);
        bia.accept_share(1).unwrap();
        assert_eq!(bia.edits_pq_from(&note.id).unwrap(), Some(1));
        let (_, pass) = bia.editor_pass(&note.id).unwrap().expect("a pass");
        assert!(pass.is_hybrid());
        assert_eq!(pass.editor_dsa(), Some(&bia.identity.dsa_key()));
        let text = bia.editor_pass_text(&note.id).unwrap().unwrap();
        assert_eq!(
            crate::edits::parse_pass_text(&text).map(|(v, p)| (v, p.to_bytes())),
            Some((1, pass.to_bytes()))
        );

        let id = Fixed([1; 16]);
        let plain = bia
            .sign_outgoing(&note.id, 1, &id, b"crdt")
            .unwrap()
            .unwrap();
        assert_eq!(
            owner.check_incoming(&note.id, 1, &id, &plain).unwrap(),
            Ok(&b"crdt"[..])
        );
        // Her ML-DSA signature broken (Ed25519 does not cover it): refused
        // with her key known, here from the pass alone once her card goes.
        let at = 4 + 1 + 64 + 64 + 2 + pass.to_bytes().len() + 10;
        let mut broken = plain;
        broken[at] ^= 1;
        assert_eq!(
            owner.check_incoming(&note.id, 1, &id, &broken).unwrap(),
            Err(BAD_SIGNATURE)
        );
        owner
            .store
            .run_sql_for_tests("UPDATE contacts SET kem_card = NULL;")
            .unwrap();
        assert!(owner.signer_dsa(&bia.identity.public()).unwrap().is_none());
        assert_eq!(
            owner.check_incoming(&note.id, 1, &id, &broken).unwrap(),
            Err(BAD_SIGNATURE),
            "the pass vouches for her key"
        );

        // The owner's edits, seen from Bia's side.
        let classic = sign_edit(&owner.identity, &note.id, 1, &id, None, b"crdt");
        let hybrid = owner
            .sign_outgoing(&note.id, 1, &id, b"crdt")
            .unwrap()
            .unwrap();
        assert!(bia.account_dsa(&owner.account()).unwrap().is_none());
        assert_eq!(
            bia.check_incoming(&note.id, 1, &id, &classic).unwrap(),
            Ok(&b"crdt"[..]),
            "nothing here could check a second signature yet"
        );
        pin_card_of(&bia, &owner);
        assert_eq!(
            bia.check_incoming(&note.id, 1, &id, &classic).unwrap(),
            Err(PQ_MISSING)
        );
        assert_eq!(
            bia.check_incoming(&note.id, 1, &id, &hybrid).unwrap(),
            Ok(&b"crdt"[..])
        );
    }

    /// ML-DSA part c3, an editor with only a classic pass where the note
    /// now takes edits signed with both keys: the pass is not kept, and
    /// their edits wait for the owner's hybrid one instead of going out to
    /// be refused.
    #[test]
    fn a_classic_pass_where_hybrid_ones_are_needed_is_not_kept() {
        let (_d, owner, _other, mut bia, note) = owner_bia_and_note();
        invite(&owner, &note.id, 1, &bia, Role::Editor);
        bia.accept_share(1).unwrap();
        bia.store
            .run_sql_for_tests(&format!(
                "DELETE FROM meta WHERE key = '{}{}';",
                crate::edits::EDITOR_PASS,
                note.id
            ))
            .unwrap();
        pin_card_of(&bia, &owner);
        let classic = EditorPass::issue(&owner.identity, &note.id, 1, &bia.identity.public());
        assert!(!bia.keep_editor_pass(&note.id, 1, &classic).unwrap());
        let id = Fixed([1; 16]);
        assert_eq!(bia.sign_outgoing(&note.id, 1, &id, b"crdt").unwrap(), None);
        // A hybrid pass whose ML-DSA signature is not the owner's: not kept.
        let mallory = qn_crypto::Identity::from_master(&qn_crypto::MasterKey::generate().unwrap());
        let mut forged =
            EditorPass::issue_hybrid(&owner.identity, &note.id, 1, &bia.identity.public(), None)
                .unwrap()
                .to_bytes();
        let theirs = EditorPass::issue_hybrid(&mallory, &note.id, 1, &bia.identity.public(), None)
            .unwrap()
            .to_bytes();
        let n = forged.len();
        forged[n - qn_crypto::DSA_SIG_LEN..].copy_from_slice(&theirs[n - qn_crypto::DSA_SIG_LEN..]);
        let forged = EditorPass::from_bytes(&forged).unwrap();
        assert!(!bia.keep_editor_pass(&note.id, 1, &forged).unwrap());
        // The owner's own hybrid pass: kept, and the edits go.
        let real =
            EditorPass::issue_hybrid(&owner.identity, &note.id, 1, &bia.identity.public(), None)
                .unwrap();
        // One that vouches for an ML-DSA key that is not Bia's: not kept,
        // so her edits wait here instead of going out to be refused.
        let wrong = EditorPass::issue_hybrid(
            &owner.identity,
            &note.id,
            1,
            &bia.identity.public(),
            Some(&mallory.dsa_key()),
        )
        .unwrap();
        assert!(!bia.keep_editor_pass(&note.id, 1, &wrong).unwrap());
        assert_eq!(bia.sign_outgoing(&note.id, 1, &id, b"crdt").unwrap(), None);
        assert!(bia.keep_editor_pass(&note.id, 1, &real).unwrap());
        assert!(
            bia.sign_outgoing(&note.id, 1, &id, b"crdt")
                .unwrap()
                .is_some()
        );
    }

    /// An invited editor learns, inside the owner's signature, from which
    /// key the note is signed and gets the owner's pass for the key it was
    /// shared under: their edits go signed with it and the owner takes
    /// them. Under a newer key with no pass yet, their edits wait; the key
    /// change that carries their pass lets them go. A reader gets no pass
    /// and their edits never leave.
    #[test]
    fn an_editors_edits_go_with_the_owners_pass_and_wait_without_it() {
        let (_d, mut owner, _other, mut bia, note) = owner_bia_and_note();
        invite(&owner, &note.id, 1, &bia, Role::Editor);
        bia.accept_share(1).unwrap();
        assert_eq!(bia.signed_from(&note.id).unwrap(), Some(1));
        assert_eq!(bia.editor_pass(&note.id).unwrap().map(|(v, _)| v), Some(1));

        let id = Fixed([1; 16]);
        let plain = bia
            .sign_outgoing(&note.id, 1, &id, b"crdt")
            .unwrap()
            .expect("signed with the pass");
        assert_eq!(
            owner.check_incoming(&note.id, 1, &id, &plain).unwrap(),
            Ok(&b"crdt"[..])
        );

        // Key 2, with Bia's pass inside: until it reaches her, her edits
        // under key 2 wait; once it does, they go.
        let old = owner.note_key(&note.id).unwrap();
        let new = old.rotate().unwrap();
        let epoch = KeyEpoch::create_signed(
            &owner.identity,
            &note.id,
            &old,
            &new,
            &[owner.identity.public().into(), bia.identity.public().into()],
            &[(bia.identity.public(), Some(bia.identity.dsa_key()))],
        )
        .unwrap();
        assert_eq!(bia.sign_outgoing(&note.id, 2, &id, b"crdt").unwrap(), None);
        let mut gone = SyncSession::new();
        let (bdoc, _) = bia.note_doc(&note.id).unwrap();
        gone.targets.insert(bdoc, Target::Note(note.id.clone()));
        bia.accept_epoch(&mut gone, &note.id, &serde_json::to_vec(&epoch).unwrap())
            .unwrap();
        assert_eq!(bia.editor_pass(&note.id).unwrap().map(|(v, _)| v), Some(2));
        let plain = bia
            .sign_outgoing(&note.id, 2, &id, b"crdt")
            .unwrap()
            .expect("now it goes");
        owner.store_note_key(&note.id, &new).unwrap();
        assert_eq!(
            owner.check_incoming(&note.id, 2, &id, &plain).unwrap(),
            Ok(&b"crdt"[..])
        );
        // The pass for key 2 is no pass for key 1 or 3.
        assert_eq!(bia.sign_outgoing(&note.id, 3, &id, b"crdt").unwrap(), None);

        // A reader: no pass, nothing leaves.
        let cd = tempfile::tempdir().unwrap();
        let mut carla = workspace(&cd);
        invite(&owner, &note.id, 2, &carla, Role::Reader);
        carla.accept_share(2).unwrap();
        assert!(carla.editor_pass(&note.id).unwrap().is_none());
        assert_eq!(
            carla.sign_outgoing(&note.id, 2, &id, b"crdt").unwrap(),
            None
        );
    }

    /// The pass travels to the account's other devices through the
    /// manifest, as text. One for someone else, or one the note's owner
    /// did not sign, is not kept; an older one never replaces a newer one.
    #[test]
    fn a_pass_from_the_manifest_is_kept_only_if_it_holds() {
        let (_d, owner, _other, mut bia, note) = owner_bia_and_note();
        let payload = invite_payload(&owner, &note.id, &bia, Role::Editor);
        bia.store
            .put_incoming_share(1, &owner.account().0, &payload, now_ms())
            .unwrap();
        bia.accept_share(1).unwrap();
        let mn = bia.manifest_note(&note.id).unwrap();
        assert_eq!(mn.signed_from, Some(1));
        let text = mn.pass.expect("the manifest carries the pass");
        assert_eq!(Some(text.clone()), bia.editor_pass_text(&note.id).unwrap());

        // As another device of Bia's that has not got it yet.
        let clear = format!(
            "DELETE FROM meta WHERE key = '{}{}';",
            crate::edits::EDITOR_PASS,
            note.id
        );
        bia.store.run_sql_for_tests(&clear).unwrap();
        bia.take_editor_pass_text(&note.id, &text).unwrap();
        assert_eq!(bia.editor_pass_text(&note.id).unwrap(), Some(text.clone()));

        // Someone else's pass, one Bia wrote herself, and junk.
        bia.store.run_sql_for_tests(&clear).unwrap();
        let cd = tempfile::tempdir().unwrap();
        let carla = workspace(&cd).identity.public();
        let theirs = EditorPass::issue(&owner.identity, &note.id, 1, &carla);
        let own = EditorPass::issue(&bia.identity, &note.id, 1, &bia.identity.public());
        for p in [theirs, own] {
            let t = format!("1:{}", to_hex(&p.to_bytes()));
            bia.take_editor_pass_text(&note.id, &t).unwrap();
        }
        bia.take_editor_pass_text(&note.id, "1:zz").unwrap();
        bia.take_editor_pass_text(&note.id, "nada").unwrap();
        assert_eq!(bia.editor_pass(&note.id).unwrap(), None);

        // Newer stays.
        let p2 = EditorPass::issue(&owner.identity, &note.id, 2, &bia.identity.public());
        bia.take_editor_pass_text(&note.id, &format!("2:{}", to_hex(&p2.to_bytes())))
            .unwrap();
        bia.take_editor_pass_text(&note.id, &text).unwrap();
        assert_eq!(bia.editor_pass(&note.id).unwrap().map(|(v, _)| v), Some(2));
    }

    /// The server's refusal of a header older than the one it holds.
    fn refuse_older_header(w: &mut Workspace, s: &mut SyncSession) {
        w.sync_handle(
            s,
            ServerMsg::Error {
                code: ErrorCode::Forbidden,
                message: HEADER_OLDER.into(),
                doc: None,
            },
        )
        .unwrap();
    }

    /// Starts a session and answers the server's challenge: the session
    /// and the login the vault sent.
    fn log_in(w: &mut Workspace, challenge: &ServerMsg) -> (SyncSession, Auth) {
        let mut s = SyncSession::new();
        let out = w.sync_handle(&mut s, challenge.clone()).unwrap();
        let [ClientMsg::Auth(a)] = out.as_slice() else {
            panic!("{out:?}")
        };
        (s, a.clone())
    }

    /// The old account's session hears an error that is not "closed": the
    /// close fails and its record stays for the next try.
    fn record_kept_after(w: &mut Workspace, s: &mut SyncSession, code: ErrorCode, message: &str) {
        let error = ServerMsg::Error {
            code,
            message: message.into(),
            doc: None,
        };
        let e = w.sync_handle(s, error).unwrap_err();
        assert!(e.to_string().contains("closing the old account"), "{e}");
        assert!(w.store.meta(ACCOUNT_CLOSE).unwrap().is_some());
    }

    /// A close record written before v0.9.54 holds no ML-DSA-87 signature,
    /// and the old identity that could make one is gone. When the server
    /// says the old account requires it, waiting would hold this vault off
    /// the new account for good: the record goes and the next session logs
    /// in as the new account. The same when the server refuses the old
    /// identity's own signature (it pinned someone else's key), with words
    /// that say so. Any other error leaves the record for the next try.
    #[test]
    fn a_close_record_from_before_ml_dsa_gives_way() {
        let d = tempfile::tempdir().unwrap();
        let mut w = synced_workspace(&d);
        change_keys(&mut w);
        let refused = || ServerMsg::Error {
            code: ErrorCode::AuthFailed,
            message: PQ_SIGNATURE_REQUIRED.into(),
            doc: None,
        };
        let challenge = ServerMsg::Challenge {
            protocol: PROTOCOL_VERSION,
            server_name: "teste".into(),
            nonce: Fixed([7; 32]),
        };
        assert_eq!(w.old_account_notice().unwrap(), None);
        // Today's record, refused: the server holds another key for the
        // old account.
        let (mut s, a) = log_in(&mut w, &challenge);
        assert!(!a.cert_pq.is_empty());
        let e = w.sync_handle(&mut s, refused()).unwrap_err();
        assert_eq!(
            e.to_string(),
            CoreError::Invalid(OLD_ACCOUNT_KEY_FOREIGN.into()).to_string()
        );
        assert!(w.store.meta(ACCOUNT_CLOSE).unwrap().is_none());
        // The screen keeps saying so until the person dismisses it.
        assert_eq!(
            w.old_account_notice().unwrap(),
            Some(OldAccountNotice::KeyForeign)
        );
        w.dismiss_old_account_notice().unwrap();
        assert_eq!(w.old_account_notice().unwrap(), None);

        // A record written by v0.9.53 itself (recorded from that version,
        // not made by today's writer: test keys only), without the new
        // fields.
        let old = include_bytes!("sync/fixtures/account-close-v0.9.53.json");
        let fields: serde_json::Value = serde_json::from_slice(old).unwrap();
        assert!(fields.get("cert_pq").is_none() && fields.get("signature_pq").is_none());
        w.store.set_meta(ACCOUNT_CLOSE, old).unwrap();
        let (mut s, a) = log_in(&mut w, &challenge);
        assert!(
            a.cert_pq.is_empty(),
            "an old record has no ML-DSA certificate"
        );
        // Any other error still leaves it for the next try.
        record_kept_after(
            &mut w,
            &mut s,
            ErrorCode::AuthFailed,
            "signature check failed",
        );
        let mut s = SyncSession::new();
        w.sync_handle(&mut s, challenge.clone()).unwrap();
        let e = w.sync_handle(&mut s, refused()).unwrap_err();
        assert_eq!(
            e.to_string(),
            CoreError::Invalid(OLD_ACCOUNT_LEFT_OPEN.into()).to_string()
        );
        assert!(w.store.meta(ACCOUNT_CLOSE).unwrap().is_none());
        assert_eq!(
            w.old_account_notice().unwrap(),
            Some(OldAccountNotice::LeftOpen)
        );
        // The next session logs in as the new account, and the notice
        // stays after it.
        let mut s = SyncSession::new();
        let out = w.sync_handle(&mut s, challenge).unwrap();
        let [ClientMsg::Auth(a)] = out.as_slice() else {
            panic!("{out:?}")
        };
        assert_eq!(a.identity_ed25519.0, w.identity.public().ed25519);
        assert!(!a.cert_pq.is_empty());
        assert_eq!(
            w.old_account_notice().unwrap(),
            Some(OldAccountNotice::LeftOpen)
        );
    }

    /// After the vault's keys changed, the next connection logs in as the
    /// old account with the kept record, closes it and nothing else; then
    /// the one after logs in as the new account and uploads its header.
    #[test]
    fn the_old_account_is_closed_in_a_session_of_its_own() {
        for confirmed_by in ["answer", "already closed"] {
            let d = tempfile::tempdir().unwrap();
            let mut w = synced_workspace(&d);
            let old = w.identity.public();
            let old_account = w.account();
            let old_device = w.device_key().unwrap().public();
            let old_close = w.identity.sign_account_close();
            let old_dsa = w.identity.dsa_key();
            let new_account = change_keys(&mut w);
            assert_ne!(new_account, old_account);

            let challenge = || ServerMsg::Challenge {
                protocol: PROTOCOL_VERSION,
                server_name: "teste".into(),
                nonce: Fixed([7; 32]),
            };
            let auth = |out: Vec<ClientMsg>| match out.as_slice() {
                [ClientMsg::Auth(a)] => a.clone(),
                _ => panic!("{out:?}"),
            };

            // Welcomed as anyone else, the closing session stops.
            let mut s = SyncSession::new();
            auth(w.sync_handle(&mut s, challenge()).unwrap());
            assert!(
                w.sync_handle(
                    &mut s,
                    ServerMsg::Welcome {
                        account: new_account,
                        generation: None,
                    }
                )
                .is_err()
            );

            let mut s = SyncSession::new();
            let a = auth(w.sync_handle(&mut s, challenge()).unwrap());
            assert_eq!(a.identity_ed25519.0, old.ed25519);
            assert_eq!(a.identity_x25519.0, old.x25519);
            // A key made for this login alone, certified by the old
            // identity, so a revoked device key cannot hold the close up.
            assert_ne!(a.device.0, old_device);
            assert_ne!(a.device.0, w.device_key().unwrap().public());
            ed25519_dalek::VerifyingKey::from_bytes(&old.ed25519)
                .unwrap()
                .verify_strict(
                    &qn_sync_proto::device_cert_bytes(&old_account, &a.device.0),
                    &ed25519_dalek::Signature::from_bytes(&a.cert.0),
                )
                .expect("the old identity certifies the closing key");
            // With its ML-DSA-87 key too (protocol 9).
            old_dsa
                .verify(
                    &qn_sync_proto::device_cert_bytes(&old_account, &a.device.0),
                    &a.cert_pq,
                )
                .expect("the old identity's ML-DSA key certifies it too");
            assert!(!s.is_ready());
            assert!(w.sync_poll(&mut s).unwrap().is_empty(), "nothing else goes");
            let out = w
                .sync_handle(
                    &mut s,
                    ServerMsg::Welcome {
                        account: old_account,
                        generation: None,
                    },
                )
                .unwrap();
            let [
                ClientMsg::CloseAccount {
                    signature,
                    pq_signature,
                },
            ] = out.as_slice()
            else {
                panic!("{out:?}")
            };
            assert_eq!(signature.0, old_close);
            old_dsa
                .verify(
                    &qn_sync_proto::account_close_bytes(&old_account),
                    pq_signature,
                )
                .expect("the close carries the old identity's ML-DSA signature");
            assert!(!s.is_ready());
            assert!(w.sync_poll(&mut s).unwrap().is_empty());
            // Anything else the old account's session hears is let be; an
            // error other than a closed account leaves the record for the
            // next try.
            assert!(w.sync_handle(&mut s, ServerMsg::Pong).unwrap().is_empty());
            record_kept_after(&mut w, &mut s, ErrorCode::Internal, "falhou");

            let done = match confirmed_by {
                "answer" => ServerMsg::AccountClosed,
                _ => ServerMsg::Error {
                    code: ErrorCode::AccountClosed,
                    message: "this account was closed".into(),
                    doc: None,
                },
            };
            let e = w.sync_handle(&mut s, done).unwrap_err();
            assert!(e.to_string().contains("connecting as the new one"), "{e}");
            assert!(
                w.store.meta(ACCOUNT_CLOSE).unwrap().is_none(),
                "{confirmed_by}"
            );

            let mut s = SyncSession::new();
            let a = auth(w.sync_handle(&mut s, challenge()).unwrap());
            assert_eq!(a.identity_ed25519.0, w.identity.public().ed25519);
            assert_ne!(a.device.0, old_device);
            let out = w
                .sync_handle(
                    &mut s,
                    ServerMsg::Welcome {
                        account: new_account,
                        generation: None,
                    },
                )
                .unwrap();
            assert!(s.is_ready());
            // The header for linking with the new phrase waits until the
            // manifest is read to its end and nothing of it is left to
            // send: an older device joining with it takes the manifest as
            // all the account has (`Workspace::relink`).
            let header =
                |out: &[ClientMsg]| out.iter().any(|m| matches!(m, ClientMsg::PutHeader { .. }));
            assert!(!header(&out), "not on the welcome: {out:?}");
            let all_sent = |w: &mut Workspace| {
                for u in w.store.unsynced_manifest(u32::MAX).unwrap() {
                    w.store.mark_pushed(&u.update_id.unwrap()).unwrap();
                }
            };
            // Everything sent, but the manifest not read to its end.
            all_sent(&mut w);
            let out = w.sync_poll(&mut s).unwrap();
            assert!(
                !header(&out),
                "not before the manifest is caught up: {out:?}"
            );
            // Read to its end, but a change of it not on the server yet.
            w.create_folder("Depois da troca", None).unwrap();
            assert!(!w.store.unsynced_manifest(1).unwrap().is_empty());
            manifest_caught_up(&mut w, &mut s);
            let out = w.sync_poll(&mut s).unwrap();
            assert!(!header(&out), "not before the manifest is sent: {out:?}");
            all_sent(&mut w);
            let out = w.sync_poll(&mut s).unwrap();
            assert!(header(&out), "the new phrase can link devices: {out:?}");
            // Given back unsent (the call after the poll failed): it goes
            // on the next poll, not only on the next connection.
            s.release(&out);
            let out = w.sync_poll(&mut s).unwrap();
            assert!(header(&out), "given back, it goes again: {out:?}");
            assert!(
                !w.sync_poll(&mut s)
                    .unwrap()
                    .iter()
                    .any(|m| matches!(m, ClientMsg::PutHeader { .. })),
                "once per connection"
            );
            // A poll that fails after building the header (here, reading
            // the answered shares fails) gives its claim back: the next
            // poll of this same connection sends it.
            let mut s = SyncSession::ready_for_tests();
            w.sync_poll(&mut s).unwrap();
            manifest_caught_up(&mut w, &mut s);
            w.store
                .run_sql_for_tests("ALTER TABLE incoming_shares RENAME TO incoming_shares_fora")
                .unwrap();
            assert!(w.sync_poll(&mut s).is_err());
            w.store
                .run_sql_for_tests("ALTER TABLE incoming_shares_fora RENAME TO incoming_shares")
                .unwrap();
            assert!(
                header(&w.sync_poll(&mut s).unwrap()),
                "after a failed poll, the next one sends it"
            );
            // A seal that fails claims nothing: the next poll of the same
            // connection seals it and sends it.
            let mut s = SyncSession::ready_for_tests();
            w.sync_poll(&mut s).unwrap();
            manifest_caught_up(&mut w, &mut s);
            super::FAIL_HEADER_SEAL.with(|f| f.set(true));
            let sealed = w.sync_poll(&mut s);
            super::FAIL_HEADER_SEAL.with(|f| f.set(false));
            assert!(sealed.is_err());
            assert!(
                header(&w.sync_poll(&mut s).unwrap()),
                "after a failed seal, the next poll sends it"
            );
            // The server answers nothing when it stores it: a connection
            // that dropped may have lost it, so the next one sends it again.
            let mut s = SyncSession::ready_for_tests();
            w.sync_poll(&mut s).unwrap();
            manifest_caught_up(&mut w, &mut s);
            assert!(
                header(&w.sync_poll(&mut s).unwrap()),
                "again on the next connection"
            );
            // Another device of the account put up a newer one: ours stops,
            // and that is not an error to show. The refusal names the
            // generation sent, not one a change of password made since: the
            // newer one still goes, and in this very session.
            let sent = w.header.generation;
            w.change_password(
                PASSWORD,
                "uma senha nova bem comprida para o teste",
                crate::KdfParams::insecure_fast(),
            )
            .unwrap();
            assert_ne!(w.header.generation, sent);
            w.sync_handle(
                &mut s,
                ServerMsg::Error {
                    code: ErrorCode::Forbidden,
                    message: HEADER_OLDER.into(),
                    doc: None,
                },
            )
            .unwrap();
            assert_eq!(
                w.store.meta(HEADER_SUPERSEDED).unwrap().as_deref(),
                Some(&sent.to_be_bytes()[..])
            );
            assert!(
                header(&w.sync_poll(&mut s).unwrap()),
                "the newer generation goes"
            );
            w.sync_handle(
                &mut s,
                ServerMsg::Error {
                    code: ErrorCode::Forbidden,
                    message: HEADER_OLDER.into(),
                    doc: None,
                },
            )
            .unwrap();
            assert!(s.changes.errors.is_empty(), "{:?}", s.changes.errors);
            let mut s = SyncSession::ready_for_tests();
            w.sync_poll(&mut s).unwrap();
            manifest_caught_up(&mut w, &mut s);
            assert!(
                !header(&w.sync_poll(&mut s).unwrap()),
                "not after a newer one"
            );
            // The other order: a change of password sends the newer
            // generation before the answer to the older one comes. That
            // answer marks the older one only; the newer one, which may
            // be lost with the connection, goes again on the next one.
            let second = "uma segunda senha nova para o teste";
            let third = "uma terceira senha nova para o teste";
            w.change_password(
                "uma senha nova bem comprida para o teste",
                second,
                crate::KdfParams::insecure_fast(),
            )
            .unwrap();
            let mut s = SyncSession::ready_for_tests();
            w.sync_poll(&mut s).unwrap();
            manifest_caught_up(&mut w, &mut s);
            assert!(
                header(&w.sync_poll(&mut s).unwrap()),
                "a new generation goes"
            );
            let older = w.header.generation;
            w.change_password(second, third, crate::KdfParams::insecure_fast())
                .unwrap();
            let newer = w.header.generation;
            assert!(newer > older);
            assert!(
                header(&w.sync_poll(&mut s).unwrap()),
                "the newer one goes before the answer to the older"
            );
            refuse_older_header(&mut w, &mut s);
            assert_eq!(
                w.store.meta(HEADER_SUPERSEDED).unwrap().as_deref(),
                Some(&older.to_be_bytes()[..]),
                "the answer marks the older generation, not the newer"
            );
            assert!(
                !header(&w.sync_poll(&mut s).unwrap()),
                "the newer one is not sent twice on one connection"
            );
            let mut s = SyncSession::ready_for_tests();
            w.sync_poll(&mut s).unwrap();
            manifest_caught_up(&mut w, &mut s);
            assert!(
                header(&w.sync_poll(&mut s).unwrap()),
                "the newer one goes again on the next connection"
            );
            // Refused in turn: now it stops.
            refuse_older_header(&mut w, &mut s);
            assert_eq!(
                w.store.meta(HEADER_SUPERSEDED).unwrap().as_deref(),
                Some(&newer.to_be_bytes()[..])
            );
            let mut s = SyncSession::ready_for_tests();
            w.sync_poll(&mut s).unwrap();
            manifest_caught_up(&mut w, &mut s);
            assert!(!header(&w.sync_poll(&mut s).unwrap()), "stops once refused");
            assert!(s.changes.errors.is_empty(), "{:?}", s.changes.errors);
        }
    }

    /// A server back from a backup taken before the close opens the old
    /// account again, and a second change of keys would close the new one.
    /// The device that closed it closes it again with the record it kept,
    /// in a session of its own, before going on as the new account; the
    /// record is kept once, and a move to another server forgets it
    /// (CodeRabbit on PR 100).
    #[test]
    fn a_restored_server_gets_the_old_account_closed_again() {
        let d = tempfile::tempdir().unwrap();
        let mut w = synced_workspace(&d);
        let old = w.identity.public();
        let old_account = w.account();
        let new_account = change_keys(&mut w);
        let challenge = ServerMsg::Challenge {
            protocol: PROTOCOL_VERSION,
            server_name: "teste".into(),
            nonce: Fixed([7; 32]),
        };
        // One session as the old account, closed by the server.
        let close = |w: &mut Workspace| {
            let (mut s, a) = log_in(w, &challenge);
            assert_eq!(a.identity_ed25519.0, old.ed25519);
            let welcome = ServerMsg::Welcome {
                account: old_account,
                generation: None,
            };
            let out = w.sync_handle(&mut s, welcome).unwrap();
            assert!(
                matches!(out.as_slice(), [ClientMsg::CloseAccount { .. }]),
                "{out:?}"
            );
            w.sync_handle(&mut s, ServerMsg::AccountClosed).unwrap_err();
            assert!(w.store.meta(ACCOUNT_CLOSE).unwrap().is_none());
        };
        // A login as the new account, on log generation `g`.
        let welcome = |w: &mut Workspace, g: u8| {
            let mut s = SyncSession::ready_for_tests();
            s.phase = Phase::AwaitWelcome;
            let welcome = ServerMsg::Welcome {
                account: new_account,
                generation: Some(Fixed([g; 16])),
            };
            w.sync_handle(&mut s, welcome)
        };
        // The record kept for a restore ("closed_account:", see restore.rs).
        let kept = |w: &Workspace| w.store.meta_prefixed("closed_account:").unwrap().len();
        close(&mut w);
        assert_eq!(kept(&w), 1);
        welcome(&mut w, 1).unwrap();
        assert!(w.store.meta(ACCOUNT_CLOSE).unwrap().is_none());

        // The server came back from a backup: the old account is owed its
        // close again, and the next session is the closing one.
        assert!(welcome(&mut w, 2).is_err());
        let again = w.account_close().unwrap().expect("the close is owed again");
        assert_eq!(again.identity.ed25519, old.ed25519);
        close(&mut w);
        assert_eq!(kept(&w), 1, "kept once, not again");
        let (_, a) = log_in(&mut w, &challenge);
        assert_eq!(a.identity_ed25519.0, w.identity.public().ed25519);

        // Another server never held the old account.
        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        assert_eq!(kept(&w), 0);
    }

    /// The playground builds nothing for a note shared to read only, and
    /// says why; the owner's copy of the same note gets its envelope, and
    /// both name the same server document.
    #[test]
    fn the_playground_holds_back_a_note_shared_to_read() {
        let (_d, mut owner, _other, mut bia, note) = owner_bia_and_note();
        owner
            .set_note_text(&note.id, "Lactato acima de quatro pede reavaliação")
            .unwrap();
        invite(&owner, &note.id, 1, &bia, Role::Reader);
        bia.accept_share(1).unwrap();
        let theirs = bia.playground(&note.id).unwrap();
        assert_eq!(theirs.held, Some(crate::Held::ReadOnly));
        assert!(theirs.sealed.is_none() && theirs.checks.is_none());
        let ours = owner.playground(&note.id).unwrap();
        assert_eq!(ours.held, None);
        let checks = ours.checks.unwrap();
        assert!(checks.opens_with_key && checks.other_key_refused);
        assert_eq!(checks.words_looked_for, 5);
        assert!(checks.words_found.is_empty(), "{:?}", checks.words_found);
        assert_eq!(ours.doc, theirs.doc, "one server document for both");
        assert_eq!(ours.account, owner.account().to_hex());
    }

    /// The manifest pushes in `out`, by update id.
    fn manifest_pushes(w: &Workspace, out: &[ClientMsg]) -> Vec<[u8; 16]> {
        let manifest = w.manifest_doc();
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::Push { doc, update, .. } if *doc == manifest => Some(update.0),
                _ => None,
            })
            .collect()
    }

    /// Answers every change of the account index in `out` with a refusal
    /// for the account's space, as a full server does.
    fn refuse_index_pushes(w: &mut Workspace, s: &mut SyncSession, out: &[ClientMsg]) {
        let manifest = w.manifest_doc();
        for update in manifest_pushes(w, out) {
            w.sync_handle(
                s,
                ServerMsg::OverQuota {
                    doc: manifest,
                    update: Fixed(update),
                    limit: QuotaLimit::Storage,
                },
            )
            .unwrap();
        }
    }

    /// Writes `text` into note `note_id` and polls: the update that carries
    /// the edit to `doc` (the poll must send it).
    fn edit_pushed(
        w: &mut Workspace,
        s: &mut SyncSession,
        note_id: &str,
        doc: DocId,
        text: &str,
    ) -> Fixed<16> {
        w.set_note_text(note_id, text).unwrap();
        w.sync_poll(s)
            .unwrap()
            .iter()
            .find_map(|m| match m {
                ClientMsg::Push { doc: d, update, .. } if *d == doc => Some(*update),
                _ => None,
            })
            .expect("the edit goes")
    }

    /// Acknowledges every manifest update not yet on the server (all sent
    /// by earlier polls), returning what the answers sent.
    fn manifest_acked(w: &mut Workspace, s: &mut SyncSession) -> Vec<ClientMsg> {
        manifest_acked_from(w, s, 1).1
    }

    /// The documents whose deletion is owed, on any server.
    fn owed(w: &Workspace) -> Vec<[u8; 16]> {
        w.pending_deletes()
            .unwrap()
            .into_iter()
            .map(|p| p.doc)
            .collect()
    }

    /// Owes the deletion of `docs` on the server in use.
    fn owe(w: &Workspace, docs: &[DocId]) {
        let bytes = w.server_deletes_queued(docs, false).unwrap().unwrap();
        w.store.set_meta(PENDING_DELETES, &bytes).unwrap();
    }

    /// The deletions asked for in `out`.
    fn deletes(out: &[ClientMsg]) -> Vec<DocId> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::DeleteDoc { doc, .. } => Some(*doc),
                _ => None,
            })
            .collect()
    }

    /// Deliverable 7a: an erased note's document is deleted on the server
    /// only after the manifest that drops it is stored there, asked once per
    /// connection, and forgotten when the server answers; the document is
    /// then no longer followed here.
    #[test]
    fn an_erased_note_is_deleted_on_the_server_after_the_manifest() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        w.trash_note(&note_id).unwrap();
        w.purge_note(&note_id).unwrap();
        assert_eq!(owed(&w), vec![doc.0]);

        // The manifest that drops the note goes first; the deletion waits.
        let out = w.sync_poll(&mut s).unwrap();
        assert!(
            !manifest_pushes(&w, &out).is_empty(),
            "the manifest drops the note"
        );
        assert!(deletes(&out).is_empty(), "deleted before the manifest");
        // The last acknowledgement frees the deletion (an answer polls again).
        let out = manifest_acked(&mut w, &mut s);
        assert_eq!(deletes(&out), vec![doc]);
        assert!(
            deletes(&w.sync_poll(&mut s).unwrap()).is_empty(),
            "asked twice"
        );

        w.sync_handle(&mut s, ServerMsg::Deleted { doc, receipt: None })
            .unwrap();
        assert!(owed(&w).is_empty());
        assert!(s.deleting.is_empty());
        assert!(s.parked.contains(&doc));
        assert!(!s.targets.contains_key(&doc));
    }

    /// Phase 14, deliverable 1: a fold asked for by a command (not built by
    /// a poll) records its size too, so a large one refused for the day
    /// pauses only folds and large items, not the small edits that still
    /// fit in the day's small-item room.
    #[test]
    fn a_fold_asked_for_by_a_command_records_its_size() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        // Text that does not compress, larger than a small item.
        let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
        let text: String = (0..SMALL_ITEM + 4096)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                char::from(b'a' + (x % 26) as u8)
            })
            .collect();
        w.set_note_text(&note_id, &text).unwrap();
        let out = w.compact_note(&mut s, &note_id).unwrap();
        let fold = out
            .iter()
            .find_map(|m| match m {
                ClientMsg::Compact { update, .. } => Some(*update),
                _ => None,
            })
            .expect("the fold goes");
        assert!(s.fold_sizes.get(&doc).is_some_and(|n| *n > SMALL_ITEM));
        w.sync_handle(
            &mut s,
            ServerMsg::OverQuota {
                doc,
                update: fold,
                limit: QuotaLimit::Daily,
            },
        )
        .unwrap();
        let day = s.quota_pauses.get(&PauseFor::Day).expect("a pause");
        assert!(day.folds, "folds wait");
        assert!(!day.all, "small edits still go");
    }

    /// Phase 14, deliverable 1: an index whose own history was already
    /// over its room (an account from before the room existed) refuses the
    /// change that drops an erased note. The app does not wait for room
    /// that would never come: it folds the index with that change in the
    /// base, and the note's deletion goes only once the server stored the
    /// fold, so the index that drops it is there first.
    #[test]
    fn a_full_index_folds_to_let_a_deletion_through() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        let manifest = w.manifest_doc();
        let (head, _) = manifest_acked_from(&mut w, &mut s, 1);
        assert_eq!(w.store.cursor(&manifest.0).unwrap(), head);
        w.trash_note(&note_id).unwrap();
        w.purge_note(&note_id).unwrap();

        let out = w.sync_poll(&mut s).unwrap();
        let sent = manifest_pushes(&w, &out);
        assert!(!sent.is_empty(), "the index drops the note");
        assert!(deletes(&out).is_empty());
        for update in sent {
            w.sync_handle(
                &mut s,
                ServerMsg::OverQuota {
                    doc: manifest,
                    update: Fixed(update),
                    limit: QuotaLimit::Items,
                },
            )
            .unwrap();
        }
        assert!(s.manifest_full);

        // The next poll sends the fold in place of the changes, with the
        // removal in its base; the deletion still waits.
        let out = w.sync_poll(&mut s).unwrap();
        assert!(manifest_pushes(&w, &out).is_empty(), "sent one by one");
        assert!(deletes(&out).is_empty(), "deleted before the index");
        let base = out
            .iter()
            .find_map(|m| match m {
                ClientMsg::Compact {
                    doc: d,
                    covers,
                    data,
                    ..
                } if *d == manifest => {
                    assert_eq!(*covers, head);
                    Some(data.to_vec())
                }
                _ => None,
            })
            .expect("the index is folded");
        let plain = w.mk.manifest_key().open(&base).unwrap();
        let folded = crate::manifest::Manifest::load(0xB0B, Some(&plain), &[]).unwrap();
        assert!(!folded.has_note(&note_id), "the base drops the note");
        assert!(
            folds(manifest, &w.sync_poll(&mut s).unwrap()).is_empty(),
            "sent twice"
        );
        // A change made while the fold is on its way is not in it.
        w.create_folder("depois da dobra", None).unwrap();

        w.sync_handle(
            &mut s,
            ServerMsg::Compacted {
                doc: manifest,
                seq: head + 1,
            },
        )
        .unwrap();
        assert!(s.take_poll_wanted());
        assert!(!s.manifest_full);
        assert!(s.manifest_fold.is_none());
        let out = w.sync_poll(&mut s).unwrap();
        assert_eq!(
            manifest_pushes(&w, &out).len(),
            1,
            "the change made meanwhile goes on its own"
        );
        // The deletion goes once the index here is all on the server.
        assert!(deletes(&out).is_empty());
        let (_, out) = manifest_acked_from(&mut w, &mut s, head + 2);
        assert_eq!(deletes(&out), vec![doc], "the deletion goes after the fold");
    }

    /// Phase 14, deliverable 1: a full index the fold for room cannot
    /// help (its base is larger than the server takes, or the server
    /// refuses the fold for the account's ceilings) would hold the
    /// deletion for ever behind the index change. For the rest of the
    /// connection the deletion goes first instead, since it is what frees
    /// the space; the index change stays queued.
    #[test]
    fn a_full_index_that_cannot_fold_lets_the_deletion_go_first() {
        for too_large in [true, false] {
            let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
            let manifest = w.manifest_doc();
            manifest_acked_from(&mut w, &mut s, 1);
            if too_large {
                s.fold_base_cap = 16;
            }
            w.trash_note(&note_id).unwrap();
            w.purge_note(&note_id).unwrap();
            let out = w.sync_poll(&mut s).unwrap();
            refuse_index_pushes(&mut w, &mut s, &out);
            assert!(s.manifest_full);
            let out = w.sync_poll(&mut s).unwrap();
            let out = if too_large {
                assert!(folds(manifest, &out).is_empty(), "too large to send");
                out
            } else {
                let fold = out
                    .iter()
                    .find_map(|m| match m {
                        ClientMsg::Compact { doc: d, update, .. } if *d == manifest => {
                            Some(*update)
                        }
                        _ => None,
                    })
                    .expect("the fold for room goes");
                assert!(deletes(&out).is_empty(), "the fold may still help");
                w.sync_handle(
                    &mut s,
                    ServerMsg::OverQuota {
                        doc: manifest,
                        update: fold,
                        limit: QuotaLimit::Storage,
                    },
                )
                .unwrap();
                w.sync_poll(&mut s).unwrap()
            };
            assert!(s.deletes_before_index, "too_large: {too_large}");
            assert!(!w.store.unsynced_manifest(1).unwrap().is_empty());
            assert_eq!(deletes(&out), vec![doc], "too_large: {too_large}");
            // With the receipt that lets our other devices drop the note
            // if this one never sends the index change.
            let receipt = out
                .iter()
                .find_map(|m| match m {
                    ClientMsg::DeleteDoc { receipt, .. } => receipt.clone(),
                    _ => None,
                })
                .expect("the deletion carries its receipt");
            assert!(w.mk.manifest_key().opens_receipt(&doc, &receipt));
        }
    }

    /// Phase 14, deliverable 1: a routine fold of the index found too
    /// large is not sealed again on this connection, and leaves no claim
    /// of a fold on its way behind: when an index change is then refused
    /// for the account's ceilings, the deletion goes first at once, ahead
    /// of the index changes on the wire, instead of waiting behind them
    /// until the connection ends.
    #[test]
    fn an_index_too_large_to_fold_still_lets_a_later_deletion_go_first() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        let manifest = w.manifest_doc();
        manifest_acked_from(&mut w, &mut s, 1);
        s.fold_base_cap = 16;
        w.store.set_meta(MANIFEST_FOLD, b"routine").unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        assert!(folds(manifest, &out).is_empty(), "too large to send");
        assert!(s.manifest_fold_oversize);
        assert!(s.manifest_fold.is_none(), "no fold is on its way");

        w.trash_note(&note_id).unwrap();
        w.purge_note(&note_id).unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        assert!(deletes(&out).is_empty(), "the index change goes first");
        refuse_index_pushes(&mut w, &mut s, &out);
        let out = w.sync_poll(&mut s).unwrap();
        assert!(s.deletes_before_index);
        assert_eq!(deletes(&out), vec![doc]);

        // From then on, a deletion goes ahead of the index changes.
        let (_d2, mut w2, mut s2, note2, doc2) = synced_edit_acked();
        manifest_acked_from(&mut w2, &mut s2, 1);
        s2.deletes_before_index = true;
        w2.trash_note(&note2).unwrap();
        w2.purge_note(&note2).unwrap();
        let out = w2.sync_poll(&mut s2).unwrap();
        let manifest2 = w2.manifest_doc();
        let delete_at = out
            .iter()
            .position(|m| matches!(m, ClientMsg::DeleteDoc { doc, .. } if *doc == doc2))
            .expect("the deletion goes");
        let push_at = out
            .iter()
            .position(|m| matches!(m, ClientMsg::Push { doc, .. } if *doc == manifest2))
            .expect("the index change goes too");
        assert!(delete_at < push_at);
    }

    /// Phase 14, deliverable 1: when deletions go ahead of the index
    /// changes, a note of ours goes first (its receipt drops it on our other
    /// devices), but a file removed on its own still waits for the index
    /// change that drops it: our other devices learn of it only from that
    /// change. Once the index change is on the server, the file goes too.
    #[test]
    fn a_file_removed_on_its_own_waits_for_the_index_even_when_deletions_go_first() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        manifest_acked_from(&mut w, &mut s, 1);
        s.deletes_before_index = true;
        let file = Fixed([7; 16]);
        let bytes = w.server_deletes_queued(&[file], true).unwrap().unwrap();
        w.store.set_meta(PENDING_DELETES, &bytes).unwrap();
        w.trash_note(&note_id).unwrap();
        w.purge_note(&note_id).unwrap();
        let out = w.sync_poll(&mut s).unwrap();
        assert_eq!(deletes(&out), vec![doc], "the note goes, the file waits");
        let (_, mut out) = manifest_acked_from(&mut w, &mut s, 2);
        out.extend(w.sync_poll(&mut s).unwrap());
        assert_eq!(
            deletes(&out),
            vec![file],
            "the index is there: the file goes"
        );
    }

    /// The pieces of `file` among `out`, by update id, in order.
    fn piece_pushes(out: &[ClientMsg], file: DocId) -> Vec<[u8; 16]> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::Push { doc, update, .. } if *doc == file => Some(update.0),
                _ => None,
            })
            .collect()
    }

    /// The emptied head the settle of `file` among `out` names, if one went.
    fn settle_of(out: &[ClientMsg], file: DocId) -> Option<u64> {
        out.iter().find_map(|m| match m {
            ClientMsg::Settle { doc, reaped_seen } if *doc == file => Some(*reaped_seen),
            _ => None,
        })
    }

    /// Adds a PDF titled `title` (its text padded with `pad`), lets the
    /// server take its document, and gives the attachment, its document and
    /// all that went out meanwhile (the follow and the pieces).
    fn pdf_being_sent(
        w: &mut Workspace,
        s: &mut SyncSession,
        title: &str,
        pad: &str,
    ) -> (String, DocId, Vec<ClientMsg>) {
        let bytes = crate::attachment::tests::pdf(title, None, pad);
        let att = match w.add_pdf(None, "a.pdf", &bytes).unwrap() {
            crate::PdfAdded::Kept { attachment, .. } => attachment.id,
            other => panic!("expected Kept, got {other:?}"),
        };
        let (file, _) = w.asset_doc(&att);
        let mut out = w.sync_poll(s).unwrap();
        out.extend(
            w.sync_handle(
                s,
                ServerMsg::Subscribed {
                    doc: file,
                    head: 0,
                    writable: true,
                },
            )
            .unwrap(),
        );
        out.extend(w.sync_poll(s).unwrap());
        (att, file, out)
    }

    /// Phase 14, deliverable 1 (protocol 13): a file added here is followed
    /// as an upload, settled once every piece and the index listing it are
    /// on the server, and only once a connection. An emptying the server
    /// reports sends every piece again; a late `Ack` from before it is not
    /// taken (that piece goes again too); the settle that follows names the
    /// emptying, an emptying said again sends nothing more, and the server's
    /// `Settled` leaves nothing owed.
    #[test]
    fn an_upload_is_settled_and_sent_again_after_an_emptying() {
        let (_d, mut w, mut s, head, _) = vault_all_sent();
        let (att, file, out) = pdf_being_sent(&mut w, &mut s, "Pedaços órfãos", "um");
        assert!(
            out.iter().any(|m| matches!(m, ClientMsg::Subscribe { docs }
                if docs.iter().any(|d| d.doc == file && d.intent == SubIntent::Upload))),
            "followed as an upload"
        );
        let pushes = piece_pushes(&out, file);
        assert!(!pushes.is_empty());
        assert_eq!(settle_of(&out, file), None, "the pieces are on their way");
        for (i, u) in pushes.iter().enumerate() {
            w.sync_handle(&mut s, ack(file, *u, i as u64 + 1)).unwrap();
        }
        assert_eq!(
            settle_of(&w.sync_poll(&mut s).unwrap(), file),
            None,
            "the index listing it is not there yet"
        );
        let (_, mut out) = manifest_acked_from(&mut w, &mut s, head + 1);
        out.extend(w.sync_poll(&mut s).unwrap());
        assert_eq!(settle_of(&out, file), Some(0));
        assert_eq!(
            settle_of(&w.sync_poll(&mut s).unwrap(), file),
            None,
            "once a connection"
        );
        // The server emptied it before the settle: every piece goes again.
        let out = w
            .sync_handle(&mut s, ServerMsg::Reaped { doc: file, head: 5 })
            .unwrap();
        let again = piece_pushes(&out, file);
        assert_eq!(again, pushes);
        // A late answer for a piece that went before the emptying.
        let out = w.sync_handle(&mut s, ack(file, again[0], 2)).unwrap();
        assert_eq!(
            w.store.unpushed_pieces(100).unwrap().len(),
            pushes.len(),
            "not taken as on the server"
        );
        assert_eq!(piece_pushes(&out, file), vec![again[0]], "it goes again");
        let mut acked = Vec::new();
        for (i, u) in again.iter().enumerate() {
            acked.extend(w.sync_handle(&mut s, ack(file, *u, 6 + i as u64)).unwrap());
        }
        assert!(w.store.unpushed_pieces(100).unwrap().is_empty());
        assert_eq!(settle_of(&acked, file), Some(5), "the settle names it");
        // Said again (as when it is followed anew): nothing goes again.
        let out = w
            .sync_handle(&mut s, ServerMsg::Reaped { doc: file, head: 5 })
            .unwrap();
        assert!(piece_pushes(&out, file).is_empty());
        assert_eq!(settle_of(&out, file), None, "the settle is on its way");
        assert!(w.store.unpushed_pieces(100).unwrap().is_empty());
        w.sync_handle(&mut s, ServerMsg::Settled { doc: file })
            .unwrap();
        assert!(w.store.settles_ready(10).unwrap().is_empty());
        assert_eq!(w.store.unsettled_reaped_seen(&att).unwrap(), None);
        // A live notice of that same emptying, arriving after the answer.
        let out = w
            .sync_handle(&mut s, ServerMsg::Reaped { doc: file, head: 5 })
            .unwrap();
        assert!(piece_pushes(&out, file).is_empty(), "old news");
        assert!(w.store.unpushed_pieces(100).unwrap().is_empty());
        assert_eq!(w.store.unsettled_reaped_seen(&att).unwrap(), None);
    }

    /// A settle that was not sent after all (the caller gave the output
    /// back) goes on a later poll of the same connection, not only on the
    /// next one.
    #[test]
    fn a_settle_given_back_goes_on_a_later_poll() {
        let (_d, mut w, mut s, head, _) = vault_all_sent();
        let (_, file, out) = pdf_being_sent(&mut w, &mut s, "Devolvido", "um");
        for (i, u) in piece_pushes(&out, file).iter().enumerate() {
            w.sync_handle(&mut s, ack(file, *u, i as u64 + 1)).unwrap();
        }
        let (_, mut out) = manifest_acked_from(&mut w, &mut s, head + 1);
        out.extend(w.sync_poll(&mut s).unwrap());
        assert_eq!(settle_of(&out, file), Some(0));
        s.release(&out);
        assert_eq!(settle_of(&w.sync_poll(&mut s).unwrap(), file), Some(0));
    }

    /// Phase 14 (protocol 13): a file this device waits for, whose upload
    /// the server emptied before it was finished, is listed as on its way
    /// and not finished, with how much of it came. The mark goes once a
    /// piece past the emptying comes (the sending device sends it again);
    /// the notice said again after that does not bring it back; the file is
    /// kept once its last piece comes.
    #[test]
    fn an_awaited_file_left_unfinished_says_so_until_it_is_sent_again() {
        let (_d, mut w, mut s, _, _) = vault_all_sent();
        // Two pieces: a little over one piece of text.
        let pad = "x".repeat(qn_crypto::ASSET_CHUNK + 64);
        let (att, file, out) = pdf_being_sent(&mut w, &mut s, "Esperado", &pad);
        let pieces: Vec<ByteBuf> = out
            .iter()
            .filter_map(|m| match m {
                ClientMsg::Push { doc, data, .. } if *doc == file => Some(data.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(pieces.len(), 2);
        // Kept on another device only: this one waits for it.
        let note = w.store.attachment(&att).unwrap().note_id;
        w.store.delete_attachment(&att).unwrap();
        let incoming = |w: &Workspace| w.incoming_attachments(&note).unwrap();
        let shown = incoming(&w);
        assert_eq!(shown.len(), 1);
        assert_eq!(
            (shown[0].id.as_str(), shown[0].received, shown[0].pieces),
            (att.as_str(), 0, 2)
        );
        assert!(!shown[0].interrupted);
        let piece = |seq: u64, data: &ByteBuf| ServerMsg::Updates {
            doc: file,
            items: vec![Item {
                seq,
                data: data.clone(),
                kind: ItemKind::Data,
            }],
            live: true,
        };
        w.sync_handle(&mut s, piece(1, &pieces[0])).unwrap();
        s.take_changes();
        // The server emptied it: the window says so.
        w.sync_handle(&mut s, ServerMsg::Reaped { doc: file, head: 4 })
            .unwrap();
        assert!(s.take_changes().incoming.contains(&note));
        assert!(incoming(&w)[0].interrupted, "left unfinished");
        // A piece past the emptying that does not fit the file is skipped:
        // it moves the cursor but says nothing of the upload going on.
        let bad = ByteBuf::from(b"xyz".to_vec());
        w.sync_handle(&mut s, piece(5, &bad)).unwrap();
        assert!(incoming(&w)[0].interrupted, "a skipped piece is no news");
        // The sending device sends it again: a piece past the emptying.
        w.sync_handle(&mut s, piece(6, &pieces[0])).unwrap();
        let changes = s.take_changes();
        assert!(changes.incoming.contains(&note));
        assert!(changes.attachments.is_empty(), "nothing kept changed");
        let shown = incoming(&w);
        assert_eq!((shown[0].received, shown[0].interrupted), (1, false));
        // Said again, as each time it is followed until it is settled.
        w.sync_handle(&mut s, ServerMsg::Reaped { doc: file, head: 4 })
            .unwrap();
        assert!(!incoming(&w)[0].interrupted, "old news");
        // The last piece: kept, no longer on its way, the mark gone.
        s.take_changes();
        w.sync_handle(&mut s, piece(7, &pieces[1])).unwrap();
        assert!(s.take_changes().attachments.contains(&note));
        assert!(w.store.attachment(&att).is_ok());
        assert!(incoming(&w).is_empty());
        assert_eq!(w.store.upload_interrupted(&att).unwrap(), None);
        // A mark for a file no longer listed goes with the next tidy-up.
        w.store.mark_upload_interrupted("removido", 2).unwrap();
        w.finish_inbox(&mut Vec::new()).unwrap();
        assert!(w.store.interrupted_uploads().unwrap().is_empty());
    }

    /// Phase 14: a file another device lists on a note before sending a
    /// piece of it, or takes off before it came, changes that note's list
    /// of files on their way, and the window is told (as `incoming`, not
    /// as a reload of the note's record).
    #[test]
    fn a_file_listed_or_taken_off_elsewhere_tells_its_note() {
        let (_d, mut w, mut s, _, doc) = vault_all_sent();
        let (att, _, _) = pdf_being_sent(&mut w, &mut s, "Do outro lado", "um");
        let note = w.store.attachment(&att).unwrap().note_id;
        let from = manifest_next(&w);
        let (head, _) = manifest_acked_from(&mut w, &mut s, from);
        s.take_changes();
        // Another device lists a different file on the same note.
        let mut other = w.manifest.attachment(&att).unwrap();
        other.id = "chegando".into();
        other.fingerprint = "outro".into();
        let listed = foreign(&w, |m| m.put_attachment(&other));
        w.sync_handle(&mut s, one_update(doc, head + 1, listed))
            .unwrap();
        assert!(s.take_changes().incoming.contains(&note));
        let shown = w.incoming_attachments(&note).unwrap();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].id, "chegando");
        // It takes it off before sending a piece.
        let gone = foreign(&w, |m| m.remove_attachment("chegando"));
        w.sync_handle(&mut s, one_update(doc, head + 2, gone))
            .unwrap();
        assert!(s.take_changes().incoming.contains(&note));
        assert!(w.incoming_attachments(&note).unwrap().is_empty());
    }

    /// Phase 14 deliverable 3: an entry whose size or piece count is past
    /// the 100 MB ceiling, or whose count does not match its size, is not
    /// followed nor shown as on its way, and a piece sent for it is not
    /// kept: a made-up count of millions of pieces costs nothing here.
    #[test]
    fn a_file_listed_past_the_ceiling_is_not_awaited() {
        let (_d, mut w, mut s, _, doc) = vault_all_sent();
        let (att, _, _) = pdf_being_sent(&mut w, &mut s, "Teto", "um");
        let note = w.store.attachment(&att).unwrap().note_id;
        let from = manifest_next(&w);
        let (head, _) = manifest_acked_from(&mut w, &mut s, from);
        let base = w.manifest.attachment(&att).unwrap();
        let ceiling = crate::attachment::MAX_ATTACHMENT_BYTES as u64;
        let odd = [
            ("milhoes", base.size, u32::MAX),
            ("um-a-menos", base.size, base.pieces + 1),
            (
                "grande-demais",
                ceiling + 1,
                crate::attachment::piece_count(ceiling + 1),
            ),
        ];
        for (i, (id, size, pieces)) in odd.into_iter().enumerate() {
            let mut entry = base.clone();
            entry.id = id.into();
            entry.fingerprint = format!("outro-{id}");
            entry.size = size;
            entry.pieces = pieces;
            assert!(!entry.fits(), "{id}");
            let listed = foreign(&w, |m| m.put_attachment(&entry));
            w.sync_handle(&mut s, one_update(doc, head + 1 + i as u64, listed))
                .unwrap();
            assert!(w.incoming_attachments(&note).unwrap().is_empty(), "{id}");
            assert!(!w.awaited_files().unwrap().iter().any(|a| a.id == id));
            // A piece that names it is not kept either.
            let mut blob = 0u32.to_be_bytes().to_vec();
            blob.extend_from_slice(&pieces.to_be_bytes());
            blob.extend_from_slice(b"selado");
            assert!(!w.take_piece(&entry, &blob).unwrap(), "{id}");
            assert_eq!(w.store.inbox_count(id).unwrap(), 0);
        }
        // The file as its own devices list it still fits.
        assert!(base.fits());
    }

    /// The notes told when the list of awaited files changes: added, gone,
    /// moved (both notes), and none when nothing changed.
    #[test]
    fn changed_notes_names_every_note_whose_awaited_files_changed() {
        let map = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            pairs
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        let before = map(&[("a", "n1"), ("b", "n2"), ("c", "n3")]);
        let after = map(&[("a", "n1"), ("c", "n4"), ("d", "n5")]);
        let notes: Vec<String> = changed_notes(&before, &after).into_iter().collect();
        assert_eq!(notes, ["n2", "n3", "n4", "n5"]);
        assert!(changed_notes(&before, &before).is_empty());
    }

    /// Phase 14, deliverable 1 (protocol 13): a file received from another
    /// device is settled from here too (its own device may have stopped
    /// before it could). When the server answers that the document was
    /// emptied, this device sends the whole file again, as an upload, and
    /// settles it naming that emptying.
    #[test]
    fn a_received_file_settles_and_fills_an_emptied_upload() {
        let (_d, mut w, mut s, head, _) = vault_all_sent();
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let row = qn_store::AttachmentRow {
            id: "recebido".into(),
            note_id: note,
            name: "r.pdf".into(),
            mime: "application/pdf".into(),
            size: 3,
            sha256: "h".into(),
            doi: None,
            key: vec![1],
            created_at: 1,
        };
        w.store
            .put_received_attachment(&row, &[b"um".to_vec(), b"dois".to_vec()])
            .unwrap();
        let (file, _) = w.asset_doc("recebido");
        let (_, mut out) = manifest_acked_from(&mut w, &mut s, head + 1);
        out.extend(w.sync_poll(&mut s).unwrap());
        assert_eq!(settle_of(&out, file), Some(0));
        let mut out = w
            .sync_handle(&mut s, ServerMsg::Reaped { doc: file, head: 3 })
            .unwrap();
        assert!(
            out.iter().any(|m| matches!(m, ClientMsg::Subscribe { docs }
                if docs.iter().any(|d| d.doc == file && d.intent == SubIntent::Upload))),
            "followed as an upload to send it again"
        );
        out.extend(
            w.sync_handle(
                &mut s,
                ServerMsg::Subscribed {
                    doc: file,
                    head: 3,
                    writable: true,
                },
            )
            .unwrap(),
        );
        let pushes = piece_pushes(&out, file);
        assert_eq!(pushes.len(), 2, "the whole file goes again");
        let mut acked = Vec::new();
        for (i, u) in pushes.iter().enumerate() {
            acked.extend(w.sync_handle(&mut s, ack(file, *u, 4 + i as u64)).unwrap());
        }
        assert_eq!(settle_of(&acked, file), Some(3));
    }

    /// Phase 14, deliverable 1: a fold of the index answered while an
    /// earlier change of another device is still unread leaves the cursor
    /// where it is, but keeps the base's place with our own: reading that
    /// change moves the cursor past the base too, so the next fold takes it
    /// in instead of leaving it behind in the log.
    #[test]
    fn a_fold_answered_before_an_earlier_change_is_read_past_after_it() {
        let (_d, mut w, mut s, _note_id, _doc) = synced_edit_acked();
        let manifest = w.manifest_doc();
        let (last, _) = manifest_acked_from(&mut w, &mut s, 1);
        assert_eq!(w.store.cursor(&manifest.0).unwrap(), last);
        s.manifest_fold = Some(([9; 16], b"token".to_vec()));
        w.sync_handle(
            &mut s,
            ServerMsg::Compacted {
                doc: manifest,
                seq: last + 2,
            },
        )
        .unwrap();
        assert_eq!(
            w.store.cursor(&manifest.0).unwrap(),
            last,
            "a change waits before it"
        );
        assert_eq!(w.manifest_own(&manifest).unwrap(), vec![last + 2]);
        // The earlier change is read: the cursor moves over the base too.
        w.store.advance_cursor(&manifest.0, last + 1).unwrap();
        w.manifest_skip_own().unwrap();
        assert_eq!(w.store.cursor(&manifest.0).unwrap(), last + 2);
        assert!(w.manifest_own(&manifest).unwrap().is_empty());
    }

    /// Phase 14, deliverable 1: a fold asked for directly waits while the
    /// owner's folds are paused (one was turned back for the day), before
    /// anything is scrubbed or sealed, and goes once the pause ends.
    #[test]
    fn a_direct_fold_waits_for_the_folds_pause() {
        let (_d, mut w, mut s, note_id, _doc) = synced_edit_acked();
        w.set_note_text(&note_id, "texto novo").unwrap();
        s.quota_pauses.insert(
            PauseFor::Day,
            QuotaPause {
                all: false,
                folds: true,
                until: i64::MAX,
            },
        );
        s.pauses_loaded = true;
        let refused = w.compact_note(&mut s, &note_id).unwrap_err();
        assert!(matches!(refused, CoreError::Invalid(_)), "{refused}");
        assert!(s.folds_in_flight.is_empty(), "nothing was sealed");
        s.quota_pauses.clear();
        let out = w.compact_note(&mut s, &note_id).unwrap();
        assert!(
            out.iter().any(|m| matches!(m, ClientMsg::Compact { .. })),
            "the pause ended: the fold goes"
        );
    }

    /// Phase 14, deliverable 1: a pause outlives the connection. A device
    /// that reconnects keeps waiting until the pause's time is up (never
    /// longer than a fresh pause), instead of knocking again at once; a
    /// pause about another server is dropped.
    #[test]
    fn a_quota_pause_survives_a_reconnect() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        let update = edit_pushed(&mut w, &mut s, &note_id, doc, "mais texto");
        w.sync_handle(
            &mut s,
            ServerMsg::OverQuota {
                doc,
                update,
                limit: QuotaLimit::Daily,
            },
        )
        .unwrap();
        assert!(w.store.meta(QUOTA_PAUSES).unwrap().is_some(), "kept");

        // A new connection reads it back.
        let mut again = SyncSession::new();
        w.quota_pauses_loaded(&mut again);
        let day = again
            .quota_pauses
            .get(&PauseFor::Day)
            .expect("still paused");
        assert!(day.all, "a small item did not fit: nothing goes");
        assert!(day.until <= now_ms() + QUOTA_RETRY_MS);

        // A pause from a clock set back is cut to a fresh pause's length.
        let mut saved: SavedPauses =
            serde_json::from_slice(&w.store.meta(QUOTA_PAUSES).unwrap().unwrap()).unwrap();
        saved.pauses[0].1.until = i64::MAX;
        w.store
            .set_meta(QUOTA_PAUSES, &serde_json::to_vec(&saved).unwrap())
            .unwrap();
        let mut later = SyncSession::new();
        w.quota_pauses_loaded(&mut later);
        let day = later
            .quota_pauses
            .get(&PauseFor::Day)
            .expect("still paused");
        assert!(day.until <= now_ms() + QUOTA_RETRY_MS);

        // Another server starts without it.
        saved.server = "wss://outro.exemplo.com/v1/sync".into();
        w.store
            .set_meta(QUOTA_PAUSES, &serde_json::to_vec(&saved).unwrap())
            .unwrap();
        let mut other = SyncSession::new();
        w.quota_pauses_loaded(&mut other);
        assert!(other.quota_pauses.is_empty());

        // Ended pauses are not kept.
        saved.server = w.configured_server().unwrap().unwrap();
        saved.pauses[0].1.until = 1;
        w.store
            .set_meta(QUOTA_PAUSES, &serde_json::to_vec(&saved).unwrap())
            .unwrap();
        let mut done = SyncSession::new();
        w.quota_pauses_loaded(&mut done);
        assert!(done.quota_pauses.is_empty());
    }

    /// Phase 14, deliverable 1: a deletion another device of ours proved
    /// with its receipt drops the note here at once, with the index change
    /// that drops it, even if that device never sends its own (it went
    /// offline right after deleting, with its index change still queued).
    /// A receipt that does not open under this account's key, or one for
    /// another document, changes nothing: the server alone never makes a
    /// note go.
    #[test]
    fn a_proven_deletion_drops_the_note_without_waiting_for_the_index() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        manifest_acked_from(&mut w, &mut s, 1);
        let seal = |key: &qn_crypto::ManifestKey, d: DocId| {
            Some(ByteBuf::from(key.seal_receipt(&d).unwrap()))
        };
        let forged = seal(
            &qn_crypto::MasterKey::generate().unwrap().manifest_key(),
            doc,
        );
        let elsewhere = seal(&w.mk.manifest_key(), Fixed([0x77; 16]));
        for receipt in [None, forged, elsewhere] {
            w.sync_handle(&mut s, ServerMsg::Deleted { doc, receipt })
                .unwrap();
            assert!(
                w.store.note(&note_id).is_ok(),
                "dropped on the server's word"
            );
            assert!(w.store.unsynced_manifest(1).unwrap().is_empty());
        }
        s.take_changes();

        let receipt = seal(&w.mk.manifest_key(), doc);
        w.sync_handle(&mut s, ServerMsg::Deleted { doc, receipt })
            .unwrap();
        assert!(w.store.note(&note_id).is_err(), "the note goes here");
        assert!(
            !w.store.unsynced_manifest(1).unwrap().is_empty(),
            "the index change that drops it goes from here"
        );
        assert!(owed(&w).is_empty(), "already deleted on the server");
        assert!(s.take_changes().tree, "the window reads the list again");
    }

    /// Phase 14, deliverable 1: when the server says the account is full,
    /// the change stays queued here and sending pauses: large items first,
    /// everything but key changes once even a small one did not fit. The
    /// person is told once, the space used is asked for, and the pause
    /// ends after a while or as soon as a deletion frees space.
    #[test]
    fn a_full_account_pauses_sending_until_space_comes_free() {
        let (_d, mut w, mut s, note_id, doc) = synced_edit_acked();
        let edit = edit_pushed(&mut w, &mut s, &note_id, doc, "mais uma edição");
        let answer = w
            .sync_handle(
                &mut s,
                ServerMsg::OverQuota {
                    doc,
                    update: edit,
                    limit: QuotaLimit::Storage,
                },
            )
            .unwrap();
        assert_eq!(answer, vec![ClientMsg::Usage], "asks for the space used");
        let said = s.take_changes().errors;
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("full"), "{said:?}");
        // A small item was refused: nothing of content goes, the edit stays
        // queued, and the person is not told again.
        let pushes = |out: &[ClientMsg]| {
            out.iter()
                .filter(|m| {
                    matches!(
                        m,
                        ClientMsg::Push {
                            kind: ItemKind::Data,
                            ..
                        }
                    )
                })
                .count()
        };
        assert_eq!(pushes(&w.sync_poll(&mut s).unwrap()), 0);
        assert!(
            w.store
                .unsynced_after(0, 10)
                .unwrap()
                .iter()
                .any(|(n, _)| *n == note_id)
        );
        w.sync_handle(
            &mut s,
            ServerMsg::OverQuota {
                doc,
                update: edit,
                limit: QuotaLimit::Storage,
            },
        )
        .unwrap();
        assert!(s.take_changes().errors.is_empty());
        // A deletion on the server frees space: the edit goes again.
        w.sync_handle(
            &mut s,
            ServerMsg::Deleted {
                doc: Fixed([0x5e; 16]),
                receipt: None,
            },
        )
        .unwrap();
        assert_eq!(pushes(&w.sync_poll(&mut s).unwrap()), 1);

        // The answer to asking for the space used reaches the screen.
        let usage = qn_sync_proto::Usage {
            stored: 10,
            stored_max: 20,
            items: 1,
            items_max: 5,
            sent_today: 3,
            sent_max: 30,
            day_ends_in: 60,
        };
        assert_eq!(w.sync_usage(&s).unwrap(), vec![ClientMsg::Usage]);
        w.sync_handle(&mut s, ServerMsg::Usage(usage)).unwrap();
        assert_eq!(s.take_changes().usage, Some(usage));
    }

    /// The pause holds back large items only when a large one was refused,
    /// never key changes, and ends on its own after a while.
    #[test]
    fn the_pause_tells_large_items_from_small_ones_and_ends() {
        let d = tempfile::tempdir().unwrap();
        let w = workspace(&d);
        let mut s = SyncSession::ready_for_tests();
        let own = PauseFor::Owner(w.account().0);
        let push = |n: u8, len: usize, kind| ClientMsg::Push {
            doc: Fixed([1; 16]),
            update: Fixed([n; 16]),
            data: ByteBuf::from(vec![0; len]),
            kind,
        };
        let now = 1_000;
        let pause = |all| QuotaPause {
            all,
            folds: false,
            until: now + 10,
        };
        s.quota_pauses.insert(own, pause(false));
        let mut out = vec![
            push(1, SMALL_ITEM + 1, ItemKind::Data),
            push(2, 10, ItemKind::Data),
            push(3, SMALL_ITEM + 1, ItemKind::KeyEpoch),
        ];
        s.in_flight.insert([1; 16]);
        w.hold_for_quota(&mut s, &mut out);
        assert_eq!(out.len(), 2, "the large edit waits");
        assert!(
            !s.in_flight.contains(&[1; 16]),
            "and is offered again later"
        );
        assert_eq!(s.push_sizes.get(&[2; 16]), Some(&10));
        s.quota_pauses.insert(own, pause(true));
        let mut out = vec![push(4, 10, ItemKind::Data), push(5, 10, ItemKind::KeyEpoch)];
        w.hold_for_quota(&mut s, &mut out);
        assert_eq!(out, vec![push(5, 10, ItemKind::KeyEpoch)]);
        s.end_quota_pauses(now + 10);
        let mut out = vec![push(4, 10, ItemKind::Data)];
        w.hold_for_quota(&mut s, &mut out);
        assert_eq!(out.len(), 1, "the pause ended");
        assert!(s.quota_pauses.is_empty());
    }

    /// A full owner holds back only changes to that owner's documents, and
    /// small changes to our account index never wait for our own ceilings
    /// (so a full account can still delete notes); the day's pause holds
    /// back everything this device sends.
    #[test]
    fn a_full_owner_holds_back_only_their_documents() {
        let (mine, theirs) = ([1; 16], [2; 16]);
        let mut s = SyncSession::ready_for_tests();
        s.quota_pauses.insert(
            PauseFor::Owner(theirs),
            QuotaPause {
                all: true,
                folds: true,
                until: i64::MAX,
            },
        );
        assert!(s.quota_holds(theirs, false, 10));
        assert!(!s.quota_holds(mine, false, 10), "our own notes still go");
        assert!(!s.quota_holds(mine, false, SMALL_ITEM + 1));
        assert!(s.folds_held(theirs) && !s.folds_held(mine));
        s.quota_pauses.insert(
            PauseFor::Owner(mine),
            QuotaPause {
                all: true,
                folds: false,
                until: i64::MAX,
            },
        );
        assert!(s.quota_holds(mine, false, 10));
        assert!(!s.quota_holds(mine, true, 10), "a small index change goes");
        assert!(
            s.quota_holds(mine, true, SMALL_ITEM + 1),
            "a large one waits"
        );
        s.quota_pauses.clear();
        s.quota_pauses.insert(
            PauseFor::Day,
            QuotaPause {
                all: true,
                folds: false,
                until: i64::MAX,
            },
        );
        assert!(s.quota_holds(mine, true, 10) && s.quota_holds(theirs, false, 10));
    }

    /// CodeRabbit on PR 91: for the day, a small item turned away means
    /// the small-item room is used up, so nothing small and no fold goes
    /// until the pause ends; a large fold turned away still lets small
    /// changes through. For an owner's ceilings a refused change pauses
    /// changes only (a fold that frees space still goes).
    #[test]
    fn a_refusal_for_the_day_holds_back_what_no_longer_fits() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let mut s = SyncSession::ready_for_tests();
        let doc = Fixed([1; 16]);
        let flags = |s: &SyncSession, k: PauseFor| {
            let p = s.quota_pauses.get(&k).expect("a pause");
            (p.all, p.folds)
        };

        s.in_flight.insert([1; 16]);
        s.push_sizes.insert([1; 16], 10);
        w.over_quota(&mut s, doc, Fixed([1; 16]), QuotaLimit::Daily);
        assert_eq!(flags(&s, PauseFor::Day), (true, true), "a small change");

        s.quota_pauses.clear();
        s.folds_in_flight.insert(doc, ([2; 16], None));
        s.fold_sizes.insert(doc, SMALL_ITEM + 1);
        w.over_quota(&mut s, doc, Fixed([2; 16]), QuotaLimit::Daily);
        assert_eq!(flags(&s, PauseFor::Day), (false, true), "a large fold");
        assert!(!s.folds_in_flight.contains_key(&doc), "answered");

        s.quota_pauses.clear();
        s.folds_in_flight.insert(doc, ([3; 16], None));
        s.fold_sizes.insert(doc, 100);
        w.over_quota(&mut s, doc, Fixed([3; 16]), QuotaLimit::Daily);
        assert_eq!(flags(&s, PauseFor::Day), (true, true), "a small fold");

        s.quota_pauses.clear();
        s.in_flight.insert([4; 16]);
        s.push_sizes.insert([4; 16], 10);
        w.over_quota(&mut s, doc, Fixed([4; 16]), QuotaLimit::Storage);
        let own = PauseFor::Owner(w.account().0);
        assert_eq!(flags(&s, own), (true, false), "an owner's ceiling");
    }

    /// CodeRabbit on PR 91: the server turning our account index's fold
    /// away for space clears its claim but keeps the debt; no fold of the
    /// index is built (or sealed) while the pause lasts, and it goes again
    /// once the pause ends, on the same connection.
    #[test]
    fn a_refused_index_fold_waits_for_the_pause_and_goes_again() {
        let (_d, mut w, mut s, _, doc) = vault_all_sent();
        folder_removed(&mut w, "pasta secreta");
        w.sync_poll(&mut s).unwrap();
        let from = manifest_next(&w);
        let (_, mut out) = manifest_acked_from(&mut w, &mut s, from);
        out.extend(w.sync_poll(&mut s).unwrap());
        let sent = folds(doc, &out);
        assert_eq!(sent.len(), 1, "the index's fold went");

        w.sync_handle(
            &mut s,
            ServerMsg::OverQuota {
                doc,
                update: Fixed(sent[0].1),
                limit: QuotaLimit::Storage,
            },
        )
        .unwrap();
        assert!(s.manifest_fold.is_none(), "the claim is cleared");
        assert!(w.store.meta(MANIFEST_FOLD).unwrap().is_some(), "still owed");
        assert!(
            folds(doc, &w.sync_poll(&mut s).unwrap()).is_empty(),
            "not built again while the pause lasts"
        );

        s.end_quota_pauses(i64::MAX);
        assert_eq!(
            folds(doc, &w.sync_poll(&mut s).unwrap()).len(),
            1,
            "built again once it ends"
        );
    }

    /// Nothing is queued while sync is off: a note that never reached a
    /// server has nothing there to delete.
    #[test]
    fn erasing_without_sync_queues_no_deletion() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&note.id, "só aqui").unwrap();
        w.trash_note(&note.id).unwrap();
        w.purge_note(&note.id).unwrap();
        assert!(w.store.meta(PENDING_DELETES).unwrap().is_none());
    }

    /// A deletion the server refuses is not asked again; one that was not
    /// sent after all goes on the next poll; and one still owed when the
    /// connection drops goes again on the next.
    #[test]
    fn a_refused_deletion_is_dropped_and_an_unsent_one_goes_again() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let mut s = SyncSession::ready_for_tests();
        let (kept, refused) = (Fixed([7; 16]), Fixed([8; 16]));
        owe(&w, &[kept, refused]);
        w.sync_poll(&mut s).unwrap();
        // The deletions go with the last answer or on the next poll.
        let mut out = manifest_acked(&mut w, &mut s);
        out.extend(w.sync_poll(&mut s).unwrap());
        assert_eq!(deletes(&out), vec![kept, refused]);

        w.sync_handle(
            &mut s,
            ServerMsg::Error {
                code: ErrorCode::Forbidden,
                message: "only the owner can delete a document".into(),
                doc: Some(refused),
            },
        )
        .unwrap();
        assert_eq!(owed(&w), vec![kept.0]);

        s.release(&[ClientMsg::DeleteDoc {
            doc: kept,
            receipt: None,
        }]);
        assert_eq!(deletes(&w.sync_poll(&mut s).unwrap()), vec![kept]);
        let (_, out) = reconnect(&mut w);
        assert_eq!(deletes(&out), vec![kept], "owed again on a new connection");
    }

    /// CodeRabbit on PR 78: erasing a note drops where its signed edits
    /// start and the pass to edit it, the keys qn-store spells out again.
    #[test]
    fn erasing_a_note_drops_its_signing_entries() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap();
        let keys = [
            format!("{}{}", crate::edits::SIGNED_FROM, note.id),
            format!("{}{}", crate::edits::EDITOR_PASS, note.id),
        ];
        for k in &keys {
            w.store.set_meta(k, b"x").unwrap();
        }
        w.trash_note(&note.id).unwrap();
        w.purge_note(&note.id).unwrap();
        for k in &keys {
            assert!(w.store.meta(k).unwrap().is_none(), "{k} was kept");
        }
    }

    /// CodeRabbit on PR 78: a vault whose sync is only paused still owes
    /// the deletion of what it had sent; it goes once sync is back on.
    #[test]
    fn erasing_with_sync_paused_still_owes_the_deletion() {
        let (_d, mut w, _s, note_id, doc) = synced_edit_acked();
        w.disable_sync().unwrap();
        w.trash_note(&note_id).unwrap();
        w.purge_note(&note_id).unwrap();
        assert_eq!(owed(&w), vec![doc.0]);
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let (mut s, _) = reconnect(&mut w);
        let mut out = manifest_acked(&mut w, &mut s);
        out.extend(w.sync_poll(&mut s).unwrap());
        assert_eq!(deletes(&out), vec![doc]);
    }

    /// CodeRabbit on PR 78: a deletion owed to one server is never sent to
    /// the server the vault moved to, nor dropped by its answers; it goes
    /// if the vault comes back.
    #[test]
    fn a_deletion_owed_to_the_old_server_waits_for_it() {
        let (_d, mut w, _s, _note_id, _doc) = synced_edit_acked();
        let gone = Fixed([7; 16]);
        owe(&w, &[gone]);
        let all_sent = |w: &mut Workspace| {
            let (mut s, mut out) = reconnect(w);
            out.extend(manifest_acked(w, &mut s));
            out.extend(w.sync_poll(&mut s).unwrap());
            (s, out)
        };
        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        let (mut s, out) = all_sent(&mut w);
        assert!(deletes(&out).is_empty(), "sent to the new server");
        // Another device's deletion of the same id, heard there.
        w.sync_handle(
            &mut s,
            ServerMsg::Deleted {
                doc: gone,
                receipt: None,
            },
        )
        .unwrap();
        assert_eq!(owed(&w), vec![gone.0], "dropped by the new server");

        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let (_, out) = all_sent(&mut w);
        assert_eq!(deletes(&out), vec![gone]);
    }

    /// CodeRabbit on PR 78: the deletions owed and the manifest change that
    /// drops the note are stored together. When the first cannot be
    /// written, the manifest still lists the note and nothing was queued;
    /// trying again does both.
    #[test]
    fn an_erase_whose_queue_cannot_be_written_changes_nothing() {
        let (_d, mut w, _s, note_id, doc) = synced_edit_acked();
        w.trash_note(&note_id).unwrap();
        let unsent = w.store.unsynced_manifest(u32::MAX).unwrap().len();
        w.store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER no_queue BEFORE INSERT ON meta
                 WHEN NEW.key = 'pending_deletes'
                 BEGIN SELECT RAISE(ABORT, 'refused'); END",
            )
            .unwrap();
        assert!(w.purge_note(&note_id).is_err());
        assert!(w.manifest.has_note(&note_id));
        assert_eq!(w.store.unsynced_manifest(u32::MAX).unwrap().len(), unsent);
        assert!(owed(&w).is_empty());
        assert!(w.store.note(&note_id).is_ok());

        w.store.run_sql_for_tests("DROP TRIGGER no_queue").unwrap();
        w.purge_note(&note_id).unwrap();
        assert!(!w.manifest.has_note(&note_id));
        assert_eq!(owed(&w), vec![doc.0]);
    }

    /// Deliverable 7b: the manifest folds sent by `out`, as (covers, id).
    fn folds(manifest: DocId, out: &[ClientMsg]) -> Vec<(u64, [u8; 16])> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::Compact {
                    doc,
                    covers,
                    update,
                    ..
                } if *doc == manifest => Some((*covers, update.0)),
                _ => None,
            })
            .collect()
    }

    /// A manifest change another device of the account made with `f` on
    /// top of what this one holds, sealed as the server keeps it.
    fn foreign(w: &Workspace, f: impl FnOnce(&crate::manifest::Manifest) -> Result<()>) -> Vec<u8> {
        let snapshot = w.manifest.snapshot().unwrap();
        let other = crate::manifest::Manifest::load(0xB0B, Some(&snapshot), &[]).unwrap();
        let update = other.change(f).unwrap().unwrap();
        let id: [u8; 16] = qn_crypto::random_bytes().unwrap();
        w.mk.manifest_key().seal(&Fixed(id), &update).unwrap()
    }

    /// Another device's new folder named `name` (see [`foreign`]).
    fn foreign_change(w: &Workspace, name: &str) -> Vec<u8> {
        foreign(w, |m| {
            m.put_folder(&crate::manifest::ManifestFolder {
                id: format!("f-{name}"),
                name: name.into(),
                parent: None,
                sort: 0,
                icon: None,
                color: None,
                sensitive: false,
            })
        })
    }

    /// Acknowledges every manifest update not yet on the server, numbering
    /// them from `next` on as the server would; returns the last number and
    /// what the answers sent.
    fn manifest_acked_from(
        w: &mut Workspace,
        s: &mut SyncSession,
        next: u64,
    ) -> (u64, Vec<ClientMsg>) {
        let manifest = w.manifest_doc();
        let pushes: Vec<[u8; 16]> = w
            .store
            .unsynced_manifest(u32::MAX)
            .unwrap()
            .into_iter()
            .filter_map(|u| u.update_id)
            .collect();
        let mut seq = next - 1;
        let mut out = Vec::new();
        for update in pushes {
            seq += 1;
            out.extend(w.sync_handle(s, ack(manifest, update, seq)).unwrap());
        }
        (seq, out)
    }

    /// A vault online and caught up, its manifest all on the server and
    /// read to its end; returns the session and the manifest's last seq.
    fn manifest_all_sent(w: &mut Workspace) -> (SyncSession, u64) {
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let mut s = SyncSession::ready_for_tests();
        w.sync_poll(&mut s).unwrap();
        manifest_caught_up(w, &mut s);
        let (head, _) = manifest_acked_from(w, &mut s, 1);
        let doc = w.manifest_doc();
        assert_eq!(
            w.store.cursor(&doc.0).unwrap(),
            head,
            "acks in a row move the cursor"
        );
        (s, head)
    }

    /// A new vault with its manifest all on the server (see
    /// [`manifest_all_sent`]), with its folder, session, the manifest's last
    /// seq and its document.
    fn vault_all_sent() -> (tempfile::TempDir, Workspace, SyncSession, u64, DocId) {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (s, head) = manifest_all_sent(&mut w);
        let doc = w.manifest_doc();
        (d, w, s, head, doc)
    }

    /// Makes a folder named `name` and deletes it: a removal.
    fn folder_removed(w: &mut Workspace, name: &str) {
        let folder = w.create_folder(name, None).unwrap().id;
        w.delete_folder(&folder).unwrap();
    }

    /// Whether the manifest snapshot this vault stores holds `text`
    /// anywhere in its history.
    fn snapshot_holds(w: &Workspace, text: &str) -> bool {
        let snapshot = w.store.meta("manifest_snapshot").unwrap().unwrap();
        let doc = loro::LoroDoc::new();
        doc.import(&snapshot).unwrap();
        let history = doc
            .export_json_updates(&loro::VersionVector::default(), &doc.oplog_vv())
            .unwrap();
        format!("{history:?}").contains(text)
    }

    /// The seq the server gives the next manifest change this vault sends,
    /// when no other device wrote meanwhile.
    fn manifest_next(w: &Workspace) -> u64 {
        w.store.cursor(&w.manifest_doc().0).unwrap() + 1
    }

    /// Deliverable 7b: a removal owes the server a fold of the manifest's
    /// log, sent once the server holds every change this device sent and
    /// nothing is left to send; the server's answer pays it.
    #[test]
    fn a_removal_folds_the_manifest_once_the_server_holds_it_all() {
        let (_d, mut w, mut s, _, doc) = vault_all_sent();
        folder_removed(&mut w, "pasta secreta");
        assert!(w.store.meta(MANIFEST_FOLD).unwrap().is_some());

        // The removal is still on its way: no fold yet.
        let out = w.sync_poll(&mut s).unwrap();
        assert!(
            folds(doc, &out).is_empty(),
            "folded before the removal was stored"
        );
        let from = manifest_next(&w);
        let (head, out) = manifest_acked_from(&mut w, &mut s, from);

        // The answer to the last change sends it, covering everything.
        assert_eq!(
            folds(doc, &out).iter().map(|f| f.0).collect::<Vec<_>>(),
            vec![head]
        );
        assert!(
            folds(doc, &w.sync_poll(&mut s).unwrap()).is_empty(),
            "sent again while the first is unanswered"
        );

        w.sync_handle(&mut s, ServerMsg::Compacted { doc, seq: head + 1 })
            .unwrap();
        assert!(w.store.meta(MANIFEST_FOLD).unwrap().is_none());
        assert_eq!(
            w.store.cursor(&doc.0).unwrap(),
            head + 1,
            "the base holds nothing new"
        );
        assert!(folds(doc, &w.sync_poll(&mut s).unwrap()).is_empty());
    }

    /// Deliverable 7b: while the server holds changes this device has not
    /// read (another device wrote), the fold waits: it would drop them.
    #[test]
    fn the_manifest_fold_waits_for_what_another_device_wrote() {
        let (_d, mut w, mut s, head, doc) = vault_all_sent();
        folder_removed(&mut w, "pasta secreta");
        w.sync_poll(&mut s).unwrap();
        // Another device's change took head + 1; ours come after it.
        let (last, out) = manifest_acked_from(&mut w, &mut s, head + 2);
        assert_eq!(
            w.store.cursor(&doc.0).unwrap(),
            head,
            "a gap stops the cursor"
        );
        assert!(folds(doc, &out).is_empty());
        assert!(folds(doc, &w.sync_poll(&mut s).unwrap()).is_empty());

        // The other device's change comes after our answers, and nothing
        // else follows it (the server never sends us our own): the cursor
        // steps over ours by itself, and the fold takes all of it in.
        let theirs = foreign_change(&w, "pasta do notebook");
        let out = w
            .sync_handle(&mut s, one_update(doc, head + 1, theirs))
            .unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), last);
        assert!(w.store.meta(MANIFEST_OWN).unwrap().is_none());
        assert!(
            w.manifest
                .folders()
                .iter()
                .any(|f| f.name == "pasta do notebook")
        );
        let mut sent = folds(doc, &out);
        sent.extend(folds(doc, &w.sync_poll(&mut s).unwrap()));
        assert_eq!(sent.iter().map(|f| f.0).collect::<Vec<_>>(), vec![last]);
    }

    /// Deliverable 7b: a removal from another device that cannot be stored
    /// leaves the scrub owed all the same (written before the change), the
    /// copy in memory as the store holds it, and the cursor before it; it
    /// is taken in when it comes again, and the scrub is done.
    #[test]
    fn a_removal_from_elsewhere_that_fails_to_store_stays_owed() {
        let (_d, mut w, mut s, _, doc) = vault_all_sent();
        let folder = w.create_folder("pasta-do-outro", None).unwrap().id;
        w.sync_poll(&mut s).unwrap();
        let from = manifest_next(&w);
        let (head, _) = manifest_acked_from(&mut w, &mut s, from);
        let gone = foreign(&w, |m| m.remove_folder(&folder));

        w.fail_manifest_store = true;
        let failed = w.sync_handle(&mut s, one_update(doc, head + 1, gone.clone()));
        assert!(failed.is_err());
        assert!(w.store.meta(MANIFEST_SCRUB).unwrap().is_some());
        assert_eq!(w.store.cursor(&doc.0).unwrap(), head);
        assert!(w.manifest.folders().iter().any(|f| f.id == folder));

        w.sync_handle(&mut s, one_update(doc, head + 1, gone))
            .unwrap();
        assert!(w.manifest.folders().iter().all(|f| f.id != folder));
        assert!(w.store.meta(MANIFEST_SCRUB).unwrap().is_none());
        assert!(!snapshot_holds(&w, "pasta-do-outro"));
    }

    /// Deliverable 7c: a memory forgotten on another device and a
    /// "remember" exchange saved here before exchanges named their memory,
    /// with the change that forgets it stored here (the cursor past it) but
    /// not projected, since the memory could not be read. Gives the vault's
    /// folder, the vault, its session and the conversation.
    fn memory_forgotten_but_not_projected() -> (tempfile::TempDir, Workspace, SyncSession, String) {
        let (d, mut w, mut s, _, doc) = vault_all_sent();
        let fact = w.remember("Tomo losartana às 8h").unwrap();
        let older = crate::memory::tests::chat_saving(&mut w, &fact, false);
        w.sync_poll(&mut s).unwrap();
        let from = manifest_next(&w);
        let (head, _) = manifest_acked_from(&mut w, &mut s, from);
        let gone = foreign(&w, |m| m.remove_note(&fact.id));
        w.fail_fact_read = true;
        let failed = w.sync_handle(&mut s, one_update(doc, head + 1, gone));
        assert!(failed.is_err());
        assert_eq!(w.store.cursor(&doc.0).unwrap(), head + 1);
        assert!(w.store.note(&fact.id).is_ok());
        assert!(w.store.meta(MANIFEST_PROJECT).unwrap().is_some());
        (d, w, s, older)
    }

    /// Deliverable 7c: the change will not come again, so the next poll
    /// makes this device match it, and the old exchange goes.
    #[test]
    fn a_projection_that_failed_is_tried_again_by_the_next_poll() {
        let (_d, mut w, mut s, older) = memory_forgotten_but_not_projected();
        w.sync_poll(&mut s).unwrap();
        assert!(w.store.meta(MANIFEST_PROJECT).unwrap().is_none());
        crate::memory::tests::lost_the_exchange(&mut w, &older);
    }

    /// Deliverable 7c: closed before the next poll, the vault erases the
    /// unlisted memory when it opens, and keeps its text for the
    /// conversations first.
    #[test]
    fn a_memory_not_projected_before_the_vault_closed_goes_when_it_opens() {
        let (d, w, _, older) = memory_forgotten_but_not_projected();
        drop(w);
        let mut w = Workspace::unlock(d.path(), PASSWORD).unwrap();
        crate::memory::tests::lost_the_exchange(&mut w, &older);
    }

    /// Deliverable 7b: the places of our own changes past the cursor are
    /// kept across connections, so a change of another device read on a
    /// later one still lets the cursor step over ours.
    #[test]
    fn the_cursor_steps_over_our_changes_on_a_later_connection() {
        let (_d, mut w, mut s, head, doc) = vault_all_sent();
        folder_removed(&mut w, "pasta secreta");
        w.sync_poll(&mut s).unwrap();
        let (last, _) = manifest_acked_from(&mut w, &mut s, head + 2);
        assert_eq!(w.store.cursor(&doc.0).unwrap(), head);

        // A new connection, caught up to where the server's log ends.
        let mut s = SyncSession::ready_for_tests();
        w.sync_poll(&mut s).unwrap();
        manifest_caught_up(&mut w, &mut s);
        let theirs = foreign_change(&w, "pasta do notebook");
        w.sync_handle(&mut s, one_update(doc, head + 1, theirs))
            .unwrap();
        assert_eq!(w.store.cursor(&doc.0).unwrap(), last);
    }

    /// Deliverable 7b: an answer to an older fold never pays a newer one
    /// (a removal made while it was on its way), and a fold that was not
    /// sent after all goes on the next poll.
    #[test]
    fn a_newer_manifest_fold_outlives_the_answer_to_an_older_one() {
        let (_d, mut w, mut s, _, doc) = vault_all_sent();

        folder_removed(&mut w, "primeira");
        w.sync_poll(&mut s).unwrap();
        let from = manifest_next(&w);
        let (head, out) = manifest_acked_from(&mut w, &mut s, from);
        assert_eq!(folds(doc, &out).len(), 1);
        s.release(&out);
        let out = w.sync_poll(&mut s).unwrap();
        assert_eq!(folds(doc, &out).len(), 1, "a released fold goes again");

        folder_removed(&mut w, "segunda");
        w.sync_handle(&mut s, ServerMsg::Compacted { doc, seq: head + 1 })
            .unwrap();
        assert!(
            w.store.meta(MANIFEST_FOLD).unwrap().is_some(),
            "the newer removal's fold was paid by the older answer"
        );
        w.sync_poll(&mut s).unwrap();
        let from = manifest_next(&w);
        let (_, out) = manifest_acked_from(&mut w, &mut s, from);
        assert_eq!(folds(doc, &out).len(), 1, "the newer fold goes too");
    }

    /// Deliverable 7b: with sync never set up, a removal leaves nothing to
    /// fold and nothing owed, and the stored history forgets the name.
    #[test]
    fn a_removal_without_sync_scrubs_the_vault_and_owes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        folder_removed(&mut w, "pasta-que-deve-sumir");
        assert!(w.store.meta(MANIFEST_FOLD).unwrap().is_none());
        assert!(w.store.meta(MANIFEST_SCRUB).unwrap().is_none());
        assert!(w.store.manifest_updates().unwrap().is_empty());
        assert!(!snapshot_holds(&w, "pasta-que-deve-sumir"));
    }

    /// A new vault with its manifest all on the server, then sync paused.
    fn vault_paused() -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let (_s, _) = manifest_all_sent(&mut w);
        w.disable_sync().unwrap();
        (d, w)
    }

    /// Deliverable 7b: changes made with sync paused stay owed to the
    /// server through the folds a removal starts (they used to count as
    /// sent, and were lost).
    #[test]
    fn a_removal_with_sync_paused_keeps_what_is_owed() {
        let (_d, mut w) = vault_paused();
        w.create_folder("feita com o sync pausado", None).unwrap();
        let gone = w.create_folder("apagada", None).unwrap().id;
        w.delete_folder(&gone).unwrap();
        assert!(!w.store.unsynced_manifest(1).unwrap().is_empty(), "lost");
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let mut s = SyncSession::ready_for_tests();
        let out = w.sync_poll(&mut s).unwrap();
        let doc = w.manifest_doc();
        assert!(
            out.iter()
                .any(|m| matches!(m, ClientMsg::Push { doc: d, .. } if *d == doc)),
            "what was written while paused is sent"
        );
    }

    /// Deliverable 7b: a stored history that holds a whole copy beside the
    /// scrubbed one (a base stored while the scrub was still owed) opens,
    /// and the scrub is done there and then, not at the next change.
    #[test]
    fn opening_a_vault_does_the_scrub_it_owes() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        w.create_folder("pasta-que-deve-sumir", None).unwrap();
        let whole: Vec<(Vec<u8>, [u8; 16])> = w
            .store
            .manifest_updates()
            .unwrap()
            .into_iter()
            .map(|u| (u.data, u.update_id.unwrap()))
            .collect();
        let folder = w.folders().unwrap().remove(0).id;
        w.delete_folder(&folder).unwrap();
        for (data, _) in &whole {
            // Kept under new ids: the history's own changes, unscrubbed.
            let id: [u8; 16] = qn_crypto::random_bytes().unwrap();
            w.store.append_manifest_update(data, true, &id).unwrap();
        }
        drop(w);

        let w = Workspace::unlock(d.path(), PASSWORD).unwrap();
        assert!(w.folders().unwrap().is_empty());
        assert!(
            w.store.manifest_updates().unwrap().is_empty(),
            "scrubbed on open"
        );
        assert!(!snapshot_holds(&w, "pasta-que-deve-sumir"));
    }

    /// Deliverable 7b: with sync paused, changes not sent yet pile up and
    /// a fold cannot take them in, so they do not count toward one: a long
    /// pause never folds the manifest, or a note, on every change.
    #[test]
    fn a_long_paused_sync_does_not_fold_on_every_change() {
        let (_d, mut w) = vault_paused();
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        for i in 0..=crate::workspace::COMPACT_AFTER_FOR_TESTS {
            w.create_folder(&format!("pasta {i}"), None).unwrap();
            w.set_note_text(&note, &format!("versão {i}")).unwrap();
        }
        assert!(
            w.store.meta(MANIFEST_FOLD).unwrap().is_none(),
            "the manifest was folded while nothing could be"
        );
        assert!(
            w.store.snapshot(&note).unwrap().is_none(),
            "the note was folded while nothing could be"
        );
    }

    /// Deliverable 7b: a vault kept by a version before the scrub holds
    /// the values of every entry it ever removed; its first opening here
    /// scrubs them, without waiting for the next removal.
    #[test]
    fn a_vault_from_before_the_scrub_is_scrubbed_on_its_first_opening() {
        let d = tempfile::tempdir().unwrap();
        let w = workspace(&d);
        let old = crate::manifest::Manifest::load(0xB0B, None, &[]).unwrap();
        old.change(|m| {
            m.put_folder(&crate::manifest::ManifestFolder {
                id: "f".into(),
                name: "pasta-de-antes".into(),
                parent: None,
                sort: 0,
                icon: None,
                color: None,
                sensitive: false,
            })
        })
        .unwrap();
        old.change(|m| m.remove_folder("f")).unwrap();
        w.store
            .set_meta("manifest_snapshot", &old.snapshot().unwrap())
            .unwrap();
        w.store
            .delete_meta(crate::workspace::MANIFEST_SCRUBBED)
            .unwrap();
        assert!(snapshot_holds(&w, "pasta-de-antes"));
        drop(w);

        let w = Workspace::unlock(d.path(), PASSWORD).unwrap();
        assert!(!snapshot_holds(&w, "pasta-de-antes"));
        assert!(
            w.store
                .meta(crate::workspace::MANIFEST_SCRUBBED)
                .unwrap()
                .is_some()
        );
    }
}
