//! Handing an identity over to a new one, after the vault's keys changed.
//!
//! Analogy: a change-of-address card signed twice. The old passport signs
//! "my new passport is this one", and the new passport signs the same
//! line, so nobody can attach a stranger's passport to the card (the new
//! signature) and nobody but the old passport's holder can write it (the
//! old one). Whoever knew the old identity can then follow the person to
//! the new one; comparing the new safety number in person is still what
//! tells an honest card from one written by someone who stole the old key.

use serde::{Deserialize, Serialize};

use crate::{CryptoError, Identity, PublicIdentity, aad};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityHandover {
    pub old: PublicIdentity,
    pub new: PublicIdentity,
    /// The old identity's signature.
    #[serde(with = "crate::b64")]
    pub old_sig: Vec<u8>,
    /// The new identity's signature over the same line.
    #[serde(with = "crate::b64")]
    pub new_sig: Vec<u8>,
}

/// What both identities sign: the old public keys followed by the new ones.
fn message(old: &PublicIdentity, new: &PublicIdentity) -> Vec<u8> {
    aad(
        "identity-handover",
        &[&old.x25519, &old.ed25519, &new.x25519, &new.ed25519],
    )
}

impl IdentityHandover {
    /// Made while both identities are at hand: during the change of keys,
    /// before the old one is gone.
    pub fn create(old: &Identity, new: &Identity) -> Result<Self, CryptoError> {
        let (o, n) = (old.public(), new.public());
        if o == n {
            return Err(CryptoError::Signature);
        }
        let msg = message(&o, &n);
        Ok(Self {
            old: o,
            new: n,
            old_sig: old.sign(&msg).to_vec(),
            new_sig: new.sign(&msg).to_vec(),
        })
    }

    /// Both signatures hold, over these two identities, which differ.
    pub fn verify(&self) -> Result<(), CryptoError> {
        if self.old == self.new {
            return Err(CryptoError::Signature);
        }
        let msg = message(&self.old, &self.new);
        self.old.verify(&msg, &self.old_sig)?;
        self.new.verify(&msg, &self.new_sig)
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
    fn a_handover_signed_by_both_holds() {
        let (old, new) = (person(), person());
        let h = IdentityHandover::create(&old, &new).unwrap();
        h.verify().unwrap();
        let back: IdentityHandover =
            serde_json::from_slice(&serde_json::to_vec(&h).unwrap()).unwrap();
        back.verify().unwrap();
        assert_eq!(back.old, old.public());
        assert_eq!(back.new, new.public());
    }

    #[test]
    fn a_stranger_cannot_be_put_on_the_card() {
        let (old, new, mallory) = (person(), person(), person());
        let h = IdentityHandover::create(&old, &new).unwrap();
        // Another new identity under the old one's signature.
        let mut swapped = h.clone();
        swapped.new = mallory.public();
        assert!(swapped.verify().is_err());
        // Mallory signs as the new one, but the old identity never did.
        let msg = message(&old.public(), &mallory.public());
        let forged = IdentityHandover {
            old: old.public(),
            new: mallory.public(),
            old_sig: h.old_sig.clone(),
            new_sig: mallory.sign(&msg).to_vec(),
        };
        assert!(forged.verify().is_err());
        // The old identity's line with a new signature missing.
        let mut half = h.clone();
        half.new_sig = h.old_sig.clone();
        assert!(half.verify().is_err());
        // Read the other way round.
        let reversed = IdentityHandover {
            old: h.new,
            new: h.old,
            old_sig: h.new_sig.clone(),
            new_sig: h.old_sig,
        };
        assert!(reversed.verify().is_err());
    }

    #[test]
    fn an_identity_cannot_hand_itself_over() {
        let me = person();
        assert!(IdentityHandover::create(&me, &me).is_err());
        let msg = message(&me.public(), &me.public());
        let sig = me.sign(&msg).to_vec();
        let h = IdentityHandover {
            old: me.public(),
            new: me.public(),
            old_sig: sig.clone(),
            new_sig: sig,
        };
        assert!(h.verify().is_err());
    }
}
