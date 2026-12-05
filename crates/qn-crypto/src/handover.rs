//! Handing an identity over to a new one, after the vault's keys changed.
//!
//! Analogy: a change-of-address card signed twice. The old passport signs
//! "my new passport is this one", and the new passport signs the same
//! line, so nobody can attach a stranger's passport to the card (the new
//! signature) and nobody but the old passport's holder can write it (the
//! old one). Whoever knew the old identity can then follow the person to
//! the new one; comparing the new safety number in person is still what
//! tells an honest card from one written by someone who stole the old key.
//!
//! Since v0.9.53 each passport also signs the line with its ML-DSA-87 key
//! (entrega 8, ML-DSA part c), over the same bytes, so an app from before
//! still checks the Ed25519 pair as always. Whoever already holds a
//! passport's ML-DSA key (its checked card) requires that passport's
//! second signature too: a card with it torn off is refused, the way a
//! stripped invite is (see [`crate::Signatory`]).

use serde::{Deserialize, Serialize};

use crate::{CryptoError, DsaKey, Identity, PublicIdentity, Signatory, aad};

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
    /// The old identity's ML-DSA-87 signature over the same line. Absent on
    /// cards from before v0.9.53; an app from before ignores the field.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub old_pq_sig: Vec<u8>,
    /// The new identity's ML-DSA-87 signature over the same line.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub new_pq_sig: Vec<u8>,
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
            old_pq_sig: old.sign_pq(&msg)?,
            new_pq_sig: new.sign_pq(&msg)?,
        })
    }

    /// Both signatures hold, over these two identities, which differ.
    /// `old_dsa` and `new_dsa` are each identity's ML-DSA key from its
    /// checked card, when the reader has one: that identity's ML-DSA
    /// signature is then required as well, not only its Ed25519 one.
    pub fn verify(
        &self,
        old_dsa: Option<&DsaKey>,
        new_dsa: Option<&DsaKey>,
    ) -> Result<(), CryptoError> {
        if self.old == self.new {
            return Err(CryptoError::Signature);
        }
        let msg = message(&self.old, &self.new);
        let old = Signatory {
            identity: &self.old,
            dsa: old_dsa,
        };
        let new = Signatory {
            identity: &self.new,
            dsa: new_dsa,
        };
        old.verify(&msg, &self.old_sig, &self.old_pq_sig)?;
        new.verify(&msg, &self.new_sig, &self.new_pq_sig)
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
        h.verify(None, None).unwrap();
        let back: IdentityHandover =
            serde_json::from_slice(&serde_json::to_vec(&h).unwrap()).unwrap();
        back.verify(None, None).unwrap();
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
        assert!(swapped.verify(None, None).is_err());
        // Mallory signs as the new one, but the old identity never did.
        let msg = message(&old.public(), &mallory.public());
        let forged = IdentityHandover {
            old: old.public(),
            new: mallory.public(),
            old_sig: h.old_sig.clone(),
            new_sig: mallory.sign(&msg).to_vec(),
            old_pq_sig: Vec::new(),
            new_pq_sig: Vec::new(),
        };
        assert!(forged.verify(None, None).is_err());
        // The old identity's line with a new signature missing.
        let mut half = h.clone();
        half.new_sig = h.old_sig.clone();
        assert!(half.verify(None, None).is_err());
        // Read the other way round.
        let reversed = IdentityHandover {
            old: h.new,
            new: h.old,
            old_sig: h.new_sig.clone(),
            new_sig: h.old_sig,
            old_pq_sig: h.new_pq_sig,
            new_pq_sig: h.old_pq_sig,
        };
        assert!(reversed.verify(None, None).is_err());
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
            old_pq_sig: Vec::new(),
            new_pq_sig: Vec::new(),
        };
        assert!(h.verify(None, None).is_err());
    }

    /// ML-DSA part c: a reader who holds a passport's ML-DSA key requires
    /// that passport's second signature; a reader who does not checks the
    /// Ed25519 pair, as an app from before does.
    #[test]
    fn a_known_ml_dsa_key_makes_its_signature_required() {
        let (old, new, mallory) = (person(), person(), person());
        let (od, nd) = (old.dsa_key(), new.dsa_key());
        let h = IdentityHandover::create(&old, &new).unwrap();
        h.verify(Some(&od), Some(&nd)).unwrap();
        let back: IdentityHandover =
            serde_json::from_slice(&serde_json::to_vec(&h).unwrap()).unwrap();
        back.verify(Some(&od), Some(&nd)).unwrap();

        // The old passport's second signature torn off: fine for a reader
        // without its ML-DSA key, refused by one who has it.
        let mut no_old = h.clone();
        no_old.old_pq_sig.clear();
        no_old.verify(None, Some(&nd)).unwrap();
        assert!(no_old.verify(Some(&od), None).is_err());
        // The same for the new passport's.
        let mut no_new = h.clone();
        no_new.new_pq_sig.clear();
        no_new.verify(Some(&od), None).unwrap();
        assert!(no_new.verify(None, Some(&nd)).is_err());
        // A second signature from someone else, or over another line.
        let mut swapped = h.clone();
        swapped.old_pq_sig = mallory
            .sign_pq(&message(&old.public(), &new.public()))
            .unwrap();
        assert!(swapped.verify(Some(&od), None).is_err());
        let other = IdentityHandover::create(&old, &mallory).unwrap();
        let mut moved = h.clone();
        moved.old_pq_sig = other.old_pq_sig;
        assert!(moved.verify(Some(&od), None).is_err());
        // The other passport's key does not stand in for this one's.
        assert!(h.verify(Some(&nd), None).is_err());
    }

    /// A card written by an app from before ML-DSA has no second
    /// signatures: it still holds for a reader who knows neither key, and
    /// its serialized form gains no empty fields that would change it. The
    /// card was recorded from v0.9.52's own `create` (the fixture file),
    /// not made by today's writer, so a writer and reader changed together
    /// cannot hide a break.
    #[test]
    fn a_card_from_before_ml_dsa_still_reads() {
        use base64::Engine as _;
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/handover-v0.9.52.json")).unwrap();
        let dsa = |field: &str| {
            let raw = base64::engine::general_purpose::STANDARD
                .decode(fixture[field].as_str().unwrap())
                .unwrap();
            DsaKey::from_bytes(&raw).unwrap()
        };
        let (old_dsa, new_dsa) = (dsa("old_dsa"), dsa("new_dsa"));
        let back: IdentityHandover = serde_json::from_value(fixture["card"].clone()).unwrap();
        assert!(back.old_pq_sig.is_empty() && back.new_pq_sig.is_empty());
        back.verify(None, None).unwrap();
        // Written back, it is the same card: no empty fields appear.
        assert_eq!(serde_json::to_value(&back).unwrap(), fixture["card"]);
        // Whoever knows either passport's ML-DSA key refuses it.
        assert!(back.verify(Some(&old_dsa), None).is_err());
        assert!(back.verify(None, Some(&new_dsa)).is_err());
    }

    /// A card from today's writer with both second signatures taken off
    /// behaves as the recorded one: it holds only without the keys.
    #[test]
    fn a_card_without_its_second_signatures_needs_no_ml_dsa_key() {
        let (old, new) = (person(), person());
        let mut h = IdentityHandover::create(&old, &new).unwrap();
        h.old_pq_sig.clear();
        h.new_pq_sig.clear();
        let json = serde_json::to_string(&h).unwrap();
        assert!(!json.contains("pq_sig"), "{json}");
        let back: IdentityHandover = serde_json::from_str(&json).unwrap();
        back.verify(None, None).unwrap();
        assert!(back.verify(Some(&old.dsa_key()), None).is_err());
    }
}
