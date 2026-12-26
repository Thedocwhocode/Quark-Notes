//! Everything the window can ask for, without Tauri types, so it can be
//! tested directly. The vault, the keys and the database stay in this
//! process; the web view only ever sees note text and summaries.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use qn_core::{
    AccessAction, AttachmentError, AttachmentInfo, CoreError, Graph, GraphFilter, ImportError,
    ImportReport, IncomingAttachment, KdfParams, MAX_ATTACHMENT_BYTES, MAX_IMPORT_BYTES,
    MAX_IMPORT_REFS, NoteContent, NoteKind, NoteSummary, PdfAdded, Playground, Referrers, TextEdit,
    WeakPassword, Workspace,
};
use qn_engine_client::{
    EngineClient, EngineError, FunctionInfo, RenderRequest, Rendered, byte_to_utf16,
};
use serde::{Deserialize, Serialize};

use crate::sensitive::{Access, log_if_guarded};

pub use crate::msg::{Msg, NoteRef};

pub type CmdResult<T> = Result<T, Msg>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FolderDto {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub sort: i64,
    pub icon: Option<String>,
    pub color: Option<String>,
    /// Marked sensitive: every note in it, at any depth, is guarded
    /// (phase 20, deliverable 8b).
    pub sensitive: bool,
}

impl From<qn_core::Folder> for FolderDto {
    fn from(f: qn_core::Folder) -> Self {
        Self {
            id: f.id,
            parent_id: f.parent_id,
            name: f.name,
            sort: f.sort,
            icon: f.icon,
            color: f.color,
            sensitive: f.sensitive,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasElement {
    pub id: String,
    pub json: String,
}

/// A password or recovery phrase from the window. Wiped from memory when
/// dropped, so it does not linger in freed heap after the command returns.
#[derive(serde::Deserialize, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// The secret as text, for the one core call that needs it. Never log or keep it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

/// A recovery phrase on its way to the window, word by word. Wiped from
/// memory when dropped, like [`Secret`] on the way in.
#[derive(Debug, PartialEq, Eq, Serialize, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
#[serde(transparent)]
pub struct Words(Vec<String>);

impl Words {
    /// Copies the recovery phrase's words into owned strings for the trip to the window.
    pub(crate) fn of(words: Vec<&str>) -> Self {
        Self(words.into_iter().map(str::to_owned).collect())
    }
}

impl std::ops::Deref for Words {
    type Target = [String];
    fn deref(&self) -> &[String] {
        &self.0
    }
}

/// Turns core errors into codes the window puts into words.
pub fn user_error(e: CoreError) -> Msg {
    match e {
        CoreError::WrongPassword => Msg::new("wrong_password"),
        CoreError::WrongRecoveryPhrase => Msg::new("wrong_recovery_phrase"),
        CoreError::TooManyAttempts { seconds } => {
            if seconds < 60 {
                Msg::new("too_many_attempts_seconds").number("count", seconds)
            } else {
                Msg::new("too_many_attempts_minutes").number("count", seconds.div_ceil(60))
            }
        }
        CoreError::WeakPassword(why) => weak_password(why),
        CoreError::NoVault => Msg::new("no_vault"),
        CoreError::VaultExists => Msg::new("vault_exists"),
        CoreError::StaleVault => Msg::new("stale_vault"),
        CoreError::Store(qn_core::StoreError::NewerVault { .. }) => Msg::new("newer_vault"),
        CoreError::NotFound(what) => Msg::new("not_found").with("detail", what),
        CoreError::Invalid(why) => Msg::new("invalid_input").with("detail", why),
        CoreError::NotShareCode => Msg::new("share_code_invalid"),
        CoreError::ReadOnly(_) => Msg::new("read_only"),
        CoreError::Import(e) => import_error(e),
        CoreError::Attachment(e) => attachment_error(e),
        CoreError::ImportLeftNotes { cause, left } => Msg::new("import_left_notes")
            .number("count", left.len() as u64)
            .about_notes(left.into_iter().map(|n| NoteRef {
                id: n.id,
                title: n.title,
            }))
            .because(user_error(*cause)),
        // The chapter's note is still in the folder, or in this device's
        // trash only (it may come back): the window names it, to open or
        // delete by hand.
        CoreError::ChapterLeft {
            cause,
            left,
            trashed_here,
        } => Msg::new(match trashed_here {
            true => "chapter_left_trash_here",
            false => "chapter_left",
        })
        .with("title", &left.title)
        .about_notes(std::iter::once(NoteRef {
            id: left.id,
            title: left.title,
        }))
        .because(user_error(*cause)),
        CoreError::ManuscriptVersion(why) => version_refused(why),
        other => Msg::internal(other),
    }
}

/// A manuscript version not kept, as the message the window shows, with
/// the limit it hit.
fn version_refused(why: qn_core::VersionRefusal) -> Msg {
    use qn_core::VersionRefusal as R;
    const MIB: usize = 1024 * 1024;
    match why {
        R::Full => {
            Msg::new("version_full").number("count", qn_core::MAX_MANUSCRIPT_VERSIONS as u64)
        }
        R::TooLarge => Msg::new("version_too_large")
            .number("megabytes", (qn_core::MAX_VERSION_BYTES / MIB) as u64),
        R::NoRoom => Msg::new("version_no_room")
            .number("megabytes", (qn_core::MAX_VERSIONS_BYTES / MIB) as u64),
        R::NoSyncRoom => Msg::new("version_no_sync_room")
            .number("megabytes", (qn_core::MAX_MANUSCRIPT_HISTORY / MIB) as u64),
        R::Empty => Msg::new("version_empty"),
    }
}

/// A reference import's refusal as the message the window shows, with the limit it hit
/// when there is one.
fn import_error(e: ImportError) -> Msg {
    match e {
        ImportError::TooLarge => Msg::new("import_too_large")
            .number("megabytes", (MAX_IMPORT_BYTES / (1024 * 1024)) as u64),
        ImportError::UnknownFormat => Msg::new("import_unknown_format"),
        ImportError::TooMany(n) => Msg::new("import_over_limit")
            .number("count", n as u64)
            .number("max", MAX_IMPORT_REFS as u64),
        ImportError::Unreadable(why) => match why.line() {
            Some(line) => Msg::new("import_unreadable_line").number("line", line as u64),
            None => Msg::new("import_unreadable"),
        },
        ImportError::UnknownExportFormat(f) => Msg::new("export_unknown_format").with("format", f),
    }
}

/// A refused attachment as the message the window shows; each refusal has its own code.
fn attachment_error(e: AttachmentError) -> Msg {
    match e {
        AttachmentError::TooLarge => Msg::new("attachment_too_large")
            .number("megabytes", (MAX_ATTACHMENT_BYTES / (1024 * 1024)) as u64),
        AttachmentError::NotPdf => Msg::new("attachment_not_pdf"),
        AttachmentError::NotImage => Msg::new("attachment_not_image"),
        AttachmentError::WrongNote => Msg::new("attachment_wrong_note"),
        AttachmentError::InTrash => Msg::new("attachment_in_trash"),
        AttachmentError::Damaged => Msg::new("attachment_damaged"),
        AttachmentError::CannotClean => Msg::new("attachment_cannot_clean"),
        AttachmentError::ReaderFailed => Msg::new("attachment_reader_failed"),
    }
}

/// Why a password was refused, as the message the window shows.
pub fn weak_password(why: WeakPassword) -> Msg {
    Msg::new(match why {
        WeakPassword::TooShort => "password_too_short",
        WeakPassword::TooLong => "password_too_long",
        WeakPassword::OnlyDigits => "password_only_digits",
        WeakPassword::Guessable => "password_guessable",
    })
}

/// The meter's view of a password: zxcvbn's score, whether it may be
/// used and, when not, why. `hint` says what makes it guessable, when
/// zxcvbn can tell; the window shows it before `problem`.
#[derive(Clone, Debug, serde::Serialize)]
pub struct PasswordCheckDto {
    pub score: u8,
    pub ok: bool,
    pub problem: Option<Msg>,
    pub hint: Option<Msg>,
}

/// Grades `password` for the strength meter with the same check that refuses a weak
/// password; a guessable one also carries a hint saying why.
pub fn password_check(password: &str) -> PasswordCheckDto {
    let c = qn_core::check_password(password);
    PasswordCheckDto {
        score: c.score,
        ok: c.ok,
        hint: match c.problem {
            Some(WeakPassword::Guessable) => c.hint.map(password_hint),
            _ => None,
        },
        problem: c.problem.map(weak_password),
    }
}

/// The message for the strength checker's hint `code`; an unknown code reads as plain
/// "guessable".
fn password_hint(code: &'static str) -> Msg {
    Msg::new(match code {
        "keyboard_rows" => "password_hint_keyboard_rows",
        "keyboard_pattern" => "password_hint_keyboard_pattern",
        "repeats" => "password_hint_repeats",
        "repeated_chunk" => "password_hint_repeated_chunk",
        "common_password" => "password_hint_common_password",
        "similar_to_common" => "password_hint_similar_to_common",
        "sequence" => "password_hint_sequence",
        "recent_years" => "password_hint_recent_years",
        "single_word" => "password_hint_single_word",
        "dates" => "password_hint_dates",
        "names" => "password_hint_names",
        _ => return Msg::new("password_guessable"),
    })
}

/// An engine failure as a message, with the engine's own words as the detail.
fn engine_error(e: EngineError) -> Msg {
    Msg::new("engine").with("detail", e)
}

/// The note kind a screen names ("doc", "canvas", "table", "mindmap",
/// "dashboard", "code", "matrix", "screening" or "manuscript"); any other
/// name, including the kinds that are not notes, is refused.
pub(crate) fn note_kind(kind: &str) -> CmdResult<NoteKind> {
    Ok(match kind {
        "doc" => NoteKind::Doc,
        "canvas" => NoteKind::Canvas,
        "table" => NoteKind::Table,
        "mindmap" => NoteKind::Mindmap,
        "dashboard" => NoteKind::Dashboard,
        "code" => NoteKind::Code,
        "matrix" => NoteKind::Matrix,
        "screening" => NoteKind::Screening,
        "manuscript" => NoteKind::Manuscript,
        other => return Err(Msg::new("unknown_note_kind").with("kind", other)),
    })
}

/// The message for a call that needs the vault while it is locked.
pub(crate) fn locked() -> Msg {
    Msg::new("vault_locked")
}

/// What an edit returns: the note's summary and the version of the text
/// the editor now shows.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Edited {
    pub note: NoteSummary,
    pub version: String,
}

pub struct Backend {
    dir: PathBuf,
    kdf: KdfParams,
    pub(crate) ws: Mutex<Option<Workspace>>,
    engine: EngineClient,
    pub(crate) sync: Mutex<crate::sync::SyncState>,
    pub(crate) semantic: Mutex<crate::semantic::SemanticState>,
    pub(crate) voice: Mutex<crate::voice::VoiceState>,
    pub(crate) ask: Mutex<crate::ask::AskState>,
    /// The retraction database and its download (see `retraction.rs`).
    pub(crate) retraction: Mutex<crate::retraction::RetractionState>,
    /// What the system notices need (see `notices.rs`).
    pub(crate) notices: Mutex<crate::notices::NoticeState>,
    /// The page and place of the last language choice written, and the
    /// last page number handed out (see `locale.rs`).
    pub(crate) locale_seq: Mutex<(u64, u64)>,
    pub(crate) locale_epoch: std::sync::atomic::AtomicU64,
    /// The vault is open. The semantic search's model server may start
    /// only while it is (see `semantic.rs`); read without taking the
    /// vault's lock, which the lock already holds when it closes this.
    pub(crate) vault_open: Arc<std::sync::atomic::AtomicBool>,
    /// The meetings' clean-up thread is running (see `meeting.rs`); false
    /// again if it could not start, so the next unlock tries once more.
    pub(crate) meetings_tidy_on: std::sync::atomic::AtomicBool,
    /// The switch that stops the transcript of the meeting being recorded
    /// or being stopped, with that meeting's id, and the locks of the vault
    /// under way (see `meeting.rs`). Kept apart from the dictation lock, so
    /// closing the vault, or deleting that meeting, can cut a stop that is
    /// still waiting for a slow model without waiting for that lock first.
    pub(crate) meeting_cut: Mutex<crate::meeting::MeetingCut>,
    /// The count of the time the vault sits unused (see `idle.rs`).
    pub(crate) idle: Mutex<crate::idle::IdleState>,
    /// Whether the notes marked sensitive are open (see `sensitive.rs`).
    pub(crate) sensitive: Mutex<crate::sensitive::SensitiveGate>,
    /// Who holds the vault's keys still (see `account_delete.rs`): 0 for
    /// nobody, or the `Pin` of "Apagar a conta" or of a change of the keys,
    /// so neither starts while the other runs.
    pub(crate) keys_pinned: std::sync::atomic::AtomicU8,
}

impl Backend {
    /// A backend for the vault in `dir`, locked, with nothing started yet: no sync, models
    /// or microphone until the app sets them up.
    pub fn new(dir: impl Into<PathBuf>, engine: EngineClient, kdf: KdfParams) -> Self {
        Self {
            dir: dir.into(),
            kdf,
            ws: Mutex::new(None),
            engine,
            sync: Mutex::new(Default::default()),
            semantic: Mutex::new(Default::default()),
            voice: Mutex::new(Default::default()),
            ask: Mutex::new(Default::default()),
            retraction: Mutex::new(Default::default()),
            notices: Mutex::new(Default::default()),
            locale_seq: Mutex::new((0, 0)),
            locale_epoch: std::sync::atomic::AtomicU64::new(0),
            vault_open: Arc::default(),
            meetings_tidy_on: std::sync::atomic::AtomicBool::new(false),
            meeting_cut: Mutex::new(Default::default()),
            idle: Mutex::new(Default::default()),
            sensitive: Mutex::new(Default::default()),
            keys_pinned: std::sync::atomic::AtomicU8::new(0),
        }
    }

    /// The vault's folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The key derivation settings for new vaults and new passwords.
    pub(crate) fn kdf(&self) -> KdfParams {
        self.kdf
    }

    /// The open vault, if any, behind its lock. A panic elsewhere never poisons it for good.
    pub(crate) fn lock_ws(&self) -> std::sync::MutexGuard<'_, Option<Workspace>> {
        // A panic while holding the lock leaves the data intact (each call is
        // its own transaction), so recover the guard instead of poisoning the app.
        self.ws
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Runs `f` on the open vault, turning its errors into messages; fails with `vault_locked`
    /// when no vault is open. For reads: [`Backend::change`] also tells sync.
    pub(crate) fn with<T>(
        &self,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        let mut guard = self.lock_ws();
        let ws = guard.as_mut().ok_or_else(locked)?;
        f(ws).map_err(user_error)
    }

    /// Like `with`, for calls that change the vault. The sync client is told
    /// to push afterwards even when the call failed: a call can fail after
    /// writing part of its work (a note made and then sent to the trash,
    /// as in a failed mind map conversion or reference import), and those
    /// writes must reach the other devices too. A poke with nothing new
    /// only schedules a look at what is waiting to be sent.
    pub(crate) fn change<T>(
        &self,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        let out = self.with(f);
        self.poke();
        out
    }

    /// "unlocked" while the vault is open ("words_unchecked" when its 24 words were never
    /// typed back), "locked" when one is on disk, "none" otherwise.
    pub fn status(&self) -> &'static str {
        if let Some(ws) = self.lock_ws().as_ref() {
            // Asked when it cannot be read: better once too often than never.
            if ws.words_unchecked().unwrap_or(true) {
                "words_unchecked"
            } else {
                "unlocked"
            }
        } else if Workspace::exists(&self.dir) {
            "locked"
        } else {
            "none"
        }
    }

    /// Creates the vault folder and a vault in it, and keeps it open. Returns the recovery
    /// phrase, word by word.
    pub fn create(&self, password: &str) -> CmdResult<Words> {
        std::fs::create_dir_all(&self.dir).map_err(|e| user_error(e.into()))?;
        let (ws, phrase) = Workspace::create(&self.dir, password, self.kdf).map_err(user_error)?;
        let words = Words::of(phrase.words());
        self.open_vault(ws);
        Ok(words)
    }

    /// Takes the 24 words typed back from the paper: once they open the
    /// vault, it stops asking for them.
    pub fn check_words(&self, phrase: &str) -> CmdResult<()> {
        self.with(|ws| ws.check_words(phrase))
    }

    /// New 24 words for a vault whose first ones were never checked.
    pub fn replace_unchecked_words(&self, password: &str) -> CmdResult<Words> {
        self.with(|ws| Ok(Words::of(ws.replace_unchecked_words(password)?.words())))
    }

    /// Opens the vault with its password and starts sync if the vault has it on.
    pub fn unlock(self: &Arc<Self>, password: &str) -> CmdResult<()> {
        let ws = Workspace::unlock(&self.dir, password).map_err(user_error)?;
        self.open_vault(ws);
        self.start_sync_if_enabled();
        self.start_meetings_tidy();
        self.start_idle_watch();
        Ok(())
    }

    /// Opens the vault with the recovery phrase, sets `new_password`, and starts sync if the
    /// vault has it on.
    pub fn recover(self: &Arc<Self>, phrase: &str, new_password: &str) -> CmdResult<()> {
        let ws =
            Workspace::recover(&self.dir, phrase, new_password, self.kdf).map_err(user_error)?;
        self.open_vault(ws);
        self.start_sync_if_enabled();
        self.start_meetings_tidy();
        self.start_idle_watch();
        Ok(())
    }

    /// Keeps `ws` as the open vault, and lets the semantic search's model
    /// server start again. Meeting sound whose day passed while the vault
    /// was closed is erased first, before anything can read it; nothing is
    /// being recorded into a closed vault, so no meeting is spared.
    pub(crate) fn open_vault(&self, mut ws: Workspace) {
        if let Err(e) = ws.meetings_tidy(qn_core::now_ms(), None) {
            // The list, the start and the saving clean again before reading.
            eprintln!("reunioes-limpeza ao abrir: {e}");
        }
        self.idle_opened(&ws);
        self.notices_opened();
        let mut guard = self.lock_ws();
        *guard = Some(ws);
        self.vault_open
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Stops sync and drops the workspace, which wipes its keys from memory.
    pub fn lock(&self) {
        // A meeting writes its last pieces and its end while the vault is
        // still open; nothing of it is left recording into a closed vault.
        // Its transcript is cut, not drained: the model stops at once and
        // the meeting is marked incomplete, so a slow model never holds the
        // vault open. The dictation lock is held until the vault is closed,
        // so a meeting that starts meanwhile finds the vault closed and
        // records nothing, and one being stopped elsewhere finishes before
        // this goes on. A stop already waiting for the model is cut first,
        // without the dictation lock it holds, so it finishes at once too;
        // so is a meeting that was still starting, as soon as it is on,
        // because the lock stays marked as under way until it is done.
        let _locking = self.meeting_locking();
        let mut voice = self.voice_state();
        let _ = self.meeting_end_under(&mut voice, crate::meeting::Ending::Cut);
        self.close_under(voice);
    }

    /// Closes the vault while `voice`, the dictation lock, is held and no
    /// meeting is left recording: the rest of [`Backend::lock`], also used
    /// by the close for being unused, which checks under this same lock that
    /// nothing is recording.
    pub(crate) fn close_under(&self, voice: std::sync::MutexGuard<'_, crate::voice::VoiceState>) {
        self.stop_client();
        let mut ws = self.lock_ws();
        // The times still due (reminders, the Pomodoro's end), kept so the
        // closed vault can still say that something is due; read before the
        // vault is dropped and before it reads as closed, so a round in
        // between finds them.
        if let Some(open) = ws.as_mut() {
            self.notices_closing(open);
        }
        // The model's memory may still hold passages of the notes. Ended
        // under the vault's lock: a question reads its passages under it
        // too, so it either finished reading before this (and is cut off
        // now) or finds the vault closed.
        self.ask_end_session();
        // The same for the semantic search's model server: closed first,
        // so a start already past its check is recorded and killed here,
        // and one not yet past it is refused.
        self.vault_open
            .store(false, std::sync::atomic::Ordering::SeqCst);
        self.semantic_release();
        self.idle_closed();
        self.sensitive_closed();
        *ws = None;
        drop(ws);
        drop(voice);
    }

    /// Changes the vault's password, sealed with this backend's key settings.
    pub fn change_password(&self, current_password: &str, new_password: &str) -> CmdResult<()> {
        let kdf = self.kdf;
        self.with(|ws| ws.change_password(current_password, new_password, kdf))
    }

    /// The fingerprint of this vault's public identity.
    pub fn fingerprint(&self) -> CmdResult<String> {
        self.with(|ws| Ok(ws.public_identity().fingerprint()))
    }

    /// Every folder, as the window lists them.
    pub fn folders(&self) -> CmdResult<Vec<FolderDto>> {
        self.with(|ws| Ok(ws.folders()?.into_iter().map(Into::into).collect()))
    }

    /// A new folder at the end of the list, inside `parent_id` when given.
    pub fn create_folder(&self, name: &str, parent_id: Option<&str>) -> CmdResult<FolderDto> {
        self.change(|ws| ws.create_folder(name, parent_id).map(Into::into))
    }

    /// Renames a folder and tells sync to push.
    pub fn rename_folder(&self, id: &str, name: &str) -> CmdResult<FolderDto> {
        self.change(|ws| ws.rename_folder(id, name).map(Into::into))
    }

    /// Sets a folder's icon and color (`None` takes either off) and tells sync to push.
    pub fn set_folder_style(
        &self,
        id: &str,
        icon: Option<&str>,
        color: Option<&str>,
    ) -> CmdResult<FolderDto> {
        self.change(|ws| ws.set_folder_style(id, icon, color).map(Into::into))
    }

    /// Deletes a folder; its notes go to the root and its sub-folders move up.
    pub fn delete_folder(&self, id: &str) -> CmdResult<()> {
        self.change(|ws| ws.delete_folder(id))
    }

    /// The notes outside the trash, of `folder` (`Some("")` for no folder, `None` for all).
    pub fn notes(&self, folder: Option<&str>) -> CmdResult<Vec<NoteSummary>> {
        self.with(|ws| ws.notes(folder))
    }

    /// The notes in the trash.
    pub fn trashed(&self) -> CmdResult<Vec<NoteSummary>> {
        self.with(|ws| ws.trashed())
    }

    /// A new empty note of `kind`, "doc", "canvas", "table", "mindmap", "dashboard",
    /// "code", "matrix", "screening" or "manuscript"; any other kind is refused.
    pub fn create_note(&self, folder_id: Option<&str>, kind: &str) -> CmdResult<NoteSummary> {
        let kind = note_kind(kind)?;
        self.change(|ws| ws.create_note(folder_id, kind))
    }

    /// A new text note titled `title`, in the folder of the note `from` where
    /// a `[[` link to it was typed (see `qn_core`'s links).
    pub fn create_linked_note(&self, from: &str, title: &str) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.create_linked_note(from, title))
    }

    /// The notes among `ids` this vault holds, with their current titles,
    /// for the links the editor shows; an id left out is a note you don't have.
    pub fn link_titles(&self, ids: &[String]) -> CmdResult<Vec<NoteSummary>> {
        self.with(|ws| ws.link_titles(ids))
    }

    /// The note titled `title` (case and spaces aside) other than `except`,
    /// if any: the `[[` menu offers it in place of making a new one.
    pub fn note_titled(&self, title: &str, except: &str) -> CmdResult<Option<NoteSummary>> {
        self.with(|ws| ws.note_titled(title, except))
    }

    /// The notes that link to note `id`, each with the passage around its
    /// links (see `qn_core`'s backlinks).
    /// A guarded note among them is listed by title while the drawer is
    /// closed, without its passages.
    pub fn linked_references(&self, id: &str) -> CmdResult<Referrers> {
        let mut found = self.with(|ws| ws.linked_references(id))?;
        self.hide_guarded_passages(&mut found);
        Ok(found)
    }

    /// The text notes that name note `id` by its title without a link;
    /// a guarded one without its passages while the drawer is closed.
    pub fn unlinked_mentions(&self, id: &str) -> CmdResult<Referrers> {
        let mut found = self.with(|ws| ws.unlinked_mentions(id))?;
        self.hide_guarded_passages(&mut found);
        Ok(found)
    }

    /// The whole-vault graph: the notes `filter` lets in and their links,
    /// laid out. The vault is held only while they are read; the layout
    /// runs after, so other calls are not kept waiting.
    pub fn vault_graph(&self, filter: &GraphFilter) -> CmdResult<Graph> {
        Ok(self.with(|ws| ws.vault_graph(filter))?.lay_out())
    }

    /// The graph of note `id`: its neighbours up to `steps` (1 or 2) away.
    pub fn note_graph(&self, id: &str, steps: u8) -> CmdResult<Graph> {
        Ok(self.with(|ws| ws.note_graph(id, steps))?.lay_out())
    }

    /// Turns the unlinked mention of `target` that starts at byte `at` of
    /// note `src` (a snippet's `at`) into a link.
    pub fn link_mention(&self, src: &str, target: &str, at: usize) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.link_mention(src, target, at))
    }

    /// A note's summary, text and the version the editor sends back with its edits.
    pub fn read_note(&self, id: &str) -> CmdResult<NoteContent> {
        self.with_note(id, |ws| ws.read_note(id))
    }

    /// Note `id` beside the blob the sync server would store for it, built
    /// and checked by the real sealing path; nothing is sent.
    pub fn playground(&self, id: &str) -> CmdResult<Playground> {
        // A manuscript's versions travel inside it with their chapters'
        // text: one with a guarded chapter, now or once, shows only while
        // the sensitive notes are open (phase 20, 8b2b3).
        self.with_guard(
            false,
            |ws| {
                Ok(ws.note_guarded(id)?
                    || (ws.note_info(id)?.kind == "manuscript"
                        && ws.manuscript_chapters_guarded(id)?))
            },
            Access::on(AccessAction::Open, id, "playground"),
            |ws| ws.playground(id),
        )
    }

    /// Applies editor edits with no base version, for the tests; the window uses
    /// [`Backend::edit_note_at`].
    pub fn edit_note(&self, id: &str, edits: &[TextEdit]) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.edit_note(id, edits))
    }

    /// Edits made on the text at version `base` (see `NoteContent::version`).
    pub fn edit_note_at(&self, id: &str, base: &str, edits: &[TextEdit]) -> CmdResult<Edited> {
        self.change(|ws| ws.edit_note_at(id, base, edits))
            .map(|(note, version)| Edited { note, version })
    }

    /// Replaces a note's whole text. The editor sends edits through
    /// [`Backend::edit_note_at`]; the tests use this to give a note its text.
    pub fn set_note_text(&self, id: &str, text: &str) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.set_note_text(id, text))
    }

    /// Reads a BibTeX, RIS or CSL-JSON text into new reference notes in `folder_id`.
    pub fn import_references(
        &self,
        folder_id: Option<&str>,
        text: &str,
    ) -> CmdResult<ImportReport> {
        self.change(|ws| ws.import_references(folder_id, text))
    }

    /// The references of `folder` (all of them with `None`) as text in
    /// `format`, and how many guarded notes' records it left out. They go
    /// in only with `guarded`, the person's yes, which needs the drawer
    /// open (phase 20, 8b2b): the text is copied or saved out of the vault.
    pub fn export_references(
        &self,
        folder: Option<&str>,
        format: &str,
        guarded: bool,
    ) -> CmdResult<ReferencesText> {
        let mut vault = self.lock_ws();
        let ws = vault.as_mut().ok_or_else(locked)?;
        self.sensitive_pass(guarded)?;
        let out = ws
            .export_references(folder, format, guarded)
            .map_err(user_error)?;
        // Each guarded record that goes out gets its line first: with no
        // line, the text is not handed over (phase 20, 8c).
        for id in &out.guarded_in {
            ws.log_access(AccessAction::Export, id, "references")
                .map_err(user_error)?;
        }
        Ok(ReferencesText {
            text: out.text,
            left_out: out.left_out,
        })
    }

    /// The `.cite` calls of `text` checked against the library: unknown and
    /// shared keys, cited references missing ABNT fields, with a folder the
    /// references there the text never cites, and, once the person has
    /// downloaded it, the cited works the retraction database lists.
    /// Reads only.
    ///
    /// While the drawer is closed, or while the window shows it closed
    /// (`shut`), a guarded note's record is held back: its key still counts
    /// as known, but nothing of it is listed (phase 20, 8b2b).
    pub fn check_citations(
        &self,
        text: &str,
        folder: Option<&str>,
        shut: bool,
    ) -> CmdResult<qn_core::CitationCheck> {
        // Read before the vault is taken, so the two locks are never held
        // together.
        let (retractions, revision) = self.retractions();
        let mut check = self.with(|ws| {
            let hold = shut || !self.sensitive_open();
            ws.check_citations(text, folder, retractions.as_deref(), hold)
        })?;
        // The screen compares this with the database's current revision to
        // know whether the check is stale, even after a same-day update.
        check.retraction_revision = Some(revision);
        Ok(check)
    }

    /// Adds a PDF to `folder_id`: on the reference the vault already has for the article,
    /// or on a new one made from the file.
    pub fn add_pdf(
        &self,
        folder_id: Option<&str>,
        name: &str,
        bytes: &[u8],
    ) -> CmdResult<PdfAdded> {
        self.change(|ws| ws.add_pdf(folder_id, name, bytes))
    }

    /// Attaches a PDF to note `note_id`, unless the vault already has it or a PDF of the
    /// same article.
    pub fn attach_pdf(&self, note_id: &str, name: &str, bytes: &[u8]) -> CmdResult<PdfAdded> {
        self.change(|ws| ws.attach_pdf(note_id, name, bytes))
    }

    /// Attaches an image to note `note_id`: the vault keeps it only as a
    /// plain PNG read and written again, so nothing hidden in the file
    /// (metadata, a place, extra data) comes in with it.
    pub fn attach_image(&self, note_id: &str, name: &str, bytes: &[u8]) -> CmdResult<PdfAdded> {
        self.change(|ws| ws.attach_image(note_id, name, bytes))
    }

    /// A note's attachments, oldest first.
    pub fn attachments(&self, note_id: &str) -> CmdResult<Vec<AttachmentInfo>> {
        self.with_note(note_id, |ws| ws.attachments(note_id))
    }

    /// A note's files still on their way here, oldest first.
    pub fn incoming_attachments(&self, note_id: &str) -> CmdResult<Vec<IncomingAttachment>> {
        self.with(|ws| ws.incoming_attachments(note_id))
    }

    /// An attachment's details and the bytes of a copy to save: the clean
    /// copy unless `clean` is false (see `Workspace::attachment_copy`).
    pub fn attachment_copy(&self, id: &str, clean: bool) -> CmdResult<(AttachmentInfo, Vec<u8>)> {
        self.with_attachment(id, AccessAction::Export, |ws| ws.attachment_copy(id, clean))
    }

    /// The PDF the reader shows (phase 16, deliverable 1): always the
    /// clean copy, made in the isolated reader, so the webview never parses
    /// the file as it came, scripts, forms and embedded files included.
    pub fn attachment_view(&self, id: &str) -> CmdResult<Vec<u8>> {
        self.with_attachment(id, AccessAction::Open, |ws| {
            ws.attachment_copy(id, true).map(|(_, bytes)| bytes)
        })
    }

    /// The marks on attachment `attachment`, by page and from the top down.
    pub fn pdf_highlights(&self, attachment: &str) -> CmdResult<Vec<qn_core::Highlight>> {
        self.with_attachment(attachment, AccessAction::Open, |ws| {
            ws.pdf_highlights(attachment)
        })
    }

    /// Marks a passage of a PDF and makes a text note from it.
    pub fn add_pdf_highlight(
        &self,
        attachment: &str,
        page: u32,
        rects: &[qn_core::HighlightRect],
        text: &str,
    ) -> CmdResult<qn_core::HighlightMade> {
        self.change(|ws| ws.add_pdf_highlight(attachment, page, rects, text))
    }

    /// Takes a mark off a PDF; the note it made stays.
    pub fn remove_pdf_highlight(&self, attachment: &str, id: &str) -> CmdResult<()> {
        self.change(|ws| ws.remove_pdf_highlight(attachment, id))
    }

    /// The review queue now: the cards due and what comes next (phase 16,
    /// deliverable 4a).
    /// While the drawer is closed, the cards from guarded notes' files are
    /// left out: each one shows a marked passage.
    pub fn review_queue(&self) -> CmdResult<qn_core::ReviewQueue> {
        self.with(|ws| ws.review_queue(qn_core::now_ms(), !self.sensitive_open()))
    }

    /// Records an answer (1 again to 4 easy) to a review card, now, and
    /// reads the queue that follows. `None` when the answer was kept but the
    /// queue could not be read: the window reads it again instead of
    /// offering the same card, which would invite a second answer.
    pub fn review_answer(&self, card: &str, grade: u8) -> CmdResult<Option<qn_core::ReviewQueue>> {
        self.change(|ws| {
            let now = qn_core::now_ms();
            ws.review_answer(card, grade, now)?;
            // Once the answer is kept, any failure to read what follows,
            // the guard's check included, is a queue to read again.
            Ok(ws.review_queue(now, !self.sensitive_open()).ok())
        })
    }

    /// Where the review schedule's weights stand (phase 16, deliverable 4b).
    pub fn review_weights(&self) -> CmdResult<qn_core::ReviewWeights> {
        self.with(qn_core::Workspace::review_weights)
    }

    /// Fits the review schedule's weights to the answers so far and keeps
    /// them, when there is history enough. The answers are read while the
    /// vault is held and fitted after it is let go: a fit takes seconds
    /// and the rest of the app goes on meanwhile. A reset (or another fit)
    /// made in those seconds wins: the fit is then dropped, so it never
    /// brings back weights the person just set aside. Gives back where the
    /// weights stand after it (still the old ones when nothing was kept).
    pub fn review_fit(&self) -> CmdResult<qn_core::ReviewWeights> {
        let training = self.with(qn_core::Workspace::review_training)?;
        let fitted = training.fit().map_err(user_error)?;
        self.change(|ws| {
            if let Some(weights) = &fitted {
                ws.keep_review_fit(&training, weights, qn_core::now_ms())?;
            }
            ws.review_weights()
        })
    }

    /// Sets the review schedule back to FSRS's default weights.
    pub fn review_reset_weights(&self) -> CmdResult<qn_core::ReviewWeights> {
        self.change(|ws| {
            ws.reset_review_weights()?;
            ws.review_weights()
        })
    }

    /// The marks of a PDF that are review cards.
    pub fn review_marks(&self, attachment: &str) -> CmdResult<Vec<String>> {
        self.with(|ws| ws.review_marks(attachment))
    }

    /// Makes a mark a review card, or takes it out with its answers.
    pub fn set_review(&self, attachment: &str, mark: &str, on: bool) -> CmdResult<()> {
        self.change(|ws| ws.set_review(attachment, mark, on, qn_core::now_ms()))
    }

    /// The file and page a note made from a mark came from.
    pub fn pdf_source(&self, note_id: &str) -> CmdResult<Option<qn_core::PdfSource>> {
        self.with_note(note_id, |ws| ws.pdf_source(note_id))
    }

    /// Erases an attachment for good, here and on the account's other devices.
    pub fn remove_attachment(&self, id: &str) -> CmdResult<()> {
        self.change(|ws| ws.remove_attachment(id))
    }

    /// Moves a note to another folder, or out of any with `None`.
    pub fn move_note(&self, id: &str, folder_id: Option<&str>) -> CmdResult<NoteSummary> {
        // Out of a marked folder, a note guarded only by it would open.
        self.change_guarded(
            |ws| ws.move_opens(id, folder_id),
            Access::on(AccessAction::Unmark, id, "move"),
            |ws| ws.rename_note_folder(id, folder_id),
        )
    }

    /// Pins a note to the top of its list, or unpins it.
    pub fn pin_note(&self, id: &str, pinned: bool) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.set_pinned(id, pinned))
    }

    /// Moves a note to the trash.
    pub fn trash_note(&self, id: &str) -> CmdResult<NoteSummary> {
        self.change(|ws| {
            log_if_guarded(ws, id, AccessAction::Trash)?;
            ws.trash_note(id)
        })
    }

    /// Takes a note back out of the trash.
    pub fn restore_note(&self, id: &str) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.restore_note(id))
    }

    /// Deletes a note for good; only a note already in the trash.
    pub fn purge_note(&self, id: &str) -> CmdResult<()> {
        self.change(|ws| {
            log_if_guarded(ws, id, AccessAction::Erase)?;
            ws.purge_note(id)
        })
    }

    /// Takes away a new note left with nothing in it in folder `made_in`;
    /// false when it holds anything or was moved, and then it stays.
    pub fn discard_note(&self, id: &str, made_in: Option<&str>) -> CmdResult<bool> {
        self.change(|ws| ws.discard_untouched(id, made_in))
    }

    /// The elements of canvas note `id`, as `(id, json)` pairs.
    pub fn canvas_elements(&self, id: &str) -> CmdResult<Vec<CanvasElement>> {
        self.with_note(id, |ws| {
            Ok(ws
                .canvas_elements(id)?
                .into_iter()
                .map(|(id, json)| CanvasElement { id, json })
                .collect())
        })
    }

    /// Writes one canvas element. The app sends its changes in batches through
    /// [`Backend::canvas_apply`]; the tests use this to set up one element.
    /// Like it, only on a drawing.
    pub fn canvas_put(&self, id: &str, element_id: &str, json: &str) -> CmdResult<NoteSummary> {
        let puts = [(element_id.to_owned(), json.to_owned())];
        self.change(|ws| ws.drawing_apply(id, &puts, &[]))
    }

    /// For tests: writes one element on note `id` of any kind, past the
    /// note's own rules, as a sync from another device does, to try how
    /// the app copes with a record changed under it. It is no window
    /// command: the window writes only through [`Backend::canvas_apply`].
    pub fn sync_put(&self, id: &str, element_id: &str, json: &str) -> CmdResult<NoteSummary> {
        let puts = [(element_id.to_owned(), json.to_owned())];
        self.change(|ws| ws.canvas_apply(id, &puts, &[]))
    }

    /// Writes `puts` and removes `removes` on canvas note `id` in one change.
    /// Refused on any other kind of note: those change only through their
    /// own typed operations (see `Workspace::drawing_apply`).
    pub fn canvas_apply(
        &self,
        id: &str,
        puts: Vec<CanvasElement>,
        removes: Vec<String>,
    ) -> CmdResult<NoteSummary> {
        let puts: Vec<(String, String)> = puts.into_iter().map(|e| (e.id, e.json)).collect();
        self.change(|ws| ws.drawing_apply(id, &puts, &removes))
    }

    /// Table note `id` as the editor shows it: columns and rows in order,
    /// each cell read as its column's type.
    pub fn table_read(&self, id: &str) -> CmdResult<qn_core::TableView> {
        self.with_note(id, |ws| ws.table_read(id))
    }

    /// Checks `ops` in order and saves them on table note `id` as one
    /// change; a refused op saves none of them.
    pub fn table_apply(&self, id: &str, ops: Vec<qn_core::TableOp>) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.table_apply(id, &ops))
    }

    /// Mind map note `id` as the editor shows it: the central idea first,
    /// then every node after its parent, siblings in their order.
    pub fn mindmap_read(&self, id: &str) -> CmdResult<qn_core::MindmapView> {
        self.with_note(id, |ws| ws.mindmap_read(id))
    }

    /// Checks `ops` in order and saves them on mind map note `id` as one
    /// change; a refused op saves none of them.
    pub fn mindmap_apply(&self, id: &str, ops: Vec<qn_core::MindmapOp>) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.mindmap_apply(id, &ops))
    }

    /// Mind map `id` as a Markdown outline, to copy.
    pub fn mindmap_outline(&self, id: &str) -> CmdResult<String> {
        self.with_note(id, |ws| ws.mindmap_outline(id))
    }

    /// A new text note in the map's folder holding mind map `id` as an outline.
    pub fn mindmap_to_note(&self, id: &str) -> CmdResult<NoteSummary> {
        // The copy would hold the map's text outside its mark: refused
        // while a guarded map is closed.
        self.change_guarded(
            |ws| ws.note_guarded(id),
            Access::on(AccessAction::Open, id, "copy"),
            |ws| ws.mindmap_to_note(id),
        )
    }

    /// Dashboard note `id` as the editor shows it: its name and its blocks
    /// in reading order.
    pub fn dashboard_read(&self, id: &str) -> CmdResult<qn_core::DashboardView> {
        self.with_note(id, |ws| ws.dashboard_read(id))
    }

    /// Checks `ops` in order and saves them on dashboard note `id` as one
    /// change; a refused op saves none of them.
    pub fn dashboard_apply(
        &self,
        id: &str,
        ops: Vec<qn_core::DashboardOp>,
    ) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.dashboard_apply(id, &ops))
    }

    /// Code note `id` as the editor opens it: name, language, code and the
    /// version its code edits are based on (they go through
    /// [`Backend::edit_note_at`], as a text note's do).
    pub fn code_read(&self, id: &str) -> CmdResult<qn_core::CodeView> {
        self.with_note(id, |ws| ws.code_read(id))
    }

    /// Saves changes to code note `id`'s name and language as one change; a
    /// refused op saves none of them.
    pub fn code_apply(&self, id: &str, ops: Vec<qn_core::CodeOp>) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.code_apply(id, &ops))
    }

    /// Text note `id`'s comments (phase 17, deliverable 4a), each
    /// thread placed in the text at version `at`, the one the editor shows.
    pub fn comments_read(&self, id: &str, at: &str) -> CmdResult<qn_core::CommentsView> {
        self.with_note(id, |ws| ws.comments_read(id, at))
    }

    /// Saves changes to text note `id`'s comments as one change and gives
    /// them back as they now stand; a refused op saves none of them.
    /// The change is kept even on a guarded note while its drawer is closed
    /// (a write is never refused), but then the view comes back empty and
    /// marked unread: it would otherwise hand out every thread and quoted
    /// passage that `comments_read` refuses.
    pub fn comments_apply(
        &self,
        id: &str,
        ops: Vec<qn_core::CommentOp>,
        at: &str,
    ) -> CmdResult<qn_core::CommentsView> {
        self.change(|ws| {
            let mut view = ws.comments_apply(id, ops, at)?;
            // The change is stored by now: a guard that cannot be read is
            // not an error (that would offer the change again) but hides
            // the view, which the window reads again.
            crate::sensitive::hide_comments_unless_open(&mut view, self.sensitive_hidden(ws, id));
            Ok(view)
        })
    }

    /// Extraction matrix `id` as the editor shows it (phase 16, deliverable
    /// 2): variables and rows in order, each row's article named, each cell
    /// with its page and words.
    pub fn matrix_read(&self, id: &str) -> CmdResult<qn_core::MatrixView> {
        self.matrix_read_as(id, false)
    }

    /// [`Backend::matrix_read`], with the rows of guarded articles held
    /// back while the drawer is closed, or while the window shows it closed
    /// (`shut`), phase 20, 8b2b. The drawer is read under the same hold of
    /// the vault as the matrix.
    pub fn matrix_read_as(&self, id: &str, shut: bool) -> CmdResult<qn_core::MatrixView> {
        self.with_note(id, |ws| {
            let hold = shut || !self.sensitive_open();
            ws.matrix_read_held(id, hold)
        })
    }

    /// Checks `ops` in order and saves them on matrix note `id` as one
    /// change; a refused op saves none of them.
    pub fn matrix_apply(&self, id: &str, ops: Vec<qn_core::MatrixOp>) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.matrix_apply(id, &ops))
    }

    /// Writes matrix `id` in `format` into `dir`, named after its title
    /// ("matriz" when it has none) under a name not taken there, with the
    /// headings in `labels`; says where it went and how many rows of
    /// guarded articles it left out. They go in only with `guarded`, which
    /// the window sends once the person said yes, and which needs the
    /// drawer open (phase 20, 8b2b): a file leaves the vault for good.
    pub fn matrix_save(
        &self,
        dir: &Path,
        id: &str,
        format: qn_core::MatrixFormat,
        labels: &qn_core::MatrixLabels,
        guarded: bool,
    ) -> CmdResult<SavedExport> {
        // The matrix's own mark, then the rows', under one hold.
        let out = self.export_guarded(id, guarded, format.extension(), |ws| {
            ws.matrix_export(id, format, labels, guarded)
        })?;
        let path = save_matrix(dir, &out.title, format, &out.bytes)?;
        Ok(SavedExport {
            path: path.display().to_string(),
            left_out: out.left_out,
        })
    }

    /// Screening `id` as the editor shows it (phase 16, deliverable 3):
    /// the searches, the reasons, each record with where it stands at both
    /// stages, and the PRISMA 2020 counts.
    pub fn screening_read(&self, id: &str) -> CmdResult<qn_core::ScreeningView> {
        self.screening_read_as(id, false)
    }

    /// [`Backend::screening_read`], with each guarded article named by its
    /// note's title alone while the drawer is closed, or while the window
    /// shows it closed (`shut`), phase 20, 8b2b.
    pub fn screening_read_as(&self, id: &str, shut: bool) -> CmdResult<qn_core::ScreeningView> {
        self.with_note(id, |ws| {
            let hold = shut || !self.sensitive_open();
            ws.screening_read_held(id, hold)
        })
    }

    /// The abstracts of `records` of screening `id`, by record id; a
    /// guarded article's stays back as in [`Backend::screening_read_as`],
    /// and goes out only once the access diary has its line, like opening
    /// the article: the title was always in the list, its text was not.
    pub fn screening_abstracts(
        &self,
        id: &str,
        records: &[String],
        shut: bool,
    ) -> CmdResult<BTreeMap<String, String>> {
        self.with_released(
            id,
            |ws| {
                let hold = shut || !self.sensitive_open();
                ws.screening_abstracts(id, records, hold)
            },
            |a| a.guarded.then_some(a.note.as_str()),
        )
        .map(|found| found.into_iter().map(|a| (a.record, a.text)).collect())
    }

    /// Checks `ops` in order and saves them on screening note `id` as one
    /// change; a refused op saves none of them.
    pub fn screening_apply(
        &self,
        id: &str,
        ops: Vec<qn_core::ScreeningOp>,
    ) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.screening_apply(id, &ops))
    }

    /// Brings a search's file into screening `id` as search `name` run on
    /// `date`, with its duplicates left out.
    pub fn screening_import(
        &self,
        id: &str,
        name: &str,
        date: &str,
        text: &str,
    ) -> CmdResult<qn_core::ScreeningImport> {
        self.change(|ws| ws.screening_import(id, name, date, text))
    }

    /// Writes screening `id`'s PRISMA diagram (an SVG image) into `dir`,
    /// named after its title, in the words of `labels`; says where it went.
    pub fn screening_save_prisma(
        &self,
        dir: &Path,
        id: &str,
        labels: &qn_core::PrismaLabels,
    ) -> CmdResult<PathBuf> {
        // The diagram leaves the vault: a guarded screening's goes in the
        // access diary each time, as an export (phase 20, 8c).
        let (title, svg) = self
            .with_access(Access::on(AccessAction::Export, id, "prisma"), |ws| {
                ws.screening_prisma_svg(id, labels)
            })?;
        save_titled(dir, &title, "prisma", "svg", svg.as_bytes())
    }

    /// Writes screening `id` as a CSV file into `dir`, named after its
    /// title, with the headings in `labels`; says where it went and how many
    /// records named a guarded article by its note's title alone. The
    /// article's record goes in only with `guarded`, the person's yes,
    /// which needs the drawer open (phase 20, 8b2b).
    pub fn screening_save_csv(
        &self,
        dir: &Path,
        id: &str,
        labels: &qn_core::ScreeningLabels,
        guarded: bool,
    ) -> CmdResult<SavedExport> {
        let out = self.export_guarded(id, guarded, "csv", |ws| {
            ws.screening_csv(id, labels, guarded)
        })?;
        let path = save_titled(dir, &out.title, "triagem", "csv", out.text.as_bytes())?;
        Ok(SavedExport {
            path: path.display().to_string(),
            left_out: out.left_out,
        })
    }

    /// Manuscript `id` as the editor shows it (phase 17, deliverable 1):
    /// its name, its word goal and its sections in order, each with its
    /// note's title, words and state.
    pub fn manuscript_read(&self, id: &str) -> CmdResult<qn_core::ManuscriptView> {
        self.manuscript_read_as(id, false)
    }

    /// [`Backend::manuscript_read`], with each sensitive section named by
    /// its title alone while the drawer is closed, or while the window
    /// shows it closed (`shut`), phase 20, 8b2b.
    pub fn manuscript_read_as(&self, id: &str, shut: bool) -> CmdResult<qn_core::ManuscriptView> {
        self.with_note(id, |ws| {
            let hold = shut || !self.sensitive_open();
            ws.manuscript_read_as(id, hold)
        })
    }

    /// Checks `ops` in order and saves them on manuscript `id` as one
    /// change; a refused op saves none of them.
    pub fn manuscript_apply(
        &self,
        id: &str,
        ops: Vec<qn_core::ManuscriptOp>,
    ) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.manuscript_apply(id, &ops))
    }

    /// Writes a new chapter titled `title` for manuscript `id`, as section
    /// `section` at level `depth` after the last section the vault holds;
    /// gives the new text note.
    pub fn manuscript_add_chapter(
        &self,
        id: &str,
        section: &str,
        title: &str,
        depth: u8,
    ) -> CmdResult<NoteSummary> {
        self.change(|ws| ws.manuscript_add_chapter(id, section, title, depth))
    }

    /// Writes manuscript `id` as a Markdown file into `dir`: put together
    /// now, or, with `version`, the text that version keeps. Named after
    /// the title ("manuscrito" when it has none); says where it went and
    /// how many sections were left out because their note could not be
    /// read (none for a version).
    /// The text now leaves the sensitive sections out unless `guarded`,
    /// the person's yes, which needs the drawer open (phase 20, 8b2b); a
    /// version keeps them, and its manuscript their mark, so it is read
    /// under the manuscript's own guard.
    pub fn manuscript_save(
        &self,
        dir: &Path,
        id: &str,
        version: Option<&str>,
        guarded: bool,
    ) -> CmdResult<ManuscriptSaved> {
        // A version is written whole, as it was kept: it waits for the
        // drawer whenever a chapter it may hold words of is guarded now.
        let out = match version {
            Some(v) => self.version_guarded(
                id,
                false,
                Access::on(AccessAction::Export, id, "version"),
                |ws| ws.manuscript_export_version(id, v),
            )?,
            None => {
                self.export_guarded(id, guarded, "md", |ws| ws.manuscript_export_as(id, guarded))?
            }
        };
        let path = save_titled(dir, &out.title, "manuscrito", "md", out.text.as_bytes())?;
        Ok(ManuscriptSaved {
            path: path.display().to_string(),
            skipped: out.skipped,
            left_out: out.left_out,
        })
    }

    /// Keeps the text manuscript `id` puts together now as version
    /// `version` named `name` (phase 17, deliverable 1b); says how many
    /// sections it left out.
    /// A version copies the sensitive sections' text into the manuscript,
    /// which takes their mark (phase 20, 8b2b): with one among them, the
    /// drawer must be open, as for reading them.
    pub fn manuscript_save_version(
        &self,
        id: &str,
        version: &str,
        name: &str,
    ) -> CmdResult<qn_core::VersionSaved> {
        let out = {
            let mut vault = self.lock_ws();
            let ws = vault.as_mut().ok_or_else(locked)?;
            // Read and kept under one hold of the vault: a mark set in
            // between cannot slip a section's text in unguarded.
            let guarded = !ws
                .manuscript_guarded_sections(id)
                .map_err(user_error)?
                .is_empty();
            self.sensitive_pass(guarded)?;
            ws.manuscript_save_version(id, version, name)
                .map_err(user_error)
        };
        self.poke();
        out
    }

    /// Manuscript `id` read for the thesis (phase 17, deliverables 2 and
    /// 3): each section read by the engine alone, as the editor shows it,
    /// and its citations formatted from the vault's references. A section
    /// the engine read with an error (or could not answer for) still goes
    /// out, without what failed, and is named in `section_errors`.
    /// The sensitive sections, and the works of sensitive notes, stay out
    /// unless `guarded`, the person's yes, which needs the drawer open
    /// (phase 20, 8b2b).
    fn thesis_read(&self, id: &str, guarded: bool) -> CmdResult<ThesisRead> {
        let source = self.export_guarded(id, guarded, "thesis", |ws| {
            ws.manuscript_thesis_as(id, guarded)
        })?;
        let mut trees = Vec::with_capacity(source.sections.len());
        let mut section_errors = Vec::new();
        for section in &source.sections {
            let req = RenderRequest {
                source: section.text.clone(),
                ..RenderRequest::default()
            };
            let nodes = match self.engine.tree(&req) {
                Ok(tree) => {
                    if tree.diagnostics.iter().any(|d| d.severity == "error") {
                        section_errors.push(section.title.clone());
                    }
                    tree.nodes
                }
                Err(EngineError::Engine(_)) => {
                    section_errors.push(section.title.clone());
                    serde_json::Value::Array(Vec::new())
                }
                Err(e) => return Err(engine_error(e)),
            };
            trees.push(nodes);
        }
        let mut groups = Vec::new();
        for nodes in &trees {
            qn_tese::tree::cite_groups(nodes, &mut groups);
        }
        let cites = self.with(|ws| ws.thesis_citations_as(&groups, guarded))?;
        Ok(ThesisRead {
            source,
            trees,
            cites,
            section_errors,
        })
    }

    /// Writes manuscript `id` as a thesis PDF laid out by the ABNT rules
    /// into `dir` (phase 17, deliverable 2): the manuscript as
    /// [`Backend::thesis_read`] reads it, laid out by Typst in the locked
    /// typesetter, with the chosen font family when this computer has it.
    /// Named after the title ("tese" when it has none); says where it went
    /// and what the person should know (sections, images or citations left
    /// out).
    pub fn manuscript_pdf(&self, dir: &Path, id: &str, guarded: bool) -> CmdResult<ThesisSaved> {
        let read = self.thesis_read(id, guarded)?;
        let built = qn_tese::abnt::build(
            &read.source.details,
            &read.sections(),
            &read.cites.marks,
            &read.cites.references,
        );
        let fonts = thesis_fonts(&font_dirs(), read.source.details.sans);
        let out = qn_leitor::typeset(&built.source, &fonts).map_err(|e| match e {
            qn_leitor::TypesetError::Failed => Msg::new("thesis_failed"),
            qn_leitor::TypesetError::Refused(why) => Msg::new("thesis_refused").with("detail", why),
        })?;
        let path = save_titled(dir, &read.source.details.title, "tese", "pdf", &out.pdf)?;
        // Found only when the typesetter loaded a regular face from the
        // files handed in: a broken file is not the font.
        Ok(read.saved(path, &built.notes, out.regular_font))
    }

    /// Writes manuscript `id` as a Word document laid out by the ABNT rules
    /// into `dir` (phase 17, deliverable 3): the same parts in the same
    /// order as the PDF, as styles and fields Word or LibreOffice lay out
    /// when the file opens. Nothing is typeset here and no font is needed:
    /// the file names the family and the program that opens it finds it.
    /// Named after the title ("tese" when it has none).
    pub fn manuscript_docx(&self, dir: &Path, id: &str, guarded: bool) -> CmdResult<ThesisSaved> {
        let read = self.thesis_read(id, guarded)?;
        let built = qn_tese::docx::build(
            &read.source.details,
            &read.sections(),
            &read.cites.marks,
            &read.cites.references,
        );
        let path = save_titled(
            dir,
            &read.source.details.title,
            "tese",
            "docx",
            &built.bytes,
        )?;
        Ok(read.saved(path, &built.notes, true))
    }

    /// Two texts of manuscript `id` compared by paragraph and by word:
    /// version `before` with version `after`, `None` for the text now.
    /// The text now leaves the sensitive sections out while the drawer is
    /// closed, or while the window shows it closed (`shut`), phase 20, 8b2b.
    pub fn manuscript_compare(
        &self,
        id: &str,
        before: Option<&str>,
        after: Option<&str>,
        shut: bool,
    ) -> CmdResult<qn_core::Comparison> {
        let run = |ws: &mut Workspace| {
            let hold = shut || !self.sensitive_open();
            ws.manuscript_compare_as(id, before, after, hold)
        };
        // The text now leaves a guarded chapter out while held; a version
        // keeps it as it was kept, so a side that is a version waits for
        // the drawer instead.
        if before.is_some() || after.is_some() {
            self.version_guarded(id, shut, Access::on(AccessAction::Open, id, "compare"), run)
        } else {
            self.with_note(id, run)
        }
    }

    /// One request to the engine, as it is.
    pub(crate) fn render_request(&self, req: &RenderRequest) -> CmdResult<Rendered> {
        self.engine.render(req).map_err(engine_error)
    }

    /// The engine's list of functions.
    pub fn functions(&self) -> CmdResult<Vec<FunctionInfo>> {
        self.engine.functions().map_err(engine_error)
    }

    /// Renders through the engine and converts its byte offsets to the
    /// UTF-16 positions the editor uses.
    pub fn render(&self, source: String, doctype: Option<String>) -> CmdResult<Rendered> {
        let req = RenderRequest {
            source,
            doctype,
            files: Default::default(),
        };
        let mut out = self.engine.render(&req).map_err(engine_error)?;
        let src = &req.source;
        for d in &mut out.diagnostics {
            d.start = byte_to_utf16(src, d.start);
            d.end = byte_to_utf16(src, d.end);
        }
        for o in &mut out.outline {
            o.start = byte_to_utf16(src, o.start);
            o.end = byte_to_utf16(src, o.end);
        }
        Ok(out)
    }
}

/// Writes `text` to a new file in `dir`. The name is the window's, cut to
/// a bare file name (no folder, no character a system refuses, not a name
/// Windows keeps for a device, not longer than any system takes); a name
/// already taken gets " (2)", " (3)" and so on, so nothing is overwritten.
/// A write that fails leaves no half-written file behind.
pub fn save_export(dir: &Path, name: &str, text: &str) -> CmdResult<PathBuf> {
    use std::io::Write;
    save_export_with(dir, name, "referencias.txt", |f| {
        f.write_all(text.as_bytes())
    })
}

/// What a saved attachment's name ends in, and the name it takes when
/// nothing usable is left of its own. Like a label on a jar: the contents
/// decide the label, never the name someone wrote on the lid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ending {
    /// The ending, dot included, in lowercase.
    ext: &'static str,
    /// The whole name used when the given one has nothing to keep.
    fallback: &'static str,
}

/// A kept PDF article.
pub const PDF_FILE: Ending = Ending {
    ext: ".pdf",
    fallback: "artigo.pdf",
};
/// A kept image, always a plain PNG (phase 20, deliverable 3b).
pub const PNG_FILE: Ending = Ending {
    ext: ".png",
    fallback: "imagem.png",
};

/// The ending for a kept file of type `mime`; anything but an image is a PDF,
/// the only other kind the vault keeps.
pub fn ending_for(mime: &str) -> Ending {
    if mime == qn_core::PNG_MIME {
        PNG_FILE
    } else {
        PDF_FILE
    }
}

/// Saves a copy of an attached file, opened, under a name not taken in `dir`.
/// The name always ends in the kind's own ending (in lowercase, so two
/// copies of one article clash alike on every system), so a file named to
/// look like a program cannot be left in the Downloads folder.
pub fn save_attachment(dir: &Path, name: &str, kind: Ending, bytes: &[u8]) -> CmdResult<PathBuf> {
    use std::io::Write;
    // The ending is judged on the name as it will be written, after the
    // same cleaning `save_export_with` does: "a.ex?e.pdf" and "a.exe .pdf"
    // would otherwise only turn into "a.exe" there, past the check.
    // The final ending goes before the cleaning, which would otherwise
    // turn "..pdf" into the name "pdf" by trimming its leading dots.
    let cleaned = sanitized(without_ending(name, kind.ext));
    let stem = without_runnable(&cleaned, kind.ext);
    // The cut to `MAX_STEM` could end the name right after a program's
    // ending, so the endings are dropped again on what the cut leaves.
    let mut cut = stem.len().min(MAX_STEM);
    while !stem.is_char_boundary(cut) {
        cut -= 1;
    }
    let stem = without_runnable(&stem[..cut], kind.ext);
    // A name with nothing but marks and dots would be cleaned down to the
    // extension alone; it takes the kind's fallback instead.
    let name = if !stem.chars().any(char::is_alphanumeric) {
        kind.fallback.to_string()
    } else {
        format!("{stem}{}", kind.ext)
    };
    save_export_with(dir, &name, kind.fallback, |f| f.write_all(bytes))
}

/// The QR code of `text` at the correction level the window names ("low",
/// "medium", "quartile" or "high"; phase 13 deliverable 6). Nothing is
/// stored or sent: the same text always gives the same drawing.
pub fn qr_code(text: &str, level: &str) -> CmdResult<qn_qr::Qr> {
    let level = qn_qr::Level::from_name(level)
        .ok_or_else(|| Msg::internal(format!("unknown QR level {level:?}")))?;
    qn_qr::Qr::new(text, level).map_err(|e| match e {
        qn_qr::QrError::Empty => Msg::new("qr_empty"),
        qn_qr::QrError::TooLong => Msg::new("qr_too_long").with("max", qn_qr::MAX_BYTES),
    })
}

/// Saves `qr` in `dir` as "qrcode.svg" or "qrcode.png" (`format` is "svg"
/// or "png"), under a name not taken there. The name is fixed, never taken
/// from the text, so what the code holds does not show in the folder and no
/// name can pass for a program.
pub fn save_qr(dir: &Path, qr: &qn_qr::Qr, format: &str) -> CmdResult<PathBuf> {
    use std::io::Write;
    let (name, bytes) = match format {
        "svg" => ("qrcode.svg", qr.svg().into_bytes()),
        "png" => ("qrcode.png", qr.png()),
        _ => return Err(Msg::internal(format!("unknown QR format {format:?}"))),
    };
    save_export_with(dir, name, name, |f| f.write_all(&bytes))
}

/// Saves an exported matrix in `dir` as "<title>.csv" or "<title>.xlsx".
/// The extension is always the format's own, so a title such as "a.exe"
/// gives "a.exe.csv", never a program. A title with no letter or digit
/// takes "matriz": cleaning "." would otherwise leave a bare "csv".
pub fn save_matrix(
    dir: &Path,
    title: &str,
    format: qn_core::MatrixFormat,
    bytes: &[u8],
) -> CmdResult<PathBuf> {
    save_titled(dir, title, "matriz", format.extension(), bytes)
}

/// Saves `bytes` in `dir` as "<title>.<ext>", under a name not taken
/// there. The extension is always `ext`, so a title such as "a.exe" gives
/// "a.exe.csv", never a program; a title with no letter or digit takes
/// `fallback`, since cleaning "." would otherwise leave a bare "csv".
pub fn save_titled(
    dir: &Path,
    title: &str,
    fallback: &str,
    ext: &str,
    bytes: &[u8],
) -> CmdResult<PathBuf> {
    use std::io::Write;
    save_titled_with(dir, title, fallback, ext, |f| f.write_all(bytes))
}

/// [`save_titled`] for a file `write` writes as it goes, such as a long
/// recording read from the vault a piece at a time.
pub(crate) fn save_titled_with(
    dir: &Path,
    title: &str,
    fallback: &str,
    ext: &str,
    write: impl Fn(&mut std::fs::File) -> std::io::Result<()>,
) -> CmdResult<PathBuf> {
    let fallback = format!("{fallback}.{ext}");
    let name = if title.chars().any(char::is_alphanumeric) {
        format!("{}.{ext}", title.trim())
    } else {
        fallback.clone()
    };
    save_export_with(dir, &name, &fallback, write)
}

/// The library's references as text, and how many guarded notes' records
/// it left out (phase 20, 8b2b).
#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReferencesText {
    pub text: String,
    pub left_out: usize,
}

/// Where an exported matrix or screening went, and how many of its rows
/// were for a guarded article the person did not say to put in (phase 20,
/// 8b2b): a matrix leaves those rows out, a screening names their article
/// by its note's title alone.
#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SavedExport {
    pub path: String,
    pub left_out: usize,
}

/// Where an exported manuscript went, and how many of its sections were
/// left out because their note could not be read (in the trash, deleted).
#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ManuscriptSaved {
    pub path: String,
    pub skipped: usize,
    /// Sensitive sections left out (phase 20, 8b2b).
    pub left_out: usize,
}

/// Where a thesis PDF went, and what it left out that the person should
/// know about.
#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThesisSaved {
    pub path: String,
    /// Sections whose note could not be read (in the trash, deleted).
    pub skipped: usize,
    /// Sensitive sections left out, and keys whose only work is a
    /// sensitive note's (phase 20, 8b2b): the person said no to them yet.
    pub left_out: usize,
    pub left_out_keys: Vec<String>,
    /// Images, which this version does not carry into the PDF.
    pub images_left_out: usize,
    /// Citation keys no reference has, and keys several references share:
    /// their marks show as the keys, and they are not in the list.
    pub unknown_keys: Vec<String>,
    pub shared_keys: Vec<String>,
    /// Why the citations could not be formatted, if they could not.
    pub format_error: Option<String>,
    /// Whether the chosen family (Times or Arial, or a free look-alike) was
    /// found here and loaded; when not, the PDF uses the serif font the
    /// app carries.
    pub font_found: bool,
    /// Titles of the sections the engine read with an error: they go out
    /// without what failed (an error box, or the whole section when the
    /// engine could not answer for it).
    pub section_errors: Vec<String>,
    /// Equations written as their LaTeX text (the Word document only), to
    /// be redone with Word's own equation editor.
    pub equations_as_text: usize,
}

/// A manuscript read for the thesis: its details and sections, the tree
/// the engine read from each section, the formatted citations, and the
/// sections read with an error.
struct ThesisRead {
    source: qn_core::ThesisSource,
    trees: Vec<serde_json::Value>,
    cites: qn_core::ThesisCitations,
    section_errors: Vec<String>,
}

impl ThesisRead {
    /// The sections as the thesis writers take them, each with its tree.
    fn sections(&self) -> Vec<qn_tese::abnt::Section<'_>> {
        self.source
            .sections
            .iter()
            .zip(&self.trees)
            .map(|(s, nodes)| qn_tese::abnt::Section {
                role: s.part,
                title: &s.title,
                depth: s.depth,
                nodes,
            })
            .collect()
    }

    /// What the person is told about the file saved at `path`.
    fn saved(self, path: PathBuf, notes: &qn_tese::tree::Notes, font_found: bool) -> ThesisSaved {
        ThesisSaved {
            path: path.display().to_string(),
            skipped: self.source.skipped,
            left_out: self.source.left_out,
            left_out_keys: self.cites.left_out,
            images_left_out: notes.images_left_out,
            unknown_keys: self.cites.unknown,
            shared_keys: self.cites.shared,
            format_error: self.cites.error,
            font_found,
            section_errors: self.section_errors,
            equations_as_text: notes.equations_as_text,
        }
    }
}

/// One font family the thesis may be set in: its file names, as Windows,
/// macOS and Linux's core-fonts package name them, and which of those are
/// its upright, regular face. Matched without regard to case.
struct FontFamily {
    files: &'static [&'static str],
    regular: &'static [&'static str],
}

/// Times New Roman, then its free look-alike (Liberation Serif).
const SERIF_FAMILIES: &[FontFamily] = &[
    FontFamily {
        files: &[
            "times.ttf",
            "timesbd.ttf",
            "timesi.ttf",
            "timesbi.ttf",
            "times new roman.ttf",
            "times new roman bold.ttf",
            "times new roman italic.ttf",
            "times new roman bold italic.ttf",
            "times_new_roman.ttf",
            "times_new_roman_bold.ttf",
            "times_new_roman_italic.ttf",
            "times_new_roman_bold_italic.ttf",
        ],
        regular: &["times.ttf", "times new roman.ttf", "times_new_roman.ttf"],
    },
    FontFamily {
        files: &[
            "liberationserif-regular.ttf",
            "liberationserif-bold.ttf",
            "liberationserif-italic.ttf",
            "liberationserif-bolditalic.ttf",
        ],
        regular: &["liberationserif-regular.ttf"],
    },
];
/// Arial, then its free look-alike (Liberation Sans).
const SANS_FAMILIES: &[FontFamily] = &[
    FontFamily {
        files: &[
            "arial.ttf",
            "arialbd.ttf",
            "ariali.ttf",
            "arialbi.ttf",
            "arial bold.ttf",
            "arial italic.ttf",
            "arial bold italic.ttf",
            "arial_bold.ttf",
            "arial_italic.ttf",
            "arial_bold_italic.ttf",
        ],
        regular: &["arial.ttf"],
    },
    FontFamily {
        files: &[
            "liberationsans-regular.ttf",
            "liberationsans-bold.ttf",
            "liberationsans-italic.ttf",
            "liberationsans-bolditalic.ttf",
        ],
        regular: &["liberationsans-regular.ttf"],
    },
];
/// Largest font file read: the families above are well under it.
const MAX_FONT_FILE: u64 = 32 * 1024 * 1024;
/// Most entries looked at while searching the font folders, and how deep:
/// enough for a full Linux font tree, bounded for a strange one.
const MAX_FONT_ENTRIES: usize = 50_000;
const MAX_FONT_DEPTH: usize = 5;

/// The folders this system keeps fonts in.
fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(windows) {
        if let Some(win) = std::env::var_os("WINDIR") {
            dirs.push(PathBuf::from(win).join("Fonts"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(
                PathBuf::from(local)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Fonts"),
            );
        }
    } else if cfg!(target_os = "macos") {
        dirs.push("/System/Library/Fonts".into());
        dirs.push("/Library/Fonts".into());
        dirs.extend(home.map(|h| h.join("Library").join("Fonts")));
    } else {
        dirs.push("/usr/share/fonts".into());
        dirs.push("/usr/local/share/fonts".into());
        if let Some(h) = home {
            dirs.push(h.join(".local").join("share").join("fonts"));
            dirs.push(h.join(".fonts"));
        }
    }
    dirs
}

/// The font files of the thesis's families found under `dirs`, read whole
/// (they are parsed only in the locked typesetter). A family is handed in
/// only with its regular face: Typst takes the first family listed, and a
/// bold or italic alone would set the whole text in that face. Folders are
/// walked without following links to other folders.
fn thesis_fonts(dirs: &[PathBuf], sans: bool) -> Vec<Vec<u8>> {
    let families = if sans { SANS_FAMILIES } else { SERIF_FAMILIES };
    let wanted = |name: &str| families.iter().any(|f| f.files.contains(&name));
    let mut found: Vec<(String, Vec<u8>)> = Vec::new();
    let mut seen = 0usize;
    let mut stack: Vec<(PathBuf, usize)> = dirs.iter().map(|d| (d.clone(), 0)).collect();
    'walk: while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_FONT_ENTRIES {
                break 'walk;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < MAX_FONT_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if !wanted(&name) || found.iter().any(|(seen, _)| *seen == name) {
                continue;
            }
            if let Some(bytes) = read_font_file(&path) {
                found.push((name, bytes));
            }
        }
    }
    let complete: Vec<&FontFamily> = families
        .iter()
        .filter(|f| {
            found
                .iter()
                .any(|(name, _)| f.regular.contains(&name.as_str()))
        })
        .collect();
    found
        .into_iter()
        .filter(|(name, _)| complete.iter().any(|f| f.files.contains(&name.as_str())))
        .map(|(_, bytes)| bytes)
        .collect()
}

/// A font file's bytes, when it is a plain file of at most
/// [`MAX_FONT_FILE`] bytes. The size is checked before anything is read,
/// and the read stops one byte past the limit, so a file that grew, a
/// device or a pipe in its place is never read whole.
fn read_font_file(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FONT_FILE {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).ok()?);
    file.take(MAX_FONT_FILE + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_FONT_FILE).then_some(bytes)
}

/// The antivirus found on this computer, as the save dialog shows it
/// (phase 14 deliverable 6).
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct AntivirusInfo {
    /// Its name ("ClamAV" or "Microsoft Defender").
    pub name: &'static str,
    /// Whether checking a file may send it off the computer.
    pub may_send: bool,
}

/// What became of a request to save a copy: saved, or held back because
/// the antivirus check did not come out clean. The window offers to save
/// anyway in the last three cases; the app never deletes anything itself.
#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SaveOutcome {
    /// Saved at `path`.
    Saved {
        /// Where the copy went.
        path: String,
    },
    /// The antivirus marked the file, with the signature's name if given.
    Flagged {
        /// The antivirus' name.
        scanner: &'static str,
        /// The signature it matched, if it said.
        signature: Option<String>,
    },
    /// Defender found something it did not remove, or could not finish:
    /// its answer does not tell which.
    Doubtful {
        /// The antivirus' name.
        scanner: &'static str,
    },
    /// The file was not checked: "none" (no antivirus found), "would_send"
    /// (the check could send the file away and the person did not agree),
    /// "too_big" or "failed".
    Unchecked {
        /// Why, as a code the window translates.
        reason: &'static str,
    },
}

/// What [`check_copy`] needs of an antivirus: [`qn_antivirus::Scanner`]
/// in the app, a stand-in in the tests.
pub trait Antivirus {
    /// Its name, as the window shows it.
    fn name(&self) -> &'static str;
    /// Whether a check may send the file off the computer.
    fn may_send_away(&self) -> bool;
    /// Its verdict on `bytes`, with `scratch` for a copy if it needs one.
    fn scan(&self, bytes: &[u8], scratch: &Path) -> qn_antivirus::Verdict;
}

impl Antivirus for qn_antivirus::Scanner {
    fn name(&self) -> &'static str {
        qn_antivirus::Scanner::name(self)
    }
    fn may_send_away(&self) -> bool {
        qn_antivirus::Scanner::may_send_away(self)
    }
    fn scan(&self, bytes: &[u8], scratch: &Path) -> qn_antivirus::Verdict {
        qn_antivirus::Scanner::scan(self, bytes, scratch)
    }
}

/// What to tell the window instead of saving, if anything, after asking
/// `scanner` (none found is `None`) about `bytes`. A check that may send
/// the file away runs only with `allow_send`; a clean verdict gives
/// `None`, and the copy is saved.
pub fn check_copy<A: Antivirus>(
    scanner: Option<&A>,
    allow_send: bool,
    bytes: &[u8],
    scratch: &Path,
) -> Option<SaveOutcome> {
    let Some(scanner) = scanner else {
        return Some(SaveOutcome::Unchecked { reason: "none" });
    };
    if scanner.may_send_away() && !allow_send {
        return Some(SaveOutcome::Unchecked {
            reason: "would_send",
        });
    }
    stop_for(scanner.scan(bytes, scratch), scanner.name())
}

/// A verdict from the antivirus named `scanner` as what to tell the
/// window, or `None` when the file is clean.
fn stop_for(verdict: qn_antivirus::Verdict, scanner: &'static str) -> Option<SaveOutcome> {
    use qn_antivirus::{Unchecked, Verdict};
    match verdict {
        Verdict::Clean => None,
        Verdict::Flagged(signature) => Some(SaveOutcome::Flagged { scanner, signature }),
        Verdict::Doubtful => Some(SaveOutcome::Doubtful { scanner }),
        Verdict::Unchecked(Unchecked::TooBig) => Some(SaveOutcome::Unchecked { reason: "too_big" }),
        Verdict::Unchecked(Unchecked::Failed) => Some(SaveOutcome::Unchecked { reason: "failed" }),
    }
}

/// A header the window sent URI-encoded (with `encodeURIComponent`), read
/// back as text. No header is `None`; one that does not decode to UTF-8 is
/// refused rather than read as something else.
pub fn header_text(raw: Option<&[u8]>) -> CmdResult<Option<String>> {
    let Some(raw) = raw else { return Ok(None) };
    let bad = || Msg::new("invalid_input").with("detail", "header");
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = raw.get(i + 1..i + 3).ok_or_else(bad)?;
            if !hex.iter().all(u8::is_ascii_hexdigit) {
                return Err(bad());
            }
            let hex = std::str::from_utf8(hex).map_err(|_| bad())?;
            out.push(u8::from_str_radix(hex, 16).map_err(|_| bad())?);
            i += 3;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map(Some).map_err(|_| bad())
}

/// Longest stem kept, in bytes: well under the 255 that file systems take,
/// leaving room for " (999)" and the extension.
pub(crate) const MAX_STEM: usize = 150;

/// The shared body of [`save_export`] and [`save_attachment`]: cleans `name` (or takes
/// `fallback`), adds " (2)" and so on until a name is free, and writes with `write` into a
/// file only this user can read. A write that fails leaves no file.
fn save_export_with(
    dir: &Path,
    name: &str,
    fallback: &str,
    write: impl Fn(&mut std::fs::File) -> std::io::Result<()>,
) -> CmdResult<PathBuf> {
    let clean = sanitized(name);
    let clean = if clean.is_empty() { fallback } else { &clean };
    let (stem, ext) = match clean.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && e.len() <= 16 => (s, format!(".{e}")),
        _ => (clean, String::new()),
    };
    let mut cut = stem.len().min(MAX_STEM);
    while !stem.is_char_boundary(cut) {
        cut -= 1;
    }
    let stem = stem[..cut].trim_end_matches(['.', ' ']);
    let fallback_stem = fallback.rsplit_once('.').map_or(fallback, |(s, _)| s);
    let stem = if stem.is_empty() { fallback_stem } else { stem };
    let stem = if windows_device(stem) {
        format!("_{stem}")
    } else {
        stem.to_string()
    };
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // The copy leaves the vault in clear: readable by this user only.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let (path, mut f) = first_free(
        dir,
        &stem,
        &ext,
        |path| options.open(path),
        "too many files with this name",
    )?;
    if let Err(e) = write(&mut f).and_then(|()| f.sync_all()) {
        drop(f);
        let _ = std::fs::remove_file(&path);
        return Err(Msg::new("export_save_failed").with("detail", e));
    }
    Ok(path)
}

/// The first of `stem` + `ext`, `stem (2)` + `ext`, ... (up to 999) in
/// `dir` that `create` makes there, with what it made. `create` must fail
/// with `AlreadyExists` on a name taken, never replace it; any other
/// failure stops the search. `taken` is the detail when all 999 are taken.
pub(crate) fn first_free<T>(
    dir: &Path,
    stem: &str,
    ext: &str,
    mut create: impl FnMut(&Path) -> std::io::Result<T>,
    taken: &str,
) -> CmdResult<(PathBuf, T)> {
    for n in 1..=999u32 {
        let name = if n == 1 {
            format!("{stem}{ext}")
        } else {
            format!("{stem} ({n}){ext}")
        };
        let path = dir.join(name);
        match create(&path) {
            Ok(made) => return Ok((path, made)),
            // Taken: the next name is tried at the top of the loop.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(Msg::new("export_save_failed").with("detail", e)),
        }
    }
    Err(Msg::new("export_save_failed").with("detail", taken))
}

/// `name` without folder marks, characters Windows refuses, control
/// characters, spaces at either end, dots at the start or dots and spaces
/// at the end: what [`save_export_with`] writes, before the fallback.
pub(crate) fn sanitized(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| {
            !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()
        })
        .collect();
    kept.trim()
        .trim_end_matches(['.', ' '])
        .trim_start_matches('.')
        .to_string()
}

/// `stem` without a final `ext` (".pdf" or ".png") and every program ending behind it
/// (phase 14 deliverable 5): with the extension hidden, "leia-me.exe.pdf"
/// would show as "leia-me.exe". "artigo.pdf.exe" comes out as "artigo",
/// and "a.exe.scr.pdf" cannot leave "a.exe" behind. Spaces and dots left
/// at the end go too, as Windows would drop them.
fn without_runnable<'a>(stem: &'a str, ext: &str) -> &'a str {
    let mut stem = without_ending(stem, ext).trim_end_matches(['.', ' ']);
    while let Some((before, suffix)) = stem.rsplit_once('.') {
        if !RUNNABLE.contains(&suffix.to_ascii_lowercase().as_str()) {
            break;
        }
        // The file's own ending (".pdf" or ".png") may sit before the
        // program one, as in "artigo.pdf.exe"; the program ending itself
        // must not be cut again from the stem, or "xcom.com" loses its "com".
        stem = without_ending(before, ext).trim_end_matches(['.', ' ']);
    }
    stem
}

/// `name` without a final `ext` (like ".pdf") in any case.
fn without_ending<'a>(name: &'a str, ext: &str) -> &'a str {
    match name.len().checked_sub(ext.len()) {
        Some(at) if name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(ext) => {
            &name[..at]
        }
        _ => name,
    }
}

/// Endings of files a system runs or opens as a program when clicked; one
/// at the end of a saved attachment's name is dropped (see [`save_attachment`]).
const RUNNABLE: &[&str] = &[
    "exe",
    "com",
    "scr",
    "pif",
    "bat",
    "cmd",
    "msi",
    "msp",
    "lnk",
    "url",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "hta",
    "ps1",
    "psm1",
    "reg",
    "cpl",
    "jar",
    "app",
    "command",
    "sh",
    "desktop",
    "appimage",
    "dmg",
    "pkg",
    "deb",
    "rpm",
    "iso",
    "html",
    "htm",
    "xhtml",
    "xht",
    "mht",
    "mhtml",
    "svg",
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "appinstaller",
    "application",
    "msc",
    "inf",
    "scf",
    "gadget",
    "vb",
    "ws",
    "wsc",
    "xll",
    "run",
];

/// Whether Windows takes the name for a device (CON, NUL, COM1 and so on),
/// whatever follows its first dot and in any case.
pub(crate) fn windows_device(stem: &str) -> bool {
    let base = stem.split('.').next().unwrap_or("").trim_end_matches(' ');
    let upper = base.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    // COM and LPT take one digit, 0 to 9, or a superscript 1, 2 or 3.
    let Some(rest) = upper
        .strip_prefix("COM")
        .or_else(|| upper.strip_prefix("LPT"))
    else {
        return false;
    };
    let mut chars = rest.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some('0'..='9' | '¹' | '²' | '³'), None)
    )
}

/// Where the engine executable is. A release build only runs the sidecar
/// that the bundle installs next to the app. A debug build may also take
/// `QD_ENGINE_BIN` or the development build in the repository.
pub fn engine_path() -> PathBuf {
    let exe_name = if cfg!(windows) {
        "qd-engine.exe"
    } else {
        "qd-engine"
    };
    // Only used to find the folder the bundle installed the app in, not to
    // decide whether anything is trusted: whoever can move or link the app
    // somewhere else can already run any program they like as this user.
    // This is also how Tauri itself finds sidecars.
    // nosemgrep: rust.lang.security.current-exe.current-exe
    let beside_app = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join(exe_name)));
    if cfg!(debug_assertions) {
        if let Some(candidate) = beside_app.filter(|c| c.is_file()) {
            return candidate;
        }
        if let Some(p) = std::env::var_os("QD_ENGINE_BIN") {
            return PathBuf::from(p);
        }
        return PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../engine/target/debug/qd-engine"
        ));
    }
    // A missing sidecar fails loudly when the engine starts, rather than
    // falling back to a path or variable that someone else could set.
    // An empty path (not a bare name, which the system would look up in PATH).
    beside_app.unwrap_or_default()
}

/// A backend whose vault lives in `tmp`, with the fast key derivation
/// of the tests.
#[cfg(test)]
pub(crate) fn backend_at(tmp: &tempfile::TempDir) -> Arc<Backend> {
    Arc::new(Backend::new(
        tmp.path().join("vault"),
        qn_engine_client::EngineClient::new(engine_path()),
        qn_core::KdfParams::insecure_fast(),
    ))
}

/// The vault password of the tests here.
#[cfg(test)]
pub(crate) const TEST_PW: &str = "pão de queijo às três da tarde";

/// [`backend_at`] with its vault made and open, under [`TEST_PW`].
#[cfg(test)]
pub(crate) fn made_backend_at(tmp: &tempfile::TempDir) -> Arc<Backend> {
    let b = backend_at(tmp);
    b.create(TEST_PW).unwrap();
    b
}

#[cfg(test)]
mod tests {
    use super::{
        Antivirus, MAX_FONT_DEPTH, MAX_FONT_FILE, PDF_FILE, PNG_FILE, SaveOutcome, check_copy,
        ending_for, header_text, qr_code, read_font_file, save_attachment, save_export,
        save_export_with, save_matrix, save_qr, stop_for, thesis_fonts, user_error,
    };
    use qn_core::{AttachmentError, CoreError, ImportError, LeftNote};
    use std::path::Path;

    /// Checks the message for chapter note "Métodos" (id "c") left by a
    /// failed link, in the folder or in this device's trash only: the
    /// code says which, and the note is named with the cause.
    fn chapter_left_says(trashed_here: bool, code: &str) {
        let m = user_error(CoreError::ChapterLeft {
            cause: Box::new(CoreError::NotFound("manuscrito".into())),
            left: LeftNote {
                id: "c".into(),
                title: "Métodos".into(),
            },
            trashed_here,
        });
        assert_eq!(m.code, code);
        assert_eq!(m.param("title"), Some("Métodos"));
        assert_eq!(m.cause.as_deref().map(|c| c.code), Some("not_found"));
        let ids: Vec<&str> = m.notes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["c"]);
        assert_eq!(m.notes[0].title, "Métodos");
    }

    /// A wrong share code and a damaged reference file are named by code
    /// and line, with no word in English for the window to show.
    #[test]
    fn a_wrong_code_and_a_damaged_file_leave_the_words_to_the_window() {
        let m = user_error(qn_core::parse_share_code("oi").unwrap_err());
        assert_eq!((m.code, m.params.len()), ("share_code_invalid", 0));
        let refused = |text: &str| {
            let why = qn_cite::read(text).unwrap_err();
            user_error(ImportError::Unreadable(why).into())
        };
        let m = refused("TY  - JOUR\nTI  - x\nTY  - BOOK\n");
        assert_eq!(m.code, "import_unreadable_line");
        assert_eq!(
            serde_json::to_value(&m.params).unwrap(),
            serde_json::json!({ "line": 3 })
        );
        let m = refused("[1]");
        assert_eq!((m.code, m.params.len()), ("import_unreadable", 0));
    }

    #[test]
    fn a_chapter_left_in_the_folder_is_named_with_its_cause() {
        chapter_left_says(false, "chapter_left");
    }

    /// A vault a newer app opened is named so (update the app), not shown
    /// as a database error.
    #[test]
    fn a_vault_from_a_newer_app_says_to_update() {
        let m = user_error(CoreError::Store(qn_core::StoreError::NewerVault {
            found: 99,
            known: 23,
        }));
        assert_eq!(m.code, "newer_vault");
    }

    #[test]
    fn a_chapter_left_in_this_trash_only_says_it_may_come_back() {
        chapter_left_says(true, "chapter_left_trash_here");
    }

    #[test]
    fn an_import_that_left_notes_says_how_many_and_why() {
        let m = user_error(CoreError::ImportLeftNotes {
            cause: Box::new(CoreError::NotFound("pasta".into())),
            left: vec![
                LeftNote {
                    id: "a".into(),
                    title: "Sono e exercício".into(),
                },
                LeftNote {
                    id: "b".into(),
                    title: "  ".into(),
                },
            ],
        });
        assert_eq!(m.code, "import_left_notes");
        assert_eq!(m.number_param("count"), Some(2));
        assert_eq!(m.cause.as_deref().map(|c| c.code), Some("not_found"));
        // Every note goes to the window, with its id to open it and its
        // title as it is (the window says "Sem título" for a blank one).
        let ids: Vec<&str> = m.notes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert_eq!(m.notes[0].title, "Sono e exercício");
        // However many there are: none is left out.
        let many = user_error(CoreError::ImportLeftNotes {
            cause: Box::new(CoreError::NotFound("pasta".into())),
            left: (0..2000)
                .map(|i| LeftNote {
                    id: format!("n{i}"),
                    title: "Mesmo título".into(),
                })
                .collect(),
        });
        assert_eq!(many.notes.len(), 2000);
        assert_eq!(many.notes[1999].id, "n1999");
        assert_eq!(many.number_param("count"), Some(2000));
        let json = serde_json::to_value(&many).unwrap();
        assert_eq!(json["notes"][1999]["id"], "n1999");
    }

    #[test]
    fn an_export_never_overwrites_and_stays_in_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let a = save_export(dir.path(), "Artigos.bib", "um").unwrap();
        let b = save_export(dir.path(), "Artigos.bib", "dois").unwrap();
        assert_eq!(a.file_name().unwrap(), "Artigos.bib");
        assert_eq!(b.file_name().unwrap(), "Artigos (2).bib");
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "um");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "dois");
        let c = save_export(dir.path(), "../../fora/..bib", "três").unwrap();
        assert_eq!(c.parent().unwrap(), dir.path());
        let d = save_export(dir.path(), " .. ", "quatro").unwrap();
        assert_eq!(d.file_name().unwrap(), "referencias.txt");
    }

    #[test]
    fn a_name_windows_keeps_for_a_device_gets_a_prefix() {
        let dir = tempfile::tempdir().unwrap();
        for (asked, got) in [
            ("CON.bib", "_CON.bib"),
            ("nul.ris", "_nul.ris"),
            ("Com1.json", "_Com1.json"),
            ("lpt9", "_lpt9"),
            ("aux.tar.bib", "_aux.tar.bib"),
            ("Console.bib", "Console.bib"),
            ("COM0.bib", "_COM0.bib"),
            ("COM¹.bib", "_COM¹.bib"),
            ("lpt³.ris", "_lpt³.ris"),
            ("CONOUT$.bib", "_CONOUT$.bib"),
            ("COM10.bib", "COM10.bib"),
            ("Comédia.bib", "Comédia.bib"),
        ] {
            let p = save_export(dir.path(), asked, "x").unwrap();
            assert_eq!(p.file_name().unwrap(), got, "{asked}");
        }
    }

    #[test]
    fn a_very_long_name_is_cut_and_still_saved() {
        let dir = tempfile::tempdir().unwrap();
        let long = format!("{}.bib", "ção".repeat(120));
        let a = save_export(dir.path(), &long, "um").unwrap();
        let b = save_export(dir.path(), &long, "dois").unwrap();
        let name = a.file_name().unwrap().to_str().unwrap().to_string();
        assert!(name.len() <= 160, "{}", name.len());
        assert!(name.ends_with(".bib") && name.starts_with("ção"));
        assert!(b.to_str().unwrap().ends_with(" (2).bib"));
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "dois");
    }

    #[test]
    fn a_write_that_fails_leaves_no_file() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let r = save_export_with(dir.path(), "Artigos.bib", "referencias.txt", |f| {
            f.write_all(b"metade")?;
            Err(std::io::Error::other("disco cheio"))
        });
        assert!(r.is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// An antivirus that answers `verdict` and counts how often it is asked.
    struct Fake {
        may_send: bool,
        verdict: qn_antivirus::Verdict,
        asked: std::cell::Cell<u32>,
    }

    impl Antivirus for Fake {
        fn name(&self) -> &'static str {
            "Microsoft Defender"
        }
        fn may_send_away(&self) -> bool {
            self.may_send
        }
        fn scan(&self, _: &[u8], _: &Path) -> qn_antivirus::Verdict {
            self.asked.set(self.asked.get() + 1);
            self.verdict.clone()
        }
    }

    #[test]
    fn a_check_that_may_send_the_file_away_runs_only_when_agreed() {
        use qn_antivirus::Verdict;
        let scratch = Path::new("/nowhere");
        let fake = |may_send, verdict| Fake {
            may_send,
            verdict,
            asked: std::cell::Cell::new(0),
        };
        // No antivirus on this computer: nothing is asked, the window is told.
        assert_eq!(
            check_copy::<Fake>(None, true, b"%PDF", scratch),
            Some(SaveOutcome::Unchecked { reason: "none" })
        );
        // May send and the person did not agree: the file is never shown.
        let sends = fake(true, Verdict::Clean);
        assert_eq!(
            check_copy(Some(&sends), false, b"%PDF", scratch),
            Some(SaveOutcome::Unchecked {
                reason: "would_send"
            })
        );
        assert_eq!(sends.asked.get(), 0);
        // Agreed, or nothing leaves the computer: asked once, clean saves.
        assert_eq!(check_copy(Some(&sends), true, b"%PDF", scratch), None);
        assert_eq!(sends.asked.get(), 1);
        let local = fake(false, Verdict::Doubtful);
        assert_eq!(
            check_copy(Some(&local), false, b"%PDF", scratch),
            Some(SaveOutcome::Doubtful {
                scanner: "Microsoft Defender"
            })
        );
        assert_eq!(local.asked.get(), 1);
    }

    #[test]
    fn only_a_clean_verdict_lets_the_copy_be_saved() {
        use qn_antivirus::{Unchecked, Verdict};
        assert_eq!(stop_for(Verdict::Clean, "ClamAV"), None);
        assert_eq!(
            stop_for(Verdict::Flagged(Some("Eicar".into())), "ClamAV"),
            Some(SaveOutcome::Flagged {
                scanner: "ClamAV",
                signature: Some("Eicar".into())
            })
        );
        assert_eq!(
            stop_for(Verdict::Doubtful, "Microsoft Defender"),
            Some(SaveOutcome::Doubtful {
                scanner: "Microsoft Defender"
            })
        );
        assert_eq!(
            stop_for(Verdict::Unchecked(Unchecked::TooBig), "ClamAV"),
            Some(SaveOutcome::Unchecked { reason: "too_big" })
        );
        assert_eq!(
            stop_for(Verdict::Unchecked(Unchecked::Failed), "ClamAV"),
            Some(SaveOutcome::Unchecked { reason: "failed" })
        );
        // The window reads the outcome by its "kind".
        let json = serde_json::to_value(SaveOutcome::Saved { path: "/x".into() }).expect("json");
        assert_eq!(json, serde_json::json!({ "kind": "saved", "path": "/x" }));
    }

    #[cfg(unix)]
    #[test]
    fn a_copy_saved_outside_the_vault_is_readable_by_this_user_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        for p in [
            save_attachment(dir.path(), "Laudo.pdf", PDF_FILE, b"%PDF-1").unwrap(),
            save_export(dir.path(), "Artigos.bib", "@article{a}").unwrap(),
            save_qr(dir.path(), &qr_code("x", "low").unwrap(), "png").unwrap(),
        ] {
            let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{}", p.display());
        }
    }

    #[test]
    fn a_qr_code_is_saved_under_a_fixed_name_that_never_shows_its_text() {
        let dir = tempfile::tempdir().unwrap();
        let qr = qr_code("senha-que-nao-deve-aparecer.exe", "medium").unwrap();
        let svg = save_qr(dir.path(), &qr, "svg").unwrap();
        let png = save_qr(dir.path(), &qr, "png").unwrap();
        let again = save_qr(dir.path(), &qr, "png").unwrap();
        let names: Vec<_> = [&svg, &png, &again]
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["qrcode.svg", "qrcode.png", "qrcode (2).png"]);
        assert_eq!(std::fs::read_to_string(&svg).unwrap(), qr.svg());
        assert_eq!(std::fs::read(&png).unwrap(), qr.png());
        assert_eq!(
            save_qr(dir.path(), &qr, "exe").unwrap_err().code,
            "internal"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[test]
    fn a_matrix_is_saved_under_its_title_and_always_its_format_s_ending() {
        use qn_core::MatrixFormat::{Csv, Xlsx};
        let dir = tempfile::tempdir().unwrap();
        let names: Vec<String> = [
            ("Revisão: sono", Csv),
            ("Revisão: sono", Csv),
            ("relatorio.exe", Xlsx),
            (" . ", Csv),
            ("", Xlsx),
        ]
        .into_iter()
        .map(|(title, format)| {
            let p = save_matrix(dir.path(), title, format, b"x").unwrap();
            assert_eq!(std::fs::read(&p).unwrap(), b"x");
            p.file_name().unwrap().to_string_lossy().into_owned()
        })
        .collect();
        assert_eq!(
            names,
            [
                "Revisão sono.csv",
                "Revisão sono (2).csv",
                "relatorio.exe.xlsx",
                "matriz.csv",
                "matriz.xlsx"
            ]
        );
    }

    #[test]
    fn a_qr_code_says_why_a_text_cannot_become_one() {
        assert_eq!(qr_code("  ", "low").unwrap_err().code, "qr_empty");
        let long = qr_code(&"a".repeat(qn_qr::MAX_BYTES + 1), "low").unwrap_err();
        assert_eq!(long.code, "qr_too_long");
        assert_eq!(long.param("max"), Some("2953"));
        assert_eq!(qr_code("a", "best").unwrap_err().code, "internal");
    }

    #[test]
    fn the_window_keeps_no_browser_profile_on_disk() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let windows = conf["app"]["windows"].as_array().unwrap();
        assert!(!windows.is_empty());
        for w in windows {
            assert_eq!(w["incognito"], serde_json::Value::Bool(true), "{w}");
        }
    }

    #[test]
    fn a_saved_pdf_always_ends_in_pdf_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let a = save_attachment(dir.path(), "Artigo.pdf", PDF_FILE, b"%PDF-1").unwrap();
        let b = save_attachment(dir.path(), "Artigo.PDF", PDF_FILE, b"%PDF-2").unwrap();
        assert_eq!(a.file_name().unwrap(), "Artigo.pdf");
        assert_eq!(b.file_name().unwrap(), "Artigo (2).pdf");
        assert_eq!(std::fs::read(&b).unwrap(), b"%PDF-2");
        // A name made to pass for a program still lands as a PDF.
        let c = save_attachment(dir.path(), "leia-me.exe", PDF_FILE, b"%PDF-3").unwrap();
        assert_eq!(c.file_name().unwrap(), "leia-me.pdf");
        // A double ending, a program's ending in capitals and one behind
        // ".pdf" are cut; an ordinary dot in the name stays.
        for (given, saved) in [
            ("artigo.pdf.exe", "artigo.pdf"),
            ("Resumo.SCR.pdf", "Resumo.pdf"),
            ("a.exe.scr.pdf", "a.pdf"),
            ("a.ex?e.pdf", "a.pdf"),
            ("a.exe .pdf", "a.pdf"),
            ("setup.MSIX.pdf", "setup.pdf"),
            // Only the program ending goes: the letters before it stay.
            ("xcom.com.pdf", "xcom.pdf"),
            ("Silva et al. 2021.pdf", "Silva et al. 2021.pdf"),
        ] {
            let own = tempfile::tempdir().unwrap();
            let p = save_attachment(own.path(), given, PDF_FILE, b"%PDF-7").unwrap();
            assert_eq!(p.file_name().unwrap(), saved, "{given}");
        }
        // Nothing usable in the name: the PDF fallback, not the references one.
        let d = save_attachment(dir.path(), "???", PDF_FILE, b"%PDF-4").unwrap();
        assert_eq!(d.file_name().unwrap(), "artigo.pdf");
        let e = save_attachment(dir.path(), "../../fora.pdf", PDF_FILE, b"%PDF-5").unwrap();
        assert_eq!(e.parent().unwrap(), dir.path());
        let f = save_attachment(dir.path(), "..pdf", PDF_FILE, b"%PDF-6").unwrap();
        assert_eq!(f.file_name().unwrap(), "artigo (2).pdf");
    }

    #[test]
    fn a_saved_image_always_ends_in_png() {
        let dir = tempfile::tempdir().unwrap();
        for (given, saved) in [
            ("Raio-X.png", "Raio-X.png"),
            ("Raio-X.PNG", "Raio-X (2).png"),
            ("foto.exe", "foto.png"),
            ("foto.png.scr", "foto (2).png"),
            ("xcom.com.png", "xcom.png"),
            ("???", "imagem.png"),
            ("..png", "imagem (2).png"),
        ] {
            let p = save_attachment(dir.path(), given, PNG_FILE, b"\x89PNG").unwrap();
            assert_eq!(p.file_name().unwrap(), saved, "{given}");
        }
        assert_eq!(ending_for(qn_core::PNG_MIME), PNG_FILE);
        assert_eq!(ending_for(qn_core::PDF_MIME), PDF_FILE);
        assert_eq!(ending_for("text/html"), PDF_FILE);
    }

    #[test]
    fn each_attachment_refusal_has_its_own_message() {
        let m = user_error(CoreError::Attachment(AttachmentError::TooLarge));
        assert_eq!(m.code, "attachment_too_large");
        assert_eq!(m.number_param("megabytes"), Some(100));
        for (e, code) in [
            (AttachmentError::NotPdf, "attachment_not_pdf"),
            (AttachmentError::NotImage, "attachment_not_image"),
            (AttachmentError::WrongNote, "attachment_wrong_note"),
            (AttachmentError::InTrash, "attachment_in_trash"),
            (AttachmentError::Damaged, "attachment_damaged"),
            (AttachmentError::CannotClean, "attachment_cannot_clean"),
            (AttachmentError::ReaderFailed, "attachment_reader_failed"),
        ] {
            assert_eq!(user_error(CoreError::Attachment(e)).code, code);
        }
    }

    #[test]
    fn each_version_refusal_names_its_limit() {
        use qn_core::VersionRefusal as R;
        let full = user_error(CoreError::ManuscriptVersion(R::Full));
        assert_eq!(full.code, "version_full");
        assert_eq!(full.number_param("count"), Some(50));
        let large = user_error(CoreError::ManuscriptVersion(R::TooLarge));
        assert_eq!(large.code, "version_too_large");
        assert_eq!(large.number_param("megabytes"), Some(2));
        let room = user_error(CoreError::ManuscriptVersion(R::NoRoom));
        assert_eq!(room.code, "version_no_room");
        assert_eq!(room.number_param("megabytes"), Some(6));
        let sync = user_error(CoreError::ManuscriptVersion(R::NoSyncRoom));
        assert_eq!(sync.code, "version_no_sync_room");
        assert_eq!(sync.number_param("megabytes"), Some(7));
        assert_eq!(
            user_error(CoreError::ManuscriptVersion(R::Empty)).code,
            "version_empty"
        );
    }

    #[test]
    fn a_header_comes_back_as_the_window_encoded_it() {
        assert_eq!(header_text(None).unwrap(), None);
        assert_eq!(
            header_text(Some(b"Sono%20e%20exerc%C3%ADcio.pdf"))
                .unwrap()
                .as_deref(),
            Some("Sono e exercício.pdf")
        );
        assert!(header_text(Some(b"quebrado%2")).is_err());
        assert!(header_text(Some(b"%zz")).is_err());
        assert!(header_text(Some(b"%FF%FE")).is_err());
        // "%+1" is not hex, though from_str_radix would take a sign.
        assert!(header_text(Some(b"%+1")).is_err());
    }

    /// The thesis's fonts are found by file name, in any case and at any
    /// depth up to the limit, each name read once, the other family and
    /// other fonts left alone; with none, the PDF says the app's font was
    /// used.
    #[test]
    fn thesis_fonts_are_found_by_name_once_each() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let deep = tmp.path().join("b").join("truetype").join("msttcorefonts");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(a.join("Times.TTF"), b"serif").unwrap();
        std::fs::write(deep.join("times.ttf"), b"same name, again").unwrap();
        std::fs::write(deep.join("LiberationSerif-Bold.ttf"), b"bold").unwrap();
        std::fs::write(deep.join("arial.ttf"), b"sans").unwrap();
        std::fs::write(deep.join("Comic.ttf"), b"other").unwrap();
        let dirs = [tmp.path().to_path_buf()];

        // One times.ttf; Liberation Serif's bold goes without its regular face.
        let serif = thesis_fonts(&dirs, false);
        assert_eq!(serif.len(), 1);
        assert!(serif[0] == b"serif" || serif[0] == b"same name, again");
        assert_eq!(thesis_fonts(&dirs, true), vec![b"sans".to_vec()]);
        // A bold face alone is not handed in: it would set the whole text
        // in bold while the notice says the app's font was used.
        let bold_only = tmp.path().join("bold-only");
        std::fs::create_dir_all(&bold_only).unwrap();
        std::fs::write(bold_only.join("ArialBD.ttf"), b"bold").unwrap();
        assert!(thesis_fonts(&[bold_only], true).is_empty());
        // Times bold beside Liberation's regular: Times, listed first, would
        // set the text in bold, so only the complete family goes in.
        let mixed = tmp.path().join("mixed");
        std::fs::create_dir_all(&mixed).unwrap();
        std::fs::write(mixed.join("timesbd.ttf"), b"times bold").unwrap();
        std::fs::write(mixed.join("LiberationSerif-Regular.ttf"), b"lib").unwrap();
        std::fs::write(mixed.join("LiberationSerif-Bold.ttf"), b"lib bold").unwrap();
        let mut picked = thesis_fonts(&[mixed], false);
        picked.sort();
        assert_eq!(picked, vec![b"lib".to_vec(), b"lib bold".to_vec()]);

        // Too deep, or nowhere: nothing is found.
        let mut far = tmp.path().join("far");
        for _ in 0..=MAX_FONT_DEPTH {
            far = far.join("d");
        }
        std::fs::create_dir_all(&far).unwrap();
        std::fs::write(far.join("arial.ttf"), b"too deep").unwrap();
        assert!(thesis_fonts(&[tmp.path().join("far")], true).is_empty());
        assert!(thesis_fonts(&[tmp.path().join("none")], false).is_empty());
    }

    #[test]
    fn a_font_file_too_large_or_not_a_file_is_never_read() {
        let tmp = tempfile::tempdir().unwrap();
        let big = tmp.path().join("big");
        std::fs::File::create(&big)
            .unwrap()
            .set_len(MAX_FONT_FILE + 1)
            .unwrap();
        assert_eq!(read_font_file(&big), None);
        let small = tmp.path().join("small");
        std::fs::write(&small, b"font").unwrap();
        assert_eq!(read_font_file(&small), Some(b"font".to_vec()));
        assert_eq!(read_font_file(tmp.path()), None);
        // A pipe named like a font would block a plain read forever.
        #[cfg(unix)]
        {
            let fifo = tmp.path().join("times.ttf");
            // Without mkfifo the case is not checked, so its absence fails.
            let made = std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .expect("mkfifo runs");
            assert!(made.success(), "mkfifo made the pipe");
            assert_eq!(read_font_file(&fifo), None);
            assert!(thesis_fonts(&[tmp.path().to_path_buf()], false).is_empty());
        }
    }
}
