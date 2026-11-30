//! The vault header: everything needed to unlock a device, safe to store in
//! clear and to back up to the server. It holds the Master Key twice, wrapped
//! by the password and by the recovery phrase. Losing both means losing the
//! data for good; that is the price of zero knowledge, and the UI says so.

use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::{CryptoError, Key32, MasterKey, aad, open, random_bytes, seal};

const VAULT_VERSION: u8 = 1;

/// Argon2id cost. Stored in the header and bound into the wrap's AAD, so an
/// attacker who edits the header to weaker numbers only breaks the unlock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    /// Memory in KiB.
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
}

impl Default for KdfParams {
    /// 64 MiB, 3 passes, 1 lane: above the OWASP floor for Argon2id and still
    /// under a second on a mid-range laptop.
    fn default() -> Self {
        Self {
            m_kib: 64 * 1024,
            t: 3,
            p: 1,
        }
    }
}

impl KdfParams {
    /// Cheapest settings Argon2 accepts. For tests only: never ship this.
    #[doc(hidden)]
    pub const fn insecure_fast() -> Self {
        Self {
            m_kib: 8,
            t: 1,
            p: 1,
        }
    }

    fn bytes(&self) -> [u8; 12] {
        let mut b = [0u8; 12];
        b[..4].copy_from_slice(&self.m_kib.to_be_bytes());
        b[4..8].copy_from_slice(&self.t.to_be_bytes());
        b[8..].copy_from_slice(&self.p.to_be_bytes());
        b
    }

    fn derive(&self, password: &str, salt: &[u8; 16]) -> Result<Key32, CryptoError> {
        let params = Params::new(self.m_kib, self.t, self.p, Some(32))
            .map_err(|e| CryptoError::Kdf(e.to_string()))?;
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut out = [0u8; 32];
        argon
            .hash_password_into(password.as_bytes(), salt, &mut out)
            .map_err(|e| CryptoError::Kdf(e.to_string()))?;
        Ok(Key32::from_bytes(out))
    }
}

/// 24 BIP-39 words encoding 256 bits. Shown once at sign-up; never stored.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct RecoveryPhrase(String);

impl RecoveryPhrase {
    fn generate() -> Result<(Self, Key32), CryptoError> {
        let entropy: [u8; 32] = random_bytes()?;
        let phrase = bip39::Mnemonic::from_entropy(&entropy)
            .map_err(|_| CryptoError::InvalidRecoveryPhrase)?
            .to_string();
        let key = Key32::from_bytes(entropy).derive("vault/recovery");
        Ok((Self(phrase), key))
    }

    /// Parses what the user typed: case and extra spaces do not matter.
    pub fn parse(input: &str) -> Result<Self, CryptoError> {
        let normalized = input
            .split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join(" ");
        let m = bip39::Mnemonic::parse_normalized(&normalized)
            .map_err(|_| CryptoError::InvalidRecoveryPhrase)?;
        if m.word_count() != 24 {
            return Err(CryptoError::InvalidRecoveryPhrase);
        }
        Ok(Self(normalized))
    }

    pub fn words(&self) -> Vec<&str> {
        self.0.split(' ').collect()
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    fn key(&self) -> Result<Key32, CryptoError> {
        let m = bip39::Mnemonic::parse_normalized(&self.0)
            .map_err(|_| CryptoError::InvalidRecoveryPhrase)?;
        let mut entropy = m.to_entropy();
        let arr: [u8; 32] = entropy
            .as_slice()
            .try_into()
            .map_err(|_| CryptoError::InvalidRecoveryPhrase)?;
        entropy.zeroize();
        Ok(Key32::from_bytes(arr).derive("vault/recovery"))
    }
}

impl std::fmt::Debug for RecoveryPhrase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RecoveryPhrase(<redacted>)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultHeader {
    pub version: u8,
    pub kdf: KdfParams,
    #[serde(with = "crate::b64::arr16")]
    pub salt: [u8; 16],
    #[serde(with = "crate::b64")]
    pub password_wrap: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub recovery_wrap: Vec<u8>,
}

impl VaultHeader {
    fn password_aad(&self) -> Vec<u8> {
        aad(
            "vault/mk/password",
            &[&[self.version], &self.kdf.bytes(), &self.salt],
        )
    }

    fn recovery_aad(&self) -> Vec<u8> {
        aad("vault/mk/recovery", &[&[self.version]])
    }
}

/// Namespace for the vault operations.
pub struct Vault;

impl Vault {
    /// Creates a brand-new key tree. Returns the header to persist, the
    /// unlocked Master Key and the recovery phrase to show the user once.
    pub fn create(
        password: &str,
        kdf: KdfParams,
    ) -> Result<(VaultHeader, MasterKey, RecoveryPhrase), CryptoError> {
        let mk = MasterKey::generate()?;
        let (phrase, rk) = RecoveryPhrase::generate()?;
        let mut header = VaultHeader {
            version: VAULT_VERSION,
            kdf,
            salt: random_bytes()?,
            password_wrap: Vec::new(),
            recovery_wrap: Vec::new(),
        };
        let kek = kdf.derive(password, &header.salt)?;
        header.password_wrap = seal(&kek, &header.password_aad(), mk.key().expose())?;
        header.recovery_wrap = seal(&rk, &header.recovery_aad(), mk.key().expose())?;
        Ok((header, mk, phrase))
    }

    pub fn unlock(header: &VaultHeader, password: &str) -> Result<MasterKey, CryptoError> {
        check_version(header)?;
        let kek = header.kdf.derive(password, &header.salt)?;
        unwrap_mk(&kek, &header.password_aad(), &header.password_wrap)
    }

    pub fn recover(
        header: &VaultHeader,
        phrase: &RecoveryPhrase,
    ) -> Result<MasterKey, CryptoError> {
        check_version(header)?;
        unwrap_mk(
            &phrase.key()?,
            &header.recovery_aad(),
            &header.recovery_wrap,
        )
    }

    /// Re-wraps the same Master Key under a new password and a fresh salt.
    /// Notes stay readable; nothing else needs re-encrypting.
    pub fn change_password(
        header: &VaultHeader,
        mk: &MasterKey,
        new_password: &str,
        kdf: KdfParams,
    ) -> Result<VaultHeader, CryptoError> {
        let mut next = header.clone();
        next.kdf = kdf;
        next.salt = random_bytes()?;
        let kek = kdf.derive(new_password, &next.salt)?;
        next.password_wrap = seal(&kek, &next.password_aad(), mk.key().expose())?;
        Ok(next)
    }

    /// Issues a new recovery phrase; the old one stops working.
    pub fn rotate_recovery(
        header: &VaultHeader,
        mk: &MasterKey,
    ) -> Result<(VaultHeader, RecoveryPhrase), CryptoError> {
        let (phrase, rk) = RecoveryPhrase::generate()?;
        let mut next = header.clone();
        next.recovery_wrap = seal(&rk, &next.recovery_aad(), mk.key().expose())?;
        Ok((next, phrase))
    }
}

fn check_version(header: &VaultHeader) -> Result<(), CryptoError> {
    if header.version == VAULT_VERSION {
        Ok(())
    } else {
        Err(CryptoError::Format("unsupported vault version"))
    }
}

fn unwrap_mk(key: &Key32, aad: &[u8], wrapped: &[u8]) -> Result<MasterKey, CryptoError> {
    let mut raw = open(key, aad, wrapped)?;
    let arr: Result<[u8; 32], _> = raw.as_slice().try_into();
    raw.zeroize();
    let arr = arr.map_err(|_| CryptoError::Format("master key length"))?;
    Ok(MasterKey(Key32::from_bytes(arr)))
}
