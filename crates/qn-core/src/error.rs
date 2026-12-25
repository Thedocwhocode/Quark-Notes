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
    #[error("that is not a Quark Notes share code")]
    NotShareCode,
    #[error("this note is read-only: {0}")]
    ReadOnly(String),
    #[error(transparent)]
    Import(#[from] crate::library::ImportError),
    #[error(transparent)]
    Attachment(#[from] crate::attachment::AttachmentError),
    /// An import failed, and some of the notes it had made could not be
    /// moved to the trash: they are still in the folder.
    #[error("{cause} ({} notes made by the import could not be moved to the trash)", left.len())]
    ImportLeftNotes {
        cause: Box<CoreError>,
        left: Vec<LeftNote>,
    },
    /// A new chapter could not be linked to its manuscript, and its note
    /// could not be moved to the trash everywhere: it is still in the
    /// folder or, when `trashed_here`, in this device's trash only, which
    /// the manifest never heard of, so it may come back to the folder.
    #[error("{cause} (the new chapter note could not be moved to the trash)")]
    ChapterLeft {
        cause: Box<CoreError>,
        left: LeftNote,
        trashed_here: bool,
    },
    /// A manuscript version was not kept (phase 17, deliverable 1b).
    #[error("{0}")]
    ManuscriptVersion(crate::manuscript::VersionRefusal),
    #[error(transparent)]
    Crypto(#[from] qn_crypto::CryptoError),
    #[error(transparent)]
    Store(#[from] qn_store::StoreError),
    #[error("CRDT error: {0}")]
    Crdt(String),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Disco(#[from] qn_disco::DiscoError),
    /// The scratch disk could not open when the vault did. The vault still
    /// opens; only what needs a scratch file fails, with this reason.
    #[error("the encrypted scratch disk is unavailable: {0}")]
    ScratchUnavailable(String),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, CoreError>;

/// A note an import made and could not move to the trash: the person is
/// told its title, so they know which one to delete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftNote {
    pub id: String,
    pub title: String,
}

impl From<&crate::NoteSummary> for LeftNote {
    fn from(n: &crate::NoteSummary) -> Self {
        Self {
            id: n.id.clone(),
            title: n.title.clone(),
        }
    }
}
