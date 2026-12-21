//! The Quark Notes sync protocol.
//!
//! Think of the server as a post office that only handles sealed envelopes:
//! it knows *which mailbox* (document) a letter goes to and in *what order*
//! letters arrived (sequence numbers), but never what is written inside.
//! Every `data` and `payload` field here is ciphertext produced on a device.
//!
//! Messages travel as CBOR in binary WebSocket frames. This crate holds only
//! types and pure functions (ids, signed transcripts), so the client, the
//! server and the tests all agree on the same bytes.

mod bytes;
mod ids;
mod msg;

pub use bytes::{Fixed, from_hex, to_hex};
pub use ids::{
    AccountId, DocId, MANIFEST_SALT, Salt, UpdateId, account_close_bytes, account_delete_bytes,
    account_id, asset_salt, auth_transcript, device_cert_bytes, device_revoke_bytes, doc_id,
    doc_salt,
};
pub use msg::{
    Auth, ClientMsg, DeviceInfo, ErrorCode, Item, ItemKind, QuotaLimit, Role, ServerMsg, Sub,
    SubIntent, Usage, key_epoch_version, sealed_key_version,
};

/// Bumped on any incompatible change to the messages.
/// Version 2 (Quark Notes v0.2): typed log items (key epochs, bases),
/// reader role, device list and revocation, server-side compaction.
/// Version 3 (v0.9.20): the server refuses edits sealed under a key older
/// than the note's newest epoch and says so (`ServerMsg::Stale`).
/// Version 4 (v0.9.25): an account can be closed for good after its keys
/// were changed (`ClientMsg::CloseAccount`, `ErrorCode::AccountClosed`).
/// Version 5 (v0.9.45): the owner deletes a document for good on the
/// server (`ClientMsg::DeleteDoc`, `ServerMsg::Deleted`).
/// Version 6 (v0.9.46): the account manifest a device folds on the server
/// can be scrubbed (`Manifest::scrub`), so its changes reuse ids that an
/// older history used for other content. The messages are the same, but a
/// v0.9.45 app stores a received base before importing it and would fail to
/// open the vault on the next start; the version keeps it off a server that
/// may hold such a base.
///
/// Protocol 7 (v0.9.49) adds the ML-KEM cards ([`ClientMsg::PutKemCard`],
/// [`ClientMsg::FetchKemCard`]): from it on, shares and key epochs are
/// sealed in the hybrid mode (X25519 + ML-KEM-1024), so every app that
/// shares has to publish its card, and a server that cannot keep one is
/// turned away.
///
/// Protocol 8 (v0.9.50): an invite's envelope carries its note id and
/// context (role, time, editor pass, identity handover) in a sealed hidden
/// part (`qn_crypto::seal_invite`), and a key epoch goes without its note id
/// (`KeyEpoch::to_wire`). The messages are the same, but a v0.9.49 app
/// cannot open such an invite or epoch and would turn it down without a
/// word; the version keeps it off the server until it is updated.
///
/// Protocol 9 (v0.9.54): the server checks the account's own card and pins
/// its ML-DSA-87 key for good (see [`DSA_KEY_PINNED`]); from then on a
/// login's device certificate, a device revocation and the closing of the
/// account each need the identity's ML-DSA-87 signature too
/// (`Auth::cert_pq`, the `pq_signature` of `ClientMsg::RevokeDevice` and
/// `ClientMsg::CloseAccount`), so forging the Ed25519 key alone no longer
/// logs in, revokes or closes. The new fields default to empty, but an app
/// before protocol 9 would be turned away at login once the key is pinned;
/// the version tells it to update first.
///
/// Protocol 10 (v0.9.55): every edit is now signed with ML-DSA-87 too, in
/// a new format (ML-DSA part c3) that an app before it reads as a bad
/// signature and would silently skip, losing other people's edits; and the
/// server takes share envelopes up to the larger [`MAX_SMALL_BLOB`]. The
/// version makes the server and every device update together.
///
/// Protocol 11 (v0.9.57): a note's history on the server can now be folded
/// into a scrubbed snapshot (deliverable 9), which keeps every change's id
/// with the deleted text forgotten. An app before it holds the same ids
/// with the text and cannot merge such a snapshot: every sync would stop on
/// it. The version keeps those apps off until they update.
///
/// Protocol 12 (v0.9.58): the server keeps a ceiling per account (phase 14,
/// deliverable 1): bytes and items stored in the documents it owns, and
/// bytes sent each day. A push past one is answered with
/// [`ServerMsg::OverQuota`](crate::ServerMsg::OverQuota), which an app
/// before it cannot read (it would stop on every such answer), and the app
/// asks how much it used with [`ClientMsg::Usage`](crate::ClientMsg::Usage).
/// A deletion also carries the owner's sealed receipt, which the server
/// keeps and hands to the owner's other devices, so they drop the note even
/// when the manifest change that drops it cannot reach the server.
///
/// Protocol 13 (v0.9.59): the pieces of an upload that never finished no
/// longer stay on the server for good (phase 14, deliverable 1). A device
/// says why it creates a file's document ([`SubIntent`](crate::SubIntent)),
/// the document stays provisional until the device settles it
/// ([`ClientMsg::Settle`](crate::ClientMsg::Settle)), and the server
/// empties one left untouched for a long time and says so
/// ([`ServerMsg::Reaped`](crate::ServerMsg::Reaped)), which an app before
/// it cannot read.
///
/// Protocol 14 (v0.9.67): the server names its log's generation in
/// [`ServerMsg::Welcome`](crate::ServerMsg::Welcome), made anew whenever its
/// data comes back from a backup (phase 14, deliverable 7b). A device that
/// sees a new one, or a log shorter than what it already read, sends again
/// everything the server may have lost since the backup. An app before it
/// would keep its place past the restored log's end and miss everything
/// written after the restore until the log grew back past that place.
///
/// Protocol 15 (v0.9.69): the account keeps its tasks in a document of a
/// new kind, `tasks`, named only in its encrypted index (phase 13,
/// deliverable 2). Nothing changes on the wire; the server and every device
/// update together because an app before it reads that document as an
/// empty text note and could save it back as one, dropping the list from
/// the Tasks tab on every device.
///
/// Protocol 16 (v0.9.73): a new kind of note, `table` (phase 11,
/// deliverable 1), named only in the encrypted index and in an invite's
/// encrypted part. Nothing changes on the wire; the server and every device
/// update together because an app before it reads a table as an empty text
/// note, where typing would add text the table never shows.
///
/// Protocol 17 (v0.9.75): a new kind of note, `mindmap` (phase 11,
/// deliverable 2), named only in the encrypted index and in an invite's
/// encrypted part. Nothing changes on the wire; the server and every device
/// update together for the same reason as protocol 16: an app before it
/// reads a mind map as an empty text note.
///
/// Protocol 18 (v0.9.77): a new kind of note, `dashboard` (phase 11,
/// deliverable 1c), named only in the encrypted index and in an invite's
/// encrypted part. Nothing changes on the wire; the server and every device
/// update together for the same reason as protocol 16: an app before it
/// reads a dashboard as an empty text note.
///
/// Protocol 19 (v0.9.78): a new kind of note, `code` (phase 11), named only
/// in the encrypted index and in an invite's encrypted part. Nothing
/// changes on the wire; the server and every device update together
/// because an app before it reads a code note as a text note: it would
/// show the code as formatted text, without its name or language, and
/// typing there would mix text formatting into the code.
///
/// Protocol 20 (v0.9.86): a new kind of note, `matrix` (phase 16,
/// deliverable 2), named only in the encrypted index and in an invite's
/// encrypted part. Nothing changes on the wire; the server and every device
/// update together for the same reason as protocol 16: an app before it
/// reads an extraction matrix as an empty text note.
///
/// Protocol 21 (v0.9.89): a new kind of note, `screening` (phase 16,
/// deliverable 3), named only in the encrypted index and in an invite's
/// encrypted part. Nothing changes on the wire; the server and every device
/// update together for the same reason as protocol 16: an app before it
/// reads a screening as an empty text note.
///
/// Protocol 22 (v0.9.93): a new kind of note, `manuscript` (phase 17,
/// deliverable 1), named only in the encrypted index and in an invite's
/// encrypted part. Nothing changes on the wire; the server and every device
/// update together for the same reason as protocol 16: an app before it
/// reads a manuscript as an empty text note.
///
/// Protocol 23 (v0.10.27): an account can be deleted with what the server
/// keeps of it (phase 20, deliverable 8d2: [`ClientMsg::DeleteAccount`],
/// answered with [`ServerMsg::AccountDeleted`]). The server and every
/// device update together: a device before it would not understand the
/// answer, and the deleted account's other devices must hear that it is
/// closed instead of logging in again.
pub const PROTOCOL_VERSION: u16 = 23;
/// The message of an [`ErrorCode::AccountClosed`] about the account this
/// connection logged in as: another device changed the vault's keys and
/// closed it. The same code with [`OTHER_ACCOUNT_CLOSED`] is about someone
/// else's account (an envelope or a share for an account that changed its
/// keys), and says nothing about ours. Servers since v0.9.25 send these
/// exact words.
pub const OWN_ACCOUNT_CLOSED: &str = "this account was closed";
/// The message of an [`ErrorCode::AccountClosed`] about the account this
/// connection logged in as when it was deleted, not moved to new keys
/// (protocol 23): its other devices have no new account to join.
pub const OWN_ACCOUNT_DELETED: &str = "this account was deleted";
/// The message of an [`ErrorCode::AccountClosed`] about another account.
pub const OTHER_ACCOUNT_CLOSED: &str = "that account was closed";
/// The message of an [`ErrorCode::Forbidden`] refusing a
/// [`ClientMsg::PutHeader`](crate::ClientMsg::PutHeader) because the server
/// holds a newer header for the account (from another of its devices).
pub const HEADER_OLDER: &str = "older than the stored header";
/// The message of an [`ErrorCode::AuthFailed`] when the account's ML-DSA-87
/// key is pinned and the login, revocation or close lacks the matching
/// ML-DSA-87 signature (protocol 9). An app that holds only an Ed25519
/// signature for the step (a close record written before v0.9.54) knows
/// from these words that it can never succeed.
pub const PQ_SIGNATURE_REQUIRED: &str = "this account requires its ML-DSA-87 signature";
/// The message of an [`ErrorCode::Forbidden`] refusing a
/// [`ClientMsg::PutKemCard`](crate::ClientMsg::PutKemCard) that would drop
/// or swap the account's pinned ML-DSA-87 key (protocol 9): once a card
/// with that key is stored, the key never changes or goes.
pub const DSA_KEY_PINNED: &str = "this account's ML-DSA-87 key is pinned";
/// The message of an [`ErrorCode::NotFound`] for a document its owner
/// deleted for good (protocol 5): a device that still lists the note stops
/// following it quietly, and the note goes when the manifest says so, or
/// (protocol 12) when the owner's receipt in the
/// [`ServerMsg::Deleted`](crate::ServerMsg::Deleted) that follows proves it.
pub const DOC_DELETED: &str = "this document was deleted";
/// Largest deletion receipt the server keeps (protocol 12; see
/// [`ClientMsg::DeleteDoc`](crate::ClientMsg::DeleteDoc)): a sealed empty
/// message, 40 bytes, with room to spare.
pub const MAX_DELETE_RECEIPT: usize = 128;
/// Largest frame either side accepts (a big note's first full state fits).
pub const MAX_FRAME: usize = 16 * 1024 * 1024;
/// Items up to this size are "small" for the server's per-account ceilings
/// (protocol 12): they may go a little past each ceiling, so an account
/// that is full can still edit and delete notes and free space. Larger
/// items (pieces of attached files, mostly) stop at the ceiling itself, and
/// an app pauses those first when the server says the account is full.
pub const SMALL_ITEM: usize = 64 * 1024;
/// Largest single update a client may push.
pub const MAX_UPDATE: usize = 8 * 1024 * 1024;
/// Largest base (a sealed snapshot that replaces a document's edits). It
/// leaves room in a frame for the message around it, so a base the server
/// takes is one it can also hand out.
pub const MAX_BASE: usize = MAX_FRAME - 64 * 1024;
/// Largest share envelope or vault header. 128 KiB since protocol 10
/// (v0.9.55): an invite's hidden part grew to 32 KiB with the hybrid pass,
/// and at 64 KiB a note's invite carried only its 45 newest older keys;
/// with this room it carries several hundred again.
pub const MAX_SMALL_BLOB: usize = 128 * 1024;
/// Largest key card a server keeps. Since v0.9.51 a card is about
/// 11.8 KiB of JSON: the 1568-byte ML-KEM key, the 2592-byte ML-DSA-87 key,
/// two Ed25519 signatures and a 4627-byte ML-DSA signature, in base64. The
/// limit is unchanged since v0.9.49, so a server of that version still keeps
/// the new cards; a test in the app checks a card still fits.
pub const MAX_KEM_CARD: usize = 12 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ProtoError {
    #[error("could not encode message: {0}")]
    Encode(String),
    #[error("could not decode message: {0}")]
    Decode(String),
    #[error("message too large")]
    TooLarge,
}

/// Encodes any protocol message as CBOR.
pub fn encode<T: serde::Serialize>(msg: &T) -> Result<Vec<u8>, ProtoError> {
    let mut out = Vec::new();
    ciborium::into_writer(msg, &mut out).map_err(|e| ProtoError::Encode(e.to_string()))?;
    if out.len() > MAX_FRAME {
        return Err(ProtoError::TooLarge);
    }
    Ok(out)
}

/// Decodes a CBOR frame, refusing oversized input before parsing it.
pub fn decode<T: serde::de::DeserializeOwned>(frame: &[u8]) -> Result<T, ProtoError> {
    if frame.len() > MAX_FRAME {
        return Err(ProtoError::TooLarge);
    }
    ciborium::from_reader(frame).map_err(|e| ProtoError::Decode(e.to_string()))
}
