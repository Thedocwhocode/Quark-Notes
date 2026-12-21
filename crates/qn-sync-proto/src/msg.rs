use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;

use crate::{AccountId, DocId, Fixed, Salt, UpdateId};

/// Login proof. The identity key certifies a per-device key, and the device
/// key signs this connection's transcript. Losing a device never exposes the
/// identity key, which stays derived from the vault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Auth {
    pub identity_x25519: Fixed<32>,
    pub identity_ed25519: Fixed<32>,
    pub device: Fixed<32>,
    /// Identity signature over [`crate::device_cert_bytes`].
    pub cert: Fixed<64>,
    pub client_nonce: Fixed<32>,
    /// Device signature over [`crate::auth_transcript`].
    pub signature: Fixed<64>,
    /// The identity's ML-DSA-87 signature over the same
    /// [`crate::device_cert_bytes`] as `cert` (protocol 9). Required once
    /// the server pinned the account's ML-DSA key (see
    /// [`ClientMsg::PutKemCard`]); empty from an app before protocol 9.
    #[serde(default)]
    pub cert_pq: ByteBuf,
}

/// Interest in a document from `since` (exclusive). With `salt`, the
/// document is created for the caller if it does not exist yet, as
/// `intent` says (protocol 13).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sub {
    pub doc: DocId,
    pub salt: Option<Salt>,
    pub since: u64,
    /// Why the device follows it: only says something when the device
    /// creates its own document (with `salt`). An app before protocol 13
    /// sends none, which reads as [`SubIntent::Plain`].
    #[serde(default)]
    pub intent: SubIntent,
}

impl Sub {
    /// Interest in a document that is kept for good once made (a note,
    /// the folder list, or one shared with us): [`SubIntent::Plain`].
    pub fn plain(doc: DocId, salt: Option<Salt>, since: u64) -> Self {
        Self {
            doc,
            salt,
            since,
            intent: SubIntent::Plain,
        }
    }
}

/// How a document the device creates for itself is kept (protocol 13,
/// phase 14 deliverable 1: the pieces of an upload that never finished).
///
/// The server cannot tell a note from an attached file, nor a finished
/// upload from half of one: both are sealed. So the device says it. A
/// file's document starts *provisional*: kept while its upload goes on,
/// and emptied by the server (its space given back) once nobody has
/// written to it for a long time. The device makes it *settled* with
/// [`ClientMsg::Settle`] once every piece is on the server and the folder
/// list that names the file is too; from then on it is kept like any
/// other document.
///
/// > Analogy: a coat check that tags a coat "being collected" while the
/// > pieces of an outfit arrive. A ticket left unclaimed for a month goes
/// > to lost and found; once the whole outfit is in and the owner signs
/// > for it, it stays for as long as they keep the ticket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SubIntent {
    /// Kept for good once made: notes, the folder list, a shared note.
    #[default]
    Plain,
    /// A file whose pieces this device is sending: created provisional,
    /// and each subscription counts as activity, so an upload held back
    /// (a full account) is not taken for abandoned while its device still
    /// connects.
    Upload,
    /// A file this device waits for: created provisional, and never
    /// counted as activity, so a device that only waits cannot keep an
    /// abandoned upload alive. Waiting settles nothing: only a `Settle`
    /// does, from the sending device or from a device of the owner that
    /// has since received the whole file.
    Follow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMsg {
    /// Allowed before login: fetch the vault header to link a new device.
    FetchHeader {
        lookup: Fixed<32>,
    },
    Auth(Auth),
    /// Store this account's encrypted vault header under `lookup`.
    /// `generation` is the header's own counter, in clear: the server refuses
    /// one lower than it holds, so a stolen device cannot roll it back.
    PutHeader {
        lookup: Fixed<32>,
        blob: ByteBuf,
        #[serde(default)]
        generation: u64,
    },
    Subscribe {
        docs: Vec<Sub>,
    },
    Push {
        doc: DocId,
        update: UpdateId,
        data: ByteBuf,
        /// What the item is ([`ItemKind`]). Only the owner may push key
        /// epochs and bases.
        #[serde(default)]
        kind: ItemKind,
    },
    /// Owner only: let another account read (and, as an editor, write) the
    /// document. Granting again changes the role. A new share names the key
    /// version it hands the member (`key_version`): if the document already
    /// has a newer key epoch, the member would get a key that no longer
    /// opens new edits, so the server refuses with `GrantStale`.
    Grant {
        doc: DocId,
        member: AccountId,
        #[serde(default)]
        role: Role,
        #[serde(default)]
        key_version: Option<u32>,
        /// Chosen by the device and echoed in `Granted` / `GrantStale`, so
        /// each reply finds the share it answers (0: none, a role change).
        #[serde(default)]
        nonce: u64,
    },
    /// Owner only: take a member off the document. With `before`, only a
    /// grant made before that point in the document's log is taken off: a
    /// removal decided on one device and sent after the key epoch that
    /// leaves the member out (stored at `before`) does not undo a share
    /// that another device of the owner made after that epoch.
    Revoke {
        doc: DocId,
        member: AccountId,
        #[serde(default)]
        before: Option<u64>,
    },
    /// Drop a sealed share envelope in another account's inbox. A share
    /// names the document and the key version it hands over: the server
    /// stores it only if `to` is still a member and that is the document's
    /// newest key, and answers `EnvelopeStale` otherwise. `nonce` is echoed.
    SendEnvelope {
        to: AccountId,
        payload: ByteBuf,
        #[serde(default)]
        nonce: u64,
        #[serde(default)]
        doc: Option<DocId>,
        #[serde(default)]
        key_version: Option<u32>,
    },
    AckEnvelope {
        id: u64,
    },
    /// This account's devices.
    ListDevices,
    /// Stops a device of this account from logging in, and drops its live
    /// sessions. `signature` is the identity key's signature over
    /// [`crate::device_revoke_bytes`], so the server cannot forge one.
    ///
    /// `pq_signature` (protocol 9) is the identity's ML-DSA-87 signature
    /// over the same bytes, required once the account's ML-DSA key is
    /// pinned.
    RevokeDevice {
        device: Fixed<32>,
        signature: Fixed<64>,
        #[serde(default)]
        pq_signature: ByteBuf,
    },
    /// Closes this account for good, after its keys were changed for new
    /// ones (finding 8). `signature` is the identity key's signature over
    /// [`crate::account_close_bytes`], so neither the server nor someone
    /// holding only a device can close it. The server then refuses logins
    /// to it, drops its devices and deletes what it owned (documents,
    /// memberships, inbox, vault headers); envelopes it already sent stay
    /// with their recipients. Answered with [`ServerMsg::AccountClosed`].
    /// `pq_signature` (protocol 9) is the ML-DSA-87 signature over the same
    /// bytes, required once the account's ML-DSA key is pinned.
    CloseAccount {
        signature: Fixed<64>,
        #[serde(default)]
        pq_signature: ByteBuf,
    },
    /// Owner only: replace everything up to `covers` with one base item
    /// (a sealed snapshot). Old edits are deleted on the server.
    Compact {
        doc: DocId,
        covers: u64,
        update: UpdateId,
        data: ByteBuf,
    },
    /// Owner only: deletes the document for good (protocol 5): its whole
    /// log (edits, key epochs, bases), its members and the share envelopes
    /// that name it. The id stays marked as deleted, so a device that still
    /// lists the note cannot create it again. Members keep the copy they
    /// have, read-only, as after a removal. Answered with
    /// [`ServerMsg::Deleted`], also when the document is already gone (a
    /// retry after a lost answer).
    ///
    /// `receipt` (protocol 12) is the owner's sealed proof of the deletion,
    /// at most [`crate::MAX_DELETE_RECEIPT`]: the server keeps it with the
    /// deleted id and gives it, in [`ServerMsg::Deleted`], to the owner's
    /// devices that still follow the document. A device that can open it
    /// drops the note without waiting for the manifest, so the deletion
    /// reaches every device even if the one that made it never comes back
    /// to send its manifest change.
    DeleteDoc {
        doc: DocId,
        #[serde(default)]
        receipt: Option<ByteBuf>,
    },
    /// Stores this account's ML-KEM card (protocol 7), replacing the one
    /// stored: the identity's signed post-quantum key, which others fetch
    /// to seal shares in the hybrid mode. At most [`crate::MAX_KEM_CARD`];
    /// each app checks the signature against the identity it already
    /// pinned, so a card the server swaps opens nothing. Since protocol 9
    /// the server checks the card too, against the account's own identity:
    /// the first card with an ML-DSA-87 key pins that key for good, and a
    /// later card without it or with another one is refused
    /// ([`crate::DSA_KEY_PINNED`]). Answered with [`ServerMsg::KemCardStored`].
    PutKemCard {
        card: ByteBuf,
    },
    /// Another account's ML-KEM card. Answered with [`ServerMsg::KemCard`].
    FetchKemCard {
        account: AccountId,
    },
    Ping,
    /// How much of this account's ceilings it used (protocol 12): the
    /// space and items its documents hold, and what it sent today.
    /// Answered with [`ServerMsg::Usage`].
    Usage,
    /// Owner only (protocol 13): every piece of this file is on the server
    /// and the folder list that names it is too, so the server keeps its
    /// document for good (see [`SubIntent`]). `reaped_seen` is the newest
    /// [`ServerMsg::Reaped`] head this device took in for it (0: none):
    /// pieces it counts as sent before that were emptied, so if the
    /// server emptied the log since then, it answers `Reaped` again and
    /// keeps the document provisional; otherwise [`ServerMsg::Settled`].
    Settle {
        doc: DocId,
        #[serde(default)]
        reaped_seen: u64,
    },
    /// Deletes this account and what the server keeps of it, for good
    /// (protocol 23, phase 20 deliverable 8d2): everything
    /// [`ClientMsg::CloseAccount`] takes away, and also its devices, the
    /// envelopes it sent that are still waiting, and its identity, card and
    /// usage. The server keeps only the account id, closed, so its other
    /// devices hear that it is closed instead of making it again. Signed
    /// like a close, over [`crate::account_delete_bytes`]. Answered with
    /// [`ServerMsg::AccountDeleted`]; the session ends after it.
    DeleteAccount {
        signature: Fixed<64>,
        #[serde(default)]
        pq_signature: ByteBuf,
    },
}

/// Which of an account's ceilings a push would pass (protocol 12, phase
/// 14). Each is code on the server, not configuration, like the per-address
/// limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuotaLimit {
    /// The bytes kept in the logs of the documents the account owns. An
    /// editor's push counts against the note owner's space.
    Storage,
    /// The number of items (edits, pieces of files, bases) those logs hold.
    Items,
    /// The bytes the account sent in the last day, whoever owns where they
    /// went.
    Daily,
}

/// One account's use of its ceilings, as [`ServerMsg::Usage`] reports it.
/// Small items (an edit, a change of the folder list) get a little room
/// past each ceiling, so an account that is full can still edit and delete
/// notes to free space; the ceilings here are where large items stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// Bytes kept in the account's documents, and the ceiling.
    pub stored: u64,
    pub stored_max: u64,
    /// Items kept in those documents, and the ceiling.
    pub items: u64,
    pub items_max: u64,
    /// Bytes sent since the account's day began, and the ceiling.
    pub sent_today: u64,
    pub sent_max: u64,
    /// Seconds until that day ends and `sent_today` starts again from 0.
    pub day_ends_in: u64,
}

/// What an item in a document's log holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    /// An edit (a sealed CRDT update).
    #[default]
    Data,
    /// A new note key, sealed to each member and signed by the owner.
    KeyEpoch,
    /// A sealed snapshot that replaces the edits before it.
    Base,
}

/// The key version a note's edit or base was sealed under: the first four
/// bytes, big-endian, which stay in clear so devices (and the server) can
/// tell keys apart without opening anything.
pub fn sealed_key_version(data: &[u8]) -> Option<u32> {
    let head: [u8; 4] = data.get(..4)?.try_into().ok()?;
    Some(u32::from_be_bytes(head))
}

/// The version a key epoch announces. Epochs are signed JSON in clear (the
/// keys inside are sealed to each member), so the server can read which
/// key a note is on without learning the key. `None` for anything that is
/// not an epoch.
pub fn key_epoch_version(data: &[u8]) -> Option<u32> {
    #[derive(Deserialize)]
    struct Announced {
        version: u32,
    }
    serde_json::from_slice::<Announced>(data)
        .ok()
        .map(|a| a.version)
}

impl ItemKind {
    /// The kind as stored in the database's `kind` column.
    pub fn code(self) -> i16 {
        match self {
            Self::Data => 0,
            Self::KeyEpoch => 1,
            Self::Base => 2,
        }
    }

    /// The kind a stored code stands for; an unknown code reads as data.
    pub fn from_code(code: i16) -> Self {
        match code {
            1 => Self::KeyEpoch,
            2 => Self::Base,
            _ => Self::Data,
        }
    }
}

/// What a member may do with a shared document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    #[default]
    Editor,
    Reader,
}

impl Role {
    /// The role as stored in the database.
    pub fn code(self) -> i16 {
        match self {
            Self::Editor => 1,
            Self::Reader => 2,
        }
    }

    /// An unknown code reads as the safer role.
    pub fn from_code(code: i16) -> Self {
        if code == 1 {
            Self::Editor
        } else {
            Self::Reader
        }
    }
}

/// One device of an account, as the server knows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub device: Fixed<32>,
    pub created_at: i64,
    pub last_seen: i64,
    pub revoked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub seq: u64,
    pub data: ByteBuf,
    #[serde(default)]
    pub kind: ItemKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    BadRequest,
    Unauthenticated,
    AuthFailed,
    Forbidden,
    NotFound,
    TooLarge,
    Unsupported,
    Internal,
    /// The account was closed (see [`ClientMsg::CloseAccount`]): it cannot
    /// log in, and nothing can be shared with it.
    AccountClosed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerMsg {
    Challenge {
        protocol: u16,
        server_name: String,
        nonce: Fixed<32>,
    },
    Header {
        blob: Option<ByteBuf>,
    },
    Welcome {
        account: AccountId,
        /// The log's generation (protocol 14, phase 14 deliverable 7b): a
        /// random id the server keeps with its data and makes anew whenever
        /// that data came back from a backup. A device that saw another one
        /// before knows the server may have lost what it confirmed since the
        /// backup, and sends everything it holds again. `None` from a server
        /// before protocol 14.
        #[serde(default)]
        generation: Option<Fixed<16>>,
    },
    /// The server stored the update as `seq`. `duplicate` = it already had it.
    Ack {
        doc: DocId,
        update: UpdateId,
        seq: u64,
        duplicate: bool,
    },
    /// Updates in order. `live` = pushed by someone just now, not catch-up.
    Updates {
        doc: DocId,
        items: Vec<Item>,
        live: bool,
    },
    /// `writable` = this account may push edits (owner or editor).
    Subscribed {
        doc: DocId,
        head: u64,
        #[serde(default = "yes")]
        writable: bool,
    },
    Granted {
        doc: DocId,
        member: AccountId,
        #[serde(default)]
        role: Role,
        #[serde(default)]
        nonce: u64,
    },
    /// The owner changed this account's role on a document it follows.
    Access {
        doc: DocId,
        writable: bool,
    },
    Revoked {
        doc: DocId,
        member: AccountId,
    },
    /// A share was refused because the key it hands over is not the
    /// document's newest (`key_version`; 0 if it has no key epoch): older,
    /// or newer than any epoch stored. Nothing changed.
    GrantStale {
        doc: DocId,
        member: AccountId,
        key_version: u32,
        #[serde(default)]
        nonce: u64,
        /// The person's role on the document when this share was turned
        /// back (None: not a member). An earlier grant that went through,
        /// its reply lost with a connection, still shows here, so the
        /// owner's device keeps them with the role the server enforces.
        #[serde(default)]
        member_role: Option<Role>,
    },
    /// The envelope was stored for `to`.
    Sent {
        to: AccountId,
        #[serde(default)]
        nonce: u64,
    },
    /// A share's envelope was not stored: `to` is no longer a member
    /// (`member` false), or the key it hands over is not the document's
    /// newest, `key_version` (seal it again under that key).
    EnvelopeStale {
        to: AccountId,
        nonce: u64,
        key_version: u32,
        member: bool,
    },
    /// A key epoch was refused: the document already holds the epoch for
    /// that version (another device of the owner changed the key first),
    /// and its newest is `key_version`. Nothing was stored.
    EpochStale {
        doc: DocId,
        update: UpdateId,
        key_version: u32,
    },
    Envelope {
        id: u64,
        from: AccountId,
        payload: ByteBuf,
    },
    Devices {
        items: Vec<DeviceInfo>,
    },
    /// A device of this account was revoked (maybe this one).
    DeviceRevoked {
        device: Fixed<32>,
    },
    /// The server replaced the edits up to `covers` with the base at `seq`.
    Compacted {
        doc: DocId,
        seq: u64,
    },
    Error {
        code: ErrorCode,
        message: String,
        doc: Option<DocId>,
    },
    Pong,
    /// This account is closed: the session ends after this message.
    AccountClosed,
    /// The edit or base `update` was sealed under a key older than the
    /// document's newest, `key_version`, and was not stored. The device
    /// waits for that key (its epoch is in the log) and seals it again.
    /// Without this, an edit sealed a moment before a key change arrived
    /// would sit in the log under a key a removed member still holds.
    Stale {
        doc: DocId,
        update: UpdateId,
        key_version: u32,
    },
    /// The document is deleted (see [`ClientMsg::DeleteDoc`]): the answer
    /// to the device that asked, and a notice to the owner's other devices
    /// that follow it. Members hear [`ServerMsg::Revoked`] instead.
    /// `receipt` is the one the owner sent with [`ClientMsg::DeleteDoc`],
    /// for the owner's other devices (also after the
    /// [`crate::DOC_DELETED`] error a device that still lists the note gets
    /// when it follows it again); the device that asked gets none.
    Deleted {
        doc: DocId,
        #[serde(default)]
        receipt: Option<ByteBuf>,
    },
    /// The card of [`ClientMsg::PutKemCard`] is stored.
    KemCardStored,
    /// The answer to [`ClientMsg::FetchKemCard`]: `card` is `None` when the
    /// account published none yet (its app is older than protocol 7, or has
    /// not connected since) or is closed.
    KemCard {
        account: AccountId,
        card: Option<ByteBuf>,
    },
    /// The push of `update` was not stored: it would pass the account's
    /// `limit` (protocol 12). Not a mistake of the device, so the
    /// connection stays open; the device holds the item and tries again on
    /// a later connection, once space was freed or the day turned. Key
    /// epochs are never refused for space, so a removal always goes
    /// through.
    OverQuota {
        doc: DocId,
        update: UpdateId,
        limit: QuotaLimit,
    },
    /// The answer to [`ClientMsg::Usage`].
    Usage(Usage),
    /// The answer to [`ClientMsg::Settle`]: the document is kept for good
    /// (or it is gone, and there is nothing left to keep).
    Settled {
        doc: DocId,
    },
    /// The server emptied this provisional document because nobody wrote to
    /// it for a long time (protocol 13): every item up to `head` is gone and
    /// its space was given back; items after `head` came later and stay. A
    /// device that keeps the file sends its pieces again, and a device that
    /// waits for it keeps waiting. Sent to whoever follows it when it
    /// happens, after `Subscribed` while it is still provisional, and in
    /// answer to a [`ClientMsg::Settle`] that did not see it yet.
    Reaped {
        doc: DocId,
        head: u64,
    },
    /// The account was deleted (see [`ClientMsg::DeleteAccount`]), with
    /// how much went with it: the documents it owned, its devices and the
    /// envelopes it had sent that were still waiting. The device keeps
    /// these in the receipt it hands the person; the session ends after it.
    AccountDeleted {
        docs: u64,
        devices: u64,
        envelopes: u64,
    },
}

/// `true`, the default for a `writable` that an older server leaves out.
fn yes() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode, encode};

    #[test]
    fn messages_roundtrip_as_compact_cbor() {
        let msgs = vec![
            ClientMsg::Ping,
            ClientMsg::Push {
                doc: Fixed([1; 16]),
                update: Fixed([2; 16]),
                data: ByteBuf::from(vec![9; 100]),
                kind: ItemKind::KeyEpoch,
            },
            ClientMsg::Grant {
                doc: Fixed([1; 16]),
                member: Fixed([2; 16]),
                role: Role::Reader,
                key_version: Some(3),
                nonce: 77,
            },
            ClientMsg::SendEnvelope {
                to: Fixed([2; 16]),
                payload: ByteBuf::from(vec![1; 8]),
                nonce: 77,
                doc: Some(Fixed([1; 16])),
                key_version: Some(3),
            },
            ClientMsg::DeleteDoc {
                doc: Fixed([4; 16]),
                receipt: Some(ByteBuf::from(vec![9; 40])),
            },
            ClientMsg::PutKemCard {
                card: ByteBuf::from(vec![5; 40]),
            },
            ClientMsg::FetchKemCard {
                account: Fixed([6; 16]),
            },
            ClientMsg::Usage,
            ClientMsg::RevokeDevice {
                device: Fixed([7; 32]),
                signature: Fixed([8; 64]),
                pq_signature: ByteBuf::from(vec![9; 30]),
            },
            ClientMsg::CloseAccount {
                signature: Fixed([8; 64]),
                pq_signature: ByteBuf::from(vec![9; 30]),
            },
            ClientMsg::DeleteAccount {
                signature: Fixed([10; 64]),
                pq_signature: ByteBuf::from(vec![11; 30]),
            },
            ClientMsg::Subscribe {
                docs: vec![
                    Sub::plain(Fixed([3; 16]), None, 7),
                    Sub {
                        doc: Fixed([4; 16]),
                        salt: Some(Fixed([5; 16])),
                        since: 0,
                        intent: SubIntent::Upload,
                    },
                    Sub {
                        doc: Fixed([6; 16]),
                        salt: Some(Fixed([7; 16])),
                        since: 2,
                        intent: SubIntent::Follow,
                    },
                ],
            },
            ClientMsg::Settle {
                doc: Fixed([4; 16]),
                reaped_seen: 9,
            },
            ClientMsg::Auth(sample_auth()),
        ];
        for m in msgs {
            let bytes = encode(&m).unwrap();
            assert_eq!(decode::<ClientMsg>(&bytes).unwrap(), m);
        }
        // Byte strings, not integer arrays: 100 bytes of data cost ~100 bytes.
        let push = encode(&ClientMsg::Push {
            doc: Fixed([1; 16]),
            update: Fixed([2; 16]),
            data: ByteBuf::from(vec![9; 100]),
            kind: ItemKind::Data,
        })
        .unwrap();
        assert!(push.len() < 170, "{}", push.len());
    }

    /// A login with every field filled, the ML-DSA certificate included.
    fn sample_auth() -> Auth {
        Auth {
            identity_x25519: Fixed([1; 32]),
            identity_ed25519: Fixed([2; 32]),
            device: Fixed([3; 32]),
            cert: Fixed([4; 64]),
            client_nonce: Fixed([5; 32]),
            signature: Fixed([6; 64]),
            cert_pq: ByteBuf::from(vec![7; 30]),
        }
    }

    /// Protocol 9 added the ML-DSA-87 signatures beside fields that were
    /// already there: a login, revocation or close written without them
    /// still reads, with the new fields empty, so the server can tell "not
    /// sent" from "wrong". The three messages were recorded from v0.9.53's
    /// own `encode` (the fixture file), not made by today's writer, so a
    /// writer and reader changed together cannot hide a break.
    #[test]
    fn messages_without_the_ml_dsa_signatures_still_read() {
        let recorded: Vec<Vec<u8>> = include_str!("fixtures/protocol-8.hex")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .map(|l| {
                (0..l.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&l[i..i + 2], 16).unwrap())
                    .collect()
            })
            .collect();
        let [auth, revoke, close] = recorded.as_slice() else {
            panic!("the fixture holds three messages");
        };
        let ClientMsg::Auth(a) = decode::<ClientMsg>(auth).unwrap() else {
            panic!("not a login");
        };
        let old = Auth {
            cert_pq: ByteBuf::new(),
            ..sample_auth()
        };
        assert_eq!(a, old);
        assert_eq!(
            decode::<ClientMsg>(revoke).unwrap(),
            ClientMsg::RevokeDevice {
                device: Fixed([7; 32]),
                signature: Fixed([8; 64]),
                pq_signature: ByteBuf::new(),
            }
        );
        assert_eq!(
            decode::<ClientMsg>(close).unwrap(),
            ClientMsg::CloseAccount {
                signature: Fixed([8; 64]),
                pq_signature: ByteBuf::new(),
            }
        );
    }

    /// A subscription from an app before protocol 13 has no `intent`, and
    /// a settle written without `reaped_seen` has none either: both read
    /// with the defaults (kept for good; nothing emptied seen), so a frame
    /// that leaves them out is never refused.
    #[test]
    fn subscriptions_and_settles_without_the_new_fields_still_read() {
        // Recorded from the protocol 12 encoder (v0.9.58, main e718462):
        // `ClientMsg::Subscribe` with one `Sub { doc: [1; 16], salt:
        // Some([2; 16]), since: 3 }`. Not made with today's `encode`, so a
        // change to both sides at once cannot hide a frame a deployed app
        // sends.
        const PROTOCOL_12_SUBSCRIBE: &str = "a169537562736372696265a164646f637381a363646f63500101010101010101\
            01010101010101016473616c7450020202020202020202020202020202026573\
            696e636503";
        let hex = PROTOCOL_12_SUBSCRIBE;
        let sub: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        assert_eq!(
            decode::<ClientMsg>(&sub).unwrap(),
            ClientMsg::Subscribe {
                docs: vec![Sub::plain(Fixed([1; 16]), Some(Fixed([2; 16])), 3)],
            }
        );
        // A settle without the field (a new message, so nothing recorded).
        #[derive(Serialize)]
        enum Old {
            Settle { doc: Fixed<16> },
        }
        let settle = encode(&Old::Settle {
            doc: Fixed([1; 16]),
        })
        .unwrap();
        assert_eq!(
            decode::<ClientMsg>(&settle).unwrap(),
            ClientMsg::Settle {
                doc: Fixed([1; 16]),
                reaped_seen: 0,
            }
        );
    }

    #[test]
    fn stale_replies_roundtrip() {
        for m in [
            ServerMsg::Stale {
                doc: Fixed([1; 16]),
                update: Fixed([2; 16]),
                key_version: 7,
            },
            ServerMsg::EpochStale {
                doc: Fixed([1; 16]),
                update: Fixed([2; 16]),
                key_version: 7,
            },
            ServerMsg::EnvelopeStale {
                to: Fixed([3; 16]),
                nonce: 9,
                key_version: 7,
                member: true,
            },
            ServerMsg::GrantStale {
                doc: Fixed([1; 16]),
                member: Fixed([3; 16]),
                key_version: 7,
                nonce: 9,
                member_role: Some(Role::Reader),
            },
            ServerMsg::Deleted {
                doc: Fixed([1; 16]),
                receipt: Some(ByteBuf::from(vec![8; 40])),
            },
            ServerMsg::KemCardStored,
            ServerMsg::KemCard {
                account: Fixed([6; 16]),
                card: Some(ByteBuf::from(vec![5; 40])),
            },
            ServerMsg::KemCard {
                account: Fixed([6; 16]),
                card: None,
            },
            ServerMsg::OverQuota {
                doc: Fixed([1; 16]),
                update: Fixed([2; 16]),
                limit: QuotaLimit::Daily,
            },
            ServerMsg::Usage(Usage {
                stored: 1,
                stored_max: 2,
                items: 3,
                items_max: 4,
                sent_today: 5,
                sent_max: 6,
                day_ends_in: 7,
            }),
            ServerMsg::Settled {
                doc: Fixed([1; 16]),
            },
            ServerMsg::Reaped {
                doc: Fixed([1; 16]),
                head: 12,
            },
            ServerMsg::AccountDeleted {
                docs: 3,
                devices: 2,
                envelopes: 1,
            },
        ] {
            assert_eq!(decode::<ServerMsg>(&encode(&m).unwrap()).unwrap(), m);
        }
    }

    #[test]
    fn key_versions_are_read_from_clear_text_only() {
        assert_eq!(sealed_key_version(&[0, 0, 0, 2, 9, 9]), Some(2));
        assert_eq!(sealed_key_version(&[0, 0, 2]), None);
        let epoch = br#"{"note_id":"n","version":3,"owner":{},"envelopes":[]}"#;
        assert_eq!(key_epoch_version(epoch), Some(3));
        assert_eq!(key_epoch_version(b"\x00\x00\x00\x03sealed"), None);
        assert_eq!(key_epoch_version(br#"{"version":-1}"#), None);
        assert_eq!(key_epoch_version(br#"{"version":4294967296}"#), None);
    }

    #[test]
    fn wrong_lengths_and_garbage_are_rejected() {
        // A Push whose doc id is 15 bytes long.
        #[derive(Serialize)]
        enum Bad {
            Push {
                doc: ByteBuf,
                update: ByteBuf,
                data: ByteBuf,
            },
        }
        let bad = encode(&Bad::Push {
            doc: ByteBuf::from(vec![0; 15]),
            update: ByteBuf::from(vec![0; 16]),
            data: ByteBuf::new(),
        })
        .unwrap();
        assert!(decode::<ClientMsg>(&bad).is_err());
        assert!(decode::<ClientMsg>(&[0xff, 0x00, 0x13]).is_err());
        assert!(decode::<ServerMsg>(&[]).is_err());
    }
}
