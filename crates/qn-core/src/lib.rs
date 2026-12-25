//! Quark Notes domain logic.
//!
//! A [`Workspace`] is one unlocked vault on this device: the key tree, the
//! encrypted database and the notes as Loro CRDT documents. Every edit is
//! stored as a small CRDT update, so two devices (or two people) can edit
//! the same note offline and merge later without conflicts.

mod access;
pub use access::AccessAction;
pub use portable::{PORTABLE_FORMAT, PortableNote};
mod ask;
mod attachment;
mod backlinks;
mod citeid;
mod cloud;
mod code;
mod comments;
mod compare;
mod cover;
mod dashboard;
mod doc;
mod edits;
mod erase;
mod error;
mod fences;
mod figure_search;
pub mod folder_style;
mod graph;
mod grobid;
mod guard;
mod highlight;
mod history;
mod idle;
mod image_search;
mod keyed;
mod library;
mod links;
mod manifest;
mod manuscript;
mod matrix;
#[cfg(test)]
mod medida;
mod meeting;
mod memory;
mod mindmap;
mod password;
mod pdf_search;
mod playground;
mod portable;
mod refcheck;
mod related;
mod rotation;
mod screening;
mod scrub_merge;
mod semantic;
mod sensitive;
pub use sensitive::PasswordAsk;
mod sheet;
mod site;
mod suggestions;
mod summary;
mod sync;
mod table;
mod tasks;
mod thesis;
#[cfg(test)]
mod trabalho;
mod workspace;
mod zotero;

pub use ask::{MAX_PASSAGES, Passage};
pub use attachment::{
    AttachmentError, AttachmentInfo, IncomingAttachment, MAX_ATTACHMENT_BYTES, PDF_MIME, PNG_MIME,
    PdfAdded,
};
pub use backlinks::{MAX_REFERRERS, MAX_SNIPPETS, Referrer, Referrers, Snippet};
pub use citeid::{CiteId, CitedReference};
pub use cloud::{CloudChoice, MAX_CLOUD_KEY_BYTES, check_cloud_key};
pub use code::{CodeOp, CodeView, MAX_CODE_LANG, MAX_CODE_OPS, MAX_CODE_TITLE};
pub use comments::{
    CommentOp, CommentPlace, CommentThread, CommentsView, MAX_COMMENT, MAX_COMMENT_OPS,
    MAX_COMMENT_QUOTE, MAX_COMMENTER_NAME, MAX_COMMENTS, NoteComment,
};
pub use compare::{Change, Comparison, Paragraph, Piece};
pub use cover::{
    COVER_ELEMENT, COVER_FIELDS, CoverChoice, CoverContext, CoverKind, CoverRequest, CoverTemplate,
    DEFAULT_SCIENTIFIC, MAX_COVER_NAME, MAX_COVER_SOURCE, MAX_COVER_TEMPLATES, NoteCover, ink_for,
};
pub use dashboard::{
    BlockKind, DASHBOARD_COLUMNS, DashBlock, DashboardOp, DashboardView, LIST_LIMITS,
    MAX_BLOCK_ROWS, MAX_BLOCK_TITLE, MAX_DASHBOARD_BLOCKS, MAX_DASHBOARD_OPS, MAX_DASHBOARD_TITLE,
};
pub use doc::{NoteDoc, TextEdit};
pub use erase::ErasedVault;
pub use error::{CoreError, LeftNote, Result};
pub use figure_search::{FIGURE_SCAN_PAGES, FIGURE_SIDE, MAX_FIGURE_PAGES, pdf_figure_pictures};
pub use graph::{
    Graph, GraphFilter, GraphNode, GraphParts, MAX_GRAPH_NOTES, MAX_NOTE_GRAPH, MAX_STEPS,
};
pub use grobid::{GrobidServer, GrobidUrlProblem, MAX_GROBID_URL_BYTES, parse_grobid_url};
pub use guard::{FREE_ATTEMPTS, wait_after};
pub use highlight::{
    HIGHLIGHT_PREFIX, Highlight, HighlightMade, HighlightRect, MAX_HIGHLIGHT_CHARS,
    MAX_HIGHLIGHT_PAGE, MAX_HIGHLIGHT_RECTS, MAX_HIGHLIGHTS, PdfSource, SOURCE_ELEMENT,
};
pub use idle::{IDLE_LOCK_DEFAULT_MIN, IDLE_LOCK_MAX_MIN};
pub use library::{
    CSL_ELEMENT, ImportError, ImportReport, LibraryEntry, MAX_IMPORT_BYTES, MAX_IMPORT_REFS,
    ReferencesExport, STUDY_KEY, TITLE_FROM_FILE,
};
pub use manuscript::{
    MAX_DEPTH, MAX_MANUSCRIPT_HISTORY, MAX_MANUSCRIPT_OPS, MAX_MANUSCRIPT_SECTIONS,
    MAX_MANUSCRIPT_TITLE, MAX_MANUSCRIPT_VERSIONS, MAX_VERSION_BYTES, MAX_VERSION_NAME,
    MAX_VERSIONS_BYTES, MAX_WORD_GOAL, ManuscriptExport, ManuscriptOp, ManuscriptSection,
    ManuscriptVersion, ManuscriptView, SectionState, VersionRefusal, VersionSaved, word_count,
};
pub use matrix::{
    MAX_MATRIX_CELL, MAX_MATRIX_COLUMNS, MAX_MATRIX_OPS, MAX_MATRIX_ROWS, MAX_MATRIX_TITLE,
    MAX_VARIABLE_ASK, MAX_VARIABLE_NAME, MatrixArticle, MatrixCell, MatrixColumn, MatrixExport,
    MatrixFormat, MatrixLabels, MatrixOp, MatrixRow, MatrixView,
};
pub use meeting::{
    MAX_CONSENT_BYTES, MAX_KEEP_DAYS, MAX_LINE_BYTES, MAX_MEETING_SECONDS, MAX_SPEAKER_CHARS,
    MAX_TRANSCRIPT_DAYS, MAX_VOICES, MEETING_RATE, MICROPHONE, Meeting, MeetingLine,
    MeetingSpeaker, MeetingTranscript, SYSTEM_SOUND, fit_line,
};
pub use memory::{
    ChatMessage, ChatSource, ChatSummary, Fact, MAX_FACT_CHARS, MAX_FACTS, MAX_MESSAGE_CHARS, Role,
    chat_excerpt,
};
pub use mindmap::{
    MAX_MINDMAP_DEPTH, MAX_MINDMAP_NODES, MAX_MINDMAP_OPS, MAX_NODE_TEXT, MINDMAP_ROOT, MindNode,
    MindmapOp, MindmapView,
};
pub use password::{
    MAX_PASSWORD_BYTES, MIN_PASSWORD_CHARS, MIN_SCORE, PasswordCheck, WeakPassword, check_password,
};
pub use pdf_search::{PDF_INDEX_CHARS, PDF_INDEX_PAGES, PdfHit, pdf_passages};
pub use playground::{CIPHER_HEAD, Checks, Held, Playground, Sealed};
pub use qn_crypto::{KdfParams, PublicIdentity, RecoveryPhrase};
pub use qn_planner as planner;
pub use qn_store::{AccessCheck, AccessLine, Folder, Guarded, NoteKind, StoreError};
pub use qn_sync_proto as proto;
pub use refcheck::{
    CitationCheck, FormattedRef, FormattedRun, IncompleteRef, MAX_LINES_PER_KEY, RefNote,
    SharedKey, UnknownKey,
};
pub use related::{MAX_RELATED, Related, RelatedNote};
pub use screening::{
    MAX_REASON_LABEL, MAX_SCREENING_OPS, MAX_SCREENING_REASONS, MAX_SCREENING_RECORDS,
    MAX_SCREENING_SOURCES, MAX_SCREENING_TITLE, MAX_SOURCE_NAME, Outcome, Prisma, PrismaLabels,
    PrismaReason, PrismaSource, ScreeningAbstract, ScreeningExport, ScreeningImport,
    ScreeningLabels, ScreeningOp, ScreeningReason, ScreeningRecord, ScreeningSource, ScreeningView,
    Stage, StageState, Verdict, Vote, prisma_svg,
};
pub use semantic::{QueryVector, SemanticJob};
pub use site::{MAX_SITE_NOTES, SiteSource, SiteSources};
pub use suggestions::{MAX_SUGGESTED, MAX_SUGGESTIONS, NoteSuggestion, SuggestionState};
pub use summary::{
    MAX_FIELD_TEXT, MAX_PAGE, MAX_QUOTE, Outline, SUMMARY_ELEMENT, Summary, SummaryField, mine_key,
    read_key,
};
pub use sync::{
    ACCOUNT_CLOSED_TEXT, ACCOUNT_DELETED_TEXT, AccountDeleted, CarryLeft, Contact, DeletedOnServer,
    DeviceView, IncomingHandover, IncomingShare, Member, OLD_ACCOUNT_KEY_FOREIGN,
    OLD_ACCOUNT_LEFT_OPEN, OldAccountNotice, Refusal, SyncChanges, SyncConfig, SyncSession,
    check_server_url, parse_share_code, share_code,
};
pub use table::{
    ColumnType, MAX_CELL_TEXT, MAX_COLUMN_NAME, MAX_COLUMN_OPTIONS, MAX_TABLE_COLUMNS,
    MAX_TABLE_OPS, MAX_TABLE_ROWS, MAX_TABLE_TITLE, TableColumn, TableOp, TableRow, TableView,
};
pub use tasks::{
    CATCH_UP_MS, DayHours, DueReminder, FocusDay, MAX_BOARD_COLUMNS, MAX_REVIEW_CARDS,
    MAX_REVIEW_QUEUE, MAX_TASK_LABELS, MAX_TASK_NAME, MAX_TASK_NOTE, MAX_TASK_TITLE,
    MIN_FIT_ANSWERS, NewTaskPlace, NoteTasksAdded, PomodoroView, ProjectView, ReminderPrefs,
    RemindersDue, ReviewCard, ReviewQueue, ReviewTraining, ReviewWeights, TaskList, TaskMove,
    TimerView,
};
pub use thesis::{
    MAX_EXAMINERS, MAX_KEYWORD, MAX_KEYWORDS, MAX_THESIS_FICHA, MAX_THESIS_FIELD,
    MAX_THESIS_NATURE, ThesisCitations, ThesisDetails, ThesisSection, ThesisSource,
};
pub use workspace::{NoteContent, NoteSummary, SearchHit, Workspace};
pub use zotero::{ZOTERO_KEY, ZOTERO_SOURCE, ZoteroReport, zotero_key};

/// Milliseconds since the Unix epoch, or 0 if the clock is before it.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A new random id (UUID v4). Until v0.9.40 ids were UUID v7, which carry
/// the time they were made; a note's id reaches the server in a share
/// envelope, so a random one no longer tells it when the note was created
/// (phase 10, deliverable 4). Lists never ordered by id alone.
pub(crate) fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
