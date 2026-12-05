//! A user's long-term identity: X25519 to receive shared keys, Ed25519 to sign
//! what they share, ML-KEM-1024 as the post-quantum half of the hybrid
//! envelope (see [`crate::KemCard`]) and ML-DSA-87 as the post-quantum half
//! of the signature (see [`crate::DsaKey`]). All four are derived from the
//! Master Key, so recovering the vault also recovers the identity with no
//! extra secret to back up.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::dsa::DsaSecret;
use crate::kem::KemSecret;
use crate::{CryptoError, DsaKey, KemCard, KemKey, MasterKey, Recipient};

pub struct Identity {
    pub(crate) dh: StaticSecret,
    pub(crate) sign: SigningKey,
    pub(crate) kem: KemSecret,
    pub(crate) dsa: DsaSecret,
}

impl Identity {
    /// Derives this account's X25519, Ed25519, ML-KEM-1024 and ML-DSA-87
    /// keys from the Master Key, so the same vault always gives the same
    /// identity. The ML-KEM seed's two halves (`d` and `z` in FIPS 203) and
    /// the ML-DSA seed (ξ in FIPS 204) come from labels of their own.
    pub fn from_master(mk: &MasterKey) -> Self {
        let dh = StaticSecret::from(*mk.derive("identity/x25519").expose());
        let sign = SigningKey::from_bytes(mk.derive("identity/ed25519").expose());
        let kem = KemSecret::from_halves(
            mk.derive("identity/ml-kem-1024/d").expose(),
            mk.derive("identity/ml-kem-1024/z").expose(),
        );
        let dsa = DsaSecret::from_seed(mk.derive("identity/ml-dsa-87").expose());
        Self { dh, sign, kem, dsa }
    }

    /// The public half of the identity, safe to share with others.
    pub fn public(&self) -> PublicIdentity {
        PublicIdentity {
            x25519: PublicKey::from(&self.dh).to_bytes(),
            ed25519: self.sign.verifying_key().to_bytes(),
        }
    }

    /// The identity's ML-KEM-1024 public key.
    pub fn kem_key(&self) -> KemKey {
        self.kem.public()
    }

    /// The identity's ML-DSA-87 public key.
    pub fn dsa_key(&self) -> DsaKey {
        self.dsa.public()
    }

    /// The card others need to seal keys to this identity with the hybrid
    /// envelope and to check its ML-DSA signatures: the ML-KEM and ML-DSA
    /// keys, signed with the identity's Ed25519 key (and the ML-DSA key
    /// also with itself).
    pub fn kem_card(&self) -> Result<KemCard, CryptoError> {
        KemCard::issue(self, self.kem_key())
    }

    /// This identity as a recipient of its own keys, always hybrid.
    pub fn recipient(&self) -> Recipient {
        Recipient::own(self)
    }

    /// Signs a message with the identity's Ed25519 key.
    pub(crate) fn sign(&self, msg: &[u8]) -> [u8; 64] {
        self.sign.sign(msg).to_bytes()
    }

    /// Signs a message with the identity's ML-DSA-87 key: the second
    /// signature that goes next to [`Identity::sign`]'s (see [`crate::dsa`]).
    pub(crate) fn sign_pq(&self, msg: &[u8]) -> Result<Vec<u8>, CryptoError> {
        self.dsa.sign(msg)
    }
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identity")
            .field("public", &self.public())
            .finish()
    }
}

/// What a user publishes so others can share with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PublicIdentity {
    #[serde(with = "crate::b64::arr32")]
    pub x25519: [u8; 32],
    #[serde(with = "crate::b64::arr32")]
    pub ed25519: [u8; 32],
}

impl PublicIdentity {
    /// Short code two people compare out of band ("safety number") to make
    /// sure the server did not swap keys. 120 bits: 30 hex digits in six groups.
    pub fn fingerprint(&self) -> String {
        let mut h = Sha256::new();
        h.update(b"qn/v1/fingerprint");
        h.update(self.x25519);
        h.update(self.ed25519);
        let digest = h.finalize();
        let hex: String = digest[..15].iter().map(|b| format!("{b:02x}")).collect();
        hex.as_bytes()
            .chunks(5)
            .map(|c| std::str::from_utf8(c).expect("hex is ascii"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Checks an Ed25519 signature made by this identity (strict check,
    /// so malleable signatures are refused).
    pub(crate) fn verify(&self, msg: &[u8], sig: &[u8]) -> Result<(), CryptoError> {
        let vk = VerifyingKey::from_bytes(&self.ed25519).map_err(|_| CryptoError::Signature)?;
        let sig: [u8; 64] = sig.try_into().map_err(|_| CryptoError::Signature)?;
        vk.verify_strict(msg, &Signature::from_bytes(&sig))
            .map_err(|_| CryptoError::Signature)
    }
}
