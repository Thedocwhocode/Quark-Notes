//! Zero-knowledge key hierarchy for Quark Notes.
//!
//! ```text
//! password ──Argon2id──► KEK ─┐
//!                             ├─wraps─► Master Key (random, 32 B)
//! recovery phrase ─HKDF──► RK ┘             │
//!                                           ├─HKDF─► SQLCipher key
//!                                           ├─HKDF─► identity (X25519 + Ed25519 + ML-KEM-1024 + ML-DSA-87)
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
mod dsa;
mod epoch;
mod error;
mod handover;
mod identity;
mod kem;
mod keys;
mod members;
mod note;
mod pad;
mod share;
mod signed;
mod sync;
mod vault;

pub use aead::{NONCE_LEN, TAG_LEN, open, seal};
pub use asset::{
    ASSET_CHUNK, ASSET_PIECE_MAX, AssetIndex, AssetKey, WrappedAssetKey, file_fingerprint,
    piece_blob, split_piece,
};
pub use dsa::{DSA_KEY_LEN, DSA_SIG_LEN, DsaKey, Signatory};
pub use epoch::{KeyEpoch, PassFor};
pub use error::CryptoError;
pub use handover::IdentityHandover;
pub use identity::{Identity, PublicIdentity};
pub use kem::{KEM_CT_LEN, KEM_KEY_LEN, KemCard, KemKey, Recipient, SUITE_CLASSIC, SUITE_HYBRID};
pub use keys::{Key32, MasterKey, random_bytes};
pub use members::MemberEvent;
pub use note::{ContentKind, NoteKey, WrappedNoteKey};
pub use pad::{FLOOR as PAD_FLOOR, pad, pad_after, padded_len, unpad};
pub use share::{
    HIDDEN_FLOOR, InviteInside, OpenedInvite, ShareEnvelope, open_invite, open_share, seal_invite,
    seal_share,
};
pub use signed::{
    EditorPass, MAX_PASS_LEN, PASS_LEN, PqProof, SIGNED_MAGIC, Signed, hybrid_edit_overhead,
    open_signed, sign_edit, sign_edit_hybrid,
};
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
    use super::*;

    /// Compiles only while every type that holds a secret wipes itself when
    /// dropped. Turning a library's `zeroize` feature off breaks the build
    /// here instead of silently leaving keys in freed memory.
    fn wipes_on_drop<T: zeroize::ZeroizeOnDrop>() {}

    #[test]
    fn every_secret_wipes_itself_when_dropped() {
        // The key tree: Master Key, note, attachment, manifest and
        // device-link keys all hold a `Key32`.
        wipes_on_drop::<Key32>();
        wipes_on_drop::<RecoveryPhrase>();
        // What the recovery phrase is parsed into: its 24 word indices are
        // the 256 bits of entropy themselves.
        wipes_on_drop::<bip39::Mnemonic>();
        // The identity and the device key.
        wipes_on_drop::<x25519_dalek::StaticSecret>();
        wipes_on_drop::<x25519_dalek::SharedSecret>();
        wipes_on_drop::<ed25519_dalek::SigningKey>();
        // The post-quantum half of the identity (the `zeroize` feature of
        // `ml-kem`).
        wipes_on_drop::<ml_kem::ml_kem_1024::DecapsulationKey>();
        // And of the signature (the `zeroize` feature of `ml-dsa`).
        wipes_on_drop::<ml_dsa::SigningKey<ml_dsa::MlDsa87>>();
    }

    #[test]
    fn aad_is_unambiguous() {
        assert_ne!(aad("x", &[b"ab", b"c"]), aad("x", &[b"a", b"bc"]));
        assert_ne!(aad("x", &[b"a"]), aad("y", &[b"a"]));
    }
}
