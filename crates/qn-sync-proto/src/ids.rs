//! Identifiers and the exact bytes that get signed.
//!
//! Every hash input starts with a domain tag and length-prefixes its fields,
//! so a value meant for one purpose can never be replayed as another.

use sha2::{Digest, Sha256};

use crate::Fixed;

/// An account = one person's identity keys, hashed.
pub type AccountId = Fixed<16>;
/// A synced document (a note, or a person's manifest).
pub type DocId = Fixed<16>;
/// Per-document salt; together with the owner's account it fixes the doc id.
pub type Salt = Fixed<16>;
/// Random id a device gives each update, so a resend is recognised.
pub type UpdateId = Fixed<16>;

/// The manifest (list of folders and notes) uses an all-zero salt; notes
/// never do because their salt is a hash.
pub const MANIFEST_SALT: Salt = Fixed([0; 16]);

/// SHA-256 of `qn/v1/` and `domain`, then each field with its length before it, so
/// no two lists of fields hash alike.
fn tagged(domain: &str, fields: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"qn/v1/");
    h.update(domain.as_bytes());
    for f in fields {
        h.update((f.len() as u32).to_be_bytes());
        h.update(f);
    }
    h.finalize().into()
}

/// The first 16 bytes of a hash.
fn first16(d: [u8; 32]) -> Fixed<16> {
    let mut out = [0u8; 16];
    out.copy_from_slice(&d[..16]);
    Fixed(out)
}

/// Account id from the identity's two public keys.
pub fn account_id(x25519: &[u8; 32], ed25519: &[u8; 32]) -> AccountId {
    first16(tagged("account", &[x25519, ed25519]))
}

/// Salt of a note's document, from its note id.
pub fn doc_salt(note_id: &str) -> Salt {
    first16(tagged("doc-salt", &[note_id.as_bytes()]))
}

/// Salt of an attachment's document, from the attachment's id. The id is
/// random, so the server learns nothing of the file from it; the file's own
/// hash is never part of it.
pub fn asset_salt(asset_id: &str) -> Salt {
    first16(tagged("asset-salt", &[asset_id.as_bytes()]))
}

/// A document id is bound to its owner: the server recomputes it on create,
/// so nobody can squat on another person's document.
pub fn doc_id(owner: &AccountId, salt: &Salt) -> DocId {
    first16(tagged("doc", &[&owner.0, &salt.0]))
}

/// What the identity key signs to vouch for a device key.
pub fn device_cert_bytes(account: &AccountId, device: &[u8; 32]) -> Vec<u8> {
    tagged("device-cert", &[&account.0, device]).to_vec()
}

/// What the identity key signs to revoke one of its devices.
pub fn device_revoke_bytes(account: &AccountId, device: &[u8; 32]) -> Vec<u8> {
    tagged("device-revoke", &[&account.0, device]).to_vec()
}

/// What the identity key signs to close its account for good.
pub fn account_close_bytes(account: &AccountId) -> Vec<u8> {
    tagged("account-close", &[&account.0]).to_vec()
}

/// What the identity key signs to delete its account and what the server
/// keeps of it (protocol 23). A tag of its own, so a signed close (an
/// identity move) can never be replayed as a deletion, nor the reverse.
pub fn account_delete_bytes(account: &AccountId) -> Vec<u8> {
    tagged("account-delete", &[&account.0]).to_vec()
}

/// What the device key signs to log in: both nonces bind it to this
/// connection, the server name stops relaying to another server.
pub fn auth_transcript(
    server_name: &str,
    server_nonce: &[u8; 32],
    client_nonce: &[u8; 32],
    account: &AccountId,
    device: &[u8; 32],
) -> Vec<u8> {
    tagged(
        "auth",
        &[
            server_name.as_bytes(),
            server_nonce,
            client_nonce,
            &account.0,
            device,
        ],
    )
    .to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_bound_to_their_inputs() {
        let a = account_id(&[1; 32], &[2; 32]);
        let b = account_id(&[2; 32], &[1; 32]);
        assert_ne!(a, b);
        let s = doc_salt("note-1");
        assert_ne!(s, doc_salt("note-2"));
        assert_ne!(s, MANIFEST_SALT);
        assert_ne!(doc_id(&a, &s), doc_id(&b, &s));
        assert_eq!(doc_id(&a, &s), doc_id(&a, &s));
        // An attachment and a note with the same id never share a document.
        assert_ne!(asset_salt("note-1"), doc_salt("note-1"));
        assert_ne!(asset_salt("a1"), asset_salt("a2"));
        assert_ne!(asset_salt("a1"), MANIFEST_SALT);
    }

    #[test]
    fn transcripts_differ_per_field() {
        let a = account_id(&[1; 32], &[2; 32]);
        let base = auth_transcript("s", &[0; 32], &[1; 32], &a, &[3; 32]);
        assert_ne!(base, auth_transcript("t", &[0; 32], &[1; 32], &a, &[3; 32]));
        assert_ne!(base, auth_transcript("s", &[1; 32], &[0; 32], &a, &[3; 32]));
        assert_ne!(base, device_cert_bytes(&a, &[3; 32]));
        assert_ne!(account_close_bytes(&a), device_revoke_bytes(&a, &[0; 32]));
        assert_ne!(
            account_close_bytes(&a),
            account_close_bytes(&account_id(&[2; 32], &[1; 32]))
        );
    }
}
