//! Attachment keys. A file attached to a note (a PDF, later a recording) is
//! sealed with a key of its own, so it can be shared, revoked or dropped
//! apart from the note's text, and kept in pieces small enough to sync.
//!
//! Each piece's associated data names the file, its key version, the
//! piece's place and how many pieces there are, so a piece cannot be moved
//! to another file or place, and a file cannot be cut short or padded
//! with pieces from another copy without the open failing.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{CryptoError, Key32, MasterKey, aad, open, seal};

/// How much of a file one sealed piece holds.
pub const ASSET_CHUNK: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetKey {
    key: Key32,
    pub version: u32,
}

impl AssetKey {
    pub fn generate() -> Result<Self, CryptoError> {
        Ok(Self {
            key: Key32::random()?,
            version: 1,
        })
    }

    /// Seals a whole file as pieces of [`ASSET_CHUNK`] bytes (an empty file
    /// is one empty piece, so it still opens as itself).
    pub fn seal_file(&self, asset_id: &str, plaintext: &[u8]) -> Result<Vec<Vec<u8>>, CryptoError> {
        let pieces: Vec<&[u8]> = if plaintext.is_empty() {
            vec![&[][..]]
        } else {
            plaintext.chunks(ASSET_CHUNK).collect()
        };
        let total =
            u32::try_from(pieces.len()).map_err(|_| CryptoError::Format("asset too large"))?;
        pieces
            .iter()
            .enumerate()
            .map(|(i, p)| seal(&self.key, &self.piece_aad(asset_id, i as u32, total), p))
            .collect()
    }

    /// Opens every piece of a file, in order, and joins them.
    pub fn open_file(&self, asset_id: &str, pieces: &[Vec<u8>]) -> Result<Vec<u8>, CryptoError> {
        let total =
            u32::try_from(pieces.len()).map_err(|_| CryptoError::Format("asset too large"))?;
        if total == 0 {
            return Err(CryptoError::Format("asset has no pieces"));
        }
        let mut out = Vec::with_capacity(pieces.len() * ASSET_CHUNK);
        for (i, p) in pieces.iter().enumerate() {
            out.extend(open(
                &self.key,
                &self.piece_aad(asset_id, i as u32, total),
                p,
            )?);
        }
        Ok(out)
    }

    fn piece_aad(&self, asset_id: &str, index: u32, total: u32) -> Vec<u8> {
        aad(
            "asset/piece",
            &[
                asset_id.as_bytes(),
                &self.version.to_be_bytes(),
                &index.to_be_bytes(),
                &total.to_be_bytes(),
            ],
        )
    }

    /// Wraps this key under the owner's Master Key, with a wrapping key
    /// apart from the one for notes' keys.
    pub fn wrap(&self, mk: &MasterKey, asset_id: &str) -> Result<WrappedAssetKey, CryptoError> {
        let sealed = seal(
            &mk.asset_wrap_key(),
            &wrap_aad(asset_id, self.version),
            self.key.expose(),
        )?;
        Ok(WrappedAssetKey {
            asset_id: asset_id.to_owned(),
            version: self.version,
            sealed,
        })
    }
}

fn wrap_aad(asset_id: &str, version: u32) -> Vec<u8> {
    aad("asset/key", &[asset_id.as_bytes(), &version.to_be_bytes()])
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrappedAssetKey {
    pub asset_id: String,
    pub version: u32,
    #[serde(with = "crate::b64")]
    pub sealed: Vec<u8>,
}

impl WrappedAssetKey {
    pub fn unwrap(&self, mk: &MasterKey) -> Result<AssetKey, CryptoError> {
        let raw = zeroize::Zeroizing::new(open(
            &mk.asset_wrap_key(),
            &wrap_aad(&self.asset_id, self.version),
            &self.sealed,
        )?);
        let arr: [u8; 32] = raw
            .as_slice()
            .try_into()
            .map_err(|_| CryptoError::Format("asset key length"))?;
        Ok(AssetKey {
            key: Key32::from_bytes(arr),
            version: self.version,
        })
    }
}

/// A file's SHA-256, in lowercase hex: how the vault knows it already holds
/// the same file. It stays inside the encrypted vault; it is never sent.
pub fn file_fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk() -> MasterKey {
        MasterKey::generate().unwrap()
    }

    #[test]
    fn a_file_comes_back_as_it_went_in_across_several_pieces() {
        let k = AssetKey::generate().unwrap();
        let data: Vec<u8> = (0..ASSET_CHUNK * 2 + 17).map(|i| (i % 251) as u8).collect();
        let pieces = k.seal_file("a1", &data).unwrap();
        assert_eq!(pieces.len(), 3);
        assert_eq!(k.open_file("a1", &pieces).unwrap(), data);
    }

    #[test]
    fn an_empty_file_is_one_piece() {
        let k = AssetKey::generate().unwrap();
        let pieces = k.seal_file("a1", b"").unwrap();
        assert_eq!(pieces.len(), 1);
        assert_eq!(k.open_file("a1", &pieces).unwrap(), b"");
        assert!(k.open_file("a1", &[]).is_err());
    }

    #[test]
    fn pieces_cannot_be_reordered_cut_short_or_moved_to_another_file() {
        let k = AssetKey::generate().unwrap();
        let data = vec![7u8; ASSET_CHUNK + 1];
        let pieces = k.seal_file("a1", &data).unwrap();
        let swapped = vec![pieces[1].clone(), pieces[0].clone()];
        assert!(k.open_file("a1", &swapped).is_err());
        assert!(k.open_file("a1", &pieces[..1]).is_err());
        assert!(k.open_file("a2", &pieces).is_err());
        let other = AssetKey::generate().unwrap();
        assert!(other.open_file("a1", &pieces).is_err());
    }

    #[test]
    fn the_key_unwraps_only_with_its_master_key_and_its_own_file() {
        let m = mk();
        let k = AssetKey::generate().unwrap();
        let w = k.wrap(&m, "a1").unwrap();
        assert_eq!(w.unwrap(&m).unwrap(), k);
        assert!(w.unwrap(&mk()).is_err());
        let mut moved = w.clone();
        moved.asset_id = "a2".into();
        assert!(moved.unwrap(&m).is_err());
        let json = serde_json::to_vec(&w).unwrap();
        let back: WrappedAssetKey = serde_json::from_slice(&json).unwrap();
        assert_eq!(back.unwrap(&m).unwrap(), k);
    }

    #[test]
    fn an_asset_key_wrap_is_not_a_note_key_wrap() {
        // The same id and version under the note wrapping must not open.
        let m = mk();
        let k = AssetKey::generate().unwrap();
        let w = k.wrap(&m, "n1").unwrap();
        let as_note = crate::WrappedNoteKey {
            note_id: "n1".into(),
            version: w.version,
            sealed: w.sealed.clone(),
        };
        assert!(as_note.unwrap(&m).is_err());
    }

    #[test]
    fn the_fingerprint_is_sha256_in_hex() {
        assert_eq!(
            file_fingerprint(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
