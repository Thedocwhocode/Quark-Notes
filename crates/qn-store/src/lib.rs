//! Encrypted local database. Every byte on disk is encrypted by SQLCipher
//! with a key derived from the Master Key; without the user's password or
//! recovery phrase the file is noise.
//!
//! The store is deliberately dumb: it keeps rows. CRDT logic lives in
//! `qn-core`, which writes Loro updates here and compacts them into snapshots.

mod access;
mod schema;

use std::collections::HashSet;
use std::path::Path;

use qn_crypto::Key32;
use rusqlite::{Connection, OptionalExtension, params};
use thiserror::Error;

pub use access::{AccessCheck, AccessLine};
pub use rusqlite;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("the database key is wrong or the file is not a Quark Notes vault")]
    WrongKey,
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("no randomness available: {0}")]
    Random(String),
    /// A setting asked for at the wrong time (the measurement's, after a
    /// store already opened).
    #[error("{0}")]
    Invalid(String),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    /// The vault is at a schema version past the last one this app knows:
    /// a newer version of the app opened it (see `schema::migrate`).
    #[error(
        "the vault was opened by a newer Quark Notes (schema {found}, this one knows up to {known})"
    )]
    NewerVault { found: i64, known: usize },
}

pub type Result<T> = std::result::Result<T, StoreError>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub sort: i64,
    /// The folder's icon, as `set:name` (see `qn_core::folder_style`).
    pub icon: Option<String>,
    /// The folder's color: a palette name or `#rrggbb`.
    pub color: Option<String>,
    /// Marked sensitive by the person: every note in it, and in the
    /// folders inside it, is guarded (see [`NoteRow::guarded`]).
    pub sensitive: bool,
}

/// The folders that guard their notes, as a table `guarded_folders(id)`
/// for the query that follows: each folder marked sensitive, then each
/// folder inside one (`UNION` drops repeats, so a loop of parents ends).
macro_rules! guarded_folders {
    () => {
        "WITH RECURSIVE guarded_folders(id) AS (
            SELECT id FROM folders WHERE sensitive = 1
            UNION SELECT f.id FROM folders f JOIN guarded_folders g ON f.parent_id = g.id) "
    };
}

/// Whether the note `n` of a query that starts with [`guarded_folders!`]
/// is guarded: its own mark, or a guarded folder's. A note in no folder is
/// tested apart, since `NULL IN (...)` is `NULL`, not false.
macro_rules! note_is_guarded {
    () => {
        "(n.sensitive = 1 OR (n.folder_id IS NOT NULL AND n.folder_id IN guarded_folders))"
    };
}

/// How a search treats the guarded notes (phase 20, 8b2). Decided before
/// the search's limits, so a guarded note never takes the place of one the
/// person may see, as a closed room's shelf never fills the reading room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Guarded {
    /// Searched like any other note: the sensitive notes are open.
    #[default]
    Searched,
    /// Found by the words of its title alone, with nothing of what is in
    /// it: the search bar while the sensitive notes are closed.
    ByTitle,
    /// Left out altogether: what a question sends to the cloud, or reads
    /// while the sensitive notes are closed, and the library's search
    /// inside the PDFs while they are closed.
    Left,
}

impl Guarded {
    /// The number the queries below compare with.
    fn code(self) -> u8 {
        match self {
            Guarded::Searched => 0,
            Guarded::ByTitle => 1,
            Guarded::Left => 2,
        }
    }
}

/// The kinds of the notes a person writes ([`NoteKind::is_note`]), as an SQL
/// list, so every query that lists, searches or indexes notes names the
/// same kinds; a test checks it against `is_note`.
macro_rules! note_kinds {
    () => {
        "('doc', 'canvas', 'table', 'mindmap', 'dashboard', 'code', 'matrix', 'screening', 'manuscript')"
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    Doc,
    Canvas,
    /// A conversation with the assistant. Never listed with the notes.
    Chat,
    /// Something the assistant was asked to remember. Never listed with
    /// the notes.
    Memory,
    /// The account's task list (phase 13): one value per field of each
    /// task. Never listed with the notes.
    Tasks,
    /// A table (phase 11): typed columns and rows, one value per cell.
    Table,
    /// A mind map (phase 11): a tree of short texts around a central idea.
    Mindmap,
    /// A dashboard (phase 11): blocks on a 12-column grid that show other
    /// notes, lists, the week's tasks and counts.
    Dashboard,
    /// A code note (phase 11): code kept with its language, coloured by
    /// the editor and never run.
    Code,
    /// An extraction matrix (phase 16): one row per article of the library,
    /// one column per variable, each cell with the page and the words that
    /// back it up.
    Matrix,
    /// The screening of a systematic review (phase 16): the records a
    /// search found, each included or excluded at two stages, and the
    /// PRISMA 2020 counts.
    Screening,
    /// A manuscript (phase 17): a thesis or an article as an ordered tree
    /// of sections, each a text note, with word goals, put together into
    /// one document when exported.
    Manuscript,
}

impl NoteKind {
    /// Every kind, so a check that must cover them all (the SQL list, a
    /// round trip) gains a new kind as soon as it is added here.
    pub const ALL: [Self; 12] = [
        Self::Doc,
        Self::Canvas,
        Self::Chat,
        Self::Memory,
        Self::Tasks,
        Self::Table,
        Self::Mindmap,
        Self::Dashboard,
        Self::Code,
        Self::Matrix,
        Self::Screening,
        Self::Manuscript,
    ];

    /// The kind as the `notes.kind` column stores it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Doc => "doc",
            Self::Canvas => "canvas",
            Self::Chat => "chat",
            Self::Memory => "memory",
            Self::Tasks => "tasks",
            Self::Table => "table",
            Self::Mindmap => "mindmap",
            Self::Dashboard => "dashboard",
            Self::Code => "code",
            Self::Matrix => "matrix",
            Self::Screening => "screening",
            Self::Manuscript => "manuscript",
        }
    }

    /// Unknown kinds (from a newer version) read as text notes.
    pub fn parse(s: &str) -> Self {
        match s {
            "canvas" => Self::Canvas,
            "chat" => Self::Chat,
            "memory" => Self::Memory,
            "tasks" => Self::Tasks,
            "table" => Self::Table,
            "mindmap" => Self::Mindmap,
            "dashboard" => Self::Dashboard,
            "code" => Self::Code,
            "matrix" => Self::Matrix,
            "screening" => Self::Screening,
            "manuscript" => Self::Manuscript,
            _ => Self::Doc,
        }
    }

    /// Notes the user writes: listed, searched, shared and indexed.
    pub fn is_note(self) -> bool {
        matches!(
            self,
            Self::Doc
                | Self::Canvas
                | Self::Table
                | Self::Mindmap
                | Self::Dashboard
                | Self::Code
                | Self::Matrix
                | Self::Screening
                | Self::Manuscript
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteRow {
    pub id: String,
    pub folder_id: Option<String>,
    pub kind: NoteKind,
    pub title: String,
    pub excerpt: String,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub trashed_at: Option<i64>,
    pub key_version: u32,
    /// The person marked this note sensitive (phase 20, deliverable 8b).
    pub sensitive: bool,
    /// The note is guarded: it carries the mark itself or sits in a folder
    /// that does, at any depth. Worked out when the row is read; writing a
    /// row never stores it, so set it to anything on a new row.
    pub guarded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateRow {
    pub seq: i64,
    pub data: Vec<u8>,
    pub synced: bool,
    /// Random id used to recognise a retried push. Updates written before
    /// sync existed have none until [`Store::ensure_update_id`] gives one.
    pub update_id: Option<[u8; 16]>,
}

/// A contact: account id, share code, first seen (ms), verified.
/// A known person, as this vault remembers them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentRow {
    pub id: String,
    pub note_id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: String,
    pub doi: Option<String>,
    /// The file's key, wrapped by the Master Key.
    pub key: Vec<u8>,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactRow {
    pub account: [u8; 16],
    pub code: String,
    pub first_seen: i64,
    pub verified: bool,
    /// What the user calls them; empty until they give a name.
    pub name: String,
}
/// A queued item: id, note id, item kind code, sealed data.
pub type OutboxRow = ([u8; 16], String, i64, Vec<u8>);
/// A PDF passage's vector: (file id, its note's id, passage number, vector bytes).
pub type PdfChunkVector = (String, String, u32, Vec<u8>);

/// A meeting recorded on this device (phase 20, deliverable 5). Only the
/// device that heard it has it: nothing of a meeting is synced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeetingRow {
    pub id: String,
    pub started_at: i64,
    /// When the recording stopped; none while it is still going.
    pub ended_at: Option<i64>,
    /// Samples per second of the kept sound.
    pub rate: u32,
    /// What was recorded: bit 0 the microphone, bit 1 the system's sound.
    pub sources: u8,
    /// Who agreed to what, as the app wrote it down (JSON).
    pub consent: String,
    /// The sound is being kept; false when the person chose to discard
    /// it or its time ran out.
    pub keep: bool,
    /// When the kept sound goes by itself (ms); stays after it went, as
    /// the record of when.
    pub delete_after: Option<i64>,
    /// When the transcript and the speakers' names go by themselves (ms);
    /// none keeps them until the meeting is deleted. Stays after they went,
    /// as the record of when.
    pub text_delete_after: Option<i64>,
    /// The transcript is still here: false once its time ran out and its
    /// key was erased.
    pub text_kept: bool,
    /// Samples kept so far, per source (microphone, system).
    pub kept: [u64; 2],
    /// Lines of transcript written so far (deliverable 6).
    pub lines: u64,
    /// Some lines of the transcript were lost.
    pub transcript_missing: bool,
}

/// A line of a meeting's transcript: who spoke (the source, and which of
/// the voices told apart on it), when, in milliseconds from the start, and
/// what was said. The text wipes itself when the row is dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeetingLineRow {
    pub source: u8,
    /// 0 for the source as a whole; from 1, a voice told apart on it.
    pub speaker: u8,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

impl Drop for MeetingLineRow {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.text);
    }
}

/// The name the person gave one speaker of a meeting: a source as a whole
/// (speaker 0) or a voice told apart on it. The name wipes itself when the
/// row is dropped, so a read that fails halfway leaves none of the names
/// it had read behind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeetingSpeakerRow {
    pub source: u8,
    pub speaker: u8,
    pub name: String,
}

impl Drop for MeetingSpeakerRow {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.name);
    }
}

/// The two parts of a meeting that each have a key of their own (see
/// migration 27), so one can be erased while the other stays: the sound
/// has a deadline of its own, the transcript does not.
#[derive(Clone, Copy)]
enum MeetingPart {
    /// The kept sound.
    Sound,
    /// The transcript lines and the names given to the speakers.
    Text,
}

impl MeetingPart {
    /// The column of `meetings` that holds this part's key.
    fn column(self) -> &'static str {
        match self {
            Self::Sound => "sound_key",
            Self::Text => "text_key",
        }
    }
}

/// What a meeting's key column says about that part.
enum PartKey {
    /// Written before migration 27 and not sealed yet. Opening the vault
    /// seals every such meeting, so this is met only by a row changed
    /// behind the store's back: it is read as it is, and never written to.
    Plain,
    /// The part is sealed with this key.
    Live(Key32),
    /// The part was erased, its key with it: nothing of it can be read or
    /// written again.
    Erased,
}

impl PartKey {
    /// Reads a key column: NULL, 32 bytes, or empty.
    fn read(v: rusqlite::types::ValueRef<'_>) -> Result<Self> {
        if matches!(v, rusqlite::types::ValueRef::Null) {
            return Ok(Self::Plain);
        }
        let bytes = v.as_blob().map_err(rusqlite::Error::from)?;
        if bytes.is_empty() {
            return Ok(Self::Erased);
        }
        // Copied into a buffer wiped when it goes, then into the key,
        // which wipes itself too.
        let raw = zeroize::Zeroizing::new(
            <[u8; 32]>::try_from(bytes).map_err(|_| StoreError::Invalid("meeting key".into()))?,
        );
        Ok(Self::Live(Key32::from_bytes(*raw)))
    }

    /// `plain` sealed with this part's key, bound to `aad`; refused when
    /// the part has no live key.
    fn seal_value(&self, aad: &[u8], plain: &[u8]) -> Result<rusqlite::types::Value> {
        match self {
            Self::Live(key) => Ok(rusqlite::types::Value::Blob(
                qn_crypto::seal(key, aad, plain).map_err(sealing)?,
            )),
            // Nothing new goes in unsealed, even beside old plain rows.
            Self::Plain => Err(StoreError::Invalid("meeting not sealed".into())),
            Self::Erased => Err(StoreError::Invalid("meeting part erased".into())),
        }
    }

    /// The bytes of `stored`, opened as this part reads them, in a buffer
    /// wiped when dropped.
    fn open_value(
        &self,
        aad: &[u8],
        stored: rusqlite::types::ValueRef<'_>,
    ) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        match self {
            Self::Live(key) => {
                let sealed = stored.as_blob().map_err(rusqlite::Error::from)?;
                Ok(zeroize::Zeroizing::new(
                    qn_crypto::open(key, aad, sealed).map_err(sealing)?,
                ))
            }
            Self::Plain => Ok(zeroize::Zeroizing::new(match stored {
                rusqlite::types::ValueRef::Text(t) => t.to_vec(),
                v => v.as_blob().map_err(rusqlite::Error::from)?.to_vec(),
            })),
            Self::Erased => Err(StoreError::Invalid("meeting part erased".into())),
        }
    }

    /// The key as its column keeps it: NULL, 32 bytes or empty. Borrowed,
    /// so no copy of the key is left behind in memory unwiped.
    fn column(&self) -> Option<&[u8]> {
        match self {
            Self::Plain => None,
            Self::Live(key) => Some(&key.expose()[..]),
            Self::Erased => Some(&[]),
        }
    }

    /// [`PartKey::open_value`] for text: the opened bytes become the
    /// string without a copy.
    fn open_text(&self, aad: &[u8], stored: rusqlite::types::ValueRef<'_>) -> Result<String> {
        let mut bytes = self.open_value(aad, stored)?;
        String::from_utf8(std::mem::take(&mut *bytes)).map_err(|e| {
            // The bytes that were not text are wiped all the same.
            let mut bad = e.into_bytes();
            zeroize::Zeroize::zeroize(&mut bad);
            StoreError::Invalid("meeting text".into())
        })
    }
}

/// A new key for one part of a meeting.
fn new_part_key() -> Result<Key32> {
    Key32::random().map_err(|e| StoreError::Random(e.to_string()))
}

/// A sealed part of a meeting that does not open: changed, moved or sealed
/// with another key.
fn sealing(e: qn_crypto::CryptoError) -> StoreError {
    StoreError::Invalid(format!("meeting data does not open: {e}"))
}

/// What piece `seq` of `source`'s sound in meeting `id` is bound to, so a
/// piece moved to another place or meeting does not open there.
fn sound_aad(id: &str, source: u8, seq: u32) -> Vec<u8> {
    format!("qn-meeting-sound/v1\0{id}\0{source}\0{seq}").into_bytes()
}

/// What a transcript line is bound to: its meeting, its number `n` in it,
/// who said it and when.
fn line_aad(id: &str, n: i64, l: &MeetingLineRow) -> Vec<u8> {
    format!(
        "qn-meeting-line/v1\0{id}\0{n}\0{}\0{}\0{}\0{}",
        l.source, l.speaker, l.start_ms, l.end_ms
    )
    .into_bytes()
}

/// What a speaker's name is bound to: its meeting and whose name it is.
fn name_aad(id: &str, source: u8, speaker: u8) -> Vec<u8> {
    format!("qn-meeting-name/v1\0{id}\0{source}\0{speaker}").into_bytes()
}

/// A share someone sent to this account, waiting for an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomingShare {
    pub id: u64,
    pub sender: [u8; 16],
    pub payload: Vec<u8>,
    pub received_at: i64,
    /// `Some("accept")` or `Some("decline")` once answered; the row goes
    /// away after the server has been told.
    pub answer: Option<String>,
}

/// A 16-byte id read from a blob column; `None` when missing or of another length.
fn id16(v: Option<Vec<u8>>) -> Option<[u8; 16]> {
    v.and_then(|v| v.try_into().ok())
}

/// One row of `note_updates` or `manifest_updates`, read as
/// `seq, data, synced, update_id`.
fn update_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<UpdateRow> {
    Ok(UpdateRow {
        seq: r.get(0)?,
        data: r.get(1)?,
        synced: r.get(2)?,
        update_id: id16(r.get(3)?),
    })
}

/// One queued piece of a file, read as `(file, place, how many pieces the
/// file has)`.
fn piece_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<(String, u32, u32)> {
    Ok((
        r.get::<_, String>(0)?,
        r.get::<_, i64>(1)? as u32,
        r.get::<_, i64>(2)? as u32,
    ))
}

const ATTACHMENT_SELECT: &str =
    "SELECT id, note_id, name, mime, size, sha256, doi, key, created_at FROM attachments";

/// An attachment row read in the column order of `ATTACHMENT_SELECT`.
fn attachment_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AttachmentRow> {
    Ok(AttachmentRow {
        id: r.get(0)?,
        note_id: r.get(1)?,
        name: r.get(2)?,
        mime: r.get(3)?,
        size: r.get::<_, i64>(4)? as u64,
        sha256: r.get(5)?,
        doi: r.get(6)?,
        key: r.get(7)?,
        created_at: r.get(8)?,
    })
}

/// `PRAGMA key = "x'…'"` for a raw key, built without leaving an unwiped
/// copy of the key in memory this crate frees.
fn pragma_key(key: &Key32) -> zeroize::Zeroizing<String> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = zeroize::Zeroizing::new(String::with_capacity(32 + 64));
    out.push_str("PRAGMA key = \"x'");
    for b in key.expose() {
        out.push(char::from(HEX[usize::from(b >> 4)]));
        out.push(char::from(HEX[usize::from(b & 0x0f)]));
    }
    out.push_str("'\";");
    out
}

/// The page cache, in KiB (finding 14).
pub const CACHE_KIB: u32 = 512;

/// What the measurement chose (memory security and the page cache in
/// KiB), and whether a store has opened yet. One lock covers both, so a
/// choice is either in place before the first store opens or refused.
#[cfg(feature = "medida")]
struct Medida {
    opened: bool,
    chosen: Option<(bool, u32)>,
}

#[cfg(feature = "medida")]
static MEDIDA: std::sync::Mutex<Medida> = std::sync::Mutex::new(Medida {
    opened: false,
    chosen: None,
});

/// The measurement's choice and whether a store opened yet, behind their lock; a panic
/// elsewhere never poisons it.
#[cfg(feature = "medida")]
fn medida() -> std::sync::MutexGuard<'static, Medida> {
    MEDIDA
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// For the hand-run measurement only: sets memory security and the page
/// cache for every store this process opens. SQLCipher's memory security
/// is one switch for the whole process and cannot be turned off once on,
/// so this must come before the first store opens, and fails after.
#[cfg(feature = "medida")]
pub fn para_medir(memory_security: bool, cache_kib: u32) -> Result<()> {
    let mut m = medida();
    if m.opened || m.chosen.is_some() {
        return Err(StoreError::Invalid(
            "set the measurement before the first store opens, and only once".into(),
        ));
    }
    m.chosen = Some((memory_security, cache_kib));
    Ok(())
}

/// Memory security and the page cache for a store opening now.
fn settings() -> (bool, u32) {
    #[cfg(feature = "medida")]
    {
        let mut m = medida();
        m.opened = true;
        if let Some(chosen) = m.chosen {
            return chosen;
        }
    }
    (true, CACHE_KIB)
}

/// How long the first store waits for SQLCipher's start-up begun elsewhere
/// in the process (see [`sqlcipher_ready`]).
const READY_TRIES: u32 = 200;
const READY_PAUSE: std::time::Duration = std::time::Duration::from_millis(10);

/// Waits, once per process, until SQLCipher can key a database. SQLite
/// marks itself started before SQLCipher's own start-up has run (SQLCipher
/// starts in `SQLITE_EXTRA_INIT`, after SQLite's start-up lock is let go),
/// so a second thread opening a vault in that window was told SQLite was
/// ready and failed to key it ("An error occurred with PRAGMA key or
/// rekey"; SQLCipher logs "sqlcipher not initialized"). Every store opens
/// through here: the first one keys a throwaway in-memory database, which
/// runs the whole start-up in its thread (or waits on one already running
/// elsewhere, trying again for a moment), and the others wait for it.
/// Only success is kept: a start-up that failed (memory short for a
/// moment, say) is tried again by the next opening, one at a time.
fn sqlcipher_ready() -> Result<()> {
    static READY: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    static TRYING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ready_with(&READY, &TRYING, READY_TRIES, || probe(settings().0))
}

/// [`sqlcipher_ready`] with its state and probe given, for tests.
fn ready_with(
    ready: &std::sync::OnceLock<()>,
    trying: &std::sync::Mutex<()>,
    tries: u32,
    probe: impl Fn() -> Result<()>,
) -> Result<()> {
    if ready.get().is_some() {
        return Ok(());
    }
    // A thread that panicked while holding it left nothing half done.
    let _one_at_a_time = trying
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if ready.get().is_some() {
        return Ok(());
    }
    let mut last = String::new();
    for _ in 0..tries {
        match probe() {
            Ok(()) => {
                let _ = ready.set(());
                return Ok(());
            }
            Err(e) => last = e.to_string(),
        }
        std::thread::sleep(READY_PAUSE);
    }
    Err(StoreError::Invalid(format!(
        "the encrypted database did not start: {last}"
    )))
}

/// Keys a throwaway in-memory database with a key that guards nothing.
fn probe(memory_security: bool) -> Result<()> {
    let conn = Connection::open_in_memory()?;
    if memory_security {
        conn.execute_batch("PRAGMA cipher_memory_security = ON;")?;
    }
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "00".repeat(32)))?;
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
        r.get::<_, i64>(0)
    })?;
    Ok(())
}

pub struct Store {
    conn: Connection,
    /// A deletion left pages in the write-ahead log that a reader kept
    /// from being cut: the clean-up tries again on its next round.
    wal_owed: bool,
}

impl Store {
    /// Opens (or creates) the encrypted database at `path`.
    pub fn open(path: &Path, key: &Key32) -> Result<Self> {
        sqlcipher_ready()?;
        let conn = Connection::open(path)?;
        Self::init(conn, key)
    }

    /// In-memory encrypted database, for tests.
    pub fn open_in_memory(key: &Key32) -> Result<Self> {
        sqlcipher_ready()?;
        Self::init(Connection::open_in_memory()?, key)
    }

    /// A stand-in for a handle whose database had to be closed: empty, in
    /// memory, and refusing every write, so nothing written to it can be
    /// lost in silence. Used while a vault's database file is swapped.
    pub fn closed() -> Result<Self> {
        let store = Self::open_in_memory(
            &Key32::random().map_err(|e| StoreError::Invalid(format!("random key: {e}")))?,
        )?;
        store.conn.execute_batch("PRAGMA query_only = ON;")?;
        Ok(store)
    }

    /// The first column of every row `sql` selects, which takes no
    /// parameters, in the order it gives.
    fn ids(&self, sql: &str) -> Result<Vec<String>> {
        let mut st = self.conn.prepare(sql)?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Keys a fresh connection, proves the key by reading the schema (`WrongKey` otherwise),
    /// sets WAL, foreign keys, secure delete and the page cache, and runs the migrations.
    fn init(conn: Connection, key: &Key32) -> Result<Self> {
        // SQLite's parser makes short-lived copies of each statement and
        // frees them, and so does the page cache with decrypted pages.
        // SQLCipher's memory security wipes every allocation on release,
        // so neither is left behind in freed memory. It is one switch for
        // the whole process, set before the key so the key's own copies
        // are covered too. Measured on a 16 MiB vault it costs about a
        // third more per call (a keystroke's save goes from 26 to 36 ms),
        // not the threefold first estimated (finding 14 in
        // docs/MODELO-DE-AMEACAS.md).
        let (memory_security, cache_kib) = settings();
        if memory_security {
            conn.execute_batch("PRAGMA cipher_memory_security = ON;")?;
        }
        // A raw 256-bit key: SQLCipher skips its own PBKDF2 since our key
        // already came out of Argon2id + HKDF. The one string here that
        // spells the key is wiped when this returns.
        let pragma = pragma_key(key);
        conn.execute_batch(&pragma)?;
        // Reading the schema is the cheapest way to prove the key is right.
        if conn
            .query_row("SELECT count(*) FROM sqlite_master", [], |r| {
                r.get::<_, i64>(0)
            })
            .is_err()
        {
            return Err(StoreError::WrongKey);
        }
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "secure_delete", "ON")?;
        // A smaller page cache keeps fewer decrypted pages in memory at any
        // moment. 512 KiB measured as fast as SQLite's 2 MiB default on a
        // 16 MiB vault; 256 KiB slowed the note list down.
        conn.pragma_update(None, "cache_size", -i64::from(cache_kib))?;
        schema::migrate(&conn)?;
        let mut store = Self {
            conn,
            wal_owed: false,
        };
        store.seal_plain_meetings()?;
        // The log an app that stopped short left behind, and the plain
        // pages the sealing just replaced, are emptied as the vault opens.
        store.forget_old_pages();
        Ok(store)
    }

    /// The schema version this database is at (SQLite's `user_version`).
    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    /// The page cache size in kibibytes (SQLite keeps a negative number
    /// for a size in KiB, a positive one for a page count).
    pub fn cache_kib(&self) -> Result<i64> {
        let n: i64 = self.conn.query_row("PRAGMA cache_size", [], |r| r.get(0))?;
        Ok(if n < 0 { -n } else { n * 4 })
    }

    /// Whether SQLCipher's memory security is on.
    pub fn memory_security(&self) -> Result<bool> {
        let v: String = self
            .conn
            .query_row("PRAGMA cipher_memory_security", [], |r| r.get(0))?;
        Ok(v == "1")
    }

    /// Writes a copy of the whole database to `path`, encrypted under
    /// `key` (the vault's Master Key changed, finding 8). The copy is a
    /// new file; this database is left as it was, so a change of keys cut
    /// short leaves the vault opening as before. Refuses a path that
    /// already exists. SQLCipher's own export carries every table and
    /// index; the schema version goes with it, and the copy is on disk
    /// before this returns.
    pub fn export_rekeyed(&self, path: &Path, key: &Key32) -> Result<()> {
        if path.exists() {
            return Err(StoreError::Invalid(format!(
                "{} already exists",
                path.display()
            )));
        }
        let target = path
            .to_str()
            .ok_or_else(|| StoreError::Invalid("the path is not UTF-8".into()))?;
        let pragma = pragma_key(key);
        // "PRAGMA key = \"x'…'\";" becomes the ATTACH's KEY clause.
        let hex = pragma
            .strip_prefix("PRAGMA key = ")
            .and_then(|k| k.strip_suffix(';'))
            .ok_or_else(|| StoreError::Invalid("key pragma".into()))?;
        let mut attach = zeroize::Zeroizing::new(String::with_capacity(hex.len() + 64));
        attach.push_str("ATTACH DATABASE ?1 AS rekeyed KEY ");
        attach.push_str(hex);
        self.conn.execute(&attach, [target])?;
        let copied = (|| -> Result<()> {
            self.conn
                .query_row("SELECT sqlcipher_export('rekeyed')", [], |_| Ok(()))?;
            let version: i64 = self
                .conn
                .pragma_query_value(None, "user_version", |r| r.get(0))?;
            self.conn
                .execute_batch(&format!("PRAGMA rekeyed.user_version = {version};"))?;
            Ok(())
        })();
        let detached = self.conn.execute_batch("DETACH DATABASE rekeyed");
        let done = copied.and_then(|_| detached.map_err(StoreError::from));
        if let Err(e) = done {
            let _ = std::fs::remove_file(path);
            return Err(e);
        }
        std::fs::File::open(path)?.sync_all()?;
        Ok(())
    }

    /// Runs `f` inside a transaction that commits only if `f` succeeds.
    pub fn transaction<T>(&mut self, f: impl FnOnce(&Store) -> Result<T>) -> Result<T> {
        self.conn.execute_batch("BEGIN IMMEDIATE")?;
        match f(self) {
            Ok(v) => {
                self.conn.execute_batch("COMMIT")?;
                Ok(v)
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    /// Runs `f` as one step: all of its writes are kept, or, when it fails,
    /// none. A savepoint, unlike [`Store::transaction`], nests inside a
    /// caller's transaction or savepoint and needs only `&self`. Each one
    /// takes the same name: SQLite closes the latest one so named, and
    /// these always close innermost first, like nested brackets.
    pub fn savepoint<T>(&self, f: impl FnOnce(&Store) -> Result<T>) -> Result<T> {
        self.conn.execute_batch("SAVEPOINT step")?;
        match f(self) {
            Ok(v) => {
                self.conn.execute_batch("RELEASE step")?;
                Ok(v)
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK TO step; RELEASE step");
                Err(e)
            }
        }
    }

    // ---------------------------------------------------------------- folders

    /// Writes a folder, replacing the one with the same id.
    pub fn put_folder(&self, f: &Folder) -> Result<()> {
        self.conn.execute(
            "INSERT INTO folders (id, parent_id, name, sort, icon, color, sensitive)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET parent_id = ?2, name = ?3, sort = ?4,
                icon = ?5, color = ?6, sensitive = ?7",
            params![
                f.id,
                f.parent_id,
                f.name,
                f.sort,
                f.icon,
                f.color,
                f.sensitive
            ],
        )?;
        Ok(())
    }

    /// Every folder, by its sort order and then by name.
    pub fn folders(&self) -> Result<Vec<Folder>> {
        let mut st = self.conn.prepare(
            "SELECT id, parent_id, name, sort, icon, color, sensitive FROM folders ORDER BY sort, name",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Folder {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                name: r.get(2)?,
                sort: r.get(3)?,
                icon: r.get(4)?,
                color: r.get(5)?,
                sensitive: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The folders that guard their notes: each one marked sensitive and
    /// every folder inside one, at any depth.
    pub fn guarded_folders(&self) -> Result<std::collections::HashSet<String>> {
        let mut st = self.conn.prepare(concat!(
            guarded_folders!(),
            "SELECT id FROM guarded_folders"
        ))?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Deletes a folder; its notes move to the root and its sub-folders move
    /// up to its parent, so nothing is ever lost by removing a folder.
    ///
    /// Nor is a guard (phase 20, deliverable 8b): the notes of a guarded
    /// folder take the mark themselves as they go to the root, and the
    /// sub-folders of one marked by itself take it as they move up, so no
    /// note is left open by taking a folder away.
    pub fn delete_folder(&self, id: &str) -> Result<()> {
        let (parent, marked): (Option<String>, bool) = self
            .conn
            .query_row(
                "SELECT parent_id, sensitive FROM folders WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(id.to_owned()))?;
        let guarded = self.guarded_folders()?.contains(id);
        self.conn.execute(
            "UPDATE folders SET parent_id = ?2, sensitive = (sensitive OR ?3) WHERE parent_id = ?1",
            params![id, parent, marked],
        )?;
        self.conn.execute(
            "UPDATE notes SET folder_id = NULL, sensitive = (sensitive OR ?2) WHERE folder_id = ?1",
            params![id, guarded],
        )?;
        self.conn
            .execute("DELETE FROM folders WHERE id = ?1", [id])?;
        Ok(())
    }

    // ------------------------------------------------------------------ notes

    /// Writes a note's row, replacing the one with the same id; `created_at` is kept from
    /// the first write.
    pub fn put_note(&self, n: &NoteRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO notes (id, folder_id, kind, title, excerpt, pinned, created_at, updated_at, trashed_at, key_version, sensitive)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET folder_id = ?2, kind = ?3, title = ?4, excerpt = ?5,
               pinned = ?6, updated_at = ?8, trashed_at = ?9, key_version = ?10, sensitive = ?11",
            params![
                n.id,
                n.folder_id,
                n.kind.as_str(),
                n.title,
                n.excerpt,
                n.pinned,
                n.created_at,
                n.updated_at,
                n.trashed_at,
                n.key_version,
                n.sensitive
            ],
        )?;
        Ok(())
    }

    /// The note with this id, trashed or not; `NotFound` when there is none.
    pub fn note(&self, id: &str) -> Result<NoteRow> {
        // Kept prepared: backlinks, mentions and search read notes one by
        // one in a loop, and the guard's folder query is costly to parse
        // each time (phase 20, deliverable 8b).
        self.conn
            .prepare_cached(&format!("{NOTE_SELECT} WHERE id = ?1"))?
            .query_row([id], note_from_row)
            .optional()?
            .ok_or_else(|| StoreError::NotFound(id.to_owned()))
    }

    /// Notes not in the trash, pinned first, newest first. `folder` filters
    /// to one folder; `Some("")` means the root.
    pub fn notes(&self, folder: Option<&str>) -> Result<Vec<NoteRow>> {
        let (sql, arg) = match folder {
            None => (
                format!("{NOTE_SELECT} WHERE trashed_at IS NULL AND {NOTES_ONLY} {NOTE_ORDER}"),
                None,
            ),
            Some("") => (
                format!(
                    "{NOTE_SELECT} WHERE trashed_at IS NULL AND folder_id IS NULL AND {NOTES_ONLY} {NOTE_ORDER}"
                ),
                None,
            ),
            Some(f) => (
                format!(
                    "{NOTE_SELECT} WHERE trashed_at IS NULL AND folder_id = ?1 AND {NOTES_ONLY} {NOTE_ORDER}"
                ),
                Some(f),
            ),
        };
        let mut st = self.conn.prepare(&sql)?;
        let rows = match arg {
            Some(a) => st
                .query_map([a], note_from_row)?
                .collect::<std::result::Result<_, _>>()?,
            None => st
                .query_map([], note_from_row)?
                .collect::<std::result::Result<_, _>>()?,
        };
        Ok(rows)
    }

    /// Every note of the vault, of any kind, in the trash or not, oldest
    /// first: what "Exportar tudo" writes out (phase 20, deliverable 8d).
    pub fn every_note(&self) -> Result<Vec<NoteRow>> {
        let mut st = self
            .conn
            .prepare(&format!("{NOTE_SELECT} ORDER BY created_at, id"))?;
        let rows = st.query_map([], note_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Lists note `id` as waiting for its content: a row the manifest
    /// brought from another device, whose document has not been read
    /// here yet (phase 20, deliverable 8d).
    pub fn set_note_awaiting(&self, id: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO notes_awaiting (note_id) VALUES (?1)",
            [id],
        )?;
        Ok(())
    }

    /// Lists note `id` as missing part of its content: an update in its
    /// log could not be opened here (its key has not arrived). Reading the
    /// log to its end does not clear it ([`Store::clear_note_awaiting`]);
    /// only [`Store::retry_note_content`], when the log is read again from
    /// the start.
    pub fn set_note_missing(&self, id: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO notes_awaiting (note_id, missing) VALUES (?1, 1)
             ON CONFLICT(note_id) DO UPDATE SET missing = MAX(missing, 1)",
            [id],
        )?;
        Ok(())
    }

    /// The notes owing a reading of their log from the start before they
    /// can count as whole (`missing = 2`, set by migration 26 for a note
    /// someone else shared): one may have had an update skipped before
    /// this version, with the cursor already past it.
    pub fn notes_owing_reread(&self) -> Result<Vec<String>> {
        self.ids("SELECT note_id FROM notes_awaiting WHERE missing = 2 ORDER BY note_id")
    }

    /// Note `id`'s log is read again from the start: what it missed may
    /// open now, so it waits again like a note whose document has not been
    /// read to its end, and that reading clears it.
    pub fn retry_note_content(&self, id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE notes_awaiting SET missing = 0 WHERE note_id = ?1",
            [id],
        )?;
        Ok(())
    }

    /// Note `id`'s document was read to its end: its content is here,
    /// unless an update in it could not be opened
    /// ([`Store::set_note_missing`]).
    pub fn clear_note_awaiting(&self, id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM notes_awaiting WHERE note_id = ?1 AND missing = 0",
            [id],
        )?;
        Ok(())
    }

    /// Whether note `id` still waits for its content
    /// ([`Store::set_note_awaiting`]).
    pub fn note_awaiting(&self, id: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM notes_awaiting WHERE note_id = ?1",
                [id],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// The notes in the trash, most recently trashed first (conversations and memories left out).
    pub fn trashed(&self) -> Result<Vec<NoteRow>> {
        let mut st = self.conn.prepare(&format!(
            "{NOTE_SELECT} WHERE trashed_at IS NOT NULL AND {NOTES_ONLY} ORDER BY trashed_at DESC"
        ))?;
        let rows = st.query_map([], note_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The assistant's conversations or memories (never trashed), newest
    /// first.
    pub fn notes_of_kind(&self, kind: NoteKind) -> Result<Vec<NoteRow>> {
        let mut st = self.conn.prepare(&format!(
            "{NOTE_SELECT} WHERE kind = ?1 AND trashed_at IS NULL ORDER BY updated_at DESC, id DESC"
        ))?;
        let rows = st.query_map([kind.as_str()], note_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Erases a note and everything that belongs to it, for good. All of it
    /// or none: a savepoint, which also nests inside a caller's transaction
    /// (the manifest's projection purges inside one), so a failure half way
    /// cannot leave the note gone with its queue and notes still kept.
    pub fn purge_note(&self, id: &str) -> Result<()> {
        self.savepoint(|st| st.purge_note_rows(id))
    }

    /// The deletes of [`Store::purge_note`], inside its savepoint.
    fn purge_note_rows(&self, id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM notes WHERE id = ?1", [id])?;
        self.drop_indexed_text(id)?;
        // What waits to go to the server for it has no foreign key to the
        // note (finding 5): its queued key changes, and the notes kept about
        // it in `meta`: under `<what>:<note id>` (epochs seen and made), and
        // where its signed edits start, where its edits signed with both
        // keys start and the owner's pass to edit it (qn-core's
        // `SIGNED_FROM`, `EDITS_PQ_FROM` and `EDITOR_PASS`). A change of keys
        // under way keeps its own `carry_…/<note id>` entries: it clears
        // them itself, and a half-made note it purges must not lose them.
        self.conn
            .execute("DELETE FROM outbox WHERE note_id = ?1", [id])?;
        self.conn.execute(
            "DELETE FROM meta WHERE (length(key) > length(?1) + 1
                 AND substr(key, length(key) - length(?1)) = ':' || ?1)
               OR key IN ('signed-from/' || ?1, 'edits-pq-from/' || ?1,
                          'editor-pass/' || ?1)",
            [id],
        )?;
        Ok(())
    }

    // --------------------------------------------------------------- note keys

    /// Keeps a note's key of `version`, wrapped, replacing one of the same version.
    pub fn put_note_key(&self, note_id: &str, version: u32, wrapped: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO note_keys (note_id, version, wrapped) VALUES (?1, ?2, ?3)",
            params![note_id, version, wrapped],
        )?;
        Ok(())
    }

    /// Stores a key version only if this note has none for it yet: a key
    /// confirmed by the note's log, or made here, is never replaced by a
    /// copy from elsewhere (this account's manifest).
    pub fn add_note_key(&self, note_id: &str, version: u32, wrapped: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO note_keys (note_id, version, wrapped) VALUES (?1, ?2, ?3)",
            params![note_id, version, wrapped],
        )?;
        Ok(())
    }

    /// Forgets one key version (one the server turned back).
    pub fn delete_note_key(&self, note_id: &str, version: u32) -> Result<()> {
        self.conn.execute(
            "DELETE FROM note_keys WHERE note_id = ?1 AND version = ?2",
            params![note_id, version],
        )?;
        Ok(())
    }

    /// Every stored note key, as `(note, version, wrapped)`.
    pub fn all_note_keys(&self) -> Result<Vec<(String, u32, Vec<u8>)>> {
        let mut st = self
            .conn
            .prepare("SELECT note_id, version, wrapped FROM note_keys ORDER BY note_id, version")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Every wrapped key of a note, oldest version first.
    pub fn note_keys(&self, note_id: &str) -> Result<Vec<(u32, Vec<u8>)>> {
        let mut st = self.conn.prepare(
            "SELECT version, wrapped FROM note_keys WHERE note_id = ?1 ORDER BY version",
        )?;
        let rows = st.query_map([note_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ------------------------------------------------------- CRDT updates/snapshot

    /// Appends a CRDT update and returns its sequence number. A random
    /// update id is generated unless one is given (a received update keeps
    /// the id it travelled with). Returns `None` if an update with that id
    /// is already stored.
    pub fn append_update(
        &self,
        note_id: &str,
        data: &[u8],
        synced: bool,
        update_id: Option<[u8; 16]>,
    ) -> Result<Option<i64>> {
        let id = match update_id {
            Some(id) => id,
            None => {
                qn_crypto::random_bytes::<16>().map_err(|e| StoreError::Random(e.to_string()))?
            }
        };
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO note_updates (note_id, data, synced, update_id) VALUES (?1, ?2, ?3, ?4)",
            params![note_id, data, synced, id.as_slice()],
        )?;
        Ok((n == 1).then(|| self.conn.last_insert_rowid()))
    }

    /// A note's CRDT updates, in the order they were written.
    pub fn updates(&self, note_id: &str) -> Result<Vec<UpdateRow>> {
        let mut st = self.conn.prepare(
            "SELECT seq, data, synced, update_id FROM note_updates WHERE note_id = ?1 ORDER BY seq",
        )?;
        let rows = st.query_map([note_id], update_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Whether note `note_id` holds an update the server has not
    /// acknowledged yet.
    pub fn has_unsynced(&self, note_id: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM note_updates WHERE note_id = ?1 AND synced = 0)",
            [note_id],
            |r| r.get(0),
        )?)
    }

    /// Updates not yet pushed to the server, across all notes, oldest first.
    pub fn unsynced(&self, limit: u32) -> Result<Vec<(String, UpdateRow)>> {
        self.unsynced_after(0, limit)
    }

    /// Like [`Store::unsynced`], starting after update `after_seq`, so a
    /// caller can page past rows it cannot use yet.
    pub fn unsynced_after(&self, after_seq: i64, limit: u32) -> Result<Vec<(String, UpdateRow)>> {
        let mut st = self.conn.prepare(
            "SELECT note_id, seq, data, update_id FROM note_updates
             WHERE synced = 0 AND seq > ?1 ORDER BY seq LIMIT ?2",
        )?;
        let rows = st.query_map(params![after_seq, limit], |r| {
            Ok((
                r.get(0)?,
                UpdateRow {
                    seq: r.get(1)?,
                    data: r.get(2)?,
                    synced: false,
                    update_id: id16(r.get(3)?),
                },
            ))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Gives an old update (from before sync) its id, once.
    pub fn ensure_update_id(&self, seq: i64) -> Result<[u8; 16]> {
        let current: Option<Vec<u8>> = self.conn.query_row(
            "SELECT update_id FROM note_updates WHERE seq = ?1",
            [seq],
            |r| r.get(0),
        )?;
        if let Some(id) = id16(current) {
            return Ok(id);
        }
        let id = qn_crypto::random_bytes::<16>().map_err(|e| StoreError::Random(e.to_string()))?;
        self.conn.execute(
            "UPDATE note_updates SET update_id = ?2 WHERE seq = ?1",
            params![seq, id.as_slice()],
        )?;
        Ok(id)
    }

    /// Marks the update with this id as on the server (note or manifest).
    pub fn mark_pushed(&self, update_id: &[u8; 16]) -> Result<()> {
        self.conn.execute(
            "UPDATE note_updates SET synced = 1 WHERE update_id = ?1",
            [update_id.as_slice()],
        )?;
        self.conn.execute(
            "UPDATE manifest_updates SET synced = 1 WHERE update_id = ?1",
            [update_id.as_slice()],
        )?;
        Ok(())
    }

    /// Marks every local change as synced (used when sync is off and the
    /// log is folded into a snapshot).
    pub fn mark_all_synced(&self) -> Result<()> {
        self.conn.execute_batch(
            "UPDATE note_updates SET synced = 1; UPDATE manifest_updates SET synced = 1;",
        )?;
        Ok(())
    }

    /// Replaces the bytes of note update `seq`, keeping its note, place,
    /// id and whether it was sent (the same changes, written again: a
    /// history scrub).
    pub fn replace_update(&self, seq: i64, data: &[u8]) -> Result<()> {
        self.conn.execute(
            "UPDATE note_updates SET data = ?2 WHERE seq = ?1",
            params![seq, data],
        )?;
        Ok(())
    }

    /// Marks these note updates as sent to the server.
    pub fn mark_synced(&self, seqs: &[i64]) -> Result<()> {
        let mut st = self
            .conn
            .prepare("UPDATE note_updates SET synced = 1 WHERE seq = ?1")?;
        for s in seqs {
            st.execute([s])?;
        }
        Ok(())
    }

    // --------------------------------------------------------------- manifest

    /// Appends a manifest update. Returns `false` if that id is stored already.
    pub fn append_manifest_update(
        &self,
        data: &[u8],
        synced: bool,
        update_id: &[u8; 16],
    ) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO manifest_updates (data, synced, update_id) VALUES (?1, ?2, ?3)",
            params![data, synced, update_id.as_slice()],
        )?;
        Ok(n == 1)
    }

    /// The manifest's CRDT updates, in the order they were written.
    pub fn manifest_updates(&self) -> Result<Vec<UpdateRow>> {
        let mut st = self
            .conn
            .prepare("SELECT seq, data, synced, update_id FROM manifest_updates ORDER BY seq")?;
        let rows = st.query_map([], update_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Up to `limit` manifest updates not yet sent, oldest first.
    pub fn unsynced_manifest(&self, limit: u32) -> Result<Vec<UpdateRow>> {
        Ok(self
            .manifest_updates()?
            .into_iter()
            .filter(|u| !u.synced)
            .take(limit as usize)
            .collect())
    }

    /// Marks the manifest updates up to `seq` as on the server: a fold of
    /// the server's copy carried them (the base it stored is the whole
    /// index as it stood here when the fold was built, so they need not go
    /// one by one). Updates written after the fold was built stay unsent.
    pub fn mark_manifest_synced_through(&self, seq: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE manifest_updates SET synced = 1 WHERE seq <= ?1 AND synced = 0",
            [seq],
        )?;
        Ok(())
    }

    /// Replaces the bytes of the manifest update `seq`, keeping its place,
    /// its id and whether it was sent (the same changes, written again).
    pub fn replace_manifest_update(&self, seq: i64, data: &[u8]) -> Result<()> {
        self.conn.execute(
            "UPDATE manifest_updates SET data = ?2 WHERE seq = ?1",
            params![seq, data],
        )?;
        Ok(())
    }

    /// Stores a manifest snapshot and drops the synced updates it covers.
    pub fn compact_manifest(&self, snapshot: &[u8], up_to_seq: i64) -> Result<()> {
        self.set_meta("manifest_snapshot", snapshot)?;
        self.conn.execute(
            "DELETE FROM manifest_updates WHERE seq <= ?1 AND synced = 1",
            [up_to_seq],
        )?;
        Ok(())
    }

    // ------------------------------------------------------------ sync state

    /// How far this device has read document `doc` on the server; 0 before the first read.
    pub fn cursor(&self, doc: &[u8; 16]) -> Result<u64> {
        Ok(self
            .conn
            .query_row(
                "SELECT cursor FROM sync_cursors WHERE doc = ?1",
                [doc.as_slice()],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .unwrap_or(0) as u64)
    }

    /// Raises the cursor (never lowers it).
    pub fn advance_cursor(&self, doc: &[u8; 16], seq: u64) -> Result<()> {
        if seq > self.cursor(doc)? {
            self.conn.execute(
                "INSERT INTO sync_cursors (doc, cursor) VALUES (?1, ?2)
                 ON CONFLICT(doc) DO UPDATE SET cursor = ?2",
                params![doc.as_slice(), seq as i64],
            )?;
        }
        Ok(())
    }

    /// Forgets one document's cursor, so the next subscription asks for it
    /// from the start.
    pub fn reset_cursor(&self, doc: &[u8; 16]) -> Result<()> {
        self.conn
            .execute("DELETE FROM sync_cursors WHERE doc = ?1", [doc.as_slice()])?;
        Ok(())
    }

    /// Notes owned by another account, with that account's id.
    pub fn shared_notes(&self) -> Result<Vec<(String, [u8; 16])>> {
        let mut st = self
            .conn
            .prepare("SELECT note_id, owner FROM shared_notes")?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, owner) = row?;
            if let Some(o) = id16(Some(owner)) {
                out.push((id, o));
            }
        }
        Ok(out)
    }

    /// The account that owns a note shared with us, or `None` for one of our own.
    pub fn note_owner(&self, note_id: &str) -> Result<Option<[u8; 16]>> {
        Ok(id16(
            self.conn
                .query_row(
                    "SELECT owner FROM shared_notes WHERE note_id = ?1",
                    [note_id],
                    |r| r.get(0),
                )
                .optional()?,
        ))
    }

    /// Records the account that owns a shared note, keeping its role and revoked flag.
    pub fn set_note_owner(&self, note_id: &str, owner: &[u8; 16]) -> Result<()> {
        // An upsert, so the role and revoked flag survive a manifest replay.
        self.conn.execute(
            "INSERT INTO shared_notes (note_id, owner) VALUES (?1, ?2)
             ON CONFLICT(note_id) DO UPDATE SET owner = excluded.owner",
            params![note_id, owner.as_slice()],
        )?;
        Ok(())
    }

    /// Our role on a note someone shared with us (`"editor"` or `"reader"`),
    /// and whether the owner removed us. `None` for our own notes.
    pub fn shared_access(&self, note_id: &str) -> Result<Option<(String, bool)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT role, revoked FROM shared_notes WHERE note_id = ?1",
                [note_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)),
            )
            .optional()?)
    }

    /// Sets our role ("editor" or "reader") on a note shared with us.
    pub fn set_shared_role(&self, note_id: &str, role: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE shared_notes SET role = ?2 WHERE note_id = ?1",
            params![note_id, role],
        )?;
        Ok(())
    }

    /// Records whether the owner removed us from a note shared with us.
    pub fn set_shared_revoked(&self, note_id: &str, revoked: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE shared_notes SET revoked = ?2 WHERE note_id = ?1",
            params![note_id, revoked],
        )?;
        Ok(())
    }

    /// Adds a member, or changes the code and role of one already here
    /// (who keeps the key version they got first, see
    /// [`Store::add_member_since`]). A new member counts from version 0.
    pub fn add_member_with_role(
        &self,
        note_id: &str,
        account: &[u8; 16],
        code: &str,
        role: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO note_members (note_id, account, code, role, since) VALUES (?1, ?2, ?3, ?4, 0)
             ON CONFLICT (note_id, account) DO UPDATE SET code = excluded.code, role = excluded.role",
            params![note_id, account.as_slice(), code, role],
        )?;
        Ok(())
    }

    /// Adds a member who got the note's key at version `since`. Someone
    /// already a member keeps the lower of the two: they hold the older
    /// key too.
    pub fn add_member_since(
        &self,
        note_id: &str,
        account: &[u8; 16],
        code: &str,
        role: &str,
        since: u32,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO note_members (note_id, account, code, role, since) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (note_id, account) DO UPDATE SET
                 code = excluded.code, role = excluded.role, since = MIN(since, excluded.since)",
            params![note_id, account.as_slice(), code, role, since],
        )?;
        Ok(())
    }

    /// People this note is shared with: `(account, share code, the key
    /// version they got first)`.
    pub fn members_since(&self, note_id: &str) -> Result<Vec<([u8; 16], String, u32)>> {
        let mut st = self.conn.prepare(
            "SELECT account, code, since FROM note_members WHERE note_id = ?1 ORDER BY code",
        )?;
        let rows = st.query_map([note_id], |r| {
            Ok((
                r.get::<_, Vec<u8>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, u32>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (a, c, v) = row?;
            if let Some(a) = id16(Some(a)) {
                out.push((a, c, v));
            }
        }
        Ok(out)
    }

    /// Our own notes (none shared with us by someone else) where `account`
    /// is a member: `(note id, role)`, in one query, so a key card that
    /// arrives does not walk every note of the vault.
    pub fn our_notes_with_member(&self, account: &[u8; 16]) -> Result<Vec<(String, String)>> {
        let mut st = self.conn.prepare(
            "SELECT m.note_id, m.role FROM note_members m
             WHERE m.account = ?1
               AND NOT EXISTS (SELECT 1 FROM shared_notes s WHERE s.note_id = m.note_id)
             ORDER BY m.note_id",
        )?;
        let rows = st.query_map([&account[..]], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// People this note is shared with: `(account, share code, role)`.
    pub fn members_with_roles(&self, note_id: &str) -> Result<Vec<([u8; 16], String, String)>> {
        let mut st = self.conn.prepare(
            "SELECT account, code, role FROM note_members WHERE note_id = ?1 ORDER BY code",
        )?;
        let rows = st.query_map([note_id], |r| {
            Ok((
                r.get::<_, Vec<u8>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (a, c, role) = row?;
            if let Some(a) = id16(Some(a)) {
                out.push((a, c, role));
            }
        }
        Ok(out)
    }

    // ---------------------------------------------------------------- contacts

    /// Remembers a person the first time we deal with them. Returns `true`
    /// if they were new.
    pub fn remember_contact(&self, account: &[u8; 16], code: &str, now: i64) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO contacts (account, code, first_seen) VALUES (?1, ?2, ?3)",
            params![account.as_slice(), code, now],
        )?;
        Ok(n == 1)
    }

    /// A known person, if we have dealt with them before.
    pub fn contact(&self, account: &[u8; 16]) -> Result<Option<ContactRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT code, first_seen, verified, name FROM contacts WHERE account = ?1",
                [account.as_slice()],
                |r| {
                    Ok(ContactRow {
                        account: *account,
                        code: r.get(0)?,
                        first_seen: r.get(1)?,
                        verified: r.get(2)?,
                        name: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    /// Every known person, oldest first.
    pub fn contacts(&self) -> Result<Vec<ContactRow>> {
        let mut st = self.conn.prepare(
            "SELECT account, code, first_seen, verified, name FROM contacts ORDER BY first_seen",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, Vec<u8>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, bool>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (a, code, first_seen, verified, name) = row?;
            if let Some(account) = id16(Some(a)) {
                out.push(ContactRow {
                    account,
                    code,
                    first_seen,
                    verified,
                    name,
                });
            }
        }
        Ok(out)
    }

    /// Sets the name the user gave a contact; `NotFound` when the contact is unknown.
    pub fn set_contact_name(&self, account: &[u8; 16], name: &str) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE contacts SET name = ?2 WHERE account = ?1",
            params![account.as_slice(), name],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound("contact".into()));
        }
        Ok(())
    }

    /// Pins a contact's ML-KEM card: kept only if none is pinned yet, so the
    /// first card that checked against their identity stays. False when one
    /// was pinned before (or the contact is unknown).
    pub fn pin_contact_card(&self, account: &[u8; 16], card: &[u8]) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE contacts SET kem_card = ?2 WHERE account = ?1 AND kem_card IS NULL",
            params![account.as_slice(), card],
        )?;
        Ok(n == 1)
    }

    /// Replaces a contact's pinned card with `new`, only while the pinned
    /// one is still exactly `old` (a compare-and-swap, so two connections
    /// upgrading at once cannot step over each other). The caller decides
    /// whether `new` may take the old one's place: since ML-DSA part b, a
    /// card from before ML-DSA gives way to the same card with the
    /// identity's ML-DSA key, never the other way. False when the pinned
    /// card was no longer `old`.
    pub fn upgrade_contact_card(&self, account: &[u8; 16], old: &[u8], new: &[u8]) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE contacts SET kem_card = ?3 WHERE account = ?1 AND kem_card = ?2",
            params![account.as_slice(), old, new],
        )?;
        Ok(n == 1)
    }

    /// The ML-KEM card pinned for a contact, if any.
    pub fn contact_card(&self, account: &[u8; 16]) -> Result<Option<Vec<u8>>> {
        Ok(self
            .conn
            .query_row(
                "SELECT kem_card FROM contacts WHERE account = ?1",
                [account.as_slice()],
                |r| r.get::<_, Option<Vec<u8>>>(0),
            )
            .optional()?
            .flatten())
    }

    /// Marks a contact as verified or not; `NotFound` when the contact is unknown.
    pub fn set_contact_verified(&self, account: &[u8; 16], verified: bool) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE contacts SET verified = ?2 WHERE account = ?1",
            params![account.as_slice(), verified],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound("contact".into()));
        }
        Ok(())
    }

    // ------------------------------------------------------------- share seen

    /// Records that an invite was answered. Returns `false` if it was seen
    /// before (a replay).
    pub fn mark_share_seen(&self, envelope_id: &[u8], now: i64) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO share_seen (envelope_id, seen_at) VALUES (?1, ?2)",
            params![envelope_id, now],
        )?;
        Ok(n == 1)
    }

    /// Whether this invite was answered before.
    pub fn share_seen(&self, envelope_id: &[u8]) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM share_seen WHERE envelope_id = ?1",
                [envelope_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    // ------------------------------------------------------------------ outbox

    /// Queues a typed item (a key epoch) to push before the note's edits.
    pub fn put_outbox(
        &self,
        id: &[u8; 16],
        note_id: &str,
        kind: i64,
        data: &[u8],
        now: i64,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO outbox (id, note_id, kind, data, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id.as_slice(), note_id, kind, data, now],
        )?;
        Ok(())
    }

    /// When the oldest item queued for `note_id` was queued (`None`: none
    /// is), so an item that must go before all of them can be queued
    /// earlier still (the outbox goes out oldest first).
    pub fn outbox_first_at(&self, note_id: &str) -> Result<Option<i64>> {
        Ok(self.conn.query_row(
            "SELECT MIN(created_at) FROM outbox WHERE note_id = ?1",
            [note_id],
            |r| r.get(0),
        )?)
    }

    /// Queued items, oldest first: `(id, note, kind, data)`.
    pub fn outbox(&self) -> Result<Vec<OutboxRow>> {
        let mut st = self
            .conn
            .prepare("SELECT id, note_id, kind, data FROM outbox ORDER BY created_at, rowid")?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, Vec<u8>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Vec<u8>>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, note, kind, data) = row?;
            if let Ok(id) = <[u8; 16]>::try_from(id.as_slice()) {
                out.push((id, note, kind, data));
            }
        }
        Ok(out)
    }

    /// Removes a message from the outbox once it was sent.
    pub fn drop_outbox(&self, id: &[u8; 16]) -> Result<()> {
        self.conn
            .execute("DELETE FROM outbox WHERE id = ?1", [id.as_slice()])?;
        Ok(())
    }

    /// Raises the key version a member is listed from to `since`, never
    /// lowering it: a share confirmed under a newer key moves them up.
    pub fn raise_member_since(&self, note_id: &str, account: &[u8; 16], since: u32) -> Result<()> {
        self.conn.execute(
            "UPDATE note_members SET since = MAX(since, ?3) WHERE note_id = ?1 AND account = ?2",
            params![note_id, account.as_slice(), since],
        )?;
        Ok(())
    }

    /// Takes an account off a note's members.
    pub fn remove_member(&self, note_id: &str, account: &[u8; 16]) -> Result<()> {
        self.conn.execute(
            "DELETE FROM note_members WHERE note_id = ?1 AND account = ?2",
            params![note_id, account.as_slice()],
        )?;
        Ok(())
    }

    /// People this note is shared with: `(account, share code)`.
    pub fn members(&self, note_id: &str) -> Result<Vec<([u8; 16], String)>> {
        let mut st = self
            .conn
            .prepare("SELECT account, code FROM note_members WHERE note_id = ?1 ORDER BY code")?;
        let rows = st.query_map([note_id], |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (a, c) = row?;
            if let Some(a) = id16(Some(a)) {
                out.push((a, c));
            }
        }
        Ok(out)
    }

    /// Stores a share from the server's inbox. Returns `false` if this id
    /// is known already (the server re-sends until it gets an answer).
    pub fn put_incoming_share(
        &self,
        id: u64,
        sender: &[u8; 16],
        payload: &[u8],
        now: i64,
    ) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO incoming_shares (id, sender, payload, received_at) VALUES (?1, ?2, ?3, ?4)",
            params![id as i64, sender.as_slice(), payload, now],
        )?;
        Ok(n == 1)
    }

    /// The share invites received, oldest first, with their answer if they have one. A
    /// row whose sender is not a 16-byte id is skipped.
    pub fn incoming_shares(&self) -> Result<Vec<IncomingShare>> {
        let mut st = self.conn.prepare(
            "SELECT id, sender, payload, received_at, answer FROM incoming_shares ORDER BY id",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, Vec<u8>>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, sender, payload, received_at, answer) = row?;
            if let Some(sender) = id16(Some(sender)) {
                out.push(IncomingShare {
                    id: id as u64,
                    sender,
                    payload,
                    received_at,
                    answer,
                });
            }
        }
        Ok(out)
    }

    /// Records the answer to a received invite; `NotFound` when there is no such invite.
    pub fn answer_incoming_share(&self, id: u64, answer: &str) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE incoming_shares SET answer = ?2 WHERE id = ?1",
            params![id as i64, answer],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound(format!("share {id}")));
        }
        Ok(())
    }

    /// Removes a received invite.
    pub fn drop_incoming_share(&self, id: u64) -> Result<()> {
        self.conn
            .execute("DELETE FROM incoming_shares WHERE id = ?1", [id as i64])?;
        Ok(())
    }

    /// A note's compacted CRDT snapshot, if it has one.
    pub fn snapshot(&self, note_id: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .conn
            .query_row(
                "SELECT data FROM note_snapshots WHERE note_id = ?1",
                [note_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Replaces the snapshot and drops the synced updates it already covers.
    /// Unsynced updates stay until the server has them.
    pub fn compact(&self, note_id: &str, snapshot: &[u8], up_to_seq: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO note_snapshots (note_id, data) VALUES (?1, ?2)
             ON CONFLICT(note_id) DO UPDATE SET data = ?2",
            params![note_id, snapshot],
        )?;
        self.conn.execute(
            "DELETE FROM note_updates WHERE note_id = ?1 AND seq <= ?2 AND synced = 1",
            params![note_id, up_to_seq],
        )?;
        Ok(())
    }

    // --------------------------------------------------------- semantic search

    /// Records the fingerprint of a note's current text. Vectors made from
    /// another text stop counting as up to date.
    pub fn set_text_hash(&self, note_id: &str, hash: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO note_fingerprints (note_id, text_hash)
             SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM notes WHERE id = ?1)
             ON CONFLICT (note_id) DO UPDATE SET text_hash = excluded.text_hash",
            params![note_id, hash],
        )?;
        Ok(())
    }

    /// Whether note `note_id`'s text fingerprint is `hash`: its search
    /// text was last stored from that text, so storing it again would
    /// change nothing.
    pub fn has_text_hash(&self, note_id: &str, hash: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM note_fingerprints WHERE note_id = ?1 AND text_hash = ?2)",
            params![note_id, hash],
            |r| r.get(0),
        )?)
    }

    /// Indexed texts of notes that have no fingerprint yet: vaults created
    /// before semantic search, filled once when the vault opens.
    pub fn texts_without_hash(&self) -> Result<Vec<(String, String, String)>> {
        let mut st = self.conn.prepare(
            "SELECT note_id, title, body FROM notes_fts
             WHERE note_id NOT IN (SELECT note_id FROM note_fingerprints)",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Up to `limit` notes, most recently edited first, whose vectors for
    /// `model` are missing or stale; each with its fingerprint. What other
    /// models made does not count, nor stand in the way.
    pub fn semantic_pending(&self, model: &str, limit: u32) -> Result<Vec<(String, String)>> {
        let mut st = self.conn.prepare(concat!(
            "SELECT s.note_id, s.text_hash FROM note_fingerprints s JOIN notes n ON n.id = s.note_id
             LEFT JOIN note_indexed i ON i.note_id = s.note_id AND i.model = ?1
             WHERE n.trashed_at IS NULL AND n.kind IN ",
            note_kinds!(),
            "
               AND (i.indexed_hash IS NULL OR i.indexed_hash <> s.text_hash)
             ORDER BY n.updated_at DESC LIMIT ?2"
        ))?;
        let rows = st.query_map(params![model, limit], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Notes whose passages for `model` no longer match their text (edited
    /// since, or not indexed by it yet): their passages must not be read
    /// as if they were current.
    pub fn semantic_stale(&self, model: &str) -> Result<Vec<String>> {
        let mut st = self.conn.prepare(
            "SELECT s.note_id FROM note_fingerprints s
             LEFT JOIN note_indexed i ON i.note_id = s.note_id AND i.model = ?1
             WHERE i.indexed_hash IS NULL OR i.indexed_hash <> s.text_hash",
        )?;
        let rows = st.query_map([model], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether note `id` has nothing left for `model` to read: its current
    /// text was indexed by that model (its passages, none for an empty
    /// note, are up to date), or it never had a text to fingerprint (a
    /// note created and never written). False while it waits to be read,
    /// was edited since, or was read by another model.
    pub fn semantic_current(&self, id: &str, model: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM note_fingerprints s
               LEFT JOIN note_indexed i ON i.note_id = s.note_id AND i.model = ?2
               WHERE s.note_id = ?1 AND (i.indexed_hash IS NULL OR i.indexed_hash <> s.text_hash))",
            params![id, model],
            |r| r.get(0),
        )?)
    }

    /// The indexed (title, body) of each note, in one pass over the index.
    pub fn indexed_texts(&self, ids: &[String]) -> Result<Vec<(String, String, String)>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let marks = vec!["?"; ids.len()].join(",");
        let mut st = self.conn.prepare(&format!(
            "SELECT r.note_id, f.title, f.body FROM notes_fts_rows r
             JOIN notes_fts f ON f.rowid = r.fts_row WHERE r.note_id IN ({marks})"
        ))?;
        let rows = st.query_map(rusqlite::params_from_iter(ids), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Replaces a note's passages and vectors for `model`, but only if its
    /// text still has the fingerprint they were made from. Returns false
    /// (and changes nothing) when the note was edited meanwhile; it stays
    /// pending. Other models keep what they made from this same text, so
    /// switching back finds it; what they made from an older text goes, so
    /// words the person deleted do not stay behind in a model not in use.
    pub fn save_chunks(
        &mut self,
        note_id: &str,
        model: &str,
        text_hash: &str,
        chunks: &[(String, Vec<u8>)],
    ) -> Result<bool> {
        self.transaction(|db| {
            let current: bool = db.conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM note_fingerprints WHERE note_id = ?1 AND text_hash = ?2)",
                params![note_id, text_hash],
                |r| r.get(0),
            )?;
            if !current {
                return Ok(false);
            }
            db.conn.execute(
                "DELETE FROM note_passages WHERE note_id = ?1 AND (model = ?2 OR model IN
                   (SELECT model FROM note_indexed WHERE note_id = ?1 AND indexed_hash <> ?3))",
                params![note_id, model, text_hash],
            )?;
            db.conn.execute(
                "DELETE FROM note_indexed WHERE note_id = ?1 AND indexed_hash <> ?2",
                params![note_id, text_hash],
            )?;
            db.conn.execute(
                "INSERT INTO note_indexed (note_id, model, indexed_hash) VALUES (?1, ?2, ?3)
                 ON CONFLICT (note_id, model) DO UPDATE SET indexed_hash = excluded.indexed_hash",
                params![note_id, model, text_hash],
            )?;
            let mut st = db.conn.prepare(
                "INSERT INTO note_passages (note_id, seq, model, text, vec) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (seq, (text, vec)) in chunks.iter().enumerate() {
                st.execute(params![note_id, seq as i64, model, text, vec])?;
            }
            Ok(true)
        })
    }

    /// Every passage vector made by `model`, as (note id, passage number,
    /// vector bytes). Trashed notes are filtered out by the caller.
    pub fn chunk_vectors(&self, model: &str) -> Result<Vec<(String, u32, Vec<u8>)>> {
        let mut st = self
            .conn
            .prepare("SELECT note_id, seq, vec FROM note_passages WHERE model = ?1")?;
        let rows = st.query_map([model], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The text of passage `seq` of a note as `model` cut it, if it was indexed.
    pub fn chunk_text(&self, note_id: &str, model: &str, seq: u32) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT text FROM note_passages WHERE note_id = ?1 AND model = ?2 AND seq = ?3",
                params![note_id, model, seq],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// (notes indexed by `model` and up to date, notes that should be).
    pub fn semantic_progress(&self, model: &str) -> Result<(u64, u64)> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(i.indexed_hash IS s.text_hash), 0), COUNT(*)
             FROM note_fingerprints s JOIN notes n ON n.id = s.note_id
             LEFT JOIN note_indexed i ON i.note_id = s.note_id AND i.model = ?1
             WHERE n.trashed_at IS NULL",
            [model],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
        )?)
    }

    // ------------------------------------------------------------- attachments

    /// Keeps an attachment and its sealed pieces, all or nothing. The pieces
    /// are still to be sent to the sync server.
    pub fn put_attachment(&mut self, row: &AttachmentRow, pieces: &[Vec<u8>]) -> Result<()> {
        self.insert_attachment(row, pieces, false)
    }

    /// Keeps an attachment that came from another device, all or nothing,
    /// and drops what was waiting for it in the inbox. Its pieces are on the
    /// server already.
    pub fn put_received_attachment(
        &mut self,
        row: &AttachmentRow,
        pieces: &[Vec<u8>],
    ) -> Result<()> {
        self.insert_attachment(row, pieces, true)
    }

    /// The shared body of [`Store::put_attachment`] and [`Store::put_received_attachment`]:
    /// the row and its pieces in one transaction; `pushed` marks the pieces as already on the
    /// server and clears the inbox entry waiting for them.
    fn insert_attachment(
        &mut self,
        row: &AttachmentRow,
        pieces: &[Vec<u8>],
        pushed: bool,
    ) -> Result<()> {
        self.transaction(|s| {
            s.conn.execute(
                "INSERT INTO attachments (id, note_id, name, mime, size, sha256, doi, key, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    row.id,
                    row.note_id,
                    row.name,
                    row.mime,
                    row.size as i64,
                    row.sha256,
                    row.doi,
                    row.key,
                    row.created_at
                ],
            )?;
            let mut st = s.conn.prepare(
                "INSERT INTO attachment_pieces (attachment_id, seq, data, pushed) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (i, p) in pieces.iter().enumerate() {
                st.execute(params![row.id, i as i64, p, pushed as i64])?;
            }
            if pushed {
                s.conn.execute(
                    "DELETE FROM attachment_inbox WHERE attachment_id = ?1",
                    [&row.id],
                )?;
                // Here at last: no longer an upload left unfinished.
                s.conn.execute(
                    "DELETE FROM meta WHERE key = ?1",
                    [upload_interrupted_key(&row.id)],
                )?;
            }
            // Whether added here or received, the file's document is
            // settled from this device too once the server has it all
            // (protocol 13): a device that received it settles an upload
            // whose own device stopped before it could.
            s.conn.execute(
                "INSERT OR IGNORE INTO attachment_unsettled (attachment_id) VALUES (?1)",
                [&row.id],
            )?;
            Ok(())
        })
    }

    /// Replaces an attachment's wrapped key (the vault's Master Key changed,
    /// finding 8).
    pub fn set_attachment_key(&self, id: &str, key: &[u8]) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE attachments SET key = ?2 WHERE id = ?1",
            params![id, key],
        )?;
        if n != 1 {
            return Err(StoreError::NotFound(format!("attachment {id}")));
        }
        Ok(())
    }

    /// Every attachment, oldest first.
    pub fn all_attachments(&self) -> Result<Vec<AttachmentRow>> {
        let mut st = self
            .conn
            .prepare(&format!("{ATTACHMENT_SELECT} ORDER BY created_at, id"))?;
        let rows = st.query_map([], attachment_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Pieces the sync server does not have yet, as `(attachment, place,
    /// how many pieces the file has)`, files oldest first and each file's
    /// pieces in order. The pieces themselves are read one at a time with
    /// [`Store::attachment_piece`], so a look at what is left stays small.
    pub fn unpushed_pieces(&self, limit: u32) -> Result<Vec<(String, u32, u32)>> {
        let mut st = self.conn.prepare(
            "SELECT p.attachment_id, p.seq,
                    (SELECT COUNT(*) FROM attachment_pieces q WHERE q.attachment_id = p.attachment_id)
             FROM attachment_pieces p JOIN attachments a ON a.id = p.attachment_id
             WHERE p.pushed = 0
             ORDER BY a.created_at, a.id, p.seq
             LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], piece_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// One sealed piece of an attachment.
    pub fn attachment_piece(&self, attachment_id: &str, seq: u32) -> Result<Vec<u8>> {
        self.conn
            .query_row(
                "SELECT data FROM attachment_pieces WHERE attachment_id = ?1 AND seq = ?2",
                params![attachment_id, seq as i64],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                StoreError::NotFound(format!("piece {seq} of attachment {attachment_id}"))
            })
    }

    /// Attachments with pieces the sync server does not have yet.
    pub fn attachments_to_push(&self) -> Result<Vec<String>> {
        self.ids("SELECT DISTINCT attachment_id FROM attachment_pieces WHERE pushed = 0 ORDER BY attachment_id")
    }

    /// The server has this piece now.
    pub fn mark_piece_pushed(&self, attachment_id: &str, seq: u32) -> Result<()> {
        self.conn.execute(
            "UPDATE attachment_pieces SET pushed = 1 WHERE attachment_id = ?1 AND seq = ?2",
            params![attachment_id, seq as i64],
        )?;
        Ok(())
    }

    /// Keeps a piece of a file on its way here. Returns `false` when that
    /// piece was already kept.
    pub fn put_inbox_piece(
        &self,
        attachment_id: &str,
        seq: u32,
        total: u32,
        data: &[u8],
    ) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO attachment_inbox (attachment_id, seq, total, data) VALUES (?1, ?2, ?3, ?4)",
            params![attachment_id, seq as i64, total as i64, data],
        )?;
        Ok(n > 0)
    }

    /// The pieces of a file on its way here, as `(place, how many pieces the
    /// sender said the file has, sealed piece)`, in order.
    pub fn inbox_pieces(&self, attachment_id: &str) -> Result<Vec<(u32, u32, Vec<u8>)>> {
        let mut st = self.conn.prepare(
            "SELECT seq, total, data FROM attachment_inbox WHERE attachment_id = ?1 ORDER BY seq",
        )?;
        let rows = st.query_map([attachment_id], |r| {
            Ok((
                r.get::<_, i64>(0)? as u32,
                r.get::<_, i64>(1)? as u32,
                r.get::<_, Vec<u8>>(2)?,
            ))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// How many pieces of a file on its way here are kept so far.
    pub fn inbox_count(&self, attachment_id: &str) -> Result<u32> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM attachment_inbox WHERE attachment_id = ?1",
            [attachment_id],
            |r| r.get::<_, i64>(0),
        )? as u32)
    }

    /// Files with pieces waiting in the inbox.
    pub fn inbox_attachments(&self) -> Result<Vec<String>> {
        self.ids("SELECT DISTINCT attachment_id FROM attachment_inbox ORDER BY attachment_id")
    }

    /// Forgets what came of a file that will not be kept, and the mark
    /// that its upload was left unfinished.
    pub fn drop_inbox(&self, attachment_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM attachment_inbox WHERE attachment_id = ?1",
            [attachment_id],
        )?;
        self.clear_upload_interrupted(attachment_id)
    }

    // ------------------------------------ uploads left unfinished (protocol 13)

    /// Marks a file on its way here whose upload the server emptied before
    /// it was finished (`head`: where the emptying ended). The device that
    /// sends it sends it again if it still has it; until a piece past `head`
    /// comes, the window says the upload was not finished.
    pub fn mark_upload_interrupted(&self, attachment_id: &str, head: u64) -> Result<()> {
        self.set_meta(&upload_interrupted_key(attachment_id), &head.to_be_bytes())
    }

    /// Where the emptying of an unfinished upload ended, if it is marked.
    pub fn upload_interrupted(&self, attachment_id: &str) -> Result<Option<u64>> {
        Ok(self
            .meta(&upload_interrupted_key(attachment_id))?
            .and_then(|b| <[u8; 8]>::try_from(b.as_slice()).ok())
            .map(u64::from_be_bytes))
    }

    /// The files marked as left unfinished, by id.
    pub fn interrupted_uploads(&self) -> Result<Vec<String>> {
        self.ids(
            "SELECT substr(key, length('upload_interrupted:') + 1) FROM meta \
             WHERE key LIKE 'upload\\_interrupted:%' ESCAPE '\\' ORDER BY key",
        )
    }

    /// Takes the mark off: the upload goes on, or the file is no longer
    /// awaited.
    pub fn clear_upload_interrupted(&self, attachment_id: &str) -> Result<()> {
        self.delete_meta(&upload_interrupted_key(attachment_id))
    }

    /// The attachment with this id; `NotFound` when there is none.
    pub fn attachment(&self, id: &str) -> Result<AttachmentRow> {
        self.conn
            .query_row(
                &format!("{ATTACHMENT_SELECT} WHERE id = ?1"),
                [id],
                attachment_from_row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("attachment {id}")))
    }

    /// A note's attachments, oldest first.
    pub fn attachments(&self, note_id: &str) -> Result<Vec<AttachmentRow>> {
        let mut st = self.conn.prepare(&format!(
            "{ATTACHMENT_SELECT} WHERE note_id = ?1 ORDER BY created_at, id"
        ))?;
        let rows = st.query_map([note_id], attachment_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The attachment holding this exact file, wherever it is.
    pub fn attachment_by_sha256(&self, sha256: &str) -> Result<Option<AttachmentRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("{ATTACHMENT_SELECT} WHERE sha256 = ?1"),
                [sha256],
                attachment_from_row,
            )
            .optional()?)
    }

    /// The first attachment kept for this article (`doi` in lowercase).
    pub fn attachment_by_doi(&self, doi: &str) -> Result<Option<AttachmentRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("{ATTACHMENT_SELECT} WHERE doi = ?1 ORDER BY created_at, id LIMIT 1"),
                [doi],
                attachment_from_row,
            )
            .optional()?)
    }

    /// An attachment's sealed pieces, in order.
    pub fn attachment_pieces(&self, id: &str) -> Result<Vec<Vec<u8>>> {
        let mut st = self
            .conn
            .prepare("SELECT data FROM attachment_pieces WHERE attachment_id = ?1 ORDER BY seq")?;
        let rows = st.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ------------------------------------------------- copies of listed files

    /// Queues the pieces of a listed file kept here under another id,
    /// sealed again under its own key, in place of any queued before. All
    /// or nothing: a savepoint (which also nests inside a transaction)
    /// puts the old pieces back if a write fails halfway.
    pub fn put_copy_pieces(&self, id: &str, pieces: &[Vec<u8>]) -> Result<()> {
        self.savepoint(|st| {
            st.conn.execute(
                "DELETE FROM attachment_copies WHERE attachment_id = ?1",
                [id],
            )?;
            let total = pieces.len() as i64;
            let mut insert = st.conn.prepare(
                "INSERT INTO attachment_copies (attachment_id, seq, total, data) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (i, p) in pieces.iter().enumerate() {
                insert.execute(params![id, i as i64, total, p])?;
            }
            // The copy's document is an upload of ours like any other: it
            // is settled once all of it is there (protocol 13).
            st.conn.execute(
                "INSERT OR IGNORE INTO attachment_unsettled (attachment_id) VALUES (?1)",
                [id],
            )?;
            Ok(())
        })
    }

    /// Queued pieces of listed copies, as `(file, place, how many pieces the
    /// file has)`, files in id order and each file's pieces in order.
    pub fn copy_pieces(&self, limit: u32) -> Result<Vec<(String, u32, u32)>> {
        let mut st = self.conn.prepare(
            "SELECT attachment_id, seq, total FROM attachment_copies
             ORDER BY attachment_id, seq LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], piece_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// One queued piece of a listed copy.
    pub fn copy_piece(&self, id: &str, seq: u32) -> Result<Vec<u8>> {
        self.conn
            .query_row(
                "SELECT data FROM attachment_copies WHERE attachment_id = ?1 AND seq = ?2",
                params![id, seq as i64],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("piece {seq} of copy {id}")))
    }

    /// The server has this piece of a listed copy: it goes.
    pub fn drop_copy_piece(&self, id: &str, seq: u32) -> Result<()> {
        self.conn.execute(
            "DELETE FROM attachment_copies WHERE attachment_id = ?1 AND seq = ?2",
            params![id, seq as i64],
        )?;
        Ok(())
    }

    /// Every queued piece of a listed copy goes (it is no longer listed),
    /// with the settle its document was owed: a document nobody settles is
    /// emptied by the server in time, which is what a removed file wants.
    pub fn drop_copies(&self, id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM attachment_copies WHERE attachment_id = ?1",
            [id],
        )?;
        self.conn.execute(
            "DELETE FROM attachment_unsettled WHERE attachment_id = ?1",
            [id],
        )?;
        Ok(())
    }

    // ------------------------------------------------- settles (protocol 13)

    /// Files whose document is owed a settle and has all its pieces on the
    /// server (none left to send here, no copy queued), as `(file, the
    /// head the server last said it emptied the document at)`, in id order.
    ///
    /// > Analogy: the parcel slip is signed only once the last box is on
    /// > the truck, not when the first one leaves the house.
    pub fn settles_ready(&self, limit: u32) -> Result<Vec<(String, u64)>> {
        let mut st = self.conn.prepare(
            "SELECT u.attachment_id, u.reaped_seen FROM attachment_unsettled u
             WHERE NOT EXISTS (SELECT 1 FROM attachment_pieces p
                               WHERE p.attachment_id = u.attachment_id AND p.pushed = 0)
               AND NOT EXISTS (SELECT 1 FROM attachment_copies c
                               WHERE c.attachment_id = u.attachment_id)
             ORDER BY u.attachment_id LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The emptied head the settle owed for this file names, or `None`
    /// when none is owed.
    pub fn unsettled_reaped_seen(&self, id: &str) -> Result<Option<u64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT reaped_seen FROM attachment_unsettled WHERE attachment_id = ?1",
                [id],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .map(|v| v as u64))
    }

    /// The server settled this file's document after a settle that named
    /// `reaped_seen`: nothing is owed any more, unless an emptying newer
    /// than that was recorded meanwhile.
    pub fn settled(&self, id: &str, reaped_seen: u64) -> Result<()> {
        self.conn.execute(
            "DELETE FROM attachment_unsettled WHERE attachment_id = ?1 AND reaped_seen <= ?2",
            params![id, reaped_seen as i64],
        )?;
        Ok(())
    }

    /// The server emptied this file's document at `head` (protocol 13):
    /// every piece kept here goes again, and the settle owed names that
    /// head, so it is taken once they are all there again. For a listed
    /// copy, queue its pieces again first ([`Store::put_copy_pieces`]).
    /// One transaction: a stop in between never leaves the settle owed
    /// with pieces still marked as on the server.
    pub fn reaped(&mut self, id: &str, head: u64) -> Result<()> {
        self.transaction(|s| {
            s.conn.execute(
                "UPDATE attachment_pieces SET pushed = 0 WHERE attachment_id = ?1",
                [id],
            )?;
            s.conn.execute(
                "INSERT INTO attachment_unsettled (attachment_id, reaped_seen) VALUES (?1, ?2)
                 ON CONFLICT (attachment_id)
                 DO UPDATE SET reaped_seen = max(reaped_seen, excluded.reaped_seen)",
                params![id, head as i64],
            )?;
            Ok(())
        })
    }

    /// Whether pieces of this listed copy are still queued.
    pub fn has_copies(&self, id: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM attachment_copies WHERE attachment_id = ?1)",
            [id],
            |r| r.get(0),
        )?)
    }

    /// Listed copies with pieces still queued.
    pub fn copies_to_push(&self) -> Result<Vec<String>> {
        self.ids("SELECT DISTINCT attachment_id FROM attachment_copies ORDER BY attachment_id")
    }

    /// Erases an attachment and its pieces for good.
    pub fn delete_attachment(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM attachments WHERE id = ?1", [id])?;
        Ok(())
    }

    // ------------------------------------------------------------------ search

    /// Puts a note's title and text in the full-text index, in place of what was there.
    pub fn index_text(&self, note_id: &str, title: &str, body: &str) -> Result<()> {
        self.savepoint(|st| {
            st.drop_indexed_text(note_id)?;
            st.conn.execute(
                "INSERT INTO notes_fts (note_id, title, body) VALUES (?1, ?2, ?3)",
                params![note_id, title, body],
            )?;
            st.conn.execute(
                "INSERT INTO notes_fts_rows (note_id, fts_row) VALUES (?1, ?2)",
                params![note_id, st.conn.last_insert_rowid()],
            )?;
            Ok(())
        })
    }

    /// Takes a note's text out of the word index, by the row that holds it
    /// (found at once, unlike a lookup by note id; see migration 15).
    fn drop_indexed_text(&self, note_id: &str) -> Result<()> {
        let row: Option<i64> = self
            .conn
            .query_row(
                "SELECT fts_row FROM notes_fts_rows WHERE note_id = ?1",
                [note_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(row) = row {
            self.conn
                .execute("DELETE FROM notes_fts WHERE rowid = ?1", [row])?;
            self.conn
                .execute("DELETE FROM notes_fts_rows WHERE note_id = ?1", [note_id])?;
        }
        Ok(())
    }

    /// Runs raw SQL against the open database. Only for tests that make a
    /// write fail on purpose; never built into the app.
    #[cfg(feature = "test-faults")]
    pub fn run_sql_for_tests(&self, sql: &str) -> Result<()> {
        self.conn.execute_batch(sql)?;
        Ok(())
    }

    /// Replaces the links note `src` makes from `origin` ('text' for its
    /// text) with `dsts`, in order, as one step: what the note links to now.
    pub fn set_links(&self, src: &str, origin: &str, dsts: &[String]) -> Result<()> {
        self.savepoint(|st| {
            st.conn.execute(
                "DELETE FROM note_links WHERE src = ?1 AND origin = ?2",
                params![src, origin],
            )?;
            let mut insert = st.conn.prepare_cached(
                "INSERT OR IGNORE INTO note_links (src, dst, origin, pos) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (pos, dst) in dsts.iter().enumerate() {
                insert.execute(params![src, dst, origin, pos as i64])?;
            }
            Ok(())
        })
    }

    /// Replaces the links board `board` draws (its arrows between note
    /// cards, phase 18 deliverable 4b) with `pairs`, each `(src, dst)`
    /// read as "note src links to note dst", as one step.
    pub fn set_board_links(&self, board: &str, pairs: &[(String, String)]) -> Result<()> {
        self.savepoint(|st| {
            st.conn
                .execute("DELETE FROM board_links WHERE board = ?1", [board])?;
            let mut insert = st.conn.prepare_cached(
                "INSERT OR IGNORE INTO board_links (board, src, dst) VALUES (?1, ?2, ?3)",
            )?;
            for (src, dst) in pairs {
                insert.execute(params![board, src, dst])?;
            }
            Ok(())
        })
    }

    /// The notes outside the trash that link to `dst`, each once, most
    /// recently edited first: its backlinks. A link drawn on a board (an
    /// arrow between two cards) counts while the board is outside the
    /// trash too.
    pub fn links_to(&self, dst: &str) -> Result<Vec<String>> {
        self.linkers(dst, true)
    }

    /// The same as [`Self::links_to`], with only the links written in the
    /// notes' text: the notes whose text shows `dst`'s title, which a
    /// rename has to rewrite.
    pub fn text_links_to(&self, dst: &str) -> Result<Vec<String>> {
        self.linkers(dst, false)
    }

    /// The notes linking to `dst` for [`Self::links_to`] and
    /// [`Self::text_links_to`]; `drawn` adds the links drawn on boards.
    /// The query starts from the links to `dst` (by their indexes), so it
    /// reads only those notes however big the vault is.
    fn linkers(&self, dst: &str, drawn: bool) -> Result<Vec<String>> {
        let boards = if drawn {
            " UNION SELECT l.src FROM board_links l JOIN notes b ON b.id = l.board
               WHERE l.dst = ?1 AND b.trashed_at IS NULL"
        } else {
            ""
        };
        let sql = format!(
            "SELECT n.id FROM (SELECT src FROM note_links WHERE dst = ?1{boards}) s
             JOIN notes n ON n.id = s.src
             WHERE n.trashed_at IS NULL AND n.kind IN {}
             ORDER BY n.updated_at DESC, n.id",
            note_kinds!()
        );
        let mut st = self.conn.prepare_cached(&sql)?;
        let rows = st.query_map([dst], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every board outside the trash on which an arrow links some note to
    /// note `dst`, as `(src, board id, board title)`, by board title:
    /// where the links drawn to `dst` come from, for the references
    /// panel, read in one query for all of `dst`'s referrers.
    pub fn boards_linking_to(&self, dst: &str) -> Result<Vec<(String, String, String)>> {
        let mut st = self.conn.prepare_cached(
            "SELECT l.src, b.id, b.title FROM board_links l JOIN notes b ON b.id = l.board
             WHERE l.dst = ?1 AND b.trashed_at IS NULL
             ORDER BY b.title, b.id",
        )?;
        let rows = st.query_map([dst], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The ids of every note outside the trash, of the kinds the note list
    /// shows (never a chat or a memory): the notes a link suggestion may
    /// name, read in one query.
    pub fn live_note_ids(&self) -> Result<HashSet<String>> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT id FROM notes WHERE trashed_at IS NULL AND {NOTES_ONLY}"
        ))?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every note linked with note `id` either way, by a link written in
    /// a note or by an arrow on a board outside the trash: the notes a
    /// link suggestion leaves out, since they are linked already.
    pub fn linked_either_way(&self, id: &str) -> Result<HashSet<String>> {
        let mut st = self.conn.prepare_cached(
            "SELECT dst FROM note_links WHERE src = ?1
             UNION SELECT src FROM note_links WHERE dst = ?1
             UNION SELECT l.dst FROM board_links l JOIN notes b ON b.id = l.board
                 WHERE l.src = ?1 AND b.trashed_at IS NULL
             UNION SELECT l.src FROM board_links l JOIN notes b ON b.id = l.board
                 WHERE l.dst = ?1 AND b.trashed_at IS NULL",
        )?;
        let rows = st.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The notes set aside as link suggestions for note `id` on this
    /// device ([`Store::dismiss_suggestion`]).
    pub fn dismissed_suggestions(&self, id: &str) -> Result<HashSet<String>> {
        let mut st = self
            .conn
            .prepare_cached("SELECT other FROM link_dismissals WHERE note = ?1")?;
        let rows = st.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Stops suggesting note `other` as a link for note `id` on this
    /// device; setting the same note aside twice changes nothing.
    pub fn dismiss_suggestion(&self, id: &str, other: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO link_dismissals (note, other) VALUES (?1, ?2)",
            [id, other],
        )?;
        Ok(())
    }

    /// Every link from one note to another, both outside the trash, as
    /// `(src, dst)` pairs, each pair once, a note's links to itself left
    /// out: the lines of the note graph (phase 18). A link to a note the
    /// vault does not hold (one shared by someone else) is left out too,
    /// as are links between kinds that are not notes.
    pub fn note_link_pairs(&self) -> Result<Vec<(String, String)>> {
        // Links written in notes, and links drawn on boards outside the
        // trash (arrows between cards, phase 18 deliverable 4b).
        let mut st = self.conn.prepare(concat!(
            "SELECT DISTINCT l.src, l.dst FROM (
                 SELECT src, dst FROM note_links
                 UNION ALL
                 SELECT a.src, a.dst FROM board_links a JOIN notes b ON b.id = a.board
                 WHERE b.trashed_at IS NULL
             ) l
             JOIN notes s ON s.id = l.src JOIN notes d ON d.id = l.dst
             WHERE l.src <> l.dst AND s.trashed_at IS NULL AND d.trashed_at IS NULL
               AND s.kind IN ",
            note_kinds!(),
            " AND d.kind IN ",
            note_kinds!(),
            " ORDER BY l.src, l.dst"
        ))?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Takes a note out of the word index and the passage vectors: the
    /// assistant's conversations and memories are never searched.
    pub fn unindex(&self, note_id: &str) -> Result<()> {
        self.drop_indexed_text(note_id)?;
        self.conn
            .execute("DELETE FROM note_passages WHERE note_id = ?1", [note_id])?;
        self.conn.execute(
            "DELETE FROM note_fingerprints WHERE note_id = ?1",
            [note_id],
        )?;
        self.conn
            .execute("DELETE FROM note_indexed WHERE note_id = ?1", [note_id])?;
        // Nor do they link anywhere.
        self.conn
            .execute("DELETE FROM note_links WHERE src = ?1", [note_id])?;
        Ok(())
    }

    /// Full-text search over titles and bodies (inside the encrypted file).
    /// Each word is matched as a prefix, so typing "quar" finds "quark",
    /// and a note must hold every word.
    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<(String, String)>> {
        self.search_scoped(query, limit, Guarded::Searched)
    }

    /// [`Store::search`], with the guarded notes treated as `guarded`
    /// says before the limit is taken.
    pub fn search_scoped(
        &self,
        query: &str,
        limit: u32,
        guarded: Guarded,
    ) -> Result<Vec<(String, String)>> {
        self.search_fts(&fts_query(query), limit, guarded)
    }

    /// The word lookup behind "Pergunte às notas": like [`Store::search`],
    /// but a note needs only some of the question's words (three letters
    /// or more), and the notes that hold more of them come first.
    pub fn search_question(
        &self,
        question: &str,
        limit: u32,
        guarded: Guarded,
    ) -> Result<Vec<(String, String)>> {
        self.search_fts(&fts_any(question), limit, guarded)
    }

    /// One FTS5 expression over titles and bodies, best first by bm25 (the
    /// title weighs four times the body), notes outside the trash only.
    /// bm25 takes one weight per column in the table's order, `note_id`
    /// (not indexed, so its weight is never used) first. A guarded note is
    /// searched, left out, or matched by its title alone as `guarded` says.
    /// Matched by its title, it is shown with no passage and not ranked by
    /// bm25, which weighs a match by the length of the whole row, body
    /// included: it comes after the notes searched in full (whose bm25 is
    /// always below zero), in title order, so neither its place nor its
    /// snippet tells anything of what is in it. Like a sealed envelope
    /// filed by the name on it, never by how heavy it is.
    ///
    /// The passage is cut only for the `limit` rows kept, after the ranking:
    /// cut for every match, a word found in all of 10,000 notes cost 10,000
    /// cuts to show 50, like photocopying a whole library to lend one shelf.
    /// `searched` marks the rows of the first branch, the ones that may show
    /// a passage; a guarded note found by its title never gets one, whatever
    /// its title is.
    fn search_fts(&self, fts: &str, limit: u32, guarded: Guarded) -> Result<Vec<(String, String)>> {
        if fts.is_empty() {
            return Ok(Vec::new());
        }
        let mut st = self.conn.prepare(concat!(
            guarded_folders!(),
            "SELECT top.id, CASE WHEN top.searched = 1 THEN (
                 SELECT snippet(notes_fts, 2, char(1), char(2), '…', 12)
                 FROM notes_fts WHERE notes_fts MATCH ?1 AND rowid = top.r
               ) ELSE '' END
             FROM (
               SELECT f.rowid AS r, f.note_id AS id,
                      bm25(notes_fts, 0.0, 4.0, 1.0) AS rank, '' AS title, 1 AS searched
               FROM notes_fts f JOIN notes n ON n.id = f.note_id
               WHERE notes_fts MATCH ?1 AND n.trashed_at IS NULL AND n.kind IN ",
            note_kinds!(),
            " AND (?3 = 0 OR NOT ",
            note_is_guarded!(),
            ")
               UNION ALL
               SELECT f.rowid, f.note_id, 0.0, n.title, 0
               FROM notes_fts f JOIN notes n ON n.id = f.note_id
               WHERE notes_fts MATCH ?4 AND ?3 = 1 AND n.trashed_at IS NULL AND n.kind IN ",
            note_kinds!(),
            " AND ",
            note_is_guarded!(),
            "
               ORDER BY rank, title, id LIMIT ?2
             ) AS top
             ORDER BY top.rank, top.title, top.id"
        ))?;
        let title = format!("title : ({fts})");
        let rows = st.query_map(params![fts, limit, guarded.code(), title], |r| {
            Ok((r.get(0)?, marked(r.get(1)?)))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The ids of the guarded notes, in the trash or not: for the searches
    /// by meaning, which rank vectors and not rows (phase 20, 8b2).
    pub fn guarded_note_ids(&self) -> Result<HashSet<String>> {
        let mut st = self.conn.prepare(concat!(
            guarded_folders!(),
            "SELECT n.id FROM notes n WHERE ",
            note_is_guarded!()
        ))?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The text notes outside the trash whose body holds the words of
    /// `phrase` one after another (case and accents aside, as the index
    /// reads them), all of them: the candidates for a note's
    /// unlinked mentions, which the caller then reads word for word. Only
    /// the text is searched (a note's heading is part of it), not the title
    /// column the list shows.
    pub fn text_notes_with_phrase(&self, phrase: &str) -> Result<Vec<String>> {
        let phrase = phrase.trim();
        if phrase.is_empty() {
            return Ok(Vec::new());
        }
        // The phrase goes in whole, quoted (a quote inside it doubled), so
        // the index's own tokenizer cuts it into words exactly as it cut the
        // notes' text.
        let fts = format!("body : \"{}\"", phrase.replace('"', "\"\""));
        let mut st = self.conn.prepare(
            "SELECT f.note_id FROM notes_fts f JOIN notes n ON n.id = f.note_id
             WHERE notes_fts MATCH ?1 AND n.trashed_at IS NULL AND n.kind = 'doc'",
        )?;
        let rows = st.query_map(params![fts], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ------------------------------------------------------- inside the PDFs

    /// Up to `limit` attached files of type `mime` (the PDFs, or since
    /// phase 20 the images), newest first, on notes outside the trash, that
    /// `model` has not read yet.
    pub fn file_semantic_pending(
        &self,
        mime: &str,
        model: &str,
        limit: u32,
    ) -> Result<Vec<String>> {
        let mut st = self.conn.prepare(concat!(
            "SELECT a.id FROM attachments a JOIN notes n ON n.id = a.note_id
             LEFT JOIN attachment_indexed s ON s.attachment_id = a.id AND s.model = ?1
             WHERE a.mime = ?3 AND n.trashed_at IS NULL
               AND n.kind IN ",
            note_kinds!(),
            " AND s.model IS NULL
             ORDER BY a.created_at DESC, a.id LIMIT ?2"
        ))?;
        let rows = st.query_map(params![model, limit, mime], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many of `ids` are attached files of type `mime`, on notes
    /// outside the trash, that `model` has still to read: the files set
    /// aside since the start that still wait, so one whose note went to
    /// the trash no longer counts.
    pub fn file_semantic_pending_among(
        &self,
        mime: &str,
        model: &str,
        ids: &[&str],
    ) -> Result<u64> {
        let mut st = self.conn.prepare(concat!(
            "SELECT EXISTS (SELECT 1 FROM attachments a JOIN notes n ON n.id = a.note_id
             LEFT JOIN attachment_indexed s ON s.attachment_id = a.id AND s.model = ?1
             WHERE a.id = ?3 AND a.mime = ?2 AND n.trashed_at IS NULL
               AND n.kind IN ",
            note_kinds!(),
            " AND s.model IS NULL)"
        ))?;
        let mut count = 0;
        for id in ids {
            if st.query_row(params![model, mime, id], |r| r.get::<_, bool>(0))? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Whether the vault still keeps attached file `attachment_id`.
    fn attachment_exists(&self, attachment_id: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM attachments WHERE id = ?1)",
            [attachment_id],
            |r| r.get(0),
        )?)
    }

    /// Replaces a PDF's passages for `model` (page, text, vector bytes) and
    /// marks it done for that model; a PDF with no text gets none and is
    /// done too. Other models keep theirs: a PDF never changes.
    /// Returns false, changing nothing, when the file was erased meanwhile.
    pub fn save_pdf_chunks(
        &mut self,
        attachment_id: &str,
        model: &str,
        chunks: &[(u32, String, Vec<u8>)],
    ) -> Result<bool> {
        self.transaction(|db| {
            if !db.attachment_exists(attachment_id)? {
                return Ok(false);
            }
            db.conn.execute(
                "DELETE FROM pdf_passages WHERE attachment_id = ?1 AND model = ?2",
                params![attachment_id, model],
            )?;
            let mut st = db.conn.prepare(
                "INSERT INTO pdf_passages (attachment_id, seq, page, model, text, vec)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for (seq, (page, text, vec)) in chunks.iter().enumerate() {
                st.execute(params![attachment_id, seq as i64, page, model, text, vec])?;
            }
            db.conn.execute(
                "INSERT OR IGNORE INTO attachment_indexed (attachment_id, model) VALUES (?1, ?2)",
                params![attachment_id, model],
            )?;
            Ok(true)
        })
    }

    /// Every PDF passage vector made by `model`, as (file id, its note's
    /// id, passage number, vector bytes). Trashed notes are filtered out by
    /// the caller.
    pub fn pdf_chunk_vectors(&self, model: &str) -> Result<Vec<PdfChunkVector>> {
        let mut st = self.conn.prepare(
            "SELECT c.attachment_id, a.note_id, c.seq, c.vec
             FROM pdf_passages c JOIN attachments a ON a.id = c.attachment_id
             WHERE c.model = ?1",
        )?;
        let rows = st.query_map([model], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One PDF passage as `model` cut it: (its page, its text).
    pub fn pdf_chunk(
        &self,
        attachment_id: &str,
        model: &str,
        seq: u32,
    ) -> Result<Option<(u32, String)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT page, text FROM pdf_passages
                 WHERE attachment_id = ?1 AND model = ?2 AND seq = ?3",
                params![attachment_id, model, seq],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// Every attached file of type `mime` the vault keeps (the PDFs, or
    /// the images), as (file id, note id, whether the note is in the trash).
    pub fn files_of(&self, mime: &str) -> Result<Vec<(String, String, bool)>> {
        let mut st = self.conn.prepare(concat!(
            "SELECT a.id, a.note_id, n.trashed_at IS NOT NULL OR n.kind NOT IN ",
            note_kinds!(),
            "
             FROM attachments a JOIN notes n ON n.id = a.note_id
             WHERE a.mime = ?1"
        ))?;
        let rows = st.query_map([mime], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Word search over the PDF passages of notes outside the trash, best
    /// first: (file id, note id, page, snippet with the words in [ ]).
    /// Each word is matched as a prefix, as in [`Store::search`].
    pub fn pdf_word_hits(
        &self,
        query: &str,
        limit: u32,
        guarded: Guarded,
    ) -> Result<Vec<(String, String, u32, String)>> {
        let fts = fts_query(query);
        if fts.is_empty() {
            return Ok(Vec::new());
        }
        // The best passage of each note first, then the limit on notes: a
        // limit on passages would let a few PDFs that repeat a common word
        // in every passage push every other note out.
        // A PDF has no title of its own to be found by: a guarded note's
        // PDFs are searched only when the guarded notes are.
        let mut st = self.conn.prepare(concat!(
            guarded_folders!(),
            ", m AS (
               SELECT c.attachment_id AS att, a.note_id AS note, c.page AS page,
                      snippet(pdf_fts, 0, char(1), char(2), '…', 12) AS snip,
                      bm25(pdf_fts) AS rank
               FROM pdf_fts f
               JOIN pdf_passages c ON c.id = f.rowid
               JOIN attachments a ON a.id = c.attachment_id
               JOIN notes n ON n.id = a.note_id
               WHERE pdf_fts MATCH ?1 AND n.trashed_at IS NULL AND n.kind IN ",
            note_kinds!(),
            " AND (?3 = 0 OR NOT ",
            note_is_guarded!(),
            ")
             ), best AS (
               SELECT att, note, page, snip, rank,
                      ROW_NUMBER() OVER (PARTITION BY note ORDER BY rank, att, page) AS k
               FROM m
             )
             SELECT att, note, page, snip FROM best WHERE k = 1 ORDER BY rank, note LIMIT ?2"
        ))?;
        let rows = st.query_map(params![fts, limit, guarded.code()], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, marked(r.get(3)?)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// (files of type `mime` indexed by `model`, files that should be),
    /// trash excluded.
    pub fn file_semantic_progress(&self, mime: &str, model: &str) -> Result<(u64, u64)> {
        Ok(self.conn.query_row(
            concat!(
                "SELECT COALESCE(SUM(s.model IS NOT NULL), 0), COUNT(*)
             FROM attachments a JOIN notes n ON n.id = a.note_id
             LEFT JOIN attachment_indexed s ON s.attachment_id = a.id AND s.model = ?1
             WHERE a.mime = ?2 AND n.trashed_at IS NULL
               AND n.kind IN ",
                note_kinds!()
            ),
            params![model, mime],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
        )?)
    }

    // ------------------------------------------------ the images, by meaning

    /// Stores the vector `model` made of image `attachment_id`, or none
    /// for a picture that would not read, and marks the image done for
    /// that model either way, so the indexer goes on to the next one.
    /// Returns false, changing nothing, when the image was erased meanwhile.
    pub fn save_image_vector(
        &mut self,
        attachment_id: &str,
        model: &str,
        vec: Option<&[u8]>,
    ) -> Result<bool> {
        self.transaction(|db| {
            if !db.attachment_exists(attachment_id)? {
                return Ok(false);
            }
            db.conn.execute(
                "DELETE FROM image_vectors WHERE attachment_id = ?1 AND model = ?2",
                params![attachment_id, model],
            )?;
            if let Some(vec) = vec {
                db.conn.execute(
                    "INSERT INTO image_vectors (attachment_id, model, vec) VALUES (?1, ?2, ?3)",
                    params![attachment_id, model, vec],
                )?;
            }
            db.conn.execute(
                "INSERT OR IGNORE INTO attachment_indexed (attachment_id, model) VALUES (?1, ?2)",
                params![attachment_id, model],
            )?;
            Ok(true)
        })
    }

    /// Every image vector made by `model`, as (image id, vector bytes).
    /// Trashed notes are filtered out by the caller.
    pub fn image_vectors(&self, model: &str) -> Result<Vec<(String, Vec<u8>)>> {
        let mut st = self
            .conn
            .prepare("SELECT attachment_id, vec FROM image_vectors WHERE model = ?1")?;
        let rows = st.query_map([model], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ------------------------------------------- the PDFs' figures, by meaning

    /// Stores the vectors `model` made of the figure pages of PDF
    /// `attachment_id`, as (page number, vector bytes), in place of any it
    /// made before, and marks the PDF's figures done for that model, also
    /// with no pages (a PDF with no figure). Returns false, changing
    /// nothing, when the PDF was erased meanwhile.
    pub fn save_figure_vectors(
        &mut self,
        attachment_id: &str,
        model: &str,
        pages: &[(u32, Vec<u8>)],
    ) -> Result<bool> {
        self.transaction(|db| {
            if !db.attachment_exists(attachment_id)? {
                return Ok(false);
            }
            db.conn.execute(
                "DELETE FROM pdf_figure_vectors WHERE attachment_id = ?1 AND model = ?2",
                params![attachment_id, model],
            )?;
            let mut insert = db.conn.prepare(
                "INSERT OR REPLACE INTO pdf_figure_vectors (attachment_id, model, page, vec)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (page, vec) in pages {
                insert.execute(params![attachment_id, model, page, vec])?;
            }
            db.conn.execute(
                "INSERT OR IGNORE INTO attachment_indexed (attachment_id, model) VALUES (?1, ?2)",
                params![attachment_id, model],
            )?;
            Ok(true)
        })
    }

    /// Every figure vector made by `model`, as (PDF id, page, vector
    /// bytes). Trashed notes are filtered out by the caller.
    pub fn figure_vectors(&self, model: &str) -> Result<Vec<(String, u32, Vec<u8>)>> {
        let mut st = self
            .conn
            .prepare("SELECT attachment_id, page, vec FROM pdf_figure_vectors WHERE model = ?1")?;
        let rows = st.query_map([model], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many PDF passages the word index holds, for tests that check an
    /// erased file leaves none of its words behind.
    pub fn pdf_word_rows(&self) -> Result<u64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM pdf_fts_docsize", [], |r| {
                r.get::<_, i64>(0)
            })? as u64)
    }

    // --------------------------------------------------------------- meetings

    /// Seals the meetings written before migration 27, each with keys of
    /// its own, all in one transaction: its kept sound, its transcript and
    /// the names given to its speakers. A meeting whose sound is not kept
    /// gets an erased sound key. Run when the vault opens; one already
    /// sealed is left alone, so it runs once.
    fn seal_plain_meetings(&mut self) -> Result<()> {
        // Read inside the transaction, which takes the write lock first:
        // another copy of the app sealing the same vault at once either
        // waits or finds nothing left, and nothing is sealed twice.
        self.transaction(|db| {
            let plain = db.ids(
                "SELECT id FROM meetings WHERE sound_key IS NULL OR text_key IS NULL ORDER BY id",
            )?;
            for id in &plain {
                db.seal_plain_meeting(id)?;
            }
            Ok(())
        })
    }

    /// [`Store::seal_plain_meetings`] for meeting `id`, inside its
    /// transaction: each piece, line and name read as written and written
    /// back sealed, then the keys set.
    fn seal_plain_meeting(&self, id: &str) -> Result<()> {
        let keep: bool =
            self.conn
                .query_row("SELECT keep FROM meetings WHERE id = ?1", [id], |r| {
                    r.get(0)
                })?;
        let sound = if keep {
            PartKey::Live(new_part_key()?)
        } else {
            PartKey::Erased
        };
        let text = PartKey::Live(new_part_key()?);
        // A sound no longer kept has no key to go under: a piece of it
        // still here goes now, as the clean-up would have taken it.
        let places: Vec<(u8, u32)> = if matches!(sound, PartKey::Live(_)) {
            let mut pieces = self
                .conn
                .prepare("SELECT source, seq FROM meeting_sound WHERE meeting_id = ?1")?;
            pieces
                .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?
        } else {
            self.conn
                .execute("DELETE FROM meeting_sound WHERE meeting_id = ?1", [id])?;
            Vec::new()
        };
        for (source, seq) in places {
            let pcm = zeroize::Zeroizing::new(self.conn.query_row(
                "SELECT pcm FROM meeting_sound
                 WHERE meeting_id = ?1 AND source = ?2 AND seq = ?3",
                params![id, source, seq],
                |r| r.get::<_, Vec<u8>>(0),
            )?);
            let sealed = sound.seal_value(&sound_aad(id, source, seq), &pcm)?;
            self.conn.execute(
                "UPDATE meeting_sound SET pcm = ?4
                 WHERE meeting_id = ?1 AND source = ?2 AND seq = ?3",
                params![id, source, seq, sealed],
            )?;
        }
        // Numbered in the order the meeting reads them.
        let mut st = self.conn.prepare(
            "SELECT rowid, source, speaker, start_ms, end_ms, text FROM meeting_lines
             WHERE meeting_id = ?1 ORDER BY start_ms, source, rowid",
        )?;
        let lines: Vec<(i64, MeetingLineRow)> = st
            .query_map([id], |r| {
                Ok((
                    r.get(0)?,
                    MeetingLineRow {
                        source: r.get(1)?,
                        speaker: r.get(2)?,
                        start_ms: r.get::<_, i64>(3)? as u64,
                        end_ms: r.get::<_, i64>(4)? as u64,
                        text: r.get(5)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        for (n, (rowid, line)) in (1..).zip(&lines) {
            self.conn.execute(
                "UPDATE meeting_lines SET text = ?2, n = ?3 WHERE rowid = ?1",
                params![
                    rowid,
                    text.seal_value(&line_aad(id, n, line), line.text.as_bytes())?,
                    n
                ],
            )?;
        }
        let mut names = self
            .conn
            .prepare("SELECT source, speaker FROM meeting_speakers WHERE meeting_id = ?1")?;
        let who: Vec<(u8, u8)> = names
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (source, speaker) in who {
            let aad = name_aad(id, source, speaker);
            let name = zeroize::Zeroizing::new(self.conn.query_row(
                "SELECT name FROM meeting_speakers
                 WHERE meeting_id = ?1 AND source = ?2 AND speaker = ?3",
                params![id, source, speaker],
                |r| r.get::<_, String>(0),
            )?);
            self.conn.execute(
                "UPDATE meeting_speakers SET name = ?4
                 WHERE meeting_id = ?1 AND source = ?2 AND speaker = ?3",
                params![id, source, speaker, text.seal_value(&aad, name.as_bytes())?],
            )?;
        }
        self.conn.execute(
            "UPDATE meetings SET sound_key = ?2, text_key = ?3 WHERE id = ?1",
            params![id, sound.column(), text.column()],
        )?;
        Ok(())
    }

    /// Writes down a new meeting as it starts. Its `kept`, `lines`,
    /// `transcript_missing` and `ended_at` are ignored: a meeting starts
    /// with none of them.
    pub fn meeting_begin(&mut self, m: &MeetingRow) -> Result<()> {
        // Its own keys from the start (see migration 27); a sound that is
        // not kept gets none, as one already erased.
        let sound_key = if m.keep { Some(new_part_key()?) } else { None };
        let text_key = new_part_key()?;
        self.conn.execute(
            "INSERT INTO meetings
             (id, started_at, ended_at, rate, sources, consent, keep, delete_after,
              sound_key, text_key, text_delete_after)
             VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                m.id,
                m.started_at,
                m.rate,
                m.sources,
                m.consent,
                m.keep,
                m.delete_after,
                sound_key.as_ref().map_or(&[][..], |k| &k.expose()[..]),
                &text_key.expose()[..],
                m.text_delete_after,
            ],
        )?;
        Ok(())
    }

    /// The key to write meeting `id`'s transcript with; none when the
    /// meeting is gone or its transcript's time ran out, which takes
    /// nothing more.
    fn text_key_to_write(&self, id: &str) -> Result<Option<PartKey>> {
        Ok(self
            .meeting_key(id, MeetingPart::Text)?
            .filter(|k| matches!(k, PartKey::Live(_))))
    }

    /// The key to read meeting `id`'s transcript with; none when the
    /// meeting is gone or its transcript's time ran out, which leaves
    /// nothing to read.
    fn text_key_to_read(&self, id: &str) -> Result<Option<PartKey>> {
        Ok(self
            .meeting_key(id, MeetingPart::Text)?
            .filter(|k| !matches!(k, PartKey::Erased)))
    }

    /// The key of `part` of meeting `id`; none when the meeting is gone.
    fn meeting_key(&self, id: &str, part: MeetingPart) -> Result<Option<PartKey>> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {} FROM meetings WHERE id = ?1",
            part.column()
        ))?;
        let mut rows = st.query([id])?;
        let Some(r) = rows.next()? else {
            return Ok(None);
        };
        Ok(Some(PartKey::read(r.get_ref(0)?)?))
    }

    /// Keeps piece `seq` of `source`'s sound (16-bit little-endian
    /// samples). Returns false, keeping nothing, when the meeting is gone
    /// or its sound is not being kept: a piece that arrives after the
    /// person deleted the meeting, or after its time ran out, is dropped.
    pub fn meeting_sound_put(
        &mut self,
        id: &str,
        source: u8,
        seq: u32,
        pcm: &[u8],
    ) -> Result<bool> {
        // Only a meeting still keeping its sound has a live sound key; a
        // meeting gone, discarding or erased keeps nothing.
        let Some(key @ PartKey::Live(_)) = self.meeting_key(id, MeetingPart::Sound)? else {
            return Ok(false);
        };
        let sealed = key.seal_value(&sound_aad(id, source, seq), pcm)?;
        let n = self.conn.execute(
            "INSERT INTO meeting_sound (meeting_id, source, seq, pcm, samples)
             SELECT ?1, ?2, ?3, ?4, ?5 WHERE EXISTS
                 (SELECT 1 FROM meetings WHERE id = ?1 AND keep = 1)",
            params![id, source, seq, sealed, (pcm.len() / 2) as i64],
        )?;
        Ok(n == 1)
    }

    /// Marks the meeting stopped at `ended_at`, with its sound kept until
    /// `delete_after` (ignored when the sound is not kept) and its
    /// transcript until `text_delete_after` (ignored once it went). Returns
    /// false when the meeting is gone.
    pub fn meeting_end(
        &mut self,
        id: &str,
        ended_at: i64,
        delete_after: Option<i64>,
        text_delete_after: Option<i64>,
    ) -> Result<bool> {
        // Its transcript, if any, is settled with the end: whatever it
        // lost was marked before this.
        let n = self.conn.execute(
            "UPDATE meetings SET ended_at = ?2, transcript_pending = 0,
                 delete_after = CASE WHEN keep = 1 THEN ?3 ELSE delete_after END,
                 text_delete_after = CASE WHEN length(text_key) > 0
                     THEN ?4 ELSE text_delete_after END
             WHERE id = ?1",
            params![id, ended_at, delete_after, text_delete_after],
        )?;
        Ok(n == 1)
    }

    /// Every meeting, newest first, with how much of its sound is kept.
    pub fn meetings(&self) -> Result<Vec<MeetingRow>> {
        self.meetings_where("1", [])
    }

    /// The meeting `id`, if it is still here.
    pub fn meeting(&self, id: &str) -> Result<Option<MeetingRow>> {
        Ok(self.meetings_where("m.id = ?1", [id])?.pop())
    }

    /// The meetings that match `filter` (a condition on `m`), newest first.
    fn meetings_where<P: rusqlite::Params>(&self, filter: &str, p: P) -> Result<Vec<MeetingRow>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT m.id, m.started_at, m.ended_at, m.rate, m.sources, m.consent, m.keep,
                    m.delete_after,
                    (SELECT COALESCE(SUM(samples), 0) FROM meeting_sound
                     WHERE meeting_id = m.id AND source = 0),
                    (SELECT COALESCE(SUM(samples), 0) FROM meeting_sound
                     WHERE meeting_id = m.id AND source = 1),
                    (SELECT COUNT(*) FROM meeting_lines WHERE meeting_id = m.id),
                    m.transcript_missing, m.text_delete_after,
                    m.text_key IS NULL OR length(m.text_key) > 0
             FROM meetings m WHERE {filter} ORDER BY m.started_at DESC, m.id"
        ))?;
        let rows = st.query_map(p, |r| {
            Ok(MeetingRow {
                id: r.get(0)?,
                started_at: r.get(1)?,
                ended_at: r.get(2)?,
                rate: r.get(3)?,
                sources: r.get(4)?,
                consent: r.get(5)?,
                keep: r.get(6)?,
                delete_after: r.get(7)?,
                kept: [r.get::<_, i64>(8)? as u64, r.get::<_, i64>(9)? as u64],
                lines: r.get::<_, i64>(10)? as u64,
                transcript_missing: r.get(11)?,
                text_delete_after: r.get(12)?,
                text_kept: r.get(13)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The first piece of `source`'s kept sound for meeting `id` numbered
    /// `from` or later, with its number, in a buffer wiped when dropped;
    /// none after the last. Read piece by piece, so a long meeting is
    /// never all in memory at once.
    pub fn meeting_sound_next(
        &self,
        id: &str,
        source: u8,
        from: u32,
    ) -> Result<Option<(u32, zeroize::Zeroizing<Vec<u8>>)>> {
        let mut st = self.conn.prepare_cached(
            "SELECT seq, pcm FROM meeting_sound
             WHERE meeting_id = ?1 AND source = ?2 AND seq >= ?3 ORDER BY seq LIMIT 1",
        )?;
        let mut rows = st.query(params![id, source, from])?;
        let Some(r) = rows.next()? else {
            return Ok(None);
        };
        let seq: u32 = r.get(0)?;
        let Some(key) = self.meeting_key(id, MeetingPart::Sound)? else {
            return Ok(None);
        };
        let pcm = key.open_value(&sound_aad(id, source, seq), r.get_ref(1)?)?;
        Ok(Some((seq, pcm)))
    }

    /// Adds `lines` to meeting `id`'s transcript, all or none. Returns
    /// false, writing nothing, when the meeting is gone or its transcript's
    /// time ran out: lines heard after the person deleted it are dropped.
    pub fn meeting_lines_put(&mut self, id: &str, lines: &[MeetingLineRow]) -> Result<bool> {
        self.transaction(|db| {
            let Some(key) = db.text_key_to_write(id)? else {
                return Ok(false);
            };
            // Numbered after the meeting's last line, inside the same
            // transaction, so no two lines share a number.
            let mut n: i64 = db.conn.query_row(
                "SELECT COALESCE(MAX(n), 0) FROM meeting_lines WHERE meeting_id = ?1",
                [id],
                |r| r.get(0),
            )?;
            let mut st = db.conn.prepare_cached(
                "INSERT INTO meeting_lines (meeting_id, source, speaker, start_ms, end_ms, text, n)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for l in lines {
                n += 1;
                let text = key.seal_value(&line_aad(id, n, l), l.text.as_bytes())?;
                st.execute(params![
                    id,
                    l.source,
                    l.speaker,
                    l.start_ms as i64,
                    l.end_ms as i64,
                    text,
                    n
                ])?;
            }
            Ok(true)
        })
    }

    /// Marks meeting `id` as being transcribed until it ends, so a meeting
    /// the app never got to stop is closed later with its transcript marked
    /// as missing lines. Returns false when the meeting is gone.
    pub fn meeting_transcript_pending(&mut self, id: &str) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE meetings SET transcript_pending = 1 WHERE id = ?1",
            [id],
        )?;
        Ok(n == 1)
    }

    /// Marks meeting `id`'s transcript as missing lines. Returns false when
    /// the meeting is gone.
    pub fn meeting_transcript_missing(&mut self, id: &str) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE meetings SET transcript_missing = 1 WHERE id = ?1",
            [id],
        )?;
        Ok(n == 1)
    }

    /// Meeting `id`'s transcript in the order it was said: by time, the
    /// microphone first when two lines start together.
    pub fn meeting_lines(&self, id: &str) -> Result<Vec<MeetingLineRow>> {
        let Some(key) = self.text_key_to_read(id)? else {
            return Ok(Vec::new());
        };
        let mut st = self.conn.prepare(
            "SELECT source, speaker, start_ms, end_ms, text, n FROM meeting_lines
             WHERE meeting_id = ?1 ORDER BY start_ms, source, n",
        )?;
        let mut rows = st.query([id])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let mut line = MeetingLineRow {
                source: r.get(0)?,
                speaker: r.get(1)?,
                start_ms: r.get::<_, i64>(2)? as u64,
                end_ms: r.get::<_, i64>(3)? as u64,
                text: String::new(),
            };
            line.text = key.open_text(&line_aad(id, r.get(5)?, &line), r.get_ref(4)?)?;
            out.push(line);
        }
        Ok(out)
    }

    /// Names `speaker` of `source` in meeting `id` (0 for the source as a
    /// whole); none, or an empty name, takes the name away. Returns false
    /// when the meeting is gone or its transcript's time ran out.
    pub fn meeting_speaker_set(
        &mut self,
        id: &str,
        source: u8,
        speaker: u8,
        name: Option<&str>,
    ) -> Result<bool> {
        self.transaction(|db| {
            let Some(key) = db.text_key_to_write(id)? else {
                return Ok(false);
            };
            match name.filter(|n| !n.is_empty()) {
                Some(n) => db.conn.execute(
                    "INSERT INTO meeting_speakers (meeting_id, source, speaker, name)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(meeting_id, source, speaker) DO UPDATE SET name = ?4",
                    params![
                        id,
                        source,
                        speaker,
                        key.seal_value(&name_aad(id, source, speaker), n.as_bytes())?
                    ],
                )?,
                None => db.conn.execute(
                    "DELETE FROM meeting_speakers
                     WHERE meeting_id = ?1 AND source = ?2 AND speaker = ?3",
                    params![id, source, speaker],
                )?,
            };
            Ok(true)
        })
    }

    /// The names the person gave the speakers of meeting `id`, by source
    /// and speaker. Each name is in a row that wipes it from the moment it
    /// is read.
    pub fn meeting_speakers(&self, id: &str) -> Result<Vec<MeetingSpeakerRow>> {
        let Some(key) = self.text_key_to_read(id)? else {
            return Ok(Vec::new());
        };
        let mut st = self.conn.prepare(
            "SELECT source, speaker, name FROM meeting_speakers WHERE meeting_id = ?1
             ORDER BY source, speaker",
        )?;
        let mut rows = st.query([id])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let mut row = MeetingSpeakerRow {
                source: r.get(0)?,
                speaker: r.get(1)?,
                name: String::new(),
            };
            row.name = key.open_text(&name_aad(id, row.source, row.speaker), r.get_ref(2)?)?;
            out.push(row);
        }
        Ok(out)
    }

    /// Erases meeting `id` and all of its sound. Returns false when it was
    /// already gone.
    pub fn meeting_delete(&mut self, id: &str) -> Result<bool> {
        // With `secure_delete` the row, its keys among it, is written over
        // with zeros as it goes; its sealed pieces go with it.
        let gone = self
            .conn
            .execute("DELETE FROM meetings WHERE id = ?1", [id])?
            == 1;
        if gone || self.wal_owed {
            self.forget_old_pages();
        }
        Ok(gone)
    }

    /// Empties the write-ahead log into the database and cuts it to
    /// nothing, so the pages a deletion replaced (a meeting's keys, for
    /// one) are not left in it. A reader holding the log open makes SQLite
    /// answer "busy" instead of failing: the cut is then owed
    /// (`wal_owed`) and [`Store::meetings_tidy`] tries again on each round
    /// until it is done. Meanwhile the copies in the log are still sealed
    /// with the vault's key.
    fn forget_old_pages(&mut self) {
        // The answer is one row: busy (1 when cut short), pages in the log,
        // pages moved into the database.
        let busy = self
            .conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                r.get::<_, i64>(0)
            });
        self.wal_owed = !matches!(busy, Ok(0));
    }

    /// Housekeeping, run every minute while the vault is open and around
    /// each recording: closes the meetings left open by an app that stopped
    /// mid-recording, other than `recording`, at the end of what they kept,
    /// the sound or the last line written, whichever goes later (their
    /// deadlines moved to count from there), then erases the kept
    /// sound and the transcripts whose time ran out by `now` (the meeting
    /// stays, as the record that it happened and who agreed). The meeting
    /// being recorded is left alone. Returns how many parts went: a meeting
    /// that lost both its sound and its transcript counts twice.
    pub fn meetings_tidy(&mut self, now: i64, recording: Option<&str>) -> Result<u64> {
        // How long a meeting left open is known to have lasted, in
        // milliseconds: its longest source of kept sound or, when the sound
        // was not kept (or lost pieces), the end of its last written line.
        // Without the lines, a transcript whose sound was discarded would
        // count its days from the start and could go before its time.
        const LENGTH_MS: &str = "MAX(
            COALESCE((SELECT MAX(s) FROM (SELECT SUM(samples) * 1000 / meetings.rate AS s
                FROM meeting_sound WHERE meeting_id = meetings.id GROUP BY source)), 0),
            COALESCE((SELECT MAX(end_ms) FROM meeting_lines
                WHERE meeting_id = meetings.id), 0))";
        let lost = self.transaction(|db| {
            // Closed first, at the end of the sound it kept, with the
            // deadline moved to count from that end as a stop would have:
            // the days promised are counted from the end of the meeting,
            // also for one the app never got to stop. A transcript still
            // pending lost the pieces heard but not yet written, so it is
            // marked incomplete.
            db.conn.execute(
                &format!(
                    "UPDATE meetings SET ended_at = started_at + {LENGTH_MS},
                         delete_after = CASE WHEN keep = 1
                             THEN delete_after + {LENGTH_MS} ELSE delete_after END,
                         text_delete_after = text_delete_after + {LENGTH_MS},
                         transcript_missing = MAX(transcript_missing, transcript_pending),
                         transcript_pending = 0
                     WHERE ended_at IS NULL AND id IS NOT ?1"
                ),
                params![recording],
            )?;
            // The meeting being recorded is never cut; its deadline is
            // days away anyway.
            db.conn.execute(
                "DELETE FROM meeting_sound WHERE meeting_id IN
                     (SELECT id FROM meetings
                      WHERE keep = 1 AND delete_after <= ?1 AND id IS NOT ?2)",
                params![now, recording],
            )?;
            // The key goes with the sound: whatever an old page still
            // holds of it can no longer be read.
            let lost = db.conn.execute(
                "UPDATE meetings SET keep = 0, sound_key = X''
                 WHERE keep = 1 AND delete_after <= ?1 AND id IS NOT ?2",
                params![now, recording],
            )?;
            // The transcript and the names given to its speakers go the
            // same way when their own time ran out, key and all.
            const TEXT_DUE: &str = "length(text_key) > 0 AND text_delete_after <= ?1
                 AND id IS NOT ?2";
            for table in ["meeting_lines", "meeting_speakers"] {
                db.conn.execute(
                    &format!(
                        "DELETE FROM {table} WHERE meeting_id IN
                             (SELECT id FROM meetings WHERE {TEXT_DUE})"
                    ),
                    params![now, recording],
                )?;
            }
            let lost_text = db.conn.execute(
                &format!("UPDATE meetings SET text_key = X'' WHERE {TEXT_DUE}"),
                params![now, recording],
            )?;
            Ok((lost + lost_text) as u64)
        })?;
        // A cut a reader held up before is tried again here, every round.
        if lost > 0 || self.wal_owed {
            self.forget_old_pages();
        }
        Ok(lost)
    }

    // -------------------------------------------------------------- key/value

    /// Writes a key/value setting, replacing any value it had.
    pub fn set_meta(&self, key: &str, value: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, value],
        )?;
        Ok(())
    }

    /// A setting written by [`Store::raise_meta_u32`] or
    /// [`Store::lower_meta_u32`], as a number (`None` when unset or not four
    /// bytes long, which both overwrite).
    pub fn meta_u32(&self, key: &str) -> Result<Option<u32>> {
        Ok(self
            .meta(key)?
            .and_then(|b| <[u8; 4]>::try_from(b.as_slice()).ok())
            .map(u32::from_be_bytes))
    }

    /// Raises a counter kept as four big-endian bytes, never lowering it,
    /// in one statement: the read, the comparison and the write cannot be
    /// split by another writer. Blobs of the same length compare byte by
    /// byte, which for big-endian numbers is numeric order; a value of any
    /// other length is not a counter and is replaced.
    pub fn raise_meta_u32(&self, key: &str, value: u32) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE \
             SET value = excluded.value \
             WHERE length(meta.value) <> 4 OR meta.value < excluded.value",
            params![key, value.to_be_bytes().as_slice()],
        )?;
        Ok(())
    }

    /// Lowers a mark kept as four big-endian bytes, never raising it: the
    /// opposite of [`Store::raise_meta_u32`], for a boundary that must keep
    /// the earliest version it was set to. Zero means unset and is never
    /// written (a no-op); an unset mark, a zero one or a value of another
    /// length takes `value`. One statement, like `raise_meta_u32`.
    pub fn lower_meta_u32(&self, key: &str, value: u32) -> Result<()> {
        if value == 0 {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE \
             SET value = excluded.value \
             WHERE length(meta.value) <> 4 OR meta.value = x'00000000' \
             OR meta.value > excluded.value",
            params![key, value.to_be_bytes().as_slice()],
        )?;
        Ok(())
    }

    /// Every key/value setting whose key starts with `prefix`, in key
    /// order. `%`, `_` and `\\` in the prefix are matched as themselves.
    pub fn meta_prefixed(&self, prefix: &str) -> Result<Vec<(String, Vec<u8>)>> {
        let escaped = prefix
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let mut stmt = self
            .conn
            .prepare("SELECT key, value FROM meta WHERE key LIKE ?1 ESCAPE '\\' ORDER BY key")?;
        let rows = stmt.query_map([format!("{escaped}%")], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Removes a key/value setting, if there is one.
    pub fn delete_meta(&self, key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM meta WHERE key = ?1", [key])?;
        Ok(())
    }

    /// Forgets everything tied to one sync server (cursors, its name, what
    /// was uploaded, which key epochs it stored), for when the vault moves
    /// to another server: nothing the old server confirmed counts there.
    /// The mark that a queued key epoch announces a key already held stays
    /// while that epoch is queued: it goes to the next server as it is, and
    /// a refusal there must not throw the key away. This relies on the
    /// mark's value being the epoch's outbox id exactly as `outbox.id`
    /// stores it; the Ack and a refusal delete the mark on the normal path,
    /// and a mark left behind is removed here once its id has left the
    /// outbox. Copies of listed files queued for the old server go too: the
    /// move seals them again for the new one. So do the sending pauses kept
    /// for a full account (`sync_quota_pauses`): they were about the old
    /// account, and the account that replaces it (on this server or
    /// another) must not wait on the old one's space or day. Every file
    /// kept here owes the new server a settle once its pieces are there
    /// (protocol 13); a copy owes its own when it is queued again. What the
    /// old server confirmed that a backup of it would lose (`restore_done:`)
    /// and what is owed again to it after one (`restore_owed:`, v0.9.67)
    /// go as well: a new server never held any of it. So do the log
    /// positions of the notes' newest key epochs (`epoch_logged:`): a new
    /// server, or one back from a backup, numbers its log again. And the other devices the old server
    /// listed (`sync_known_devices`): a new server lists its own.
    pub fn clear_sync_state(&self) -> Result<()> {
        self.conn.execute_batch(
            "DELETE FROM sync_cursors;
             DELETE FROM meta WHERE key IN ('sync_server_name', 'sync_log_generation', 'header_uploaded', 'header_superseded', 'pending_revokes', 'sync_quota_pauses', 'sync_known_devices');
             DELETE FROM meta WHERE key LIKE 'epoch\\_seen:%' ESCAPE '\\';
             DELETE FROM meta WHERE key LIKE 'epoch\\_read:%' ESCAPE '\\';
             DELETE FROM meta WHERE key LIKE 'epoch\\_turned\\_back:%' ESCAPE '\\';
             DELETE FROM meta WHERE key LIKE 'epoch\\_awaits\\_share:%' ESCAPE '\\';
             DELETE FROM meta WHERE key LIKE 'epoch\\_logged:%' ESCAPE '\\';
             DELETE FROM meta WHERE key LIKE 'upload\\_interrupted:%' ESCAPE '\\';
             DELETE FROM meta WHERE key LIKE 'restore\\_done:%' ESCAPE '\\';
             DELETE FROM meta WHERE key LIKE 'restore\\_owed:%' ESCAPE '\\';
             DELETE FROM meta WHERE key LIKE 'epoch\\_reused:%' ESCAPE '\\'
                 AND value NOT IN (SELECT id FROM outbox);
             UPDATE attachment_pieces SET pushed = 0;
             DELETE FROM attachment_copies;
             DELETE FROM attachment_inbox;
             DELETE FROM attachment_unsettled;
             INSERT INTO attachment_unsettled (attachment_id) SELECT id FROM attachments;",
        )?;
        Ok(())
    }

    /// Every note id, trashed ones included.
    pub fn all_note_ids(&self) -> Result<Vec<String>> {
        self.ids("SELECT id FROM notes ORDER BY id")
    }

    /// The ids of every note of kind `kind`, in the trash too, in id order.
    pub fn note_ids_of_kind(&self, kind: NoteKind) -> Result<Vec<String>> {
        let mut st = self
            .conn
            .prepare("SELECT id FROM notes WHERE kind = ?1 ORDER BY id")?;
        let rows = st.query_map([kind.as_str()], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The value of a key/value setting, if set.
    pub fn meta(&self, key: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }
}

/// The key/value setting that marks a file's upload as left unfinished
/// (see [`Store::mark_upload_interrupted`]).
fn upload_interrupted_key(attachment_id: &str) -> String {
    format!("upload_interrupted:{attachment_id}")
}

/// A note's columns, the last one whether it is guarded (its own mark or a
/// guarded folder's). A note in no folder is tested apart: `NULL IN (...)`
/// is `NULL`, not false, and would not read as a bool. Every `WHERE` and
/// `ORDER BY` is added after it.
const NOTE_SELECT: &str = concat!(
    guarded_folders!(),
    "SELECT id, folder_id, kind, title, excerpt, pinned, created_at, updated_at, trashed_at, key_version, sensitive, ",
    "(sensitive = 1 OR (folder_id IS NOT NULL AND folder_id IN guarded_folders)) FROM notes"
);
const NOTE_ORDER: &str = "ORDER BY pinned DESC, updated_at DESC";
/// Leaves out the assistant's conversations, memories and task list.
const NOTES_ONLY: &str = concat!("kind IN ", note_kinds!());

/// A note row read in the column order of `NOTE_SELECT`; an unknown kind (from a newer
/// version) reads as a text note.
fn note_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<NoteRow> {
    Ok(NoteRow {
        id: r.get(0)?,
        folder_id: r.get(1)?,
        kind: NoteKind::parse(&r.get::<_, String>(2)?),
        title: r.get(3)?,
        excerpt: r.get(4)?,
        pinned: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
        trashed_at: r.get(8)?,
        key_version: r.get(9)?,
        sensitive: r.get(10)?,
        guarded: r.get(11)?,
    })
}

/// A typed query as FTS5 terms, one per word: each word kept to its
/// letters and digits and matched as a prefix, so typing "quar" finds
/// "quark".
fn fts_terms(query: &str) -> impl Iterator<Item = (usize, String)> + '_ {
    // A typed word with punctuation inside ("COVID-19", "IL-6") was
    // indexed as several tokens, so it becomes a phrase of them, the last
    // one a prefix: "covid 19"*. A PDF's word broken across two lines
    // ("follow-" then "up") was joined when it was read, so the parts run
    // together are tried too: ("follow up"* OR "followup"*). Each term
    // comes with its letter count, for the caller that skips short words.
    query
        .split_whitespace()
        .map(|w| {
            w.split(|c: char| !is_token_char(c))
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|parts| !parts.is_empty())
        .map(|parts| {
            // Letters and digits only: an accent typed as its own mark
            // ("pe\u{301}") stays in the term but is not a letter, so "pé"
            // counts two either way.
            let letters = parts
                .iter()
                .flat_map(|p| p.chars())
                .filter(|c| c.is_alphanumeric())
                .count();
            let term = match parts.as_slice() {
                [one] => format!("\"{one}\"*"),
                _ => format!("(\"{}\"* OR \"{}\"*)", parts.join(" "), parts.concat()),
            };
            (letters, term)
        })
}

/// What the search bar asks: every word must be in the note.
fn fts_query(query: &str) -> String {
    fts_terms(query)
        .map(|(_, t)| t)
        .collect::<Vec<_>>()
        // FTS5 takes no bare space before a group in brackets.
        .join(" AND ")
}

/// What a question asks: any of its words of three letters or more, the
/// notes that hold more of them (and rarer ones) ranked first by bm25. A
/// question is a sentence, not a list of keywords: "Quantos ovos vão na
/// massa do bolo?" names words ("quantos", "massa") the recipe never uses,
/// so asking for all of them finds nothing.
fn fts_any(query: &str) -> String {
    let mut seen = HashSet::new();
    fts_terms(query)
        .filter(|(letters, t)| *letters >= 3 && seen.insert(t.to_lowercase()))
        .map(|(_, t)| t)
        .collect::<Vec<_>>()
        .join(" OR ")
}

/// Whether the index's tokenizer (unicode61, remove_diacritics 2) keeps
/// `c` inside a word: letters and digits, and the combining accents it
/// strips, so an accent typed as a separate mark ("se\u{301}rico") stays
/// part of its word, as it does in the index. The list is the one SQLite
/// folds; other combining marks split a word there too.
fn is_token_char(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(
            c as u32,
            0x300..=0x304
                | 0x306..=0x30C
                | 0x30F
                | 0x311
                | 0x31B
                | 0x323..=0x328
                | 0x32D..=0x32E
                | 0x330..=0x331
        )
}

/// A snippet with the matched words between [ and ]. The text's own
/// brackets (a citation's "[12]", a link's "[text](url)") become round
/// ones first, so the screen never takes them for a match.
fn marked(snippet: String) -> String {
    snippet
        .chars()
        .map(|c| match c {
            '[' => '(',
            ']' => ')',
            '\u{1}' => '[',
            '\u{2}' => ']',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A question keeps its words of three letters or more, each once,
    /// any of them enough; the search bar still needs every word.
    #[test]
    fn a_question_asks_for_any_word_the_search_bar_for_all() {
        assert_eq!(
            fts_any("Quantos ovos vão na massa do bolo? Ovos!"),
            r#""Quantos"* OR "ovos"* OR "vão"* OR "massa"* OR "bolo"*"#
        );
        assert_eq!(fts_any("e o a de"), "");
        // "pé" two letters whether its accent is one character or two.
        assert_eq!(fts_any("pé"), "");
        assert_eq!(fts_any("pe\u{301}"), "");
        assert_eq!(fts_any("café"), r#""café"*"#);
        assert_eq!(fts_any("cafe\u{301}"), "\"cafe\u{301}\"*");
        assert_eq!(
            fts_any("IL-6 no sangue"),
            r#"("IL 6"* OR "IL6"*) OR "sangue"*"#
        );
        assert_eq!(fts_query("ovos bolo"), r#""ovos"* AND "bolo"*"#);
    }

    /// A start-up that failed is not kept: the next opening tries again
    /// and, once it works, it is kept and never tried again.
    #[test]
    fn a_start_up_that_failed_is_tried_again() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let ready = std::sync::OnceLock::new();
        let trying = std::sync::Mutex::new(());
        let calls = AtomicU32::new(0);
        let failing = || {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(StoreError::Invalid("not yet".into()))
        };
        let err = ready_with(&ready, &trying, 3, failing).unwrap_err();
        assert!(err.to_string().contains("not yet"), "{err}");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert!(ready_with(&ready, &trying, 3, failing).is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 6);
        let works = || {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        };
        ready_with(&ready, &trying, 3, works).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 7);
        ready_with(&ready, &trying, 3, failing).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 7);
    }

    #[test]
    fn the_key_pragma_spells_the_raw_key_in_hex() {
        let mut raw = [0u8; 32];
        for (i, b) in raw.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(37).wrapping_add(0xa5);
        }
        let hex: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        let pragma = pragma_key(&Key32::from_bytes(raw));
        assert_eq!(pragma.as_str(), format!("PRAGMA key = \"x'{hex}'\";"));
    }

    /// Every query that lists or searches notes names exactly the kinds a
    /// person writes: a new kind of note cannot be left out of one.
    #[test]
    fn the_sql_kind_list_matches_is_note() {
        let listed: Vec<String> = NoteKind::ALL
            .iter()
            .filter(|k| k.is_note())
            .map(|k| format!("'{}'", k.as_str()))
            .collect();
        assert_eq!(note_kinds!(), format!("({})", listed.join(", ")));
    }

    /// A meeting kept with its sound, one line and one name, for the tests
    /// on its keys.
    fn kept_meeting(s: &mut Store, id: &str) {
        s.meeting_begin(&MeetingRow {
            id: id.into(),
            started_at: 1_000,
            ended_at: None,
            rate: 16_000,
            sources: 0b11,
            consent: "{}".into(),
            keep: true,
            delete_after: Some(5_000),
            kept: [0, 0],
            lines: 0,
            transcript_missing: false,
            text_delete_after: None,
            text_kept: true,
        })
        .unwrap();
        assert!(s.meeting_sound_put(id, 0, 0, b"SOMSOMSOMSOM").unwrap());
        assert!(
            s.meeting_lines_put(
                id,
                &[MeetingLineRow {
                    source: 0,
                    speaker: 0,
                    start_ms: 10,
                    end_ms: 20,
                    text: "consulta de março".into(),
                }]
            )
            .unwrap()
        );
        assert!(
            s.meeting_speaker_set(id, 1, 0, Some("Doutora Ana"))
                .unwrap()
        );
    }

    /// One column of one row, as its bytes, in a buffer wiped when
    /// dropped (the column may be a key).
    fn raw(s: &Store, sql: &str, id: &str) -> zeroize::Zeroizing<Vec<u8>> {
        zeroize::Zeroizing::new(
            s.conn
                .query_row(sql, [id], |r| match r.get_ref(0)? {
                    rusqlite::types::ValueRef::Text(t) => Ok(t.to_vec()),
                    v => Ok(v.as_blob()?.to_vec()),
                })
                .unwrap(),
        )
    }

    /// Whether `needle` appears anywhere in `hay`.
    fn holds(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }

    /// Checks that the meeting written by `kept_meeting` lies sealed in the
    /// vault (no sound, line or name readable in its raw bytes) and still
    /// reads back whole through the store.
    fn sealed_and_whole(s: &Store, id: &str) {
        let pcm = raw(s, "SELECT pcm FROM meeting_sound WHERE meeting_id = ?1", id);
        assert!(!holds(&pcm, b"SOMSOM"), "the sound is sealed");
        let line = raw(
            s,
            "SELECT text FROM meeting_lines WHERE meeting_id = ?1",
            id,
        );
        assert!(!holds(&line, "março".as_bytes()), "the line is sealed");
        let name = raw(
            s,
            "SELECT name FROM meeting_speakers WHERE meeting_id = ?1",
            id,
        );
        assert!(!holds(&name, b"Ana"), "the name is sealed");
        let (_, back) = s.meeting_sound_next(id, 0, 0).unwrap().unwrap();
        assert_eq!(&back[..], b"SOMSOMSOMSOM");
        assert_eq!(s.meeting_lines(id).unwrap()[0].text, "consulta de março");
        assert_eq!(s.meeting_speakers(id).unwrap()[0].name, "Doutora Ana");
    }

    /// The sound, the transcript and the names of a meeting are sealed in
    /// the vault with keys of that meeting alone, and read back whole.
    #[test]
    fn a_meeting_is_sealed_with_keys_of_its_own() {
        let mut s = Store::open_in_memory(&Key32::random().unwrap()).unwrap();
        kept_meeting(&mut s, "m1");
        sealed_and_whole(&s, "m1");
        assert_ne!(
            raw(&s, "SELECT sound_key FROM meetings WHERE id = ?1", "m1"),
            raw(&s, "SELECT text_key FROM meetings WHERE id = ?1", "m1"),
            "a key per part"
        );
        assert_eq!(
            s.meeting("m1").unwrap().unwrap().kept,
            [6, 0],
            "counted from the sound, not its sealed bytes"
        );
        // A piece moved to another place does not open there.
        s.conn
            .execute(
                "UPDATE meeting_sound SET seq = 1 WHERE meeting_id = 'm1'",
                [],
            )
            .unwrap();
        assert!(s.meeting_sound_next("m1", 0, 0).is_err());
    }

    /// When the sound's time runs out its key goes with it: a piece copied
    /// before can no longer be opened, while the transcript stays.
    #[test]
    fn the_sound_goes_with_its_key_and_the_transcript_stays() {
        let mut s = Store::open_in_memory(&Key32::random().unwrap()).unwrap();
        kept_meeting(&mut s, "m1");
        let key = raw(&s, "SELECT sound_key FROM meetings WHERE id = ?1", "m1");
        assert_eq!(key.len(), 32);
        // Left open, it ends at its last line (20 ms in, later than its few
        // samples of sound), and its day moves by as much.
        assert_eq!(s.meetings_tidy(5_019, None).unwrap(), 0, "not yet");
        assert_eq!(s.meetings_tidy(5_020, None).unwrap(), 1);
        assert!(
            raw(&s, "SELECT sound_key FROM meetings WHERE id = ?1", "m1").is_empty(),
            "the key is gone"
        );
        assert!(s.meeting_sound_next("m1", 0, 0).unwrap().is_none());
        assert!(
            !s.meeting_sound_put("m1", 0, 1, b"MAIS").unwrap(),
            "nothing more kept"
        );
        assert_eq!(s.meeting_lines("m1").unwrap().len(), 1, "the text stays");
        assert_eq!(s.meeting_speakers("m1").unwrap().len(), 1);
        // Deleting the meeting takes its other key and everything else.
        assert!(s.meeting_delete("m1").unwrap());
        let left: i64 = s
            .conn
            .query_row(
                "SELECT (SELECT count(*) FROM meetings) + (SELECT count(*) FROM meeting_lines)
                      + (SELECT count(*) FROM meeting_speakers)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
    }

    /// Each line is sealed to its own number in the meeting: two lines said
    /// at the same moment by the same voice cannot trade texts, and a
    /// meeting whose sound is not kept has an erased sound key, not none.
    #[test]
    fn lines_said_at_the_same_moment_cannot_trade_places() {
        let mut s = Store::open_in_memory(&Key32::random().unwrap()).unwrap();
        kept_meeting(&mut s, "m1");
        let twin = |text: &str| MeetingLineRow {
            source: 0,
            speaker: 0,
            start_ms: 50,
            end_ms: 60,
            text: text.into(),
        };
        assert!(
            s.meeting_lines_put("m1", &[twin("sim"), twin("não")])
                .unwrap()
        );
        let said: Vec<String> = s
            .meeting_lines("m1")
            .unwrap()
            .iter()
            .map(|l| l.text.clone())
            .collect();
        assert_eq!(said, ["consulta de março", "sim", "não"]);
        s.conn
            .execute_batch(
                "UPDATE meeting_lines SET text = (SELECT text FROM meeting_lines WHERE n = 3)
                 WHERE n = 2",
            )
            .unwrap();
        assert!(s.meeting_lines("m1").is_err(), "a text moved does not open");

        let mut discarded = MeetingRow {
            id: "m2".into(),
            keep: false,
            delete_after: None,
            ..s.meeting("m1").unwrap().unwrap()
        };
        discarded.ended_at = None;
        s.meeting_begin(&discarded).unwrap();
        let kind: String = s
            .conn
            .query_row(
                "SELECT typeof(sound_key) FROM meetings WHERE id = 'm2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kind, "blob", "erased, not a meeting still to seal");
        assert!(raw(&s, "SELECT sound_key FROM meetings WHERE id = ?1", "m2").is_empty());
    }

    /// A reader holding the write-ahead log open keeps a deletion's old
    /// pages from being cut: the cut is owed and the clean-up does it once
    /// the reader is gone, even with nothing new to erase.
    #[test]
    fn an_old_page_held_by_a_reader_is_cut_on_the_next_round() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cofre.db");
        let key = Key32::random().unwrap();
        let mut s = Store::open(&path, &key).unwrap();
        kept_meeting(&mut s, "m1");
        let reader = Store::open(&path, &key).unwrap();
        reader
            .conn
            .execute_batch("BEGIN; SELECT count(*) FROM meetings;")
            .unwrap();
        assert!(s.meeting_delete("m1").unwrap());
        let wal = dir.path().join("cofre.db-wal");
        assert!(s.wal_owed, "the reader held the log");
        assert!(std::fs::metadata(&wal).unwrap().len() > 0);
        assert_eq!(s.meetings_tidy(0, None).unwrap(), 0);
        assert!(s.wal_owed, "still held");
        reader.conn.execute_batch("COMMIT;").unwrap();
        assert_eq!(s.meetings_tidy(0, None).unwrap(), 0, "nothing new to erase");
        assert!(!s.wal_owed);
        assert_eq!(std::fs::metadata(&wal).unwrap().len(), 0, "the log is cut");
    }

    /// A transcript with a deadline goes by itself when its time runs out,
    /// its lines, names and key with it, while the sound keeps its own
    /// deadline; the deadline of a meeting left open moves to count from
    /// the end of the sound it kept, as the sound's does.
    #[test]
    fn the_transcript_goes_with_its_key_when_its_time_runs_out() {
        let mut s = Store::open_in_memory(&Key32::random().unwrap()).unwrap();
        kept_meeting(&mut s, "m1");
        assert!(
            s.meeting_end("m1", 2_000, Some(50_000), Some(8_000))
                .unwrap()
        );
        assert_eq!(s.meetings_tidy(7_999, None).unwrap(), 0, "not yet");
        assert_eq!(s.meeting_lines("m1").unwrap().len(), 1);
        assert_eq!(s.meetings_tidy(8_000, None).unwrap(), 1);
        assert!(
            raw(&s, "SELECT text_key FROM meetings WHERE id = ?1", "m1").is_empty(),
            "the key is gone"
        );
        assert!(s.meeting_lines("m1").unwrap().is_empty());
        assert!(s.meeting_speakers("m1").unwrap().is_empty());
        let rows: i64 = s
            .conn
            .query_row(
                "SELECT (SELECT count(*) FROM meeting_lines) + (SELECT count(*) FROM meeting_speakers)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 0, "no sealed row left behind");
        let m = s.meeting("m1").unwrap().unwrap();
        assert!(!m.text_kept);
        assert_eq!(
            m.text_delete_after,
            Some(8_000),
            "kept as the record of when"
        );
        assert_eq!(m.lines, 0);
        let late = MeetingLineRow {
            source: 0,
            speaker: 0,
            start_ms: 30,
            end_ms: 40,
            text: "tarde".into(),
        };
        assert!(
            !s.meeting_lines_put("m1", &[late]).unwrap(),
            "nothing more written"
        );
        assert!(!s.meeting_speaker_set("m1", 1, 0, Some("Bia")).unwrap());
        assert!(
            s.meeting_end("m1", 2_000, Some(50_000), Some(90_000))
                .unwrap()
                && s.meeting("m1").unwrap().unwrap().text_delete_after == Some(8_000),
            "an erased transcript keeps the date it went"
        );
        assert!(
            s.meeting_sound_next("m1", 0, 0).unwrap().is_some(),
            "the sound keeps its own deadline"
        );
        assert_eq!(s.meetings_tidy(50_000, None).unwrap(), 1);
        assert!(s.meeting_sound_next("m1", 0, 0).unwrap().is_none());

        // Left open: the deadline counts from the end of the sound kept,
        // here a second of it.
        kept_meeting(&mut s, "m2");
        assert!(s.meeting_sound_put("m2", 0, 1, &[0u8; 32_000]).unwrap());
        s.conn
            .execute(
                "UPDATE meetings SET text_delete_after = 3000 WHERE id = 'm2'",
                [],
            )
            .unwrap();
        assert_eq!(s.meetings_tidy(3_500, Some("other")).unwrap(), 0);
        let m = s.meeting("m2").unwrap().unwrap();
        assert_eq!(
            m.text_delete_after,
            Some(4_000),
            "moved by the second of sound"
        );
        assert!(m.text_kept);

        // Left open with its sound discarded: the deadline counts from the
        // end of the last line written, not from the start.
        s.meeting_begin(&MeetingRow {
            id: "m3".into(),
            started_at: 1_000,
            ended_at: None,
            rate: 16_000,
            sources: 0b01,
            consent: "{}".into(),
            keep: false,
            delete_after: None,
            kept: [0, 0],
            lines: 0,
            transcript_missing: false,
            text_delete_after: Some(3_000),
            text_kept: true,
        })
        .unwrap();
        let said = MeetingLineRow {
            source: 0,
            speaker: 0,
            start_ms: 2_000,
            end_ms: 2_500,
            text: "fim".into(),
        };
        assert!(s.meeting_lines_put("m3", &[said]).unwrap());
        assert_eq!(s.meetings_tidy(3_500, Some("other")).unwrap(), 0);
        let m = s.meeting("m3").unwrap().unwrap();
        assert_eq!(m.ended_at, Some(3_500), "ends at its last line");
        assert_eq!(m.text_delete_after, Some(5_500));
        assert!(m.text_kept && m.lines == 1, "kept until its own day");
    }

    /// A meeting written before migration 27 is sealed when the vault
    /// opens, once, and reads back as it was.
    #[test]
    fn meetings_written_before_their_keys_are_sealed_when_the_vault_opens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cofre.db");
        let key = Key32::random().unwrap();
        {
            let mut s = Store::open(&path, &key).unwrap();
            kept_meeting(&mut s, "m1");
            // As an older app left it: no keys, everything as written.
            s.conn
                .execute_batch(
                    "UPDATE meetings SET sound_key = NULL, text_key = NULL;
                     UPDATE meeting_sound SET pcm = CAST('SOMSOMSOMSOM' AS BLOB);
                     UPDATE meeting_lines SET text = 'consulta de março';
                     UPDATE meeting_speakers SET name = 'Doutora Ana';",
                )
                .unwrap();
            let (_, plain) = s.meeting_sound_next("m1", 0, 0).unwrap().unwrap();
            assert_eq!(&plain[..], b"SOMSOMSOMSOM", "read as it is until sealed");
        }
        let s = Store::open(&path, &key).unwrap();
        let sealed_key = raw(&s, "SELECT text_key FROM meetings WHERE id = ?1", "m1");
        assert_eq!(sealed_key.len(), 32);
        sealed_and_whole(&s, "m1");
        drop(s);
        let s = Store::open(&path, &key).unwrap();
        assert_eq!(
            raw(&s, "SELECT text_key FROM meetings WHERE id = ?1", "m1"),
            sealed_key,
            "sealed once"
        );
    }
}
