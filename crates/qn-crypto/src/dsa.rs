//! The post-quantum half of signing: an ML-DSA-87 key (FIPS 204) per
//! identity, next to its Ed25519 key.
//!
//! Analogy: Ed25519 is the signature everyone already knows; ML-DSA is a
//! second signature, in a different hand, on the same page. A reader who
//! knows both hands checks both, so a forger has to imitate the two. If a
//! quantum computer one day imitates the first, the second still gives the
//! forgery away; if the newer lattice signature turns out to have a flaw,
//! the old one still holds.
//!
//! Two rules make the second signature worth having:
//!
//! - The Ed25519 signature stays exactly as it was, over the same bytes,
//!   and the ML-DSA signature goes in a field of its own over those same
//!   bytes. An app that does not know ML-DSA yet ignores the new field and
//!   still checks the old signature, so nothing needs a protocol change.
//! - A reader who knows the signer's ML-DSA key (from the signer's
//!   [`crate::KemCard`], fixed in the vault the first time it was checked)
//!   refuses anything that comes without the ML-DSA signature. Stripping
//!   the new signature to fall back on Ed25519 alone is then useless. A
//!   reader who does not know the key yet checks Ed25519 alone, which is
//!   what every reader did before.
//!
//! The ML-DSA public key is 2592 bytes and a signature 4627, far too long
//! for the `qn1:` share code, so the key travels on the identity's
//! [`crate::KemCard`], next to the ML-KEM key.
//!
//! The implementation is RustCrypto's `ml-dsa`, pure Rust with no `unsafe`,
//! tested against NIST's ACVP vectors but never independently audited. As
//! with ML-KEM, the hybrid design is what makes that acceptable: a flaw in
//! it still leaves Ed25519 in the way.

use ml_dsa::signature::{Keypair, Signer, Verifier};
use ml_dsa::{EncodedVerifyingKey, MlDsa87, Signature, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::{CryptoError, PublicIdentity};

/// Length of an ML-DSA-87 public (verifying) key.
pub const DSA_KEY_LEN: usize = 2592;
/// Length of an ML-DSA-87 signature.
pub const DSA_SIG_LEN: usize = 4627;

/// An identity's ML-DSA-87 public key, checked when it is read: a byte
/// string of any other length never becomes a `DsaKey`.
#[derive(Clone, PartialEq)]
pub struct DsaKey(Box<VerifyingKey<MlDsa87>>);

impl DsaKey {
    /// Reads a key from its 2592 encoded bytes, refusing any other length.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        let raw = EncodedVerifyingKey::<MlDsa87>::try_from(bytes)
            .map_err(|_| CryptoError::Format("an ML-DSA-87 key is 2592 bytes"))?;
        Ok(Self(Box::new(VerifyingKey::decode(&raw))))
    }

    /// The 2592 encoded bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.encode().to_vec()
    }

    /// Short name of the key, for logs and debugging.
    pub fn digest(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(b"qn/v1/ml-dsa-87/key");
        h.update(self.0.encode());
        h.finalize().into()
    }

    /// Checks an ML-DSA-87 signature made with this key over `msg`. A
    /// signature of the wrong length, or one whose encoding FIPS 204 does
    /// not accept, is refused like a wrong one. Public for the sync server,
    /// which checks the account's own signatures (protocol 9); every
    /// message signed in this workspace starts with its own domain tag, so
    /// the empty context string adds nothing (see [`DsaSecret::sign`]).
    pub fn verify(&self, msg: &[u8], sig: &[u8]) -> Result<(), CryptoError> {
        let sig = Signature::<MlDsa87>::try_from(sig).map_err(|_| CryptoError::Signature)?;
        self.0.verify(msg, &sig).map_err(|_| CryptoError::Signature)
    }
}

impl Eq for DsaKey {}

crate::b64::public_key_traits!(DsaKey);

/// The identity's secret ML-DSA-87 key, rebuilt from a 32-byte seed that
/// itself comes from the Master Key. Wiped from memory when dropped (the
/// `zeroize` feature of `ml-dsa`).
pub(crate) struct DsaSecret(Box<SigningKey<MlDsa87>>);

impl DsaSecret {
    /// Builds the key from the seed FIPS 204 calls ξ.
    pub(crate) fn from_seed(xi: &[u8; 32]) -> Self {
        let mut seed = ml_dsa::Seed::default();
        seed.copy_from_slice(xi);
        let sk = SigningKey::<MlDsa87>::from_seed(&seed);
        zeroize::Zeroize::zeroize(seed.as_mut_slice());
        Self(Box::new(sk))
    }

    /// The public half.
    pub(crate) fn public(&self) -> DsaKey {
        DsaKey(Box::new(self.0.verifying_key()))
    }

    /// Signs `msg` with the deterministic variant of ML-DSA and an empty
    /// context string: every message signed here already starts with its
    /// own domain tag (see [`crate::aad`]), which is what the context
    /// string would add. The library gives up only if its rejection loop
    /// runs out of tries, which has negligible odds; that is reported as a
    /// failed signature instead of a panic.
    pub(crate) fn sign(&self, msg: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let sig: Signature<MlDsa87> = self.0.try_sign(msg).map_err(|_| CryptoError::Signature)?;
        Ok(sig.encode().to_vec())
    }
}

/// Who is expected to have signed something: their identity and, once
/// their card was checked, their ML-DSA key. Built from a bare identity
/// (`&PublicIdentity` converts into it, for a signer whose card is not
/// known yet) or with [`Signatory::hybrid`].
#[derive(Clone, Copy, Debug)]
pub struct Signatory<'a> {
    pub identity: &'a PublicIdentity,
    pub dsa: Option<&'a DsaKey>,
}

impl<'a> Signatory<'a> {
    /// A signer whose ML-DSA key is known: their ML-DSA signature is then
    /// required, not only checked when present.
    pub fn hybrid(identity: &'a PublicIdentity, dsa: &'a DsaKey) -> Self {
        Self {
            identity,
            dsa: Some(dsa),
        }
    }

    /// Checks both signatures over `msg`: Ed25519 always; ML-DSA when the
    /// signer's key is known, in which case a missing ML-DSA signature is
    /// refused (otherwise stripping it would bring the check back to
    /// Ed25519 alone). When the key is not known, the ML-DSA signature
    /// cannot be checked and is ignored, as an app from before ML-DSA
    /// ignores it.
    pub(crate) fn verify(&self, msg: &[u8], ed: &[u8], pq: &[u8]) -> Result<(), CryptoError> {
        self.identity.verify(msg, ed)?;
        match (self.dsa, pq.is_empty()) {
            (Some(_), true) => Err(CryptoError::Signature),
            (Some(key), false) => key.verify(msg, pq),
            (None, _) => Ok(()),
        }
    }
}

impl<'a> From<&'a PublicIdentity> for Signatory<'a> {
    /// A signer whose ML-DSA key is not known yet: only Ed25519 is checked.
    fn from(identity: &'a PublicIdentity) -> Self {
        Self {
            identity,
            dsa: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Identity, MasterKey};

    /// Known answer: the example key of the IETF draft on ML-DSA in X.509
    /// (draft-ietf-lamps-dilithium-certificates, seed 00 01 … 1f) must give
    /// its published public key, whose SHA-256 is below (the same example
    /// ships with the `ml-dsa` crate). If the library ever derived keys
    /// differently, every card would change and old signatures would stop
    /// checking, so the build fails here first.
    #[test]
    fn the_ietf_example_seed_gives_the_published_public_key() {
        let xi: [u8; 32] = std::array::from_fn(|i| i as u8);
        let key = DsaSecret::from_seed(&xi).public().to_bytes();
        assert_eq!(key.len(), DSA_KEY_LEN);
        assert_eq!(&key[..4], &[0x97, 0x92, 0xbc, 0xec]);
        let hex: String = Sha256::digest(&key)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hex,
            "91dc389cfaa01470b7f66eee45a4ae9026d154817c754dfe22298b3fa241ffcd"
        );
        assert_eq!(DsaKey::from_bytes(&key).unwrap().to_bytes(), key);
    }

    #[test]
    fn a_key_of_the_wrong_size_is_refused_and_one_survives_json() {
        let key = Identity::from_master(&MasterKey::generate().unwrap()).dsa_key();
        let bytes = key.to_bytes();
        assert!(DsaKey::from_bytes(&bytes[..DSA_KEY_LEN - 1]).is_err());
        let mut long = bytes;
        long.push(0);
        assert!(DsaKey::from_bytes(&long).is_err());
        let json = serde_json::to_string(&key).unwrap();
        assert_eq!(serde_json::from_str::<DsaKey>(&json).unwrap(), key);
    }

    #[test]
    fn a_signature_checks_only_for_its_message_and_key() {
        let alice = Identity::from_master(&MasterKey::generate().unwrap());
        let mallory = Identity::from_master(&MasterKey::generate().unwrap());
        let sig = alice.sign_pq(b"message").unwrap();
        assert_eq!(sig.len(), DSA_SIG_LEN);
        assert!(alice.dsa_key().verify(b"message", &sig).is_ok());
        assert!(alice.dsa_key().verify(b"messagf", &sig).is_err());
        assert!(mallory.dsa_key().verify(b"message", &sig).is_err());
        assert!(alice.dsa_key().verify(b"message", &sig[1..]).is_err());
        let mut flipped = sig;
        flipped[10] ^= 1;
        assert!(alice.dsa_key().verify(b"message", &flipped).is_err());
    }

    /// The rule that makes the second signature worth having: once the
    /// signer's ML-DSA key is known, an Ed25519 signature alone (the
    /// ML-DSA one stripped, or never made) is refused; without the key,
    /// Ed25519 alone is what is checked, as before ML-DSA.
    #[test]
    fn a_known_key_makes_the_ml_dsa_signature_required() {
        let alice = Identity::from_master(&MasterKey::generate().unwrap());
        let (id, dsa) = (alice.public(), alice.dsa_key());
        let ed = alice.sign(b"m");
        let pq = alice.sign_pq(b"m").unwrap();
        let hybrid = Signatory::hybrid(&id, &dsa);
        let classic = Signatory::from(&id);
        assert!(hybrid.verify(b"m", &ed, &pq).is_ok());
        assert!(hybrid.verify(b"m", &ed, &[]).is_err());
        assert!(classic.verify(b"m", &ed, &[]).is_ok());
        // A bad Ed25519 signature fails both ways, whatever the ML-DSA one.
        let mut bad = ed;
        bad[0] ^= 1;
        assert!(hybrid.verify(b"m", &bad, &pq).is_err());
        assert!(classic.verify(b"m", &bad, &pq).is_err());
        // An ML-DSA signature over another message fails with the key.
        let other = alice.sign_pq(b"n").unwrap();
        assert!(hybrid.verify(b"m", &ed, &other).is_err());
    }
}
