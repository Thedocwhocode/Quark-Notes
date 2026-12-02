use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("wrong password")]
    WrongPassword,
    #[error("too many wrong tries; wait {seconds} s")]
    TooManyAttempts { seconds: u64 },
    #[error("{0}")]
    WeakPassword(crate::password::WeakPassword),
    #[error("the recovery phrase does not open this vault")]
    WrongRecoveryPhrase,
    #[error("there is no vault here yet")]
    NoVault,
    #[error("a vault already exists here")]
    VaultExists,
    #[error("this vault file is older than one this device already opened")]
    StaleVault,
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("this note is read-only: {0}")]
    ReadOnly(String),
    #[error(transparent)]
    Import(#[from] crate::library::ImportError),
    #[error(transparent)]
    Crypto(#[from] qn_crypto::CryptoError),
    #[error(transparent)]
    Store(#[from] qn_store::StoreError),
    #[error("CRDT error: {0}")]
    Crdt(String),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, CoreError>;
