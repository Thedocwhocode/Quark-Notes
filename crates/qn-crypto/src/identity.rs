//! A user's long-term identity: X25519 to receive shared keys, Ed25519 to sign
//! what they share. Both are derived from the Master Key, so recovering the
//! vault also recovers the identity with no extra secret to back up.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::{CryptoError, MasterKey};

pub struct Identity {
    pub(crate) dh: StaticSecret,
    pub(crate) sign: SigningKey,
}

impl Identity {
    /// Derives this account's X25519 and Ed25519 keys from the Master Key,
    /// so the same vault always gives the same identity.
    pub fn from_master(mk: &MasterKey) -> Self {
        let dh = StaticSecret::from(*mk.derive("identity/x25519").expose());
        let sign = SigningKey::from_bytes(mk.derive("identity/ed25519").expose());
        Self { dh, sign }
    }

    /// The public half of the identity, safe to share with others.
    pub fn public(&self) -> PublicIdentity {
        PublicIdentity {
            x25519: PublicKey::from(&self.dh).to_bytes(),
            ed25519: self.sign.verifying_key().to_bytes(),
        }
    }

    /// Signs a message with the identity's Ed25519 key.
    pub(crate) fn sign(&self, msg: &[u8]) -> [u8; 64] {
        self.sign.sign(msg).to_bytes()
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
