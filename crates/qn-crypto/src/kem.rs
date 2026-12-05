//! The post-quantum half of sharing: an ML-KEM-1024 key (FIPS 203) per
//! identity, published on a card the identity signs.
//!
//! Analogy: X25519 is the lock everyone already has on their mailbox; ML-KEM
//! is a second, different lock bolted next to it. A shared key now goes in a
//! box closed by both, so whoever opens it later has to pick both locks. If
//! a quantum computer one day picks the first (the "harvest now, decrypt
//! later" risk in the threat model), the second still holds; if the newer
//! lattice lock turns out to have a flaw, the old one still holds.
//!
//! The ML-KEM public key is 1568 bytes, far too long for the `qn1:` share
//! code people paste to each other. So the code stays as it is (X25519 and
//! Ed25519), and the ML-KEM key travels on a [`KemCard`] signed by the
//! Ed25519 key in that code: the server only carries the card, and a card it
//! forged or swapped fails the signature.
//!
//! The implementation is RustCrypto's `ml-kem`, pure Rust with no `unsafe`,
//! tested against NIST's ACVP vectors and Wycheproof but never independently
//! audited. The hybrid design is what makes that acceptable: a flaw in it
//! still leaves X25519 in the way.

use ml_kem::{Decapsulate, Encapsulate, KeyExport, ml_kem_1024};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{CryptoError, DsaKey, Identity, PublicIdentity, Signatory, aad};

/// Algorithm id of the classic envelope: X25519 alone.
pub const SUITE_CLASSIC: u16 = 0;
/// Algorithm id of the hybrid envelope: X25519 and ML-KEM-1024 together.
pub const SUITE_HYBRID: u16 = 1;
/// Length of an ML-KEM-1024 public (encapsulation) key.
pub const KEM_KEY_LEN: usize = 1568;
/// Length of an ML-KEM-1024 ciphertext.
pub const KEM_CT_LEN: usize = 1568;

/// An identity's ML-KEM-1024 public key, checked when it is built or read:
/// a byte string of the wrong length, or one that fails FIPS 203's
/// modulus check, never becomes a `KemKey`.
#[derive(Clone, PartialEq, Eq)]
pub struct KemKey(Box<ml_kem_1024::EncapsulationKey>);

impl KemKey {
    /// Reads a key from its 1568 encoded bytes, refusing any other length
    /// and any encoding FIPS 203 does not accept.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        let raw = ml_kem::Key::<ml_kem_1024::EncapsulationKey>::try_from(bytes)
            .map_err(|_| CryptoError::Format("an ML-KEM-1024 key is 1568 bytes"))?;
        ml_kem_1024::EncapsulationKey::new(&raw)
            .map(|ek| Self(Box::new(ek)))
            .map_err(|_| CryptoError::Format("not a valid ML-KEM-1024 key"))
    }

    /// The 1568 encoded bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.to_bytes().to_vec()
    }

    /// Short name of the key, kept in every hybrid envelope so its
    /// recipient knows the envelope was sealed to their current key (and
    /// the KDF is bound to that exact key).
    pub fn digest(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(b"qn/v1/ml-kem-1024/key");
        h.update(self.0.to_bytes());
        h.finalize().into()
    }

    /// Draws a fresh shared secret and the ciphertext that carries it to the
    /// key's owner. Uses the system's random source, like every other key
    /// here; if the system cannot give random bytes the library panics
    /// instead of encapsulating with weak ones.
    pub(crate) fn encapsulate(&self) -> (Vec<u8>, zeroize::Zeroizing<[u8; 32]>) {
        let (ct, ss) = self.0.encapsulate();
        (ct.to_vec(), zeroize::Zeroizing::new(ss.into()))
    }
}

crate::b64::public_key_traits!(KemKey);

/// The identity's secret ML-KEM-1024 key, rebuilt from a 64-byte seed that
/// itself comes from the Master Key. Wiped from memory when dropped.
pub(crate) struct KemSecret(Box<ml_kem_1024::DecapsulationKey>);

impl KemSecret {
    /// Builds the key from the two 32-byte halves FIPS 203 calls `d` and
    /// `z`, both derived from the Master Key.
    pub(crate) fn from_halves(d: &[u8; 32], z: &[u8; 32]) -> Self {
        let mut seed = ml_kem::Seed::default();
        seed[..32].copy_from_slice(d);
        seed[32..].copy_from_slice(z);
        let dk = ml_kem_1024::DecapsulationKey::from_seed(seed);
        zeroize::Zeroize::zeroize(seed.as_mut_slice());
        Self(Box::new(dk))
    }

    /// The public half.
    pub(crate) fn public(&self) -> KemKey {
        KemKey(Box::new(self.0.encapsulation_key().clone()))
    }

    /// Recovers the shared secret from a ciphertext. A ciphertext of the
    /// wrong length is refused; a changed one of the right length gives an
    /// unrelated secret (FIPS 203's implicit rejection), which then fails
    /// to open the sealed key.
    pub(crate) fn decapsulate(
        &self,
        ct: &[u8],
    ) -> Result<zeroize::Zeroizing<[u8; 32]>, CryptoError> {
        let ct = ml_kem_1024::Ciphertext::try_from(ct).map_err(|_| CryptoError::Decrypt)?;
        Ok(zeroize::Zeroizing::new(self.0.decapsulate(&ct).into()))
    }
}

/// What a user publishes next to their identity so others can seal keys to
/// them with ML-KEM too: the public key, the identity it belongs to and that
/// identity's Ed25519 signature over both. From the ML-DSA delivery on, the
/// card also carries the identity's ML-DSA-87 key, so others can check its
/// second signature (see [`crate::dsa`]).
///
/// The ML-DSA part is added beside the old fields, under signatures of its
/// own, so `signature` covers exactly the bytes it always did: an app from
/// before ML-DSA ignores the new fields and still accepts the card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KemCard {
    pub suite: u16,
    pub owner: PublicIdentity,
    pub key: KemKey,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
    /// The identity's ML-DSA-87 key. Absent on a card from before ML-DSA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsa: Option<DsaKey>,
    /// The Ed25519 signature that ties `dsa` to the identity and to `key`.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub dsa_signature: Vec<u8>,
    /// The same bytes signed with the ML-DSA key itself: proof that the
    /// owner holds it, so nobody can put someone else's key on their card.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub dsa_proof: Vec<u8>,
}

impl KemCard {
    /// The exact bytes the owner signs.
    fn signed_bytes(suite: u16, owner: &PublicIdentity, key: &KemKey) -> Vec<u8> {
        aad(
            "kem-card",
            &[
                &suite.to_be_bytes(),
                &owner.x25519,
                &owner.ed25519,
                &key.to_bytes(),
            ],
        )
    }

    /// The exact bytes that tie the ML-DSA key to the card: the owner, the
    /// ML-KEM key and the ML-DSA key, under a tag of their own, so they can
    /// never be mistaken for the bytes of [`KemCard::signed_bytes`].
    fn dsa_bytes(suite: u16, owner: &PublicIdentity, key: &KemKey, dsa: &DsaKey) -> Vec<u8> {
        aad(
            "kem-card/ml-dsa-87",
            &[
                &suite.to_be_bytes(),
                &owner.x25519,
                &owner.ed25519,
                &key.to_bytes(),
                &dsa.to_bytes(),
            ],
        )
    }

    /// The card of `identity`, signed by it, with its ML-DSA key. Fails only
    /// if ML-DSA signing gives up (see [`crate::dsa`]).
    pub(crate) fn issue(identity: &Identity, key: KemKey) -> Result<Self, CryptoError> {
        let owner = identity.public();
        let signature = identity
            .sign(&Self::signed_bytes(SUITE_HYBRID, &owner, &key))
            .to_vec();
        let dsa = identity.dsa_key();
        let tie = Self::dsa_bytes(SUITE_HYBRID, &owner, &key, &dsa);
        Ok(Self {
            suite: SUITE_HYBRID,
            owner,
            dsa_signature: identity.sign(&tie).to_vec(),
            dsa_proof: identity.sign_pq(&tie)?,
            key,
            signature,
            dsa: Some(dsa),
        })
    }

    /// Checks the card belongs to `owner` (a pinned contact, or someone
    /// whose share code was compared by fingerprint) and was signed by
    /// them, and returns who to seal to. A card for another identity, an
    /// unknown suite or a bad signature is refused. When the card carries
    /// an ML-DSA key, both of that key's signatures must hold too, or the
    /// whole card is refused: half an ML-DSA part (the key without its
    /// signatures, or signatures without the key) is never accepted.
    pub fn verify(&self, owner: &PublicIdentity) -> Result<Recipient, CryptoError> {
        if &self.owner != owner || self.suite != SUITE_HYBRID {
            return Err(CryptoError::Signature);
        }
        owner.verify(
            &Self::signed_bytes(self.suite, &self.owner, &self.key),
            &self.signature,
        )?;
        match &self.dsa {
            Some(dsa) => {
                let tie = Self::dsa_bytes(self.suite, &self.owner, &self.key, dsa);
                owner.verify(&tie, &self.dsa_signature)?;
                dsa.verify(&tie, &self.dsa_proof)?;
            }
            None if !(self.dsa_signature.is_empty() && self.dsa_proof.is_empty()) => {
                return Err(CryptoError::Signature);
            }
            None => {}
        }
        Ok(Recipient {
            identity: *owner,
            kem: Some(self.key.clone()),
        })
    }

    /// Who signed with this card's keys: the owner and, on a card from the
    /// ML-DSA delivery on, their ML-DSA key. Call [`KemCard::verify`] first;
    /// a card that did not pass it vouches for nothing.
    pub fn signatory(&self) -> Signatory<'_> {
        Signatory {
            identity: &self.owner,
            dsa: self.dsa.as_ref(),
        }
    }
}

/// Who a note key is sealed to. Built from an identity alone (classic
/// envelope) or from a card checked with [`KemCard::verify`] (hybrid
/// envelope): there is no way to attach an ML-KEM key that no one signed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipient {
    identity: PublicIdentity,
    kem: Option<KemKey>,
}

impl Recipient {
    /// A recipient reached with X25519 alone, for someone whose card is not
    /// known yet.
    pub fn classic(identity: PublicIdentity) -> Self {
        Self {
            identity,
            kem: None,
        }
    }

    /// An identity sealing to itself: its own ML-KEM key needs no card to
    /// be trusted, so no card (and none of its three signatures) is made.
    pub(crate) fn own(me: &Identity) -> Self {
        Self {
            identity: me.public(),
            kem: Some(me.kem_key()),
        }
    }

    /// The recipient's identity.
    pub fn identity(&self) -> &PublicIdentity {
        &self.identity
    }

    /// The recipient's checked ML-KEM key, if their card was given.
    pub fn kem(&self) -> Option<&KemKey> {
        self.kem.as_ref()
    }
}

impl From<PublicIdentity> for Recipient {
    /// Same as [`Recipient::classic`].
    fn from(identity: PublicIdentity) -> Self {
        Self::classic(identity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MasterKey;

    /// Known answer: the example key pair of the IETF draft on ML-KEM in
    /// X.509 (draft-ietf-lamps-kyber-certificates, seed 00 01 … 3f) must
    /// give its published public key, whose SHA-256 is below (the same
    /// example ships with the `ml-kem` crate). If the library ever derived
    /// keys differently, every card would change and old envelopes would
    /// stop opening, so the build fails here first.
    #[test]
    fn the_ietf_example_seed_gives_the_published_public_key() {
        let d: [u8; 32] = std::array::from_fn(|i| i as u8);
        let z: [u8; 32] = std::array::from_fn(|i| 32 + i as u8);
        let key = KemSecret::from_halves(&d, &z).public().to_bytes();
        assert_eq!(key.len(), KEM_KEY_LEN);
        assert_eq!(&key[..4], &[0x4b, 0x94, 0xc2, 0x94]);
        let hex: String = Sha256::digest(&key)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hex,
            "c7b8fa0aa471d5ae18922d6ccad5b31e1d84f92ae723abfd13747018740a8530"
        );
        assert_eq!(KemKey::from_bytes(&key).unwrap().to_bytes(), key);
    }

    #[test]
    fn a_key_of_the_wrong_size_or_out_of_range_is_refused() {
        let key = Identity::from_master(&MasterKey::generate().unwrap()).kem_key();
        let bytes = key.to_bytes();
        assert!(KemKey::from_bytes(&bytes[..KEM_KEY_LEN - 1]).is_err());
        let mut long = bytes.clone();
        long.push(0);
        assert!(KemKey::from_bytes(&long).is_err());
        // FIPS 203 modulus check: a coefficient of 0xfff is above q = 3329.
        let mut bad = bytes;
        bad[0] = 0xff;
        bad[1] |= 0x0f;
        assert!(KemKey::from_bytes(&bad).is_err());
    }

    #[test]
    fn encapsulation_round_trips_and_a_changed_ciphertext_gives_another_secret() {
        let mk = MasterKey::generate().unwrap();
        let secret = KemSecret::from_halves(
            mk.derive("identity/ml-kem-1024/d").expose(),
            mk.derive("identity/ml-kem-1024/z").expose(),
        );
        let (ct, ss) = secret.public().encapsulate();
        assert_eq!(ct.len(), KEM_CT_LEN);
        assert_eq!(*secret.decapsulate(&ct).unwrap(), *ss);
        let mut changed = ct.clone();
        changed[100] ^= 1;
        assert_ne!(*secret.decapsulate(&changed).unwrap(), *ss);
        assert!(secret.decapsulate(&ct[1..]).is_err());
    }

    #[test]
    fn a_card_opens_only_for_its_owner_with_its_signature() {
        let alice = Identity::from_master(&MasterKey::generate().unwrap());
        let mallory = Identity::from_master(&MasterKey::generate().unwrap());
        let card = alice.kem_card().unwrap();
        let r = card.verify(&alice.public()).unwrap();
        assert_eq!(r.kem(), Some(&alice.kem_key()));
        assert_eq!(r.identity(), &alice.public());
        // Someone else's card does not pass for Alice's.
        assert!(mallory.kem_card().unwrap().verify(&alice.public()).is_err());
        // Nor does Alice's card with the server's key swapped in.
        let mut swapped = card.clone();
        swapped.key = mallory.kem_key();
        assert!(swapped.verify(&alice.public()).is_err());
        // Nor with another suite.
        let mut suite = card.clone();
        suite.suite = SUITE_CLASSIC;
        assert!(suite.verify(&alice.public()).is_err());
        // A card survives JSON both ways.
        let json = serde_json::to_string(&card).unwrap();
        assert_eq!(serde_json::from_str::<KemCard>(&json).unwrap(), card);
    }

    /// The card's ML-DSA part: the key is Alice's, tied to her identity and
    /// ML-KEM key by her Ed25519 signature and proven by the key's own
    /// signature. Swapping the key, or keeping half of the part, is
    /// refused; the checked card names her ML-DSA key as her signatory.
    #[test]
    fn a_card_carries_a_checked_ml_dsa_key() {
        let alice = Identity::from_master(&MasterKey::generate().unwrap());
        let mallory = Identity::from_master(&MasterKey::generate().unwrap());
        let card = alice.kem_card().unwrap();
        card.verify(&alice.public()).unwrap();
        let who = card.signatory();
        assert_eq!(who.identity, &alice.public());
        assert_eq!(who.dsa, Some(&alice.dsa_key()));
        // Mallory's ML-DSA key on Alice's card: neither signature holds.
        let mut swapped = card.clone();
        swapped.dsa = Some(mallory.dsa_key());
        assert!(swapped.verify(&alice.public()).is_err());
        // Mallory's key with her own proof, still under Alice's tie: the
        // Ed25519 signature over the tie covers the key, so it fails.
        let tie = KemCard::dsa_bytes(SUITE_HYBRID, &alice.public(), &card.key, &mallory.dsa_key());
        swapped.dsa_proof = mallory.sign_pq(&tie).unwrap();
        assert!(swapped.verify(&alice.public()).is_err());
        // The key without its signatures, or signatures without the key.
        let mut bare = card.clone();
        bare.dsa_signature.clear();
        assert!(bare.verify(&alice.public()).is_err());
        let mut unproven = card.clone();
        unproven.dsa_proof.clear();
        assert!(unproven.verify(&alice.public()).is_err());
        let mut keyless = card.clone();
        keyless.dsa = None;
        assert!(keyless.verify(&alice.public()).is_err());
    }

    /// A card the app published before ML-DSA (v0.9.50), frozen as text:
    /// Alice is `MasterKey([1; 32])`. It still checks, names no ML-DSA key,
    /// and the card the app writes now keeps its first four fields
    /// byte for byte, so an app from before ML-DSA still accepts it.
    #[test]
    fn a_card_from_before_ml_dsa_still_checks() {
        let alice = Identity::from_master(&crate::keys::MasterKey(crate::keys::Key32::from_bytes(
            [1; 32],
        )));
        let old: KemCard = serde_json::from_str(V0_9_50_CARD).unwrap();
        old.verify(&alice.public()).unwrap();
        assert_eq!(old.signatory().dsa, None);
        let new = alice.kem_card().unwrap();
        assert_eq!(
            (new.suite, new.owner, &new.key, &new.signature),
            (old.suite, old.owner, &old.key, &old.signature)
        );
        // Read the way an app before ML-DSA reads it: the new fields are
        // ignored and the rest is the old card.
        let mut json: serde_json::Value = serde_json::to_value(&new).unwrap();
        for field in ["dsa", "dsa_signature", "dsa_proof"] {
            assert!(json.as_object_mut().unwrap().remove(field).is_some());
        }
        assert_eq!(serde_json::from_value::<KemCard>(json).unwrap(), old);
    }

    /// The card above, as v0.9.50 published it for `MasterKey([1; 32])`.
    const V0_9_50_CARD: &str = r#"{"suite":1,"owner":{"x25519":"uCmcqshESbIqlZUdblTDawCtGKAzDCCqkALyp6epVzI=","ed25519":"birmM2/6cQ2YWT7v+ivW0SeBVjAvOszsbfx4SecmL+0="},"key":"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","signature":"UZSDVkorLYbElB2ZCvjWp/XHAEFw6skude8Jc7jr/Rwk5h5FLfQ3YxNiSuz4SVLZ2A0WvWom26hDGy0s2HnoCg=="}"#;
}
