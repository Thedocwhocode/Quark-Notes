//! The vault header: everything needed to unlock a device, safe to store in
//! clear and to back up to the server. It holds the Master Key twice, wrapped
//! by the password and by the recovery phrase. Losing both means losing the
//! data for good; that is the price of zero knowledge, and the UI says so.
//!
//! The header carries a MAC keyed from the Master Key and a `generation`
//! counter bumped on every password or phrase change. A client remembers the
//! highest generation it has seen, so a server that serves an old header
//! (still openable with an old, leaked password) gets refused.
//!
//! Not covered yet: rotating the Master Key itself after a compromise
//! (re-wrap every note key and re-key SQLCipher). Planned for a later phase.

use argon2::{Algorithm, Argon2, Params, Version};
use hmac::{KeyInit, Mac};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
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
    /// Floor for new vaults (OWASP's minimum for Argon2id: 19 MiB, t=2).
    const MIN: Self = Self {
        m_kib: 19 * 1024,
        t: 2,
        p: 1,
    };
    /// Ceiling for any header we read, so a hostile header cannot make the
    /// app allocate gigabytes or spin for minutes.
    const MAX: Self = Self {
        m_kib: 1024 * 1024,
        t: 16,
        p: 8,
    };

    /// Cheapest settings Argon2 accepts. Exists only with the
    /// `insecure-test-params` feature, which only test builds turn on.
    #[cfg(feature = "insecure-test-params")]
    pub const fn insecure_fast() -> Self {
        Self {
            m_kib: 8,
            t: 1,
            p: 1,
        }
    }

    fn check_ceiling(&self) -> Result<(), CryptoError> {
        if self.m_kib > Self::MAX.m_kib || self.t > Self::MAX.t || self.p > Self::MAX.p {
            return Err(CryptoError::Kdf(
                "parameters above the allowed ceiling".into(),
            ));
        }
        Ok(())
    }

    fn check_floor(&self) -> Result<(), CryptoError> {
        if cfg!(feature = "insecure-test-params") {
            return Ok(());
        }
        if self.m_kib < Self::MIN.m_kib || self.t < Self::MIN.t {
            return Err(CryptoError::Kdf(
                "parameters below the security floor".into(),
            ));
        }
        Ok(())
    }

    fn bytes(&self) -> [u8; 12] {
        let mut b = [0u8; 12];
        b[..4].copy_from_slice(&self.m_kib.to_be_bytes());
        b[4..8].copy_from_slice(&self.t.to_be_bytes());
        b[8..].copy_from_slice(&self.p.to_be_bytes());
        b
    }

    fn derive(&self, password: &str, salt: &[u8; 16]) -> Result<Key32, CryptoError> {
        self.check_ceiling()?;
        // NFKC so "é" typed as one code point (Windows) or two (macOS) gives
        // the same key; otherwise the user is locked out on the other device.
        let password = zeroize::Zeroizing::new(password.nfkc().collect::<String>());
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
        let normalized: String = input
            .split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join(" ");
        let normalized = zeroize::Zeroizing::new(normalized);
        let m = bip39::Mnemonic::parse_normalized(&normalized)
            .map_err(|_| CryptoError::InvalidRecoveryPhrase)?;
        if m.word_count() != 24 {
            return Err(CryptoError::InvalidRecoveryPhrase);
        }
        Ok(Self(normalized.to_string()))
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
    /// Random id of this vault, bound into every wrap and the MAC.
    #[serde(with = "crate::b64::arr16")]
    pub vault_id: [u8; 16],
    /// Bumped on each password change or phrase rotation.
    pub generation: u64,
    pub kdf: KdfParams,
    #[serde(with = "crate::b64::arr16")]
    pub salt: [u8; 16],
    #[serde(with = "crate::b64")]
    pub password_wrap: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub recovery_wrap: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub mac: Vec<u8>,
}

impl VaultHeader {
    fn password_aad(&self) -> Vec<u8> {
        aad(
            "vault/mk/password",
            &[
                &[self.version],
                &self.vault_id,
                &self.generation.to_be_bytes(),
                &self.kdf.bytes(),
                &self.salt,
            ],
        )
    }

    fn recovery_aad(&self) -> Vec<u8> {
        aad("vault/mk/recovery", &[&[self.version], &self.vault_id])
    }

    fn compute_mac(&self, mk: &MasterKey) -> Vec<u8> {
        let key = mk.derive("vault/header-mac");
        let mut m =
            hmac::Hmac::<sha2::Sha256>::new_from_slice(key.expose()).expect("any key length");
        m.update(&aad(
            "vault/header",
            &[
                &[self.version],
                &self.vault_id,
                &self.generation.to_be_bytes(),
                &self.kdf.bytes(),
                &self.salt,
                &self.password_wrap,
                &self.recovery_wrap,
            ],
        ));
        m.finalize().into_bytes().to_vec()
    }

    fn seal_mac(&mut self, mk: &MasterKey) {
        self.mac = self.compute_mac(mk);
    }

    /// Checks the header was written by someone holding the Master Key.
    fn verify_mac(&self, mk: &MasterKey) -> Result<(), CryptoError> {
        use subtle::ConstantTimeEq;
        if bool::from(self.compute_mac(mk).ct_eq(&self.mac)) {
            Ok(())
        } else {
            Err(CryptoError::Decrypt)
        }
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
        kdf.check_floor()?;
        let mk = MasterKey::generate()?;
        let (phrase, rk) = RecoveryPhrase::generate()?;
        let mut header = VaultHeader {
            version: VAULT_VERSION,
            vault_id: random_bytes()?,
            generation: 1,
            kdf,
            salt: random_bytes()?,
            password_wrap: Vec::new(),
            recovery_wrap: Vec::new(),
            mac: Vec::new(),
        };
        let kek = kdf.derive(password, &header.salt)?;
        header.password_wrap = seal(&kek, &header.password_aad(), mk.key().expose())?;
        header.recovery_wrap = seal(&rk, &header.recovery_aad(), mk.key().expose())?;
        header.seal_mac(&mk);
        Ok((header, mk, phrase))
    }

    /// Unlocks with the password. `min_generation` is the highest generation
    /// this device has seen (0 on a new device); older headers are refused.
    pub fn unlock(
        header: &VaultHeader,
        password: &str,
        min_generation: u64,
    ) -> Result<MasterKey, CryptoError> {
        check_header(header, min_generation)?;
        let kek = header.kdf.derive(password, &header.salt)?;
        let mk = unwrap_mk(&kek, &header.password_aad(), &header.password_wrap)?;
        header.verify_mac(&mk)?;
        Ok(mk)
    }

    pub fn recover(
        header: &VaultHeader,
        phrase: &RecoveryPhrase,
        min_generation: u64,
    ) -> Result<MasterKey, CryptoError> {
        check_header(header, min_generation)?;
        let mk = unwrap_mk(
            &phrase.key()?,
            &header.recovery_aad(),
            &header.recovery_wrap,
        )?;
        header.verify_mac(&mk)?;
        Ok(mk)
    }

    /// Re-wraps the same Master Key under a new password and a fresh salt.
    /// Notes stay readable; nothing else needs re-encrypting.
    pub fn change_password(
        header: &VaultHeader,
        mk: &MasterKey,
        new_password: &str,
        kdf: KdfParams,
    ) -> Result<VaultHeader, CryptoError> {
        kdf.check_floor()?;
        let mut next = header.clone();
        next.generation = bump(header.generation)?;
        next.kdf = kdf;
        next.salt = random_bytes()?;
        let kek = kdf.derive(new_password, &next.salt)?;
        next.password_wrap = seal(&kek, &next.password_aad(), mk.key().expose())?;
        next.seal_mac(mk);
        Ok(next)
    }

    /// Issues a new recovery phrase. The old one no longer opens this header,
    /// and devices that saw it refuse older headers via `min_generation`.
    pub fn rotate_recovery(
        header: &VaultHeader,
        mk: &MasterKey,
    ) -> Result<(VaultHeader, RecoveryPhrase), CryptoError> {
        let (phrase, rk) = RecoveryPhrase::generate()?;
        let mut next = header.clone();
        next.generation = bump(header.generation)?;
        next.recovery_wrap = seal(&rk, &next.recovery_aad(), mk.key().expose())?;
        next.seal_mac(mk);
        Ok((next, phrase))
    }
}

fn check_header(header: &VaultHeader, min_generation: u64) -> Result<(), CryptoError> {
    if header.version != VAULT_VERSION {
        return Err(CryptoError::Format("unsupported vault version"));
    }
    if header.generation < min_generation {
        return Err(CryptoError::Format("stale vault header (rollback)"));
    }
    Ok(())
}

fn bump(generation: u64) -> Result<u64, CryptoError> {
    generation
        .checked_add(1)
        .ok_or(CryptoError::Format("vault generation overflow"))
}

fn unwrap_mk(key: &Key32, aad: &[u8], wrapped: &[u8]) -> Result<MasterKey, CryptoError> {
    let mut raw = open(key, aad, wrapped)?;
    let arr: Result<[u8; 32], _> = raw.as_slice().try_into();
    raw.zeroize();
    let arr = arr.map_err(|_| CryptoError::Format("master key length"))?;
    Ok(MasterKey(Key32::from_bytes(arr)))
}
