//! Zero-knowledge key hierarchy for Quark Notes.
//!
//! ```text
//! password ──Argon2id──► KEK ─┐
//!                             ├─wraps─► Master Key (random, 32 B)
//! recovery phrase ─HKDF──► RK ┘             │
//!                                           ├─HKDF─► SQLCipher key
//!                                           ├─HKDF─► identity (X25519 + Ed25519)
//!                                           ├─wraps─► note keys (random, per note)
//!                                           └─wraps─► attachment keys (random, per file)
//! ```
//!
//! Nothing here ever leaves the device in clear. The server only ever sees
//! ciphertext, wrapped keys and public keys, so neither the operator nor an
//! attacker holding the database can read or recover a note.

mod aead;
mod asset;
mod b64;
mod epoch;
mod error;
mod identity;
mod keys;
mod note;
mod share;
mod sync;
mod vault;

pub use aead::{NONCE_LEN, TAG_LEN, open, seal};
pub use asset::{
    ASSET_CHUNK, AssetIndex, AssetKey, WrappedAssetKey, file_fingerprint, piece_blob, split_piece,
};
pub use epoch::KeyEpoch;
pub use error::CryptoError;
pub use identity::{Identity, PublicIdentity};
pub use keys::{Key32, MasterKey, random_bytes};
pub use note::{ContentKind, NoteKey, WrappedNoteKey};
pub use share::{ShareEnvelope, open_share, seal_share};
pub use sync::{DeviceKey, ManifestKey, split_update};
pub use vault::{KdfParams, LinkSecret, RecoveryPhrase, Vault, VaultHeader};

/// Builds an unambiguous associated-data string: a domain tag followed by
/// length-prefixed fields, so `("ab","c")` and `("a","bc")` never collide.
pub(crate) fn aad(domain: &str, fields: &[&[u8]]) -> Vec<u8> {
    let mut out =
        Vec::with_capacity(16 + domain.len() + fields.iter().map(|f| f.len() + 4).sum::<usize>());
    out.extend_from_slice(b"qn/v1/");
    out.extend_from_slice(domain.as_bytes());
    for f in fields {
        out.extend_from_slice(&(f.len() as u32).to_be_bytes());
        out.extend_from_slice(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::aad;

    #[test]
    fn aad_is_unambiguous() {
        assert_ne!(aad("x", &[b"ab", b"c"]), aad("x", &[b"a", b"bc"]));
        assert_ne!(aad("x", &[b"a"]), aad("y", &[b"a"]));
    }
}
