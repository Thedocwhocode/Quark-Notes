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

    /// Refuses parameters so large that a forged header could freeze the
    /// device while deriving the key.
    fn check_ceiling(&self) -> Result<(), CryptoError> {
        if self.m_kib > Self::MAX.m_kib || self.t > Self::MAX.t || self.p > Self::MAX.p {
            return Err(CryptoError::Kdf(
                "parameters above the allowed ceiling".into(),
            ));
        }
        Ok(())
    }

    /// Refuses parameters weaker than the security floor (except in test
    /// builds that ask for fast parameters).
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

    /// The parameters as 12 bytes, for AADs and the header MAC.
    fn bytes(&self) -> [u8; 12] {
        let mut b = [0u8; 12];
        b[..4].copy_from_slice(&self.m_kib.to_be_bytes());
        b[4..8].copy_from_slice(&self.t.to_be_bytes());
        b[8..].copy_from_slice(&self.p.to_be_bytes());
        b
    }

    /// Derives the password key with Argon2id after checking the ceiling.
    fn derive(&self, password: &str, salt: &[u8; 16]) -> Result<Key32, CryptoError> {
        self.check_ceiling()?;
        // NFKC so "é" typed as one code point (Windows) or two (macOS) gives
        // the same key; otherwise the user is locked out on the other device.
        let password = zeroize::Zeroizing::new(password.nfkc().collect::<String>());
        let params = Params::new(self.m_kib, self.t, self.p, Some(32))
            .map_err(|e| CryptoError::Kdf(e.to_string()))?;
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut out = zeroize::Zeroizing::new([0u8; 32]);
        argon
            .hash_password_into(password.as_bytes(), salt, out.as_mut_slice())
            .map_err(|e| CryptoError::Kdf(e.to_string()))?;
        Ok(Key32::from_bytes(*out))
    }
}

/// 24 BIP-39 words encoding 256 bits. Shown once at sign-up; never stored.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct RecoveryPhrase(String);

impl RecoveryPhrase {
    /// A new 24-word phrase from 32 random bytes, with the key it opens.
    fn generate() -> Result<(Self, Key32), CryptoError> {
        let entropy = zeroize::Zeroizing::new(random_bytes::<32>()?);
        let phrase = bip39::Mnemonic::from_entropy(entropy.as_slice())
            .map_err(|_| CryptoError::InvalidRecoveryPhrase)?
            .to_string();
        let key = Key32::from_bytes(*entropy).derive("vault/recovery");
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

    /// The phrase split into its words, for showing them to the user.
    pub fn words(&self) -> Vec<&str> {
        self.0.split(' ').collect()
    }

    /// The phrase as one string; callers keep it only as long as they need it.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// The device-link secret this phrase opens.
    pub fn link_secret(&self) -> Result<LinkSecret, CryptoError> {
        Ok(link_from_recovery(&self.key()?))
    }

    /// The key this phrase opens, from the entropy the words encode.
    fn key(&self) -> Result<Key32, CryptoError> {
        let m = bip39::Mnemonic::parse_normalized(&self.0)
            .map_err(|_| CryptoError::InvalidRecoveryPhrase)?;
        let entropy = zeroize::Zeroizing::new(m.to_entropy());
        let arr: zeroize::Zeroizing<[u8; 32]> = zeroize::Zeroizing::new(
            entropy
                .as_slice()
                .try_into()
                .map_err(|_| CryptoError::InvalidRecoveryPhrase)?,
        );
        Ok(Key32::from_bytes(*arr).derive("vault/recovery"))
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
    /// The device-link secret (derived from the recovery phrase) wrapped
    /// under the Master Key, so an unlocked device can publish the header
    /// for a new device without keeping the phrase. Empty on old vaults.
    #[serde(with = "crate::b64", default, skip_serializing_if = "Vec::is_empty")]
    pub link_wrap: Vec<u8>,
}

impl VaultHeader {
    /// Binds the password wrap to the vault, its generation and the exact
    /// KDF parameters and salt, so none of them can be swapped.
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

    /// Binds the recovery wrap to this vault.
    fn recovery_aad(&self) -> Vec<u8> {
        aad("vault/mk/recovery", &[&[self.version], &self.vault_id])
    }

    /// Binds the sealed device-link secret to this vault.
    fn link_aad(&self) -> Vec<u8> {
        aad("vault/link", &[&[self.version], &self.vault_id])
    }

    /// HMAC over every header field but `mac` itself, keyed from the Master
    /// Key. `link_wrap` is left out entirely when it is empty, so headers
    /// made before that field existed keep their MAC.
    fn compute_mac(&self, mk: &MasterKey) -> Vec<u8> {
        let key = mk.derive("vault/header-mac");
        let mut m =
            hmac::Hmac::<sha2::Sha256>::new_from_slice(key.expose()).expect("any key length");
        let version = [self.version];
        let generation = self.generation.to_be_bytes();
        let kdf = self.kdf.bytes();
        let mut fields: Vec<&[u8]> = vec![
            &version,
            &self.vault_id,
            &generation,
            &kdf,
            &self.salt,
            &self.password_wrap,
            &self.recovery_wrap,
        ];
        // Appended only when present, so headers made before the field
        // existed keep their MAC.
        if !self.link_wrap.is_empty() {
            fields.push(&self.link_wrap);
        }
        m.update(&aad("vault/header", &fields));
        m.finalize().into_bytes().to_vec()
    }

    /// Writes the header MAC after a change.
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
            link_wrap: Vec::new(),
        };
        let kek = kdf.derive(password, &header.salt)?;
        header.password_wrap = seal(&kek, &header.password_aad(), mk.key().expose())?;
        header.recovery_wrap = seal(&rk, &header.recovery_aad(), mk.key().expose())?;
        header.set_link(&mk, &rk)?;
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

    /// Opens the vault with the recovery phrase when the password is lost,
    /// after the same version and rollback checks as the password path.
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
    ///
    /// The password wrap is bound to the generation, so the new generation
    /// needs it sealed again, and only the password can do that: without
    /// it, the password would stop opening the vault after a rotation. A
    /// wrong password is refused before anything is written.
    pub fn rotate_recovery(
        header: &VaultHeader,
        mk: &MasterKey,
        password: &str,
    ) -> Result<(VaultHeader, RecoveryPhrase), CryptoError> {
        let kek = header.kdf.derive(password, &header.salt)?;
        if unwrap_mk(&kek, &header.password_aad(), &header.password_wrap)? != *mk {
            return Err(CryptoError::Decrypt);
        }
        let (phrase, rk) = RecoveryPhrase::generate()?;
        let mut next = header.clone();
        next.generation = bump(header.generation)?;
        next.password_wrap = seal(&kek, &next.password_aad(), mk.key().expose())?;
        next.recovery_wrap = seal(&rk, &next.recovery_aad(), mk.key().expose())?;
        next.set_link(mk, &rk)?;
        next.seal_mac(mk);
        Ok((next, phrase))
    }

    /// Replaces the whole key tree (finding 8): a new Master Key, and with
    /// it a new identity, database key and note-key wraps, and a new
    /// recovery phrase. The password stays the same and is sealed again
    /// under a fresh salt. The vault id stays, so the header still names
    /// the same vault and its generation keeps counting up: a device that
    /// saw the new header refuses the old one, which the old phrase opens.
    ///
    /// Nothing opens the new header with the old Master Key or the old
    /// phrase, so someone who learned either learns nothing of the new
    /// tree. A wrong password is refused before anything is made.
    pub fn rotate_master(
        header: &VaultHeader,
        mk: &MasterKey,
        password: &str,
    ) -> Result<(VaultHeader, MasterKey, RecoveryPhrase), CryptoError> {
        let kek = header.kdf.derive(password, &header.salt)?;
        if unwrap_mk(&kek, &header.password_aad(), &header.password_wrap)? != *mk {
            return Err(CryptoError::Decrypt);
        }
        header.kdf.check_floor()?;
        let new_mk = MasterKey::generate()?;
        let (phrase, rk) = RecoveryPhrase::generate()?;
        let mut next = header.clone();
        next.generation = bump(header.generation)?;
        next.salt = random_bytes()?;
        let kek = next.kdf.derive(password, &next.salt)?;
        next.password_wrap = seal(&kek, &next.password_aad(), new_mk.key().expose())?;
        next.recovery_wrap = seal(&rk, &next.recovery_aad(), new_mk.key().expose())?;
        next.set_link(&new_mk, &rk)?;
        next.seal_mac(&new_mk);
        Ok((next, new_mk, phrase))
    }

    /// The device-link secret, if this vault has one (vaults made before
    /// device linking get it on their next recovery-phrase rotation).
    pub fn link_secret(
        header: &VaultHeader,
        mk: &MasterKey,
    ) -> Result<Option<LinkSecret>, CryptoError> {
        if header.link_wrap.is_empty() {
            return Ok(None);
        }
        header.verify_mac(mk)?;
        let raw = zeroize::Zeroizing::new(open(
            &mk.derive("vault/link-wrap"),
            &header.link_aad(),
            &header.link_wrap,
        )?);
        let arr: zeroize::Zeroizing<[u8; 32]> = zeroize::Zeroizing::new(
            raw.as_slice()
                .try_into()
                .map_err(|_| CryptoError::Format("link secret length"))?,
        );
        Ok(Some(LinkSecret(Key32::from_bytes(*arr))))
    }
}

impl VaultHeader {
    /// Stores the device-link secret from the recovery key, sealed under a
    /// key from the Master Key, so a device opened with the password can
    /// still publish the header for a new device without keeping the phrase.
    fn set_link(&mut self, mk: &MasterKey, rk: &Key32) -> Result<(), CryptoError> {
        let link = link_from_recovery(rk);
        self.link_wrap = seal(
            &mk.derive("vault/link-wrap"),
            &self.link_aad(),
            link.0.expose(),
        )?;
        Ok(())
    }
}

/// The device-link secret every device derives from the recovery key.
fn link_from_recovery(rk: &Key32) -> LinkSecret {
    LinkSecret(rk.derive("sync/link"))
}

/// Lets a new device find and open the vault header on the server using
/// only the recovery phrase. The server stores the header sealed under a key
/// from this secret, so it can neither read it nor brute-force the password
/// wrap inside it.
pub struct LinkSecret(Key32);

impl LinkSecret {
    /// Where the sealed header lives on the server. Reveals nothing.
    pub fn lookup(&self) -> [u8; 32] {
        *self.0.derive("sync/link/lookup").expose()
    }

    /// Seals the vault header for the server, under a key from this secret.
    pub fn seal_header(&self, header: &VaultHeader) -> Result<Vec<u8>, CryptoError> {
        let json = serde_json::to_vec(header).map_err(|_| CryptoError::Format("header json"))?;
        seal(
            &self.0.derive("sync/link/header"),
            &aad("sync/link/header", &[]),
            &json,
        )
    }

    /// Opens a header sealed by [`LinkSecret::seal_header`].
    pub fn open_header(&self, blob: &[u8]) -> Result<VaultHeader, CryptoError> {
        let json = open(
            &self.0.derive("sync/link/header"),
            &aad("sync/link/header", &[]),
            blob,
        )?;
        serde_json::from_slice(&json).map_err(|_| CryptoError::Format("header json"))
    }
}

impl std::fmt::Debug for LinkSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LinkSecret(<redacted>)")
    }
}

/// Refuses an unknown vault version or a header older than one this
/// device has already seen (a rollback).
fn check_header(header: &VaultHeader, min_generation: u64) -> Result<(), CryptoError> {
    if header.version != VAULT_VERSION {
        return Err(CryptoError::Format("unsupported vault version"));
    }
    if header.generation < min_generation {
        return Err(CryptoError::Format("stale vault header (rollback)"));
    }
    Ok(())
}

/// The next header generation, refusing to wrap around.
fn bump(generation: u64) -> Result<u64, CryptoError> {
    generation
        .checked_add(1)
        .ok_or(CryptoError::Format("vault generation overflow"))
}

/// Opens a wrapped Master Key, refusing any length but 32 bytes.
fn unwrap_mk(key: &Key32, aad: &[u8], wrapped: &[u8]) -> Result<MasterKey, CryptoError> {
    let raw = zeroize::Zeroizing::new(open(key, aad, wrapped)?);
    let arr: zeroize::Zeroizing<[u8; 32]> = zeroize::Zeroizing::new(
        raw.as_slice()
            .try_into()
            .map_err(|_| CryptoError::Format("master key length"))?,
    );
    Ok(MasterKey(Key32::from_bytes(*arr)))
}
