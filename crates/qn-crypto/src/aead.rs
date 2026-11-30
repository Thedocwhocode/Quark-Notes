//! XChaCha20-Poly1305 with a random 192-bit nonce prepended to the output.
//! The large nonce makes random generation safe without any counter state,
//! which matters for offline devices that sync later.

use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};

use crate::{CryptoError, Key32, random_bytes};

pub const NONCE_LEN: usize = 24;
pub const TAG_LEN: usize = 16;

/// Encrypts `plaintext` bound to `aad`. Output: `nonce ‖ ciphertext ‖ tag`.
pub fn seal(key: &Key32, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let cipher = XChaCha20Poly1305::new(key.expose().into());
    let nonce_bytes: [u8; NONCE_LEN] = random_bytes()?;
    let nonce = XNonce::from(nonce_bytes);
    let ct = cipher
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| CryptoError::Format("plaintext too long"))?;
    let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Reverses [`seal`]. Fails if the key, the AAD or any byte differs.
pub fn open(key: &Key32, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if sealed.len() < NONCE_LEN + TAG_LEN {
        return Err(CryptoError::Decrypt);
    }
    let (nonce_bytes, ct) = sealed.split_at(NONCE_LEN);
    let nonce_arr: [u8; NONCE_LEN] = nonce_bytes.try_into().expect("split at NONCE_LEN");
    let cipher = XChaCha20Poly1305::new(key.expose().into());
    cipher
        .decrypt(&XNonce::from(nonce_arr), Payload { msg: ct, aad })
        .map_err(|_| CryptoError::Decrypt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tamper() {
        let k = Key32::random().unwrap();
        let ct = seal(&k, b"ctx", b"hello").unwrap();
        assert_eq!(open(&k, b"ctx", &ct).unwrap(), b"hello");
        assert_eq!(open(&k, b"other", &ct), Err(CryptoError::Decrypt));
        let mut bad = ct.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert_eq!(open(&k, b"ctx", &bad), Err(CryptoError::Decrypt));
        assert_eq!(
            open(&Key32::random().unwrap(), b"ctx", &ct),
            Err(CryptoError::Decrypt)
        );
        assert_eq!(open(&k, b"ctx", &ct[..10]), Err(CryptoError::Decrypt));
    }

    #[test]
    fn nonces_are_fresh() {
        let k = Key32::random().unwrap();
        assert_ne!(seal(&k, b"", b"x").unwrap(), seal(&k, b"", b"x").unwrap());
    }
}
