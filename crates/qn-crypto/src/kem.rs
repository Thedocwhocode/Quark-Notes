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
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};

use crate::{CryptoError, Identity, PublicIdentity, aad};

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

impl std::fmt::Debug for KemKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let d = self.digest();
        let hex: String = d[..8].iter().map(|b| format!("{b:02x}")).collect();
        write!(f, "KemKey({hex}…)")
    }
}

impl Serialize for KemKey {
    /// Written as base64 of the 1568 encoded bytes.
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        crate::b64::serialize(&self.to_bytes(), s)
    }
}

impl<'de> Deserialize<'de> for KemKey {
    /// Read back with the same checks as [`KemKey::from_bytes`].
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = crate::b64::deserialize(d)?;
        Self::from_bytes(&raw).map_err(serde::de::Error::custom)
    }
}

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
/// identity's Ed25519 signature over both.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KemCard {
    pub suite: u16,
    pub owner: PublicIdentity,
    pub key: KemKey,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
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

    /// The card of `identity`, signed by it.
    pub(crate) fn issue(identity: &Identity, key: KemKey) -> Self {
        let owner = identity.public();
        let signature = identity
            .sign(&Self::signed_bytes(SUITE_HYBRID, &owner, &key))
            .to_vec();
        Self {
            suite: SUITE_HYBRID,
            owner,
            key,
            signature,
        }
    }

    /// Checks the card belongs to `owner` (a pinned contact, or someone
    /// whose share code was compared by fingerprint) and was signed by
    /// them, and returns who to seal to. A card for another identity, an
    /// unknown suite or a bad signature is refused.
    pub fn verify(&self, owner: &PublicIdentity) -> Result<Recipient, CryptoError> {
        if &self.owner != owner || self.suite != SUITE_HYBRID {
            return Err(CryptoError::Signature);
        }
        owner.verify(
            &Self::signed_bytes(self.suite, &self.owner, &self.key),
            &self.signature,
        )?;
        Ok(Recipient {
            identity: *owner,
            kem: Some(self.key.clone()),
        })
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
        let card = alice.kem_card();
        let r = card.verify(&alice.public()).unwrap();
        assert_eq!(r.kem(), Some(&alice.kem_key()));
        assert_eq!(r.identity(), &alice.public());
        // Someone else's card does not pass for Alice's.
        assert!(mallory.kem_card().verify(&alice.public()).is_err());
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
}
