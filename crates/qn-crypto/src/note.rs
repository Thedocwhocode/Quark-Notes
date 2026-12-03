//! Per-note keys. Each note has its own random key so it can be shared or
//! revoked alone. Rotating (on revoke) bumps `version`; old ciphertext stays
//! readable with the old key, new writes use the new one.

use serde::{Deserialize, Serialize};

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

impl NoteKey {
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

    pub fn encrypt(
        &self,
        note_id: &str,
        kind: ContentKind,
        plaintext: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        seal(&self.key, &self.content_aad(note_id, kind), plaintext)
    }

    pub fn decrypt(
        &self,
        note_id: &str,
        kind: ContentKind,
        sealed: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        open(&self.key, &self.content_aad(note_id, kind), sealed)
    }

    fn content_aad(&self, note_id: &str, kind: ContentKind) -> Vec<u8> {
        aad(
            "note/content",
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
    pub fn unwrap(&self, mk: &MasterKey) -> Result<NoteKey, CryptoError> {
        let raw = zeroize::Zeroizing::new(open(
            &mk.note_wrap_key(),
            &wrap_aad(&self.note_id, self.version),
            &self.sealed,
        )?);
        NoteKey::from_raw(&raw, self.version)
    }
}
