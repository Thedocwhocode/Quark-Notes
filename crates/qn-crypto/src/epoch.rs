//! Key epochs: how a note changes key when someone loses access.
//!
//! Analogy: changing the lock on a shared flat. The owner cuts a new key,
//! puts one copy in a sealed envelope for each person who still lives there
//! (and one for themself), and pins the bundle to the door, signed. Whoever
//! was asked to leave finds no envelope with their name, so edits sealed
//! with the new key stay closed to them.
//!
//! The bundle travels inside the note's own log, so it always arrives
//! before the first edit sealed with the new key. It also carries the old
//! key sealed under the new one, so a device that only knows the newest
//! key can still walk back and read older history.

use serde::{Deserialize, Serialize};

use crate::{
    CryptoError, Identity, NoteKey, PublicIdentity, ShareEnvelope, aad, open, open_share, seal,
    seal_share,
};

/// Context bytes signed inside the envelopes of an epoch.
const EPOCH_CONTEXT: &[u8] = b"key-epoch";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEpoch {
    pub note_id: String,
    pub version: u32,
    pub owner: PublicIdentity,
    pub envelopes: Vec<ShareEnvelope>,
    /// The previous key, sealed under the new one.
    #[serde(with = "crate::b64")]
    pub prev: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

fn prev_aad(note_id: &str, new_v: u32, old_v: u32) -> Vec<u8> {
    aad(
        "note/keychain",
        &[
            note_id.as_bytes(),
            &new_v.to_be_bytes(),
            &old_v.to_be_bytes(),
        ],
    )
}

impl KeyEpoch {
    /// Builds the epoch for `new` (the version after `old`), with one
    /// envelope per recipient. Include the owner among the recipients so the
    /// owner's other devices learn the key from the log too.
    pub fn create(
        owner: &Identity,
        note_id: &str,
        old: &NoteKey,
        new: &NoteKey,
        recipients: &[PublicIdentity],
    ) -> Result<Self, CryptoError> {
        if old.version.checked_add(1) != Some(new.version) {
            return Err(CryptoError::Format(
                "a key epoch must follow the previous version",
            ));
        }
        let envelopes = recipients
            .iter()
            .map(|r| seal_share(owner, r, note_id, new, EPOCH_CONTEXT))
            .collect::<Result<Vec<_>, _>>()?;
        let prev = seal(
            &new.key,
            &prev_aad(note_id, new.version, old.version),
            old.key.expose(),
        )?;
        let mut epoch = Self {
            note_id: note_id.to_owned(),
            version: new.version,
            owner: owner.public(),
            envelopes,
            prev,
            signature: Vec::new(),
        };
        epoch.signature = owner.sign(&epoch.signed_bytes()).to_vec();
        Ok(epoch)
    }

    fn signed_bytes(&self) -> Vec<u8> {
        let mut fields: Vec<&[u8]> = vec![
            self.note_id.as_bytes(),
            &self.owner.x25519,
            &self.owner.ed25519,
            &self.prev,
        ];
        let version = self.version.to_be_bytes();
        fields.push(&version);
        for e in &self.envelopes {
            fields.push(&e.recipient_x25519);
            fields.push(&e.signature);
        }
        aad("key-epoch", &fields)
    }

    /// Checks the epoch was signed by `owner` and every envelope in it too.
    pub fn verify(&self, owner: &PublicIdentity) -> Result<(), CryptoError> {
        if &self.owner != owner {
            return Err(CryptoError::Signature);
        }
        owner.verify(&self.signed_bytes(), &self.signature)?;
        for e in &self.envelopes {
            if e.note_id != self.note_id
                || e.version != self.version
                || &e.sender != owner
                || e.context != EPOCH_CONTEXT
            {
                return Err(CryptoError::Signature);
            }
        }
        Ok(())
    }

    /// The new key, if this epoch has an envelope for `me`. `None` means
    /// `me` was removed from the note. Call [`KeyEpoch::verify`] first.
    pub fn key_for(&self, me: &Identity) -> Result<Option<NoteKey>, CryptoError> {
        let mine = me.public().x25519;
        match self.envelopes.iter().find(|e| e.recipient_x25519 == mine) {
            Some(e) => open_share(me, e, &self.owner).map(Some),
            None => Ok(None),
        }
    }

    /// The key before this epoch's, recovered with this epoch's key.
    pub fn previous(&self, new: &NoteKey) -> Result<NoteKey, CryptoError> {
        if new.version != self.version || self.version < 2 {
            return Err(CryptoError::Format("wrong key for this epoch"));
        }
        let old_v = self.version - 1;
        let raw = zeroize::Zeroizing::new(open(
            &new.key,
            &prev_aad(&self.note_id, self.version, old_v),
            &self.prev,
        )?);
        NoteKey::from_raw(&raw, old_v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MasterKey;

    fn person() -> Identity {
        Identity::from_master(&MasterKey::generate().unwrap())
    }

    #[test]
    fn only_remaining_members_get_the_new_key() {
        let owner = person();
        let stays = person();
        let leaves = person();
        let old = NoteKey::generate().unwrap();
        let new = old.rotate().unwrap();
        let epoch =
            KeyEpoch::create(&owner, "n1", &old, &new, &[owner.public(), stays.public()]).unwrap();
        epoch.verify(&owner.public()).unwrap();
        assert_eq!(epoch.key_for(&stays).unwrap(), Some(new.clone()));
        assert_eq!(epoch.key_for(&owner).unwrap(), Some(new.clone()));
        assert_eq!(epoch.key_for(&leaves).unwrap(), None);
        assert_eq!(epoch.previous(&new).unwrap(), old);
    }

    #[test]
    fn a_forged_or_tampered_epoch_is_refused() {
        let owner = person();
        let mallory = person();
        let old = NoteKey::generate().unwrap();
        let new = old.rotate().unwrap();
        // Signed by someone else than the owner.
        let forged = KeyEpoch::create(&mallory, "n1", &old, &new, &[owner.public()]).unwrap();
        assert!(forged.verify(&owner.public()).is_err());
        // An envelope dropped after signing.
        let mut cut = KeyEpoch::create(
            &owner,
            "n1",
            &old,
            &new,
            &[owner.public(), mallory.public()],
        )
        .unwrap();
        cut.envelopes.pop();
        assert!(cut.verify(&owner.public()).is_err());
        // Skipping a version is refused at creation.
        let far = new.rotate().unwrap();
        assert!(KeyEpoch::create(&owner, "n1", &old, &far, &[]).is_err());
        // So is wrapping around after the last version.
        let last = NoteKey {
            key: old.key.clone(),
            version: u32::MAX,
        };
        let zero = NoteKey {
            key: new.key.clone(),
            version: 0,
        };
        assert!(KeyEpoch::create(&owner, "n1", &last, &zero, &[]).is_err());
    }
}
