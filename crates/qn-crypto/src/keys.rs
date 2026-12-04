use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::CryptoError;

/// Fills a fresh array from the operating system's CSPRNG.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], CryptoError> {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).map_err(|_| CryptoError::Rng)?;
    Ok(out)
}

/// A 256-bit secret that is wiped from memory when dropped and never printed.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Key32([u8; 32]);

impl PartialEq for Key32 {
    /// Constant-time, so comparing keys never leaks timing.
    fn eq(&self, other: &Self) -> bool {
        use subtle::ConstantTimeEq;
        self.0.ct_eq(&other.0).into()
    }
}

impl Eq for Key32 {}

impl Key32 {
    /// Wraps 32 raw bytes as a key.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// A new key from the operating system's secure random source.
    pub fn random() -> Result<Self, CryptoError> {
        Ok(Self(random_bytes()?))
    }

    /// The raw bytes; callers keep them only as long as they need them.
    pub fn expose(&self) -> &[u8; 32] {
        &self.0
    }

    /// HKDF-SHA256 expand with arbitrary `info` bytes.
    pub(crate) fn derive_bytes(&self, info: &[u8]) -> Key32 {
        let hk = Hkdf::<Sha256>::new(Some(b"quark-notes/hkdf/v1"), &self.0);
        let mut out = [0u8; 32];
        hk.expand(info, &mut out)
            .expect("32 bytes is a valid HKDF-SHA256 output length");
        Key32(out)
    }

    /// Derives an independent sub-key with HKDF-SHA256. Each `label` gives an
    /// unrelated key, so compromising one never reveals another.
    pub fn derive(&self, label: &str) -> Key32 {
        self.derive_bytes(label.as_bytes())
    }
}

impl std::fmt::Debug for Key32 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key32(<redacted>)")
    }
}

/// The root of a user's key tree. Only ever lives in memory while unlocked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MasterKey(pub(crate) Key32);

impl MasterKey {
    /// A new random Master Key for a new vault.
    pub fn generate() -> Result<Self, CryptoError> {
        Ok(Self(Key32::random()?))
    }

    /// Raw key for SQLCipher (`PRAGMA key = "x'…'"`).
    pub fn database_key(&self) -> Key32 {
        self.0.derive("db/sqlcipher")
    }

    /// A sub-key for one purpose, named by its label (HKDF).
    pub(crate) fn derive(&self, label: &str) -> Key32 {
        self.0.derive(label)
    }

    /// The underlying key, for code inside this crate only.
    pub(crate) fn key(&self) -> &Key32 {
        &self.0
    }

    /// Dedicated sub-key for wrapping note keys, so the Master Key itself is
    /// only ever used as HKDF input.
    pub(crate) fn note_wrap_key(&self) -> Key32 {
        self.0.derive("wrap/notes")
    }

    /// Wraps attachments' keys, apart from notes' keys.
    pub(crate) fn asset_wrap_key(&self) -> Key32 {
        self.0.derive("wrap/assets")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derivation_is_deterministic_and_separated() {
        let k = Key32::from_bytes([7; 32]);
        assert_eq!(k.derive("a"), k.derive("a"));
        assert_ne!(k.derive("a"), k.derive("b"));
        assert_ne!(k.derive("a").expose(), k.expose());
    }

    #[test]
    fn debug_never_prints_secret() {
        let k = Key32::from_bytes([0xab; 32]);
        assert!(!format!("{k:?}").contains("ab"));
    }
}
