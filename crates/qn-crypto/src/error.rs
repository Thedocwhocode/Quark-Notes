use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CryptoError {
    /// Authentication failed: wrong key, wrong password or tampered data.
    /// Deliberately vague so callers cannot leak which one it was.
    #[error("could not decrypt: wrong key or tampered data")]
    Decrypt,
    #[error("the recovery phrase is not valid")]
    InvalidRecoveryPhrase,
    #[error("key derivation failed: {0}")]
    Kdf(String),
    #[error("signature check failed")]
    Signature,
    #[error("malformed input: {0}")]
    Format(&'static str),
    #[error("the system random number generator failed")]
    Rng,
}
