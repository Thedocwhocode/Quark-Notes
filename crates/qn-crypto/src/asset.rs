//! Attachment keys. A file attached to a note (a PDF, later a recording) is
//! sealed with a key of its own, so it can be shared, revoked or dropped
//! apart from the note's text, and kept in pieces small enough to sync.
//!
//! Each piece's associated data names the file, its key version, the
//! piece's place and how many pieces there are, so a piece cannot be moved
//! to another file or place, and a file cannot be cut short or padded
//! with pieces from another copy without the open failing.
//!
//! The last piece is padded (phase 10, deliverable 4), so the server learns
//! only roughly how big a file is: a file of one piece is padded like any
//! sealed content (see `pad.rs`), and in a file of several pieces the last
//! one is padded to a full piece. The piece count, about one per megabyte,
//! still shows.

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use zeroize::Zeroizing;

use crate::pad::{pad_to, padded_len, unpad};
use crate::{CryptoError, Key32, MasterKey, aad, open, seal};

/// How much of a file one sealed piece holds.
pub const ASSET_CHUNK: usize = 1024 * 1024;

/// The longest a piece's plaintext gets: a full piece and the padding
/// marker, in the last piece of a file sealed with padding.
pub const ASSET_PIECE_MAX: usize = ASSET_CHUNK + 1;

/// The associated data's domain for pieces sealed with padding (the last
/// one padded), and for pieces sealed by apps from before it.
const PADDED: &str = "asset/piece/padded";
const LEGACY: &str = "asset/piece";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetKey {
    key: Key32,
    pub version: u32,
}

impl AssetKey {
    /// A fresh random key for a new attached file, at version 1.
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
        let last = pieces.len() - 1;
        pieces
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let aad = self.piece_aad(PADDED, asset_id, i as u32, total);
                if i < last {
                    return seal(&self.key, &aad, p);
                }
                // Alone, the piece pads like any content; after others, to
                // a full piece, so only the piece count tells the size.
                let target = if total == 1 {
                    padded_len(p.len() + 1).min(ASSET_PIECE_MAX)
                } else {
                    ASSET_PIECE_MAX
                };
                seal(&self.key, &aad, &Zeroizing::new(pad_to(p, target)))
            })
            .collect()
    }

    /// Opens every piece of a file, in order, and joins them.
    pub fn open_file(&self, asset_id: &str, pieces: &[Vec<u8>]) -> Result<Vec<u8>, CryptoError> {
        let total =
            u32::try_from(pieces.len()).map_err(|_| CryptoError::Format("asset too large"))?;
        if total == 0 {
            return Err(CryptoError::Format("asset has no pieces"));
        }
        // The first piece says how the file was sealed: with padding (now)
        // or without it (apps up to v0.9.40). Every piece must agree.
        let padded = open(
            &self.key,
            &self.piece_aad(PADDED, asset_id, 0, total),
            &pieces[0],
        )
        .is_ok();
        let domain = if padded { PADDED } else { LEGACY };
        let mut out = Vec::with_capacity(pieces.len() * ASSET_CHUNK);
        let last = pieces.len() - 1;
        for (i, p) in pieces.iter().enumerate() {
            let plain = open(
                &self.key,
                &self.piece_aad(domain, asset_id, i as u32, total),
                p,
            )?;
            if padded && i == last {
                out.extend(unpad(plain)?);
            } else {
                out.extend(plain);
            }
        }
        Ok(out)
    }

    /// Binds one sealed piece to its file, key version, position and the
    /// file's piece count, so pieces cannot be swapped, dropped or reordered,
    /// under `domain` ([`PADDED`] or [`LEGACY`]).
    fn piece_aad(&self, domain: &str, asset_id: &str, index: u32, total: u32) -> Vec<u8> {
        aad(
            domain,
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

/// Binds a wrapped file key to its file and key version.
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
    /// Opens this file key with the owner's Master Key.
    pub fn unwrap(&self, mk: &MasterKey) -> Result<AssetKey, CryptoError> {
        let raw = zeroize::Zeroizing::new(open(
            &mk.asset_wrap_key(),
            &wrap_aad(&self.asset_id, self.version),
            &self.sealed,
        )?);
        let arr: zeroize::Zeroizing<[u8; 32]> = zeroize::Zeroizing::new(
            raw.as_slice()
                .try_into()
                .map_err(|_| CryptoError::Format("asset key length"))?,
        );
        Ok(AssetKey {
            key: Key32::from_bytes(*arr),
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

/// Hashes that take a key, for what attachments' sync needs to name
/// without saying what the file is. The key comes from the Master Key, so
/// only this account's devices can make or check these names; a server or
/// anyone else who holds the same file gets different ones.
pub struct AssetIndex(Key32);

impl MasterKey {
    /// The keyed hash this account uses to name its files without showing
    /// their plain hashes to the server.
    pub fn asset_index(&self) -> AssetIndex {
        AssetIndex(self.derive("assets/keyed-hash"))
    }
}

impl AssetIndex {
    /// HMAC-SHA256 over the domain-separated fields.
    fn mac(&self, domain: &str, fields: &[&[u8]]) -> [u8; 32] {
        let mut m =
            Hmac::<Sha256>::new_from_slice(self.0.expose()).expect("HMAC takes any key length");
        m.update(&aad(domain, fields));
        m.finalize().into_bytes().into()
    }

    /// The name this account gives a file, from its SHA-256 (hex): how two
    /// devices see they hold the same file. It travels only inside the
    /// sealed manifest, and even there is not the file's plain hash.
    pub fn fingerprint(&self, sha256_hex: &str) -> String {
        self.mac("asset/fingerprint", &[sha256_hex.as_bytes()])
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// The update id of one piece of a file on the server: always the same
    /// for the same piece, so a piece sent again after a cut connection is
    /// recognised instead of stored twice.
    pub fn piece_id(&self, asset_id: &str, index: u32) -> [u8; 16] {
        let d = self.mac(
            "asset/piece-id",
            &[asset_id.as_bytes(), &index.to_be_bytes()],
        );
        let mut out = [0u8; 16];
        out.copy_from_slice(&d[..16]);
        out
    }
}

impl std::fmt::Debug for AssetIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AssetIndex(<redacted>)")
    }
}

/// How a sealed piece travels: its place and how many pieces the file has,
/// then the piece. Both numbers are also in the piece's associated data, so
/// changing them on the way makes the piece fail to open.
pub fn piece_blob(index: u32, total: u32, sealed: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + sealed.len());
    out.extend_from_slice(&index.to_be_bytes());
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(sealed);
    out
}

/// Reads [`piece_blob`] back as `(index, total, sealed piece)`.
pub fn split_piece(blob: &[u8]) -> Result<(u32, u32, &[u8]), CryptoError> {
    if blob.len() < 8 {
        return Err(CryptoError::Format("piece too short"));
    }
    let index = u32::from_be_bytes(blob[..4].try_into().expect("4 bytes"));
    let total = u32::from_be_bytes(blob[4..8].try_into().expect("4 bytes"));
    if total == 0 || index >= total {
        return Err(CryptoError::Format("piece out of place"));
    }
    Ok((index, total, &blob[8..]))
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

    /// Seals `data` the way apps up to v0.9.40 did: no padding, under the
    /// old associated data.
    fn seal_legacy(k: &AssetKey, asset_id: &str, data: &[u8]) -> Vec<Vec<u8>> {
        let pieces: Vec<&[u8]> = if data.is_empty() {
            vec![&[][..]]
        } else {
            data.chunks(ASSET_CHUNK).collect()
        };
        let total = pieces.len() as u32;
        pieces
            .iter()
            .enumerate()
            .map(|(i, p)| seal(&k.key, &k.piece_aad(LEGACY, asset_id, i as u32, total), p).unwrap())
            .collect()
    }

    #[test]
    fn only_a_bucket_of_the_size_shows_in_the_sealed_pieces() {
        let k = AssetKey::generate().unwrap();
        let overhead = crate::NONCE_LEN + crate::TAG_LEN;
        // One piece: padded like any content, so nearby sizes look the same.
        let a = k.seal_file("a1", &vec![1u8; 300_000]).unwrap();
        let b = k.seal_file("a1", &vec![1u8; 302_500]).unwrap();
        assert_eq!(a[0].len(), b[0].len());
        assert_eq!(a[0].len() - overhead, padded_len(300_001));
        // A few bytes and an empty file look the same too.
        let tiny = k.seal_file("a1", b"%PDF").unwrap();
        assert_eq!(tiny[0].len(), k.seal_file("a1", b"").unwrap()[0].len());
        // Several pieces: the last one is always a full piece, so a file of
        // three pieces tells only that it is between two and three megabytes.
        for len in [
            ASSET_CHUNK * 2 + 1,
            ASSET_CHUNK * 2 + 700_000,
            ASSET_CHUNK * 3,
        ] {
            let pieces = k.seal_file("a1", &vec![9u8; len]).unwrap();
            assert_eq!(pieces.len(), 3);
            assert!(pieces.iter().all(|p| p.len() <= ASSET_PIECE_MAX + overhead));
            assert_eq!(pieces[2].len(), ASSET_PIECE_MAX + overhead, "{len}");
            assert_eq!(k.open_file("a1", &pieces).unwrap(), vec![9u8; len]);
        }
        // A file of exactly one full piece still opens as itself.
        let full = vec![5u8; ASSET_CHUNK];
        assert_eq!(
            k.open_file("a1", &k.seal_file("a1", &full).unwrap())
                .unwrap(),
            full
        );
    }

    /// Files sealed by v0.9.40 (merge base 88020e2, before padding) with
    /// `AssetKey { key: [9; 32], version: 2 }` as asset "a1", recorded once
    /// so the reference does not go through the helpers this change edits.
    const SMALL_BEFORE_PADDING: &str =
        "FkGlop8GD+X7+J1itkiosrdb61bmY0V1wDcQmtZaNz6gH+m8Dj6cWlrJtEfIZCkzAqi70Whh";
    const EMPTY_BEFORE_PADDING: &str = "5/1A13UJjOhX2wrTWF0nhIGVxTLbyhqWw/xsFeYkK1REZCj1la+n2g==";

    #[test]
    fn a_file_sealed_before_padding_still_opens() {
        use base64::Engine;
        let k = AssetKey {
            key: Key32::from_bytes([9; 32]),
            version: 2,
        };
        let piece = |s: &str| base64::engine::general_purpose::STANDARD.decode(s).unwrap();
        let small = vec![piece(SMALL_BEFORE_PADDING)];
        assert_eq!(k.open_file("a1", &small).unwrap(), b"%PDF-1.4 velho");
        assert!(k.open_file("a2", &small).is_err());
        let empty = vec![piece(EMPTY_BEFORE_PADDING)];
        assert_eq!(k.open_file("a1", &empty).unwrap(), b"");
    }

    #[test]
    fn files_of_several_pieces_open_in_either_form_and_the_forms_never_mix() {
        let k = AssetKey::generate().unwrap();
        // Several pieces in the old form (too big to record as a fixture;
        // the fixed small files above pin the old associated data).
        let data: Vec<u8> = (0..ASSET_CHUNK * 2 + 17).map(|i| (i % 253) as u8).collect();
        let old = seal_legacy(&k, "a1", &data);
        assert_eq!(k.open_file("a1", &old).unwrap(), data);
        // A legacy piece in a padded file, or the reverse, does not open.
        let data = vec![4u8; ASSET_CHUNK + 9];
        let new = k.seal_file("a1", &data).unwrap();
        let old = seal_legacy(&k, "a1", &data);
        assert!(
            k.open_file("a1", &[new[0].clone(), old[1].clone()])
                .is_err()
        );
        assert!(
            k.open_file("a1", &[old[0].clone(), new[1].clone()])
                .is_err()
        );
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
            sealed: w.sealed,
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

    #[test]
    fn keyed_names_hide_the_file_and_differ_between_accounts() {
        let m = mk();
        let index = m.asset_index();
        let sha = file_fingerprint(b"abc");
        let fp = index.fingerprint(&sha);
        assert_eq!(fp, m.asset_index().fingerprint(&sha));
        assert_eq!(fp.len(), 64);
        assert_ne!(fp, sha);
        // Another account names the same file otherwise.
        assert_ne!(fp, mk().asset_index().fingerprint(&sha));
        assert_ne!(fp, index.fingerprint(&file_fingerprint(b"abd")));
        // Piece ids are stable, and differ by file, place and account.
        let id = index.piece_id("a1", 0);
        assert_eq!(id, m.asset_index().piece_id("a1", 0));
        assert_ne!(id, index.piece_id("a1", 1));
        assert_ne!(id, index.piece_id("a2", 0));
        assert_ne!(id, mk().asset_index().piece_id("a1", 0));
        assert_eq!(format!("{index:?}"), "AssetIndex(<redacted>)");
    }

    #[test]
    fn a_piece_travels_with_its_place_and_cannot_be_moved() {
        let k = AssetKey::generate().unwrap();
        let data = vec![3u8; ASSET_CHUNK + 5];
        let pieces = k.seal_file("a1", &data).unwrap();
        let blob = piece_blob(1, 2, &pieces[1]);
        let (i, total, sealed) = split_piece(&blob).unwrap();
        assert_eq!((i, total, sealed), (1, 2, &pieces[1][..]));
        assert!(split_piece(&blob[..7]).is_err());
        assert!(split_piece(&piece_blob(2, 2, b"x")).is_err());
        assert!(split_piece(&piece_blob(0, 0, b"x")).is_err());
        // A place changed on the way: the file no longer opens.
        let moved = piece_blob(0, 2, &pieces[1]);
        let (_, _, sealed) = split_piece(&moved).unwrap();
        assert!(
            k.open_file("a1", &[sealed.to_vec(), pieces[0].clone()])
                .is_err()
        );
    }
}
