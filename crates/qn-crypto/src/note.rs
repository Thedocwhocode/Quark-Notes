//! Per-note keys. Each note has its own random key so it can be shared or
//! revoked alone. Rotating (on revoke) bumps `version`; old ciphertext stays
//! readable with the old key, new writes use the new one.

use serde::{Deserialize, Serialize};

use crate::pad::{open_padded, seal_padded};
use crate::{CryptoError, Key32, MasterKey, aad, open, seal};

/// What a ciphertext holds. Bound into the AAD so a snapshot can never be
/// replayed as an update, nor a title as an asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentKind {
    Update,
    Snapshot,
    Meta,
    Asset,
    Canvas,
}

impl ContentKind {
    /// The label each kind of content puts in its AAD, so an update can never
    /// be opened as a snapshot or any other kind.
    fn tag(self) -> &'static [u8] {
        match self {
            Self::Update => b"update",
            Self::Snapshot => b"snapshot",
            Self::Meta => b"meta",
            Self::Asset => b"asset",
            Self::Canvas => b"canvas",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteKey {
    pub(crate) key: Key32,
    pub version: u32,
}

impl MasterKey {
    /// The first key of a note that a device of the account brings back
    /// after the account's keys changed (it had the note, the device that
    /// changed the keys never read it). Every device that brings the same
    /// note back gets the same key, so two of them doing it at once never
    /// give one note two keys. Only the Master Key gives it, like any key
    /// it wraps.
    pub fn carried_note_key(&self, note_id: &str) -> NoteKey {
        NoteKey {
            key: self.derive(&format!("carry/note/{note_id}")),
            version: 1,
        }
    }
}

impl NoteKey {
    /// A fresh random key for a new note, at version 1.
    pub fn generate() -> Result<Self, CryptoError> {
        Ok(Self {
            key: Key32::random()?,
            version: 1,
        })
    }

    /// A fresh key for the next version, used after revoking someone.
    pub fn rotate(&self) -> Result<Self, CryptoError> {
        let version = self
            .version
            .checked_add(1)
            .ok_or(CryptoError::Format("note key version overflow"))?;
        Ok(Self {
            key: Key32::random()?,
            version,
        })
    }

    /// Seals one piece of this note's content of the given kind, padded
    /// (see `pad.rs`) so its length says little about the content.
    pub fn encrypt(
        &self,
        note_id: &str,
        kind: ContentKind,
        plaintext: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        seal_padded(
            &self.key,
            &self.content_aad("note/content/padded", note_id, kind),
            &self.content_aad("note/content", note_id, kind),
            plaintext,
            usize::MAX,
        )
    }

    /// Opens content sealed by [`NoteKey::encrypt`] for the same note and
    /// kind, also when an app from before padding sealed it.
    pub fn decrypt(
        &self,
        note_id: &str,
        kind: ContentKind,
        sealed: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        open_padded(
            &self.key,
            &self.content_aad("note/content/padded", note_id, kind),
            &self.content_aad("note/content", note_id, kind),
            sealed,
        )
    }

    /// Binds sealed content to the note, the key version and the content
    /// kind, under `domain` (`note/content/padded` now, `note/content`
    /// before padding).
    fn content_aad(&self, domain: &str, note_id: &str, kind: ContentKind) -> Vec<u8> {
        aad(
            domain,
            &[note_id.as_bytes(), &self.version.to_be_bytes(), kind.tag()],
        )
    }

    /// Wraps this key under the owner's Master Key for storage and sync.
    pub fn wrap(&self, mk: &MasterKey, note_id: &str) -> Result<WrappedNoteKey, CryptoError> {
        let sealed = seal(
            &mk.note_wrap_key(),
            &wrap_aad(note_id, self.version),
            self.key.expose(),
        )?;
        Ok(WrappedNoteKey {
            note_id: note_id.to_owned(),
            version: self.version,
            sealed,
        })
    }

    /// Seals an older version of this note's key under this one, so whoever
    /// is handed this key can read what was written before it (someone
    /// shared after a key change). The AAD binds the note and both
    /// versions: the sealed key opens only as that version of that note,
    /// and only under this key. Only an older version is sealed.
    pub fn seal_older(&self, note_id: &str, older: &NoteKey) -> Result<Vec<u8>, CryptoError> {
        if older.version >= self.version {
            return Err(CryptoError::Format("only an older key version is sealed"));
        }
        seal(
            &self.key,
            &older_aad(note_id, self.version, older.version),
            older.key.expose(),
        )
    }

    /// Opens an older key that [`NoteKey::seal_older`] sealed under this
    /// one as version `version` of `note_id`.
    pub fn open_older(
        &self,
        note_id: &str,
        version: u32,
        sealed: &[u8],
    ) -> Result<NoteKey, CryptoError> {
        if version >= self.version {
            return Err(CryptoError::Format("only an older key version is sealed"));
        }
        let raw = zeroize::Zeroizing::new(open(
            &self.key,
            &older_aad(note_id, self.version, version),
            sealed,
        )?);
        NoteKey::from_raw(&raw, version)
    }

    /// Builds a key from 32 raw bytes, refusing any other length.
    pub(crate) fn from_raw(raw: &[u8], version: u32) -> Result<Self, CryptoError> {
        let arr: zeroize::Zeroizing<[u8; 32]> = zeroize::Zeroizing::new(
            raw.try_into()
                .map_err(|_| CryptoError::Format("note key length"))?,
        );
        Ok(Self {
            key: Key32::from_bytes(*arr),
            version,
        })
    }
}

/// Binds an older key, sealed under a newer one, to the note and both versions.
fn older_aad(note_id: &str, version: u32, older: u32) -> Vec<u8> {
    aad(
        "note/older-key",
        &[
            note_id.as_bytes(),
            &version.to_be_bytes(),
            &older.to_be_bytes(),
        ],
    )
}

/// Binds a wrapped note key to its note and key version.
fn wrap_aad(note_id: &str, version: u32) -> Vec<u8> {
    aad("note/key", &[note_id.as_bytes(), &version.to_be_bytes()])
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrappedNoteKey {
    pub note_id: String,
    pub version: u32,
    #[serde(with = "crate::b64")]
    pub sealed: Vec<u8>,
}

impl WrappedNoteKey {
    /// Opens this note key with the owner's Master Key.
    pub fn unwrap(&self, mk: &MasterKey) -> Result<NoteKey, CryptoError> {
        let raw = zeroize::Zeroizing::new(open(
            &mk.note_wrap_key(),
            &wrap_aad(&self.note_id, self.version),
            &self.sealed,
        )?);
        NoteKey::from_raw(&raw, self.version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `NoteKey { key: [7; 32], version: 3 }.encrypt("n1", Meta, "titulo
    /// antigo")`, sealed by v0.9.40 (merge base 88020e2, before padding)
    /// and recorded once, so the reference does not go through the helpers
    /// this change edits.
    const META_BEFORE_PADDING: &str =
        "iAFn8Yde7F3FSYBeTsEYdBUWVglL8S3e5/iMAQD9dnyFY3NuW9wpMQVpPHi4KQTMcALm54o=";

    #[test]
    fn content_sealed_before_padding_still_opens_and_new_content_is_padded() {
        use base64::Engine;
        let key = NoteKey {
            key: Key32::from_bytes([7; 32]),
            version: 3,
        };
        let old = base64::engine::general_purpose::STANDARD
            .decode(META_BEFORE_PADDING)
            .unwrap();
        assert_eq!(
            key.decrypt("n1", ContentKind::Meta, &old).unwrap(),
            b"titulo antigo"
        );
        assert!(key.decrypt("n1", ContentKind::Update, &old).is_err());
        let new = key.encrypt("n1", ContentKind::Meta, b"titulo").unwrap();
        assert_eq!(
            new.len(),
            crate::NONCE_LEN + crate::PAD_FLOOR + crate::TAG_LEN
        );
        assert_eq!(
            key.decrypt("n1", ContentKind::Meta, &new).unwrap(),
            b"titulo"
        );
    }

    #[test]
    fn a_carried_note_gets_the_same_key_on_every_device_and_no_other() {
        let mk = MasterKey::generate().unwrap();
        let a = mk.carried_note_key("n1");
        assert_eq!(a, mk.carried_note_key("n1"));
        assert_eq!(a.version, 1);
        assert_ne!(a, mk.carried_note_key("n2"));
        assert_ne!(a, MasterKey::generate().unwrap().carried_note_key("n1"));
        // It opens what it seals, like any note key.
        let blob = a.encrypt("n1", ContentKind::Snapshot, b"texto").unwrap();
        assert_eq!(
            a.decrypt("n1", ContentKind::Snapshot, &blob).unwrap(),
            b"texto"
        );
    }
}
