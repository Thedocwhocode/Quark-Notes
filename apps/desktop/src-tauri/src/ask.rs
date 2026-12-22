//! "Pergunte às notas" for the window: the model's download and choice,
//! the local llama-server's lifecycle, and the question itself, streamed
//! to the window as it is written. Like the rest of the backend it has no
//! Tauri types.
//!
//! The server is a tenant that moves in only when needed: it starts with
//! the first question (or when the dialog opens, to save the wait), stays
//! while questions keep coming, and leaves after [`IDLE`] without one, or
//! at once when the vault is locked, taking with it whatever passages it
//! still held in memory.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use qn_ask::doi_lookup::{LookupProblem, Service as LookupService};
use qn_ask::grobid::GrobidProblem;
use qn_ask::model::{self, LlmModel, MODELS};
use qn_ask::prompt::{Context, Turn};
use qn_ask::sidecar::{LlamaServer, ServerConfig};
use qn_ask::tools::{Tool, Writing};
use qn_ask::translate::Target;
use qn_ask::{Answer, AskError, CloudLlm, CloudProblem, Llm, RigLlm, Source, hardware};
use qn_core::{
    ChatMessage, ChatSource, ChatSummary, Fact, GrobidServer, GrobidUrlProblem, NoteKind,
    NoteSummary, Passage, QueryVector, Role,
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::backend::{Backend, CmdResult, user_error};
use crate::msg::Msg;
use crate::sensitive::GuardedRead;

const SETTINGS_FILE: &str = "perguntas.json";
/// How long the server stays without a question.
pub const IDLE: Duration = Duration::from_secs(10 * 60);

pub type AskNotifier = Arc<dyn Fn(AskEvent) + Send + Sync>;

/// What the window hears while a question is answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum AskEvent {
    /// The model is being loaded into memory (the first question waits).
    Carregando,
    /// The model is loaded.
    Pronto,
    /// The passages the answer may cite, numbered as `[n]` will be,
    /// before the first piece of text.
    Fontes { fontes: Vec<Source> },
    /// A piece of the answer.
    Texto { texto: String },
    /// The question asked to remember something, now kept: the window
    /// shows "Vou lembrar disso: …" in its own language at once.
    Lembrado { fato: String },
    /// A note is being translated: `feito` of `total` pieces are done.
    Traduzindo { feito: usize, total: usize },
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Settings {
    model: Option<String>,
}

/// The running server and the client that talks to it, kept together so
/// the server lives exactly as long as someone can still ask it.
struct Engine {
    llm: RigLlm,
    // Dropped after `llm`: killing the server stops the process.
    server: Arc<LlamaServer>,
}

/// The work the model is doing, so a second one is told what to wait for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Job {
    #[default]
    Answering,
    Translating,
    Drawing,
    Writing,
    Arranging,
    Reading,
    Summarizing,
    Filling,
}

impl Job {
    /// Why `other` cannot start while this job holds the model.
    fn busy(self, other: Job) -> Msg {
        match self {
            Job::Translating => Msg::new("model_busy_translating"),
            Job::Drawing => Msg::new("model_busy_drawing"),
            Job::Writing => Msg::new("model_busy_writing"),
            Job::Arranging => Msg::new("model_busy_arranging"),
            Job::Reading => Msg::new("model_busy_reading"),
            Job::Summarizing => Msg::new("model_busy_summarizing"),
            Job::Filling => Msg::new("model_busy_filling"),
            Job::Answering if other == Job::Answering => Msg::new("question_busy"),
            Job::Answering => Msg::new("model_busy_answering"),
        }
    }
}

/// Builds the cloud model from the user's key. The app's own is
/// [`CloudLlm::new`]; tests put a stand-in here, so nothing leaves the
/// machine while they run.
pub type CloudMaker = Arc<dyn Fn(Zeroizing<String>) -> Arc<dyn Llm> + Send + Sync>;

/// Looks a DOI up in Crossref or OpenAlex. The app's own is
/// [`qn_ask::doi_lookup::Lookup`]; tests put a stand-in here, so nothing
/// leaves the machine while they run.
pub type Finder =
    Arc<dyn Fn(LookupService, &str) -> Result<qn_cite::Reference, LookupProblem> + Send + Sync>;

/// Reads a copy of a PDF's first pages with the person's GROBID server.
/// The app's own is [`qn_ask::grobid::Grobid`]; tests put a stand-in here,
/// so nothing leaves the machine while they run.
pub type PageReader =
    Arc<dyn Fn(&GrobidServer, &[u8]) -> Result<qn_cite::Reference, GrobidProblem> + Send + Sync>;

#[derive(Default)]
pub struct AskState {
    settings: Option<Settings>,
    engine: Option<Arc<Engine>>,
    /// For tests: a model that needs no server.
    stand_in: Option<Arc<dyn Llm>>,
    /// For tests: what answers in place of Anthropic when the cloud is on.
    cloud_maker: Option<CloudMaker>,
    /// For tests: what answers in place of Crossref, OpenAlex and PubMed.
    finder: Option<Finder>,
    /// For tests: what answers in place of a GROBID server.
    grobid: Option<PageReader>,
    /// For tests: what answers in place of the Zotero on this computer.
    pub(crate) zotero: Option<Arc<dyn crate::zotero::ZoteroSource>>,
    starting: bool,
    /// The process of a start under way, kept here from the moment it is
    /// created so a lock can kill it before it has finished loading.
    launching: Option<Arc<LlamaServer>>,
    downloading: Option<(String, u64, u64)>,
    stop_download: Arc<AtomicBool>,
    asking: Option<Arc<AtomicBool>>,
    /// What holds `asking`: a question, a translation or a diagram.
    work: Job,
    /// The window's tag for the job that holds `asking`, so the stop it
    /// sends for that one never reaches a later job: a question started
    /// just after it ended, before the window heard.
    tag: Option<u64>,
    /// A stop that arrived for a tagged job before that job took the
    /// model (Stop pressed right after the button that started it). The
    /// job, when it comes, ends at once instead of running to the end.
    early_stop: Option<(u64, Instant)>,
    last_used: Option<Instant>,
    error: Option<Msg>,
    /// A model set aside by a removal cut short could not be put back (or
    /// its stale copy deleted). Every read of the choice tries again until
    /// it works, so a fault that clears later heals without a restart.
    set_aside_stuck: bool,
    /// Bumped when the server must go (lock, removal, new choice), so a
    /// start that finishes late is thrown away.
    generation: u64,
    /// Bumped when the vault locks. A question belongs to the session it
    /// started in: once that ends it may no longer read passages, start a
    /// server, or show the window anything.
    session: u64,
    reaper: bool,
    notifier: Option<AskNotifier>,
}

/// What the window gets back when an answer ends: which sources the text
/// cites, and nothing from the notes. The text and the passages already
/// came as [`AskEvent`]s, each shown only while the vault session lasted;
/// this reply crosses to the window after [`Backend::ask_question`] has
/// returned, when a lock can no longer hold it back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AskOutcome {
    pub cited: Vec<usize>,
    pub not_found: bool,
    /// The conversation the question and its answer were added to (empty
    /// when they could not be kept).
    pub conversation: String,
    /// The question was a request to remember something, now kept.
    pub remembered: bool,
}

impl From<&Answer> for AskOutcome {
    fn from(a: &Answer) -> Self {
        Self {
            cited: a.cited.clone(),
            not_found: a.not_found,
            conversation: String::new(),
            remembered: false,
        }
    }
}

/// An answer and where it was kept.
#[derive(Clone, Debug)]
pub struct AskReply {
    pub answer: Answer,
    pub conversation: String,
    /// What a "lembre que …" question saved.
    pub remembered: Option<Fact>,
}

impl From<&AskReply> for AskOutcome {
    fn from(r: &AskReply) -> Self {
        Self {
            conversation: r.conversation.clone(),
            remembered: r.remembered.is_some(),
            ..Self::from(&r.answer)
        }
    }
}

/// The ways of asking to remember something, in the languages the app
/// speaks. What follows is the thing to remember.
const REMEMBER: &[&str] = &[
    "lembre-se de que ",
    "lembre-se que ",
    "lembre que ",
    "lembra que ",
    "please remember that ",
    "remember that ",
    "recuerda que ",
    "recuerde que ",
];

/// The answer as the conversation keeps it: whole when it fits, else cut
/// at the vault's limit, so an unusually long reply never stops the
/// exchange from being saved. The screen already showed it in full.
pub fn stored_answer(text: &str) -> String {
    let max = qn_core::MAX_MESSAGE_CHARS;
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(max - 1).collect();
    cut.push('…');
    cut
}

/// The thing to remember, when `question` asks to remember it.
pub fn remember_request(question: &str) -> Option<String> {
    let q = question.trim();
    // "Lembra que dia é a consulta?" asks something; it goes to the model.
    if q.ends_with(['?', '？']) {
        return None;
    }
    let lower = q.to_lowercase();
    let prefix = REMEMBER.iter().find(|p| lower.starts_with(*p))?;
    // The prefixes are ASCII, so the same byte count cuts the original.
    let rest = q.get(prefix.len()..)?.trim();
    let rest = rest.trim_end_matches(['.', '!']).trim();
    let mut chars = rest.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// The turns of a conversation the model reads: each question with the
/// answer that followed it, the last [`qn_ask::prompt::HISTORY_TURNS`] of
/// them, as the prompt holds no more; every note those answers drew on,
/// cited or read through an earlier answer, which an answer written from
/// them inherits (phase 20, 8b2); and, apart, the notes they were only
/// guessed to have read ([`ChatMessage::guessed`]), which it is guessed to
/// have read too. A turn the model never reads passes nothing on, as a
/// page left out of the copy carries no stamp.
fn turns_of(messages: &[ChatMessage]) -> (Vec<Turn>, Vec<String>, Vec<String>) {
    let mut out: Vec<(Turn, &ChatMessage)> = Vec::new();
    let mut pending: Option<&str> = None;
    for m in messages {
        match m.role {
            Role::User => pending = Some(&m.text),
            Role::Assistant => {
                // A remembered fact is no answer, and a forgotten one
                // (drawn from a note deleted since) has nothing left to
                // give the model.
                // A held one (drawn from a guarded note, phase 20, 8b2)
                // is not this question's to send.
                if let Some(q) = pending.take()
                    && m.remembered.is_none()
                    && !m.forgotten
                    && !m.held
                {
                    out.push((
                        Turn {
                            question: q.to_owned(),
                            answer: m.text.clone(),
                        },
                        m,
                    ));
                }
            }
        }
    }
    let sent = out.split_off(out.len().saturating_sub(qn_ask::prompt::HISTORY_TURNS));
    let notes = crate::sensitive::notes_of(sent.iter().map(|(_, m)| *m));
    let mut guessed: Vec<String> = Vec::new();
    for id in sent.iter().flat_map(|(_, m)| &m.guessed) {
        if !notes.contains(id) && !guessed.contains(id) {
            guessed.push(id.clone());
        }
    }
    (sent.into_iter().map(|(t, _)| t).collect(), notes, guessed)
}

/// Joins two rankings: the first one's passages, then the second's that
/// are not already there, at most `max`.
fn merge_passages(first: Vec<Passage>, second: Vec<Passage>, max: usize) -> Vec<Passage> {
    let mut out = first;
    for p in second {
        if out.len() >= max {
            break;
        }
        if !out.iter().any(|q| q.note_id == p.note_id && q.seq == p.seq) {
            out.push(p);
        }
    }
    out.truncate(max);
    out
}

/// How long a stop that came before its job is kept. The job it names
/// arrives within a moment or not at all, and the window's tags start over
/// when it reloads, so an old stop must not wait for a new job by chance.
const EARLY_STOP: Duration = Duration::from_secs(5);

impl AskState {
    /// Whether the window stopped the job `tag` before it got here. A
    /// stop is used up by its own job; another job that comes in first
    /// passes and leaves it waiting, like a note on a desk addressed to a
    /// colleague who has not arrived yet. An old one is thrown away.
    fn stopped_before_start(&mut self, tag: Option<u64>) -> bool {
        match self.early_stop {
            Some((_, at)) if at.elapsed() >= EARLY_STOP => {
                self.early_stop = None;
                false
            }
            Some((job, _)) if Some(job) == tag => {
                self.early_stop = None;
                true
            }
            _ => false,
        }
    }

    /// Lets the server go now: its process is killed here, not when the
    /// last answer still holding the engine lets go of it, and a start
    /// under way is thrown away (its `generation` no longer matches). Like
    /// switching off the stove rather than waiting for the last pot to be
    /// taken off it.
    fn retire_engine(&mut self) {
        if let Some(e) = self.engine.take() {
            e.server.stop();
        }
        if let Some(s) = self.launching.take() {
            s.stop();
        }
        self.generation += 1;
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AskModelInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    pub bytes: u64,
    pub min_ram: u64,
    /// This computer's memory is enough for it (see `LlmModel::fits`).
    pub fits: bool,
    pub installed: bool,
}

/// What the "Pergunte às notas" dialog shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AskStatus {
    pub models: Vec<AskModelInfo>,
    /// The model this computer's memory suits best.
    pub recommended: &'static str,
    pub ram: u64,
    pub cpus: usize,
    pub chosen: Option<String>,
    /// This build found its llama-server.
    pub server_found: bool,
    /// The processor runs the bundled llama-server.
    pub cpu_ok: bool,
    /// The model is loaded and answering.
    pub ready: bool,
    pub starting: bool,
    pub downloading: Option<(String, u64, u64)>,
    pub asking: bool,
    pub error: Option<Msg>,
    /// The user chose the cloud: every job answers there, with their key.
    pub cloud: bool,
}

/// The GROBID server set on this device, as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GrobidView {
    /// The address as kept: "http://localhost:8070".
    pub url: String,
    /// What the person is shown before the pages leave for another
    /// machine: "grobid.example.org".
    pub host: String,
    /// On this computer: nothing crosses the network, nothing is asked.
    pub local: bool,
}

impl GrobidView {
    /// The view of a GROBID server the window shows: its address, its host and whether it
    /// is on this computer.
    fn of(s: &GrobidServer) -> Self {
        Self {
            url: s.base.clone(),
            host: s.host.clone(),
            local: s.local,
        }
    }
}

/// How much of the first pages' text a reading by GROBID is held to: the
/// two pages it read, whole.
const GROUND_CHARS: usize = 40_000;

/// What the window may know about the cloud: whether a key is kept and
/// chosen, and which model it would talk to. Never the key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CloudStatus {
    pub has_key: bool,
    pub on: bool,
    pub model: &'static str,
}

/// The local model with this id, or `model_unknown`.
fn find(id: &str) -> CmdResult<&'static LlmModel> {
    model::find(id).ok_or_else(|| Msg::new("model_unknown").with("id", id))
}

/// Why a model download stopped: a file that does not match its pinned
/// checksum, or the connection or the disk (with the library's words).
fn download_cause(e: AskError) -> Msg {
    match e {
        AskError::Checksum { .. } => Msg::new("model_checksum"),
        other => Msg::new("download_interrupted").with("detail", other),
    }
}

/// Writes an [`Llm`] that hands both calls, the budget of
/// [`Llm::complete_long`] included, to the model in field `$inner`, after
/// `self.$check()` when one is named: the running server's client
/// ([`Engine`]) and the cloud that looks again before each request
/// ([`GuardedCloud`]) are the same relay, one with a look at the door.
macro_rules! llm_through {
    ($inner:ident $(, after $check:ident)?) => {
        llm_through!(@call complete () -> (), $inner $(, $check)?);
        llm_through!(@call complete_long (max_tokens: u64) -> qn_ask::Ended, $inner $(, $check)?);
    };
    (@call $name:ident ($($extra:ident: $ty:ty)?) -> $out:ty, $inner:ident $(, $check:ident)?) => {
        /// The [`Llm`] call of this name on the inner model, every
        /// argument passed on as it came.
        fn $name(
            &self,
            $($extra: $ty,)?
            system: &str,
            user: &str,
            sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
            keep_going: &dyn Fn() -> bool,
        ) -> qn_ask::Result<$out> {
            $(self.$check()?;)?
            self.$inner.$name($($extra,)? system, user, sink, keep_going)
        }
    };
}

/// The cloud model for a job whose material was open when it was read,
/// looking again right before each request leaves the computer (phase
/// 20, 8b2): a note or PDF marked since, or gone, stops the job with
/// [`CloudProblem::Guarded`] and nothing more is sent, like a courier who
/// reads the label again at the door. What the job read as guarded never
/// gets here: [`Backend::engine_for`] keeps it on the local model.
struct GuardedCloud {
    /// The cloud model itself.
    inner: Arc<dyn Llm>,
    /// Whose vault holds the marks.
    backend: Arc<Backend>,
    /// The notes whose words the requests carry.
    notes: Vec<String>,
    /// The PDF whose pages they carry, if any.
    pdf: Option<String>,
}

impl GuardedCloud {
    /// Fails when any of the material is guarded now (or gone, or its mark
    /// cannot be read), or the vault closed: nothing is to be sent then.
    fn check(&self) -> qn_ask::Result<()> {
        let guard = self.backend.lock_ws();
        let Some(ws) = guard.as_ref() else {
            return Err(AskError::Cancelled);
        };
        let marked = |r: qn_core::Result<bool>| r.unwrap_or(true);
        let guarded = self
            .notes
            .iter()
            .any(|id| marked(ws.note_guarded_or_gone(id)))
            || self
                .pdf
                .as_deref()
                .is_some_and(|p| marked(ws.attachment_guarded_or_gone(p)));
        if guarded {
            return Err(AskError::Cloud(CloudProblem::Guarded));
        }
        Ok(())
    }
}

impl Llm for GuardedCloud {
    llm_through!(inner, after check);
}

/// A model error as the message the window shows; the cloud's refusals each have their own.
fn ask_error(e: AskError) -> Msg {
    match e {
        AskError::Cancelled => Msg::new("question_cancelled"),
        AskError::NotInstalled => Msg::new("model_not_downloaded"),
        AskError::Server(m) => Msg::new("model_no_response").with("detail", m),
        AskError::Llm(m) => Msg::new("model_failed").with("detail", m),
        AskError::Checksum { .. } => Msg::new("model_checksum"),
        AskError::Cloud(p) => Msg::new(match p {
            CloudProblem::KeyRejected => "cloud_key_rejected",
            CloudProblem::NoCredit => "cloud_no_credit",
            CloudProblem::NotAllowed => "cloud_not_allowed",
            CloudProblem::RateLimited => "cloud_rate_limited",
            CloudProblem::Busy => "cloud_busy",
            CloudProblem::Refused => "cloud_refused",
            CloudProblem::Unreachable => "cloud_unreachable",
            CloudProblem::Unexpected => "cloud_failed",
            CloudProblem::Guarded => "sensitive_marked_meanwhile",
        }),
        other => Msg::internal(other),
    }
}

/// Where the llama-server sidecar is: beside the app (where the bundle
/// installs it), and in development also `QN_LLAMA_SERVER` or the file
/// `scripts/stage-llama.sh` leaves in `binaries/`.
pub fn llama_server_path() -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };
    // Only used to find the folder the bundle installed the app in, as
    // for the engine sidecar (see `backend::engine_path`).
    // nosemgrep: rust.lang.security.current-exe.current-exe
    let beside = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(exe)))
        .filter(|p| p.is_file());
    if beside.is_some() || !cfg!(debug_assertions) {
        return beside;
    }
    if let Some(p) = std::env::var_os("QN_LLAMA_SERVER").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let staged = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/binaries"));
    std::fs::read_dir(staged)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("llama-server-"))
        })
}

/// Where [`Backend::ask_remove`] sets a model aside before deleting it:
/// beside it, under a name no model or download uses.
fn set_aside_path(path: &std::path::Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".apagando");
    path.with_file_name(name)
}

/// What the window shows while a model set aside cannot be put back.
fn set_aside_stuck(detail: impl std::fmt::Display) -> Msg {
    Msg::new("model_set_aside_stuck").with("detail", detail)
}

/// Undoes a removal cut short: a model set aside whose place is empty goes
/// back there; one whose place was filled again (downloaded anew) is the
/// stale copy and is deleted.
fn put_back_set_aside(path: &std::path::Path) -> std::io::Result<()> {
    let aside = set_aside_path(path);
    if !there(&aside)? {
        return Ok(());
    }
    if there(path)? {
        remove_if_there(&aside)
    } else {
        std::fs::rename(&aside, path)
    }
}

/// Whether something sits at `path`. Only "not found" means no: any other
/// failure to look (a folder that cannot be read, say) is an error, so the
/// caller tries again later instead of taking it for an empty place.
fn there(path: &std::path::Path) -> std::io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Deletes a file; one already gone counts as deleted.
fn remove_if_there(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// The reference record of note `id` and its first PDF, for a job whose
/// model reads the PDF to fill the record or write beside it. Known before
/// the model is asked for: a note in the trash, one shared to read only
/// (the record cannot take what the model finds), one with no record and
/// one with no PDF are turned down.
fn record_and_pdf(
    ws: &mut qn_core::Workspace,
    id: &str,
) -> CmdResult<(qn_cite::Reference, qn_core::AttachmentInfo)> {
    writable_tool_target(ws, id)?;
    Ok((
        reference_of(ws, id)?,
        first_pdf(ws, id, Msg::new("reference_no_pdf"))?,
    ))
}

/// Whether note `id` can take what a tool brings back: not in the trash
/// (`tools_in_trash`) and not shared to read only (`read_only`). Checked
/// before anything is sent, so nothing is sent for nothing.
fn writable_tool_target(ws: &qn_core::Workspace, id: &str) -> CmdResult<()> {
    if ws.note_info(id).map_err(user_error)?.trashed {
        return Err(Msg::new("tools_in_trash"));
    }
    if !ws.is_writable(id).map_err(user_error)? {
        return Err(Msg::new("read_only"));
    }
    Ok(())
}

/// The reference record of note `id`, or `reference_none`.
fn reference_of(ws: &mut qn_core::Workspace, id: &str) -> CmdResult<qn_cite::Reference> {
    ws.reference(id)
        .map_err(user_error)?
        .ok_or_else(|| Msg::new("reference_none"))
}

/// The first PDF attached to note `id`, or the refusal `missing`. Images
/// attached to the same note are passed over: the PDF tools cannot read them.
fn first_pdf(
    ws: &qn_core::Workspace,
    id: &str,
    missing: Msg,
) -> CmdResult<qn_core::AttachmentInfo> {
    ws.attachments(id)
        .map_err(user_error)?
        .into_iter()
        .find(|a| a.mime == qn_core::PDF_MIME)
        .ok_or(missing)
}

impl Backend {
    /// The assistant's state, behind its lock; a panic elsewhere never poisons it.
    pub(crate) fn ask_state(&self) -> std::sync::MutexGuard<'_, AskState> {
        self.ask
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Admits a model job that a window can stop by its `tag` (translate,
    /// diagram, board, text tool, reference, summary). Admitted like a
    /// question: under the vault's own lock, so it joins the session before
    /// a lock or finds the vault closed, and only while no other job holds
    /// the model. Returns the flag that stops it and the session it joined.
    fn admit_job(&self, job: Job, tag: Option<u64>) -> CmdResult<(Arc<AtomicBool>, u64)> {
        let guard = self.lock_ws();
        if guard.is_none() {
            return Err(crate::backend::locked());
        }
        let mut st = self.ask_state();
        if st.stopped_before_start(tag) {
            return Err(Msg::new("question_cancelled"));
        }
        if st.asking.is_some() {
            return Err(st.work.busy(job));
        }
        let flag = Arc::new(AtomicBool::new(false));
        st.asking = Some(Arc::clone(&flag));
        st.work = job;
        st.tag = tag;
        Ok((flag, st.session))
    }

    /// Lets the model go after a job that [`Backend::admit_job`] let in,
    /// and hands back the state still held, for a check that has to happen
    /// in the same hold.
    fn release_job(&self) -> std::sync::MutexGuard<'_, AskState> {
        let mut st = self.ask_state();
        st.asking = None;
        st.work = Job::Answering;
        st.tag = None;
        st.last_used = Some(Instant::now());
        st
    }

    /// Whether a job of `session` still counts once the model has replied:
    /// not after a lock (`vault_was_locked`), nor after a stop pressed as
    /// the reply came in (cancelled), so nothing it found is kept.
    fn still_wanted(&self, cancelled: &AtomicBool, session: u64) -> CmdResult<()> {
        if self.ask_state().session != session {
            return Err(Msg::new("vault_was_locked"));
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(ask_error(AskError::Cancelled));
        }
        Ok(())
    }

    /// The point of no return for a model job that writes (a translated
    /// note, readings in a matrix), taken while the caller holds the
    /// vault's lock and under the lock [`Backend::ask_cancel_job`] takes. A
    /// lock or a stop that came before it keeps the write back; a stop that
    /// comes after finds a flag nobody reads, and the write the window is
    /// about to hear of is made. Like posting a letter: until it is in the
    /// box it can be kept back.
    fn point_of_no_return(&self, cancelled: &AtomicBool, session: u64) -> CmdResult<()> {
        let mut st = self.ask_state();
        if st.session != session {
            return Err(Msg::new("vault_was_locked"));
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(ask_error(AskError::Cancelled));
        }
        st.asking = Some(Arc::new(AtomicBool::new(false)));
        Ok(())
    }

    /// Runs `read` on the vault for a job of `session`: turned down with
    /// `vault_was_locked` once the vault was locked after the job began.
    fn in_session<T>(
        &self,
        session: u64,
        read: impl FnOnce(&mut qn_core::Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        // Material taken as not guarded: the drawer is never asked.
        self.in_session_guarded(session, |_| Ok(false), read)
            .map(|(read, _)| read)
    }

    /// [`Backend::in_session`] for a job that hands what it reads to a
    /// model (phase 20, 8b2): `guarded` says whether that material is
    /// guarded, and a guarded one is read only while the sensitive notes
    /// are open, as when the person opens it (else `sensitive_locked`).
    /// Both under the same hold of the vault, so a mark set in between
    /// cannot slip it out. Gives back the read and the moment it was made
    /// ([`GuardedRead`]): whether it was guarded, which keeps the job off
    /// the cloud ([`Backend::engine_for`]), and what
    /// [`Backend::sensitive_still`] checks before the result goes out.
    fn in_session_guarded<T>(
        &self,
        session: u64,
        guarded: impl FnOnce(&qn_core::Workspace) -> qn_core::Result<bool>,
        read: impl FnOnce(&mut qn_core::Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<(T, GuardedRead)> {
        self.in_vault_of(session, |ws| {
            let moment = self.sensitive_read(guarded(ws).map_err(user_error)?)?;
            Ok((read(ws).map_err(user_error)?, moment))
        })
    }

    /// Runs `f` on the open vault, under its hold, only while it is still
    /// the vault of a model's job of `session`: one locked since, even if
    /// opened again, answers `vault_was_locked` and `f` never runs.
    fn in_vault_of<T>(
        &self,
        session: u64,
        f: impl FnOnce(&mut qn_core::Workspace) -> CmdResult<T>,
    ) -> CmdResult<T> {
        let mut guard = self.lock_ws();
        let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
        if self.ask_state().session != session {
            return Err(Msg::new("vault_was_locked"));
        }
        f(ws)
    }

    /// Note `id` read for a model's job of `session`, and whether it is
    /// guarded ([`Backend::in_session_guarded`]).
    fn note_for_model(
        &self,
        session: u64,
        id: &str,
    ) -> CmdResult<(qn_core::NoteContent, GuardedRead)> {
        self.in_session_guarded(session, |ws| ws.note_guarded(id), |ws| ws.read_note(id))
    }

    /// The bytes of note `id`'s PDF `pdf` read for a model's job of
    /// `session`, and whether either is guarded: the note's own words (a
    /// matrix's questions) go to the model with the pages, so a mark on
    /// either keeps the job on this computer.
    fn pdf_for_model(
        &self,
        session: u64,
        id: &str,
        pdf: &str,
    ) -> CmdResult<(Vec<u8>, GuardedRead)> {
        let ((_, bytes), sensitive) = self.in_session_guarded(
            session,
            |ws| Ok(ws.note_guarded(id)? || ws.attachment_guarded(pdf)?),
            |ws| ws.attachment_file(pdf),
        )?;
        Ok((bytes, sensitive))
    }

    /// Where the assistant's events go (the window). Set once at start.
    pub fn set_ask_notifier(&self, f: impl Fn(AskEvent) + Send + Sync + 'static) {
        self.ask_state().notifier = Some(Arc::new(f));
    }

    /// For tests: answer with `llm` instead of a llama-server.
    pub fn use_llm(&self, llm: Arc<dyn Llm>) {
        self.ask_state().stand_in = Some(llm);
    }

    /// For tests: build the cloud model with `make` instead of reaching
    /// Anthropic.
    pub fn use_cloud_maker(
        &self,
        make: impl Fn(Zeroizing<String>) -> Arc<dyn Llm> + Send + Sync + 'static,
    ) {
        self.ask_state().cloud_maker = Some(Arc::new(make));
    }

    /// For tests: answer DOI and PMID lookups with `find` instead of the
    /// internet.
    pub fn use_finder(
        &self,
        find: impl Fn(LookupService, &str) -> Result<qn_cite::Reference, LookupProblem>
        + Send
        + Sync
        + 'static,
    ) {
        self.ask_state().finder = Some(Arc::new(find));
    }

    /// For tests: read the first pages with `read` instead of a GROBID
    /// server.
    pub fn use_grobid(
        &self,
        read: impl Fn(&GrobidServer, &[u8]) -> Result<qn_cite::Reference, GrobidProblem>
        + Send
        + Sync
        + 'static,
    ) {
        self.ask_state().grobid = Some(Arc::new(read));
    }

    /// The cloud model, when the user switched the cloud on; `None` with
    /// the cloud off, no key, or the vault locked. The vault is read
    /// first and let go before the model's own state is touched (the
    /// order every caller keeps), and the key is held only as long as the
    /// model that uses it.
    fn cloud_llm(&self) -> CmdResult<Option<Arc<dyn Llm>>> {
        let key = {
            let guard = self.lock_ws();
            let Some(ws) = guard.as_ref() else {
                return Ok(None);
            };
            ws.cloud_key().map_err(user_error)?
        };
        let Some(key) = key else {
            return Ok(None);
        };
        let make = self.ask_state().cloud_maker.clone();
        Ok(Some(match make {
            Some(make) => make(key),
            None => Arc::new(CloudLlm::new(key)),
        }))
    }

    /// The cloud settings kept in the vault: whether there is a key and whether it is on.
    fn cloud_choice(&self) -> CmdResult<qn_core::CloudChoice> {
        self.with(|ws| ws.cloud_choice())
    }

    /// Whether a cloud key is kept, whether the cloud is on, and its model.
    pub fn cloud_status(&self) -> CmdResult<CloudStatus> {
        let c = self.cloud_choice()?;
        Ok(CloudStatus {
            has_key: c.has_key,
            on: c.on,
            model: qn_ask::CLOUD_MODEL,
        })
    }

    /// Keeps the user's key, encrypted in the vault on this device. It
    /// does not switch the cloud on: that is a choice of its own.
    pub fn cloud_set_key(&self, key: Zeroizing<String>) -> CmdResult<()> {
        // A copy brings spaces and line breaks along at either end.
        let key = Zeroizing::new(key.trim().to_owned());
        if !qn_core::check_cloud_key(&key) {
            return Err(Msg::new("cloud_key_invalid"));
        }
        self.with(|ws| ws.set_cloud_key(&key))
    }

    /// Erases the key and switches the cloud off.
    pub fn cloud_forget_key(&self) -> CmdResult<()> {
        self.with(|ws| ws.forget_cloud_key())
    }

    /// Switches the cloud on or off. A job already running keeps the
    /// model it started with; the next one follows the new choice.
    pub fn cloud_use(&self, on: bool) -> CmdResult<()> {
        if on && !self.cloud_choice()?.has_key {
            return Err(Msg::new("cloud_key_missing"));
        }
        self.with(|ws| ws.set_cloud_on(on))
    }

    /// GGUF files sit beside the other models, outside the vault.
    fn llm_dir(&self) -> PathBuf {
        self.models_root().join("llm")
    }

    /// A copy of the local model choice, read from disk the first time.
    fn ask_settings(&self) -> Settings {
        let mut st = self.ask_state();
        self.settings_in(&mut st).clone()
    }

    /// The choice as `st` holds it, read from disk the first time. That
    /// first read also puts back any model a removal set aside and never
    /// finished with (the app closed in between), so a saved choice never
    /// points at a file that is only sitting under another name. If that
    /// fails, the window is told and every later read tries again.
    fn settings_in<'a>(&self, st: &'a mut AskState) -> &'a Settings {
        if st.settings.is_none() || st.set_aside_stuck {
            let dir = self.llm_dir();
            // Every model gets its try; the last failure is the one shown.
            let mut failed = None;
            for m in MODELS {
                if let Err(e) = put_back_set_aside(&m.path(&dir)) {
                    failed = Some(e);
                }
            }
            let was_stuck = st.set_aside_stuck;
            st.set_aside_stuck = failed.is_some();
            if let Some(e) = failed {
                st.error = Some(set_aside_stuck(e));
            } else if was_stuck
                && st
                    .error
                    .as_ref()
                    .is_some_and(|m| m.code == "model_set_aside_stuck")
            {
                st.error = None;
            }
        }
        st.settings.get_or_insert_with(|| {
            std::fs::read(self.models_root().join(SETTINGS_FILE))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        })
    }

    /// Writes the choice to disk (whole or not at all), and only then
    /// lets the rest of the app see it. The whole change happens under the
    /// state's lock, so two choices made at once cannot interleave: the
    /// file and memory end on the same model, and when the model changes
    /// the engine and any start of the old one are dropped in the same
    /// step (a start compares the generation before it installs).
    /// The caller holds that lock, so a check it made and this write are
    /// one step.
    fn save_settings_in(&self, st: &mut AskState, s: Settings) -> CmdResult<()> {
        let changed = self.settings_in(st).model != s.model;
        let root = self.models_root();
        let bytes = serde_json::to_vec(&s).map_err(Msg::internal)?;
        let tmp = root.join(format!("{SETTINGS_FILE}.tmp"));
        std::fs::create_dir_all(&root)
            .and_then(|()| std::fs::write(&tmp, bytes))
            .and_then(|()| std::fs::rename(&tmp, root.join(SETTINGS_FILE)))
            .map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                Msg::new("model_choice_save_failed").with("detail", e)
            })?;
        st.settings = Some(s);
        if changed {
            st.retire_engine();
        }
        Ok(())
    }

    /// The vault is open, and the session a question or a start belongs
    /// to. Read under the vault's own lock, which [`Backend::lock`] holds
    /// while it ends the session.
    fn open_session(&self) -> CmdResult<u64> {
        let guard = self.lock_ws();
        if guard.is_none() {
            return Err(crate::backend::locked());
        }
        Ok(self.ask_state().session)
    }

    /// Shows `e` to the window only while `session` lasts. The check and
    /// the delivery happen under one lock, the one [`Backend::ask_end_session`]
    /// takes, so a lock cannot slip in between them.
    fn publish(&self, session: u64, e: AskEvent) -> bool {
        let st = self.ask_state();
        if st.session != session {
            return false;
        }
        if let Some(n) = &st.notifier {
            n(e);
        }
        true
    }

    /// Where "Pergunte às notas" stands: each local model and whether it is on disk, the
    /// recommended one for this machine, the choice, and whether a model is ready or busy.
    pub fn ask_status(&self) -> CmdResult<AskStatus> {
        let cloud = match self.lock_ws().as_ref() {
            Some(ws) => ws.cloud_choice().map_err(user_error)?.on,
            None => false,
        };
        let dir = self.llm_dir();
        let machine = hardware::measure();
        let chosen = self.ask_settings().model;
        let st = self.ask_state();
        Ok(AskStatus {
            models: MODELS
                .iter()
                .map(|m| AskModelInfo {
                    id: m.id,
                    label: m.label,
                    note: m.note,
                    bytes: m.file.bytes,
                    min_ram: m.min_ram,
                    fits: m.fits(machine.ram),
                    installed: m.is_installed(&dir),
                })
                .collect(),
            recommended: model::recommend(machine.ram).id,
            ram: machine.ram,
            cpus: machine.cpus,
            chosen,
            server_found: st.stand_in.is_some() || llama_server_path().is_some(),
            cpu_ok: st.stand_in.is_some() || hardware::cpu_supported(),
            ready: cloud || st.stand_in.is_some() || st.engine.is_some(),
            starting: st.starting,
            downloading: st.downloading.clone(),
            asking: st.asking.is_some(),
            error: st.error.clone(),
            cloud,
        })
    }

    /// Downloads a model in the background, checks it against its pinned
    /// SHA-256, then chooses it.
    pub fn ask_download(self: &Arc<Self>, id: &str) -> CmdResult<()> {
        let m = find(id)?;
        let stop = {
            let mut st = self.ask_state();
            if st.downloading.is_some() {
                return Err(Msg::new("model_already_downloading"));
            }
            st.downloading = Some((m.id.to_owned(), 0, m.file.bytes));
            st.error = None;
            st.stop_download = Arc::new(AtomicBool::new(false));
            Arc::clone(&st.stop_download)
        };
        let b = Arc::clone(self);
        std::thread::spawn(move || {
            let result = model::download_with(
                &m.file,
                &b.llm_dir(),
                |done, total| b.ask_state().downloading = Some((m.id.to_owned(), done, total)),
                || !stop.load(Ordering::Relaxed),
                // Cancel sets its flag under this same lock, so the file is
                // either placed before the cancel or not at all.
                |place| {
                    let _st = b.ask_state();
                    if stop.load(Ordering::Relaxed) {
                        return Err(AskError::Cancelled);
                    }
                    place()
                },
            );
            // The slot stays taken until the outcome is in, so a second
            // download cannot start, finish and be overruled by this one.
            let error = match result {
                Ok(()) => b.ask_choose(m.id).err(),
                Err(AskError::Cancelled) => None,
                Err(e) => Some(Msg::new("download_failed").because(download_cause(e))),
            };
            let mut st = b.ask_state();
            if error.is_some() {
                st.error = error;
            }
            st.downloading = None;
        });
        Ok(())
    }

    /// Stops the download. Set under the state lock, which the download's
    /// last step also takes: a cancel that lands before the file is in
    /// place always wins.
    pub fn ask_cancel_download(&self) {
        let st = self.ask_state();
        st.stop_download.store(true, Ordering::Relaxed);
    }

    /// Switches to a model that is already on disk. A running server with
    /// another model leaves; the next question starts the new one.
    pub fn ask_choose(&self, id: &str) -> CmdResult<()> {
        let m = find(id)?;
        // Checked and recorded under the lock [`Backend::ask_remove`] also
        // holds, so a removal cannot delete the file in between.
        let mut st = self.ask_state();
        if !m.is_installed(&self.llm_dir()) {
            return Err(Msg::new("model_not_downloaded"));
        }
        // A change of model also drops a start of the old one still under
        // way, inside the same step that records the choice.
        self.save_settings_in(
            &mut st,
            Settings {
                model: Some(m.id.to_owned()),
            },
        )?;
        st.error = None;
        Ok(())
    }

    /// Deletes a model's file; if it was the chosen one, nothing is chosen.
    /// The two happen as one step that can be undone: the file is first set
    /// aside under another name, the cleared choice is saved, and only then
    /// is the file deleted. If the file cannot be set aside, or the choice
    /// cannot be saved, the file goes back and the choice stays, so the next
    /// question can still use it. Like moving a book to the "to give away"
    /// box and crossing it off the list before it leaves the house.
    pub fn ask_remove(&self, id: &str) -> CmdResult<()> {
        let m = find(id)?;
        // One step under the state's lock, the one [`Backend::ask_choose`]
        // records a choice under: a model chosen while this runs is either
        // chosen before (and then removed with its file) or after, never
        // erased by an old reading of the choice.
        let mut st = self.ask_state();
        let chosen = self.settings_in(&mut st).model.as_deref() == Some(m.id);
        if chosen {
            // The server holds the file open (on Windows it cannot be
            // deleted while it does).
            st.retire_engine();
            if let Some(flag) = &st.asking {
                flag.store(true, Ordering::Relaxed);
            }
        }
        let path = m.path(&self.llm_dir());
        let aside = set_aside_path(&path);
        let gone = |e: std::io::Error| Msg::new("model_delete_failed").with("detail", e);
        // A leftover from a removal cut short goes back first, so this
        // removal starts from the model where it belongs.
        put_back_set_aside(&path).map_err(gone)?;
        let moved = match std::fs::rename(&path, &aside) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(gone(e)),
        };
        if chosen && let Err(e) = self.save_settings_in(&mut st, Settings { model: None }) {
            if moved && std::fs::rename(&aside, &path).is_err() {
                // The file could not come back: the choice must not point
                // at a model that is no longer there.
                st.settings = Some(Settings { model: None });
                return Err(Msg::new("model_left_aside").because(e));
            }
            return Err(e);
        }
        remove_if_there(&aside).map_err(|e| {
            // Still a whole model: back in its place, just no longer chosen.
            let _ = std::fs::rename(&aside, &path);
            gone(e)
        })
    }

    /// Ends the vault session for "Pergunte às notas": the server leaves,
    /// the answer stops, and nothing begun in this session may show the
    /// window anything or start a server again. [`Backend::lock`] calls it
    /// while holding the vault's lock, so a question either read its
    /// passages before (and is now cut off) or finds the vault closed.
    pub(crate) fn ask_end_session(&self) {
        let mut st = self.ask_state();
        st.session += 1;
        st.retire_engine();
        if let Some(flag) = &st.asking {
            flag.store(true, Ordering::Relaxed);
        }
    }

    /// Loads the chosen model in the background, so the first question
    /// does not wait for it. Does nothing if it is loaded or loading.
    pub fn ask_prepare(self: &Arc<Self>) -> CmdResult<()> {
        let session = self.open_session()?;
        let b = Arc::clone(self);
        std::thread::spawn(move || {
            // A failure is recorded by the start itself, only while the
            // session and the model it started with are still current.
            let _ = b.engine(&|| true, session, true);
        });
        Ok(())
    }

    /// The model to answer with, starting the server if needed. Waits for
    /// a start already under way.
    /// With `record`, a start of its own that fails leaves its error in
    /// the status, checked and written under one lock: a start thrown away
    /// by a lock or a new choice leaves nothing behind.
    fn engine(
        self: &Arc<Self>,
        keep_going: &dyn Fn() -> bool,
        session: u64,
        record: bool,
    ) -> CmdResult<Arc<dyn Llm>> {
        // The user's choice of the cloud comes before any model here.
        if let Some(llm) = self.cloud_llm()? {
            if self.ask_state().session != session {
                return Err(Msg::new("vault_was_locked"));
            }
            return Ok(llm);
        }
        self.local_engine(keep_going, session, record)
    }

    /// [`Backend::engine`] for a job whose material, note `note` and its
    /// PDF `pdf` if any, may be guarded (phase 20, 8b2): a guarded note
    /// never leaves the computer, so for one read as guarded it is the
    /// local model, whatever the cloud choice. With no local model ready
    /// while the cloud is on, the person hears why the cloud was passed
    /// over (`sensitive_needs_local`). Material read as open goes to the
    /// cloud only while it stays open: each request looks again before it
    /// leaves ([`GuardedCloud`]).
    fn engine_for(
        self: &Arc<Self>,
        keep_going: &dyn Fn() -> bool,
        session: u64,
        read: GuardedRead,
        note: &str,
        pdf: Option<&str>,
    ) -> CmdResult<Arc<dyn Llm>> {
        if !read.guarded {
            if let Some(cloud) = self.cloud_llm()? {
                if self.ask_state().session != session {
                    return Err(Msg::new("vault_was_locked"));
                }
                return Ok(self.guarded_cloud(cloud, vec![note.to_owned()], pdf));
            }
            return self.local_engine(keep_going, session, false);
        }
        match self.local_engine(keep_going, session, false) {
            Err(e)
                if matches!(e.code, "model_none_chosen" | "model_not_downloaded")
                    && self.cloud_choice().is_ok_and(|c| c.on && c.has_key) =>
            {
                Err(Msg::new("sensitive_needs_local").because(e))
            }
            other => other,
        }
    }

    /// `cloud`, looking again before each request that `notes` and `pdf`
    /// are still open ([`GuardedCloud`]).
    fn guarded_cloud(
        self: &Arc<Self>,
        cloud: Arc<dyn Llm>,
        notes: Vec<String>,
        pdf: Option<&str>,
    ) -> Arc<dyn Llm> {
        Arc::new(GuardedCloud {
            inner: cloud,
            backend: Arc::clone(self),
            notes,
            pdf: pdf.map(str::to_owned),
        })
    }

    /// The model on this computer, whatever the cloud choice: for work
    /// whose material never leaves the computer (a meeting's transcript).
    /// Starts the server if needed and waits for a start under way, like
    /// [`Backend::engine`].
    fn local_engine(
        self: &Arc<Self>,
        keep_going: &dyn Fn() -> bool,
        session: u64,
        record: bool,
    ) -> CmdResult<Arc<dyn Llm>> {
        let ended = || Msg::new("vault_was_locked");
        let generation = loop {
            let mut st = self.ask_state();
            if st.session != session {
                return Err(ended());
            }
            if let Some(llm) = &st.stand_in {
                return Ok(Arc::clone(llm));
            }
            if let Some(e) = &st.engine {
                if e.server.is_running() {
                    let e: Arc<Engine> = Arc::clone(e);
                    return Ok(e as Arc<dyn Llm>);
                }
                // The server died (out of memory, killed): start a new
                // one rather than asking the dead one again.
                st.retire_engine();
            }
            if !st.starting {
                st.starting = true;
                st.error = None;
                break st.generation;
            }
            drop(st);
            if !keep_going() {
                return Err(ask_error(AskError::Cancelled));
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        let started = self.start_engine(generation, session, keep_going);
        let mut st = self.ask_state();
        st.starting = false;
        // Ready or not, the start is over: the engine (if any) holds the
        // process now, and a dropped one takes it down with it.
        st.launching = None;
        let engine = match started {
            Ok(e) => e,
            Err(e) => {
                if record && st.session == session && st.generation == generation {
                    st.error = Some(e.clone());
                }
                return Err(e);
            }
        };
        if st.session != session {
            return Err(ended());
        }
        if st.generation != generation {
            return Err(Msg::new("model_changed_or_locked"));
        }
        st.engine = Some(Arc::clone(&engine));
        st.last_used = Some(Instant::now());
        // Told inside the same step that installs the engine: a lock that
        // comes after it retires this engine and the window hears that
        // afterwards, never "ready" for a server already stopped.
        if let Some(n) = &st.notifier {
            n(AskEvent::Pronto);
        }
        drop(st);
        self.start_reaper();
        Ok(engine as Arc<dyn Llm>)
    }

    /// Starts llama-server with the chosen model, after checking the file, the server
    /// and the processor. Stops early when the start is no longer wanted (a lock, a new
    /// choice); the process is recorded so a lock can kill it.
    fn start_engine(
        &self,
        generation: u64,
        session: u64,
        keep_going: &dyn Fn() -> bool,
    ) -> CmdResult<Arc<Engine>> {
        let id = self
            .ask_settings()
            .model
            .ok_or_else(|| Msg::new("model_none_chosen"))?;
        let m = find(&id)?;
        let dir = self.llm_dir();
        if !m.is_installed(&dir) {
            return Err(ask_error(AskError::NotInstalled));
        }
        // Told only while the session lasts: a start that a lock has
        // already cut off shows nothing and goes no further.
        if !self.publish(session, AskEvent::Carregando) {
            return Err(Msg::new("vault_was_locked"));
        }
        // The file first: a damaged model is what the person can fix.
        Self::verify_model(m, &dir)?;
        let exe = llama_server_path().ok_or_else(|| Msg::new("llama_server_missing"))?;
        if !hardware::cpu_supported() {
            return Err(Msg::new("cpu_unsupported"));
        }
        let cfg = ServerConfig::new(exe, m.path(&dir), hardware::threads(&hardware::measure()));
        let server = LlamaServer::start_with(
            &cfg,
            || keep_going() && self.ask_state().generation == generation,
            // The process is created and recorded under the lock the vault's
            // lock also takes: either the lock comes first and nothing is
            // created, or it finds the process recorded and kills it.
            |spawn| {
                let mut st = self.ask_state();
                if st.generation != generation {
                    return Err(AskError::Cancelled);
                }
                let s = Arc::new(spawn()?);
                st.launching = Some(Arc::clone(&s));
                Ok(s)
            },
        )
        .map_err(ask_error)?;
        let llm = RigLlm::connect(server.socket(), server.token(), server.peer_check())
            .map_err(ask_error)?;
        Ok(Arc::new(Engine { llm, server }))
    }

    /// Checks the model file against its pinned SHA-256 before every
    /// start. No shortcut by size or file times: a copy altered within
    /// the file system's timestamp tick would slip past one. The read
    /// also warms the page cache the server then loads the model from.
    fn verify_model(m: &'static LlmModel, dir: &std::path::Path) -> CmdResult<()> {
        m.file.verify(dir).map_err(ask_error)
    }

    /// Lets the server go after [`IDLE`] without a question.
    fn start_reaper(self: &Arc<Self>) {
        let mut st = self.ask_state();
        if st.reaper {
            return;
        }
        st.reaper = true;
        drop(st);
        let b = Arc::downgrade(self);
        std::thread::Builder::new()
            .name("modelo-ocioso".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_secs(30));
                    let Some(b) = b.upgrade() else { return };
                    let mut st = b.ask_state();
                    let idle = st.last_used.is_some_and(|t| t.elapsed() >= IDLE);
                    if st.engine.is_some() && st.asking.is_none() && idle {
                        st.retire_engine();
                    }
                }
            })
            .expect("start the idle watcher");
    }

    /// Answers `question` from the vault's notes. The text also arrives
    /// piece by piece as [`AskEvent::Texto`]; [`Backend::ask_cancel`]
    /// stops it.
    pub fn ask_question(self: &Arc<Self>, question: &str) -> CmdResult<Answer> {
        self.ask_in(question, None).map(|r| r.answer)
    }

    /// Asks `question` in a conversation (a new one when `conversation` is
    /// none or no longer there), and keeps the question and its answer in
    /// it. The model reads what the user asked to remember and the last
    /// turns, so a follow-up like "e o exame?" is understood.
    pub fn ask_in(
        self: &Arc<Self>,
        question: &str,
        conversation: Option<&str>,
    ) -> CmdResult<AskReply> {
        let question = question.trim();
        if question.is_empty() {
            return Err(Msg::new("question_empty"));
        }
        if question.chars().count() > qn_core::MAX_MESSAGE_CHARS {
            return Err(Msg::new("question_too_long"));
        }
        let (cancelled, session) = {
            // Admitted under the vault's own lock, which [`Backend::lock`]
            // holds while it ends the session and closes the vault: a
            // question either joins the session before the lock (and is
            // cut off by it) or finds the vault closed. It can never take
            // the number of the session after the lock.
            let guard = self.lock_ws();
            if guard.is_none() {
                return Err(crate::backend::locked());
            }
            let mut st = self.ask_state();
            if st.asking.is_some() {
                return Err(st.work.busy(Job::Answering));
            }
            let flag = Arc::new(AtomicBool::new(false));
            st.asking = Some(Arc::clone(&flag));
            st.work = Job::Answering;
            st.tag = None;
            (flag, st.session)
        };
        let result = self.answer_in(question, conversation, &cancelled, session);
        let mut st = self.ask_state();
        st.asking = None;
        st.last_used = Some(Instant::now());
        result
    }

    /// The body of [`Backend::ask_in`]: reads the conversation and the memories, answers
    /// (or keeps a "remember" request without the model), and adds the exchange to the
    /// conversation. Every step checks the session, so a lock cuts it off.
    fn answer_in(
        self: &Arc<Self>,
        question: &str,
        conversation: Option<&str>,
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<AskReply> {
        let ended = || Msg::new("vault_was_locked");
        // The cloud, chosen before anything is read: what goes to it
        // leaves out every guarded note (phase 20, 8b2).
        let cloud = self.cloud_llm()?;
        // The drawer as the question starts: an answer drawn from a
        // guarded note is kept and handed back only if it stayed open
        // from here on ([`Backend::sensitive_still`]).
        let (open, moment) = self.sensitive_moment();
        // The turns the model reads and what to remember, read once; every
        // note the model reads through those turns, which its answer
        // inherits, and the ones it is only guessed to read through them;
        // and whether any of them was guarded as they were read.
        let (turns, facts, inherited, guessed, history_guarded) = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            if self.ask_state().session != session {
                return Err(ended());
            }
            let mut history = match conversation {
                Some(id) => ws.chat(id).unwrap_or_default(),
                None => Vec::new(),
            };
            // An earlier answer drawn from a guarded note is not sent with
            // the question to the cloud, nor read while the drawer is
            // closed: the model would hand its words on. Every note the
            // turns that are sent drew on, guarded or not, passes on to the
            // new answer, so one marked later holds it too.
            if cloud.is_some() || !open {
                crate::sensitive::hold_guarded_answers(&mut history, |id| {
                    ws.note_guarded_or_gone(id)
                })
                .map_err(user_error)?;
            }
            let (turns, inherited, guessed) = turns_of(&history);
            let mut history_guarded = false;
            for id in inherited.iter().chain(&guessed) {
                history_guarded =
                    history_guarded || ws.note_guarded_or_gone(id).map_err(user_error)?;
            }
            let facts: Vec<String> = ws
                .facts()
                .map_err(user_error)?
                .into_iter()
                .map(|f| f.text)
                .collect();
            (turns, facts, inherited, guessed, history_guarded)
        };
        // What holds the answer while guarded: recorded or guessed alike.
        let holds: Vec<String> = inherited.iter().chain(&guessed).cloned().collect();

        let (answer, remembered, asked) = if let Some(thing) = remember_request(question) {
            // Kept without the model: it is the user's own sentence.
            // The session check and the write under one guard: a lock
            // between them could otherwise land the fact in the vault
            // opened after it.
            let fact = {
                let mut guard = self.lock_ws();
                let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
                if self.ask_state().session != session {
                    return Err(ended());
                }
                ws.remember(&thing).map_err(user_error)?
            };
            self.poke();
            // The fact itself: the window adds "Vou lembrar disso:" in its language.
            let text = fact.text.clone();
            let shown = self.publish(session, AskEvent::Fontes { fontes: Vec::new() })
                && self.publish(session, AskEvent::Lembrado { fato: text.clone() });
            if !shown {
                return Err(ended());
            }
            let answer = Answer {
                text,
                sources: Vec::new(),
                cited: Vec::new(),
                not_found: false,
            };
            // Nothing was read: no model woke.
            (answer, Some(fact), Asked::NOTHING)
        } else {
            let ctx = Context {
                facts,
                history: turns,
            };
            let read = moment.holding(history_guarded);
            let (answer, asked) =
                self.answer_question(question, &ctx, &holds, cloud, read, cancelled, session)?;
            (answer, None, asked)
        };

        // Kept in the conversation, under the same session check. Keeping
        // it is apart from the answer: an answer already shown, and a memory
        // already saved, are not reported as failed when the conversation
        // cannot be written (a second try would save the memory twice). An
        // empty id tells the window this exchange was not kept.
        let conversation = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            if self.ask_state().session != session {
                return Err(ended());
            }
            // A memory kept on request is the person's own sentence, and
            // "not in your notes" said with no model awake read nothing:
            // neither read an earlier answer.
            let (inherited, guessed): (&[String], &[String]) = if asked.woke {
                (&inherited, &guessed)
            } else {
                (&[], &[])
            };
            // An answer drawn from a guarded note is that note's content:
            // if the drawer closed while the model wrote it, even to open
            // again, it is neither kept nor handed back (phase 20, 8b2).
            // Guarded as it was read, or as its notes stand now: a mark
            // taken off meanwhile does not free it.
            let drew = asked.read.now_for_any(
                ws,
                inherited
                    .iter()
                    .chain(guessed)
                    .chain(answer.sources.iter().map(|s| &s.note_id))
                    .map(String::as_str),
            )?;
            // Kept with the drawer held open till it is written.
            self.sensitive_commit(drew, || {
                Ok(keep_exchange(
                    ws,
                    conversation,
                    question,
                    &answer,
                    (inherited, guessed),
                    remembered.as_ref(),
                )
                .unwrap_or_default())
            })?
        };
        self.poke();
        Ok(AskReply {
            answer,
            conversation,
            remembered,
        })
    }
}

/// What answering a question read, for keeping its answer (phase 20,
/// 8b2).
#[derive(Clone, Copy)]
struct Asked {
    /// Whether a model woke and read the passages and the earlier turns.
    woke: bool,
    /// What it read, as the drawer stood: guarded when any of it was.
    read: GuardedRead,
}

impl Asked {
    /// No model woke: nothing was read.
    const NOTHING: Self = Self {
        woke: false,
        read: GuardedRead::OPEN,
    };
}

/// The last line conversation `c` shows while the sensitive notes are
/// closed, made again from its `messages` with every answer drawn from a
/// note `guarded` says is guarded held (phase 20, 8b2). One that ends on a
/// held answer shows no last line at all, like a closed envelope with no
/// window: the question is not offered in its place. One whose messages
/// or marks cannot be read stays listed with no last line and says so,
/// never with the line kept in the vault, which may be a held answer's
/// start; the other conversations are listed as usual.
fn excerpt_while_closed(
    c: &mut ChatSummary,
    messages: qn_core::Result<Vec<ChatMessage>>,
    guarded: impl Fn(&str) -> qn_core::Result<bool>,
) {
    let made = messages.and_then(|mut messages| {
        crate::sensitive::hold_guarded_answers(&mut messages, guarded)?;
        Ok(if messages.last().is_some_and(|m| m.held) {
            String::new()
        } else {
            qn_core::chat_excerpt(&messages)
        })
    });
    match made {
        Ok(excerpt) => c.excerpt = excerpt,
        Err(_) => {
            c.excerpt.clear();
            c.unreadable = true;
        }
    }
}

/// Adds a question and its answer to the conversation (or to a new one when
/// it is gone), and gives its id.
fn keep_exchange(
    ws: &mut qn_core::Workspace,
    conversation: Option<&str>,
    question: &str,
    answer: &Answer,
    (inherited, guessed): (&[String], &[String]),
    remembered: Option<&Fact>,
) -> qn_core::Result<String> {
    let existing = conversation.filter(|id| ws.chat(id).is_ok());
    let mut reply = ChatMessage::assistant(&stored_answer(&answer.text));
    reply.sources = answer
        .sources
        .iter()
        .map(|s| ChatSource {
            n: s.n,
            note_id: s.note_id.clone(),
            title: s.title.clone(),
            seq: s.seq,
        })
        .collect();
    reply.cited.clone_from(&answer.cited);
    // Every note it read through earlier answers: it is held as soon as
    // any of them is guarded, now or later (phase 20, 8b2).
    reply.inherited = inherited.to_vec();
    // And the ones it was only guessed to read: held, never erased.
    reply.guessed = guessed.to_vec();
    reply.not_found = answer.not_found;
    reply.remembered = remembered.map(|f| f.text.clone());
    // Names the memory, so the exchange goes when it is forgotten.
    reply.fact = remembered.map(|f| f.id.clone());
    // Both or neither: a question is never kept without its answer. A new
    // conversation is only listed once both are kept, so a failure never
    // leaves an empty one behind, here or on other devices.
    let messages = [ChatMessage::user(question), reply];
    match existing {
        Some(id) => {
            ws.add_chat_messages(id, &messages)?;
            Ok(id.to_owned())
        }
        None => Ok(ws.start_chat_with(&messages)?.0.id),
    }
}

impl Backend {
    /// Finds the passages for `question` (with the previous question too, for a follow-up),
    /// shows them, and lets the model answer from them, piece by piece. With no passages the
    /// model is not woken: the answer says it is not in the notes.
    ///
    /// `read` is the drawer's moment as the question started, guarded when
    /// the earlier turns sent (which drew on `inherited`) were. A guarded
    /// passage makes it guarded too, and then each piece shown checks the
    /// drawer is still open since: a close stops the answer where it is
    /// (`sensitive_locked`), like a tap turned off mid-glass (phase 20,
    /// 8b2). Gives back whether a model woke and what it read.
    #[allow(clippy::too_many_arguments)]
    fn answer_question(
        self: &Arc<Self>,
        question: &str,
        ctx: &Context,
        inherited: &[String],
        cloud: Option<Arc<dyn Llm>>,
        read: GuardedRead,
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<(Answer, Asked)> {
        let keep_going = || !cancelled.load(Ordering::Relaxed);
        let ended = || Msg::new("vault_was_locked");
        // The passages first: a locked vault or empty notes answer
        // without waking the model.
        let e = self.embedder();
        let qv = e.as_ref().and_then(|e| e.embed_query(question).ok());
        let passages = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            // Locked and unlocked again since the question was asked.
            if self.ask_state().session != session {
                return Err(ended());
            }
            let meaning = e
                .as_ref()
                .zip(qv.as_ref())
                .map(|(e, v)| QueryVector::of(e.as_ref(), v));
            // A guarded note's passages go only to the model on this
            // computer, and only while the drawer is open (phase 20, 8b2):
            // with the cloud on, or the drawer closed, the question is
            // answered from the other notes, as if those were not there.
            // They are left out before the best passages are picked, so
            // they never take an open note's place.
            let scope = if cloud.is_some() || !self.sensitive_open() {
                qn_core::Guarded::Left
            } else {
                qn_core::Guarded::Searched
            };
            let now = ws
                .ask_passages(question, meaning, scope)
                .map_err(user_error)?;
            // A follow-up ("e o exame?") names little by itself: the
            // previous question, read with it, finds the notes it is about.
            let passages = match ctx.history.last() {
                Some(t) => {
                    let joined = format!("{} {question}", t.question);
                    let before = ws.ask_passages(&joined, None, scope).map_err(user_error)?;
                    merge_passages(now, before, qn_core::MAX_PASSAGES)
                }
                None => now,
            };
            // Whether any passage is a guarded note's, as it is read.
            let mut guarded = false;
            for p in &passages {
                guarded = guarded || ws.note_guarded_or_gone(&p.note_id).map_err(user_error)?;
            }
            (passages, guarded)
        };
        let (passages, passages_guarded) = passages;
        // A model reads the earlier turns only when it wakes for passages.
        let woke = !passages.is_empty();
        let read = read.holding(woke && (read.guarded || passages_guarded));
        let llm: Arc<dyn Llm> = if !woke {
            // Not asked: `answer` says "not in your notes" by itself.
            Arc::new(qn_ask::ScriptedLlm::default())
        } else if let Some(cloud) = cloud {
            // The choice read before the passages: the ones it left in
            // are the ones it may receive, while they stay open; so are
            // the notes the earlier turns sent drew on.
            if self.ask_state().session != session {
                return Err(ended());
            }
            let notes = passages
                .iter()
                .map(|p| p.note_id.clone())
                .chain(inherited.iter().cloned())
                .collect();
            self.guarded_cloud(cloud, notes, None)
        } else {
            self.local_engine(&keep_going, session, false)?
        };
        // Shown only while the drawer stayed open since the question
        // started, when any of it is guarded: as it was read, or as its
        // notes stand at each piece, so a note marked while the model
        // writes stops what is not shown yet (phase 20, 8b2). An answer
        // with no model awake read none of them.
        let drawn: Vec<String> = if woke {
            passages
                .iter()
                .map(|p| p.note_id.clone())
                .chain(inherited.iter().cloned())
                .collect()
        } else {
            Vec::new()
        };
        // Each event goes out under the same locks as its check, so the
        // drawer cannot close between the two.
        let hand_over = |e: AskEvent| {
            self.sensitive_hand_over(read, drawn.iter().map(String::as_str), || {
                self.publish(session, e)
            })
        };
        let shown = hand_over(AskEvent::Fontes {
            fontes: passages
                .iter()
                .enumerate()
                .map(|(i, p)| Source {
                    n: i + 1,
                    note_id: p.note_id.clone(),
                    title: p.title.clone(),
                    seq: p.seq,
                    text: p.text.clone(),
                })
                .collect(),
        })?;
        if !shown {
            return Err(ended());
        }
        let closed = std::cell::Cell::new(false);
        let answer = qn_ask::answer_with(
            question,
            passages,
            ctx,
            llm.as_ref(),
            |piece| {
                // A drawer closed while a guarded answer streams stops it.
                let texto = piece.to_owned();
                match hand_over(AskEvent::Texto { texto }) {
                    Ok(true) => std::ops::ControlFlow::Continue(()),
                    Ok(false) => std::ops::ControlFlow::Break(()),
                    Err(_) => {
                        closed.set(true);
                        std::ops::ControlFlow::Break(())
                    }
                }
            },
            &keep_going,
        );
        if self.ask_state().session != session {
            return Err(ended());
        }
        if closed.get() {
            return Err(crate::sensitive::sensitive_locked());
        }
        Ok((answer.map_err(ask_error)?, Asked { woke, read }))
    }

    // ------------------------------------------------- conversations, memories

    /// The conversations, most recent first. While the sensitive notes are
    /// closed, each excerpt is made again from the messages with every
    /// answer drawn from a guarded note held (phase 20, 8b2): the excerpt
    /// kept in the vault may be such an answer's start, even one before
    /// the last when keeping the list's line up to date failed.
    pub fn ask_conversations(&self) -> CmdResult<Vec<ChatSummary>> {
        self.ask_conversations_as(false)
    }

    /// [`Self::ask_conversations`], read as closed when `shut`: the window
    /// asks so whenever it shows the drawer closed, even while Rust's
    /// drawer is open, as when closing it failed and its answer was lost
    /// too, so the list never holds more than the window says.
    pub fn ask_conversations_as(&self, shut: bool) -> CmdResult<Vec<ChatSummary>> {
        self.with(|ws| {
            let mut list = ws.chats()?;
            if shut || !self.sensitive_open() {
                for c in &mut list {
                    let messages = ws.chat(&c.id);
                    excerpt_while_closed(c, messages, |id| ws.note_guarded_or_gone(id));
                }
            }
            Ok(list)
        })
    }

    /// The messages of conversation `id`, oldest first. While the
    /// sensitive notes are closed, each answer drawn from a guarded note
    /// comes without its text and sources (phase 20, 8b2).
    pub fn ask_conversation(&self, id: &str) -> CmdResult<Vec<ChatMessage>> {
        self.ask_conversation_as(id, false)
    }

    /// [`Self::ask_conversation`], read as closed when `shut`, as
    /// [`Self::ask_conversations_as`] is.
    pub fn ask_conversation_as(&self, id: &str, shut: bool) -> CmdResult<Vec<ChatMessage>> {
        self.with(|ws| {
            let mut messages = ws.chat(id)?;
            if shut || !self.sensitive_open() {
                crate::sensitive::hold_guarded_answers(&mut messages, |id| {
                    ws.note_guarded_or_gone(id)
                })?;
            }
            Ok(messages)
        })
    }

    /// Erases a conversation for good and tells sync.
    pub fn ask_delete_conversation(&self, id: &str) -> CmdResult<()> {
        self.change(|ws| ws.delete_chat(id))
    }

    /// Everything the assistant remembers, newest first.
    pub fn memory_list(&self) -> CmdResult<Vec<Fact>> {
        self.with(qn_core::Workspace::facts)
    }

    /// Keeps `text` for the assistant to remember and tells sync.
    pub fn memory_add(&self, text: &str) -> CmdResult<Fact> {
        self.change(|ws| ws.remember(text))
    }

    /// Rewrites a memory, which gets a new id, and tells sync.
    pub fn memory_edit(&self, id: &str, text: &str) -> CmdResult<Fact> {
        self.change(|ws| ws.edit_fact(id, text))
    }

    /// Forgets a memory and tells sync.
    pub fn memory_delete(&self, id: &str) -> CmdResult<()> {
        self.change(|ws| ws.forget_fact(id))
    }

    /// Stops the answer being written.
    pub fn ask_cancel(&self) {
        if let Some(flag) = &self.ask_state().asking {
            flag.store(true, Ordering::Relaxed);
        }
    }

    /// Stops the translation or diagram the window tagged `job`, and
    /// nothing else: once it has ended, the model may already hold another.
    pub fn ask_cancel_job(&self, job: u64) {
        let mut st = self.ask_state();
        if st.tag == Some(job)
            && let Some(flag) = &st.asking
        {
            flag.store(true, Ordering::Relaxed);
        } else {
            // Not running (yet): kept for a moment, in case the job is
            // still on its way in.
            st.early_stop = Some((job, Instant::now()));
        }
    }
}

/// What the window gets back when a translation ends: the new note and
/// how many lines stayed in their own language. Nothing of the text
/// crosses back here; the window opens the new note like any other, which
/// a lock in between closes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TranslateOutcome {
    pub note_id: String,
    pub kept: usize,
}

impl Backend {
    /// "Traduzir nota": the note `id` in `target` (one of the window's own
    /// language codes), written by the same local model as the answers,
    /// into a new note in the same folder. The new note ends with a line
    /// naming the original. Shares the model with "Pergunte às notas": one
    /// of the two at a time, and [`Backend::ask_cancel`] stops either.
    pub fn note_translate(self: &Arc<Self>, id: &str, target: &str) -> CmdResult<TranslateOutcome> {
        self.note_translate_as(id, target, None)
    }

    /// [`Backend::note_translate`], tagged by the window, which
    /// [`Backend::ask_cancel_job`] then stops while it holds the model.
    pub fn note_translate_as(
        self: &Arc<Self>,
        id: &str,
        target: &str,
        tag: Option<u64>,
    ) -> CmdResult<TranslateOutcome> {
        let target = Target::parse(target)
            .ok_or_else(|| Msg::new("invalid_input").with("detail", target))?;
        let (cancelled, session) = self.admit_job(Job::Translating, tag)?;
        let result = self.translate_in(id, target, &cancelled, session);
        drop(self.release_job());
        result
    }

    /// The body of [`Backend::note_translate_as`]: translates a text note with the model
    /// and saves it as a new note in the same folder, with a line naming the original. A stop
    /// that comes before the note is made makes none.
    fn translate_in(
        self: &Arc<Self>,
        id: &str,
        target: Target,
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<TranslateOutcome> {
        let keep_going = || !cancelled.load(Ordering::Relaxed);
        let ended = || Msg::new("vault_was_locked");
        let (note, sensitive) = self.note_for_model(session, id)?;
        if note.note.kind != NoteKind::Doc.as_str() {
            return Err(Msg::new("translate_only_text"));
        }
        // Known without the model: a note of code alone does not load one
        // (nor ask for one to be chosen) only to be turned down.
        if !qn_ask::translate::translatable(&note.body) {
            return Err(Msg::new("translate_nothing"));
        }
        let llm = self.engine_for(&keep_going, session, sensitive, id, None)?;
        let translated = qn_ask::translate::translate(
            llm.as_ref(),
            &note.body,
            target,
            &mut |feito, total| {
                // Shown only while the session lasts; once it ends, the
                // model is told to stop at its next look.
                if !self.publish(session, AskEvent::Traduzindo { feito, total }) {
                    cancelled.store(true, Ordering::Relaxed);
                }
            },
            &keep_going,
        );
        if self.ask_state().session != session {
            return Err(ended());
        }
        let translated = translated.map_err(ask_error)?;
        if translated.lines == 0 {
            return Err(Msg::new("translate_nothing"));
        }
        if translated.kept == translated.lines {
            return Err(Msg::new("translate_failed"));
        }
        let text = translated.text.trim_end();
        // A code or formula block the note leaves open would swallow the
        // rule and the line naming the original: it is closed first.
        let close = qn_ask::translate::closing_line(text)
            .map(|c| format!("\n{c}"))
            .unwrap_or_default();
        let body = format!(
            "{text}{close}\n\n---\n\n{}\n",
            target.footer(&note.note.title)
        );
        let made = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            // A stop that came before this makes no note.
            self.point_of_no_return(cancelled, session)?;
            // A drawer closed while the model translated a guarded note
            // makes no note either, and one that closes now waits until
            // the note is made (phase 20, 8b2).
            self.sensitive_commit_for(ws, id, sensitive, |ws| {
                let made = ws
                    .create_note(note.note.folder_id.as_deref(), NoteKind::Doc)
                    .map_err(user_error)?;
                // Marked like the original before its text goes in, so a
                // translation of a sensitive note is never open (phase 20,
                // 8b2), as it is now and as it was read: one read guarded
                // stays guarded even if its mark came off while the model
                // worked, and its own mark passes on even into a marked
                // folder, whatever the drawer did meanwhile.
                if let Err(e) = ws
                    .mark_like(id, &made.id)
                    .and_then(|()| {
                        ws.keep_mark(&made.id, id, note.note.sensitive, sensitive.guarded)
                    })
                    .and_then(|()| ws.set_note_text(&made.id, &body).map(drop))
                {
                    // An empty note named after nothing would only
                    // confuse: it goes, through the trash, as a person
                    // would remove it. If that fails too, the note stays,
                    // and sync still hears of it below, as of any note
                    // that was made.
                    let _ = ws
                        .trash_note(&made.id)
                        .and_then(|_| ws.purge_note(&made.id));
                    Err(user_error(e))
                } else {
                    Ok(made)
                }
            })
        };
        // Sync is nudged either way: a note was made, and kept, trashed or
        // erased; skipping the nudge on failure left other devices behind.
        self.poke();
        let made = made?;
        Ok(TranslateOutcome {
            note_id: made.id,
            kept: translated.kept,
        })
    }
}

/// What the window gets back when a diagram is sketched: Mermaid text the
/// canvas reader has already accepted, which the window puts on the board
/// (through the drawing's own history, so Ctrl+Z takes it back). The
/// sketch itself is not written to the vault here; only the board's mark.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiagramOutcome {
    pub mermaid: String,
    /// The model read only the start of a long note.
    pub cut: bool,
    /// The board the sketch goes to, as it stands after taking the note's
    /// mark (phase 20, 8b2b3): the window guards it from this answer, not
    /// from a later save of the shapes that may fail. None when no board
    /// was named.
    pub board: Option<NoteSummary>,
}

impl Backend {
    /// "Diagrama a partir da nota": the note `id` sketched by the local
    /// model as a Mermaid flowchart, checked by the same reader the canvas
    /// uses. Shares the model with questions and translations, one at a
    /// time; [`Backend::ask_cancel`] stops it.
    pub fn note_diagram(self: &Arc<Self>, id: &str) -> CmdResult<DiagramOutcome> {
        self.note_diagram_as(id, None)
    }

    /// [`Backend::note_diagram`], tagged by the window, which
    /// [`Backend::ask_cancel_job`] then stops while it holds the model.
    pub fn note_diagram_as(
        self: &Arc<Self>,
        id: &str,
        tag: Option<u64>,
    ) -> CmdResult<DiagramOutcome> {
        self.note_diagram_for(id, None, tag)
    }

    /// [`Backend::note_diagram_as`] for the sketch the window puts on
    /// drawing `board`: a sketch of a sensitive note is that note's
    /// content, so the board takes its mark before the sketch is handed
    /// over (phase 20, 8b2b3), as a translation does. A board already
    /// guarded alike keeps its own guard.
    pub fn note_diagram_for(
        self: &Arc<Self>,
        id: &str,
        board: Option<&str>,
        tag: Option<u64>,
    ) -> CmdResult<DiagramOutcome> {
        let (cancelled, session) = self.admit_job(Job::Drawing, tag)?;
        let result = self.diagram_in(id, board, &cancelled, session);
        drop(self.release_job());
        result
    }

    /// The body of [`Backend::note_diagram_for`]: the model sketches a text note as Mermaid
    /// that the canvas reader accepts. Only `board`'s mark is written.
    fn diagram_in(
        self: &Arc<Self>,
        id: &str,
        board: Option<&str>,
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<DiagramOutcome> {
        let keep_going = || !cancelled.load(Ordering::Relaxed);
        let (note, sensitive) = self.note_for_model(session, id)?;
        if note.note.kind != NoteKind::Doc.as_str() {
            return Err(Msg::new("diagram_only_text"));
        }
        // Known without the model: nothing to sketch loads nothing.
        if !qn_ask::diagram::drawable(&note.body) {
            return Err(Msg::new("diagram_nothing"));
        }
        let llm = self.engine_for(&keep_going, session, sensitive, id, None)?;
        let check = |src: &str| {
            qn_canvas::mermaid::parse(src)
                .map(|_| ())
                .map_err(|p| p.to_string())
        };
        // The title is the note's first line, already in the body.
        let drawing = qn_ask::diagram::draw(llm.as_ref(), "", &note.body, &check, &keep_going);
        // A stop pressed as the reply came in still counts: nothing is
        // handed to the board.
        self.still_wanted(cancelled, session)?;
        // Nor once the sensitive notes closed as the model read a guarded
        // one, even if they opened again: its sketch is the note's content
        // (phase 20, 8b2). Guarded as read or as marked since.
        self.sensitive_still_for(sensitive, [id])?;
        let (mermaid, cut) = match drawing.map_err(ask_error)? {
            qn_ask::diagram::Drawing::Done { mermaid, cut } => (mermaid, cut),
            qn_ask::diagram::Drawing::Failed { .. } => return Err(Msg::new("diagram_failed")),
        };
        let board = match board {
            Some(board) => {
                Some(self.board_takes_mark(id, &note.note, board, sensitive, cancelled, session)?)
            }
            None => None,
        };
        Ok(DiagramOutcome {
            mermaid,
            cut,
            board,
        })
    }

    /// Gives drawing `board` the mark of note `source`, read as `note`
    /// when its sketch was made (`read`), before the sketch goes to the
    /// board; hands back the board as it then stands. Done under the
    /// vault's hold and the drawer's, so a drawer that closed since keeps
    /// the sketch back and the board unmarked (`sensitive_locked`), and a
    /// vault locked or a stop pressed since writes nothing (the point of
    /// no return is taken under the same hold).
    fn board_takes_mark(
        &self,
        source: &str,
        note: &NoteSummary,
        board: &str,
        read: GuardedRead,
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<NoteSummary> {
        if board == source {
            return Err(Msg::new("diagram_only_text"));
        }
        let marked = self.in_vault_of(session, |ws| {
            self.point_of_no_return(cancelled, session)?;
            self.sensitive_commit_for(ws, source, read, |ws| {
                // As read, and as marked since: one read guarded stays
                // guarded even if its mark came off while the model worked.
                ws.mark_like(source, board)
                    .and_then(|()| ws.keep_mark(board, source, note.sensitive, read.guarded))
                    .and_then(|()| ws.note_info(board))
                    .map_err(user_error)
            })
        })?;
        // A mark is a change other devices hear of.
        self.poke();
        Ok(marked)
    }
}

/// A shape on the board as the window lists it for "Organizar": what it
/// is and the words in it. Ids stay in the window, which maps the model's
/// numbers back to them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BoardShape {
    pub kind: String,
    pub label: String,
}

/// What the window gets back when the board is arranged: actions the
/// canvas reader has already accepted for that list, which the window
/// carries out through the drawing's own history (so Ctrl+Z takes them
/// back). Nothing is written to the vault here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BoardOutcome {
    pub actions: String,
}

impl Backend {
    /// "Organizar o quadro": `request` carried out on `shapes` by the local
    /// model as loose actions (connect, align, distribute, add), checked by
    /// the same reader the canvas uses. Shares the model with questions,
    /// translations, diagrams and the text tools, one at a time;
    /// [`Backend::ask_cancel`] stops it. `id` is the board's note: a
    /// guarded board is arranged only by the model on this computer, and
    /// only while the sensitive notes are open (phase 20, 8b2).
    pub fn board_arrange(
        self: &Arc<Self>,
        id: &str,
        shapes: &[BoardShape],
        request: &str,
    ) -> CmdResult<BoardOutcome> {
        self.board_arrange_as(id, shapes, request, None)
    }

    /// [`Backend::board_arrange`], tagged by the window, which
    /// [`Backend::ask_cancel_job`] then stops while it holds the model.
    pub fn board_arrange_as(
        self: &Arc<Self>,
        id: &str,
        shapes: &[BoardShape],
        request: &str,
        tag: Option<u64>,
    ) -> CmdResult<BoardOutcome> {
        // Known without the model: nothing is loaded for these.
        if shapes.len() > qn_canvas::actions::MAX_SHAPES {
            return Err(Msg::new("board_too_many_shapes"));
        }
        if request.chars().count() > qn_ask::board::REQUEST_CHARS {
            return Err(Msg::new("board_request_too_long"));
        }
        if !qn_ask::board::askable(request) {
            return Err(Msg::new("board_nothing"));
        }
        let (cancelled, session) = self.admit_job(Job::Arranging, tag)?;
        let result = self.arrange_in(id, shapes, request, &cancelled, session);
        let st = self.release_job();
        // Checked in the same hold that lets the model go: a lock or a stop
        // that came in up to this moment still keeps the actions off the
        // board, and none can slip in between the check and the release.
        if st.session != session {
            return Err(Msg::new("vault_was_locked"));
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(ask_error(AskError::Cancelled));
        }
        result
    }

    /// The body of [`Backend::board_arrange_as`]: the model turns `request` into board
    /// actions for the listed shapes, checked by the canvas reader. Nothing is written.
    fn arrange_in(
        self: &Arc<Self>,
        id: &str,
        shapes: &[BoardShape],
        request: &str,
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<BoardOutcome> {
        let keep_going = || !cancelled.load(Ordering::Relaxed);
        // The shapes' words are the board's content: a guarded board's go
        // only to the model on this computer (phase 20, 8b2).
        let ((), sensitive) =
            self.in_session_guarded(session, |ws| ws.note_guarded(id), |_| Ok(()))?;
        let llm = self.engine_for(&keep_going, session, sensitive, id, None)?;
        let listed: Vec<qn_ask::board::Listed> = shapes
            .iter()
            .map(|s| qn_ask::board::Listed {
                kind: s.kind.clone(),
                label: s.label.clone(),
            })
            .collect();
        let known = listed.len();
        let check = |src: &str| {
            qn_canvas::actions::parse(src, known)
                .map(|_| ())
                .map_err(|p| p.to_string())
        };
        // A lock or a stop that came in meanwhile is checked by the caller,
        // as it lets the model go.
        let arranging = qn_ask::board::arrange(llm.as_ref(), &listed, request, &check, &keep_going);
        // An added shape's words come from the board: not handed back once
        // the sensitive notes closed as the model read a guarded one, even
        // if they opened again; nor, with the drawer closed, once the
        // board was marked while the model worked.
        self.sensitive_still_for(sensitive, [id])?;
        match arranging.map_err(ask_error)? {
            qn_ask::board::Arranging::Done { actions } => Ok(BoardOutcome { actions }),
            qn_ask::board::Arranging::Failed { .. } => Err(Msg::new("board_failed")),
        }
    }
}

/// What the window gets back when a text tool has written its draft. Nothing
/// is written to the vault here: the window shows the draft, and the person
/// puts it in the note (an edit of the editor's own, which Ctrl+Z takes
/// back) or asks for a new note with [`Backend::note_tool_save`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToolOutcome {
    pub text: String,
    /// The model read only the start of a long note.
    pub cut: bool,
}

/// One article of the library view: its note, its record and how many
/// PDFs it has.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LibraryRow {
    pub note: qn_core::NoteSummary,
    pub reference: ReferenceView,
    pub pdfs: usize,
    /// The note is guarded and the drawer is closed: the record is held
    /// back, only the note's title shows (phase 20, 8b2b).
    pub held: bool,
}

/// A note's article record, as the reference panel shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ReferenceView {
    pub title: String,
    /// The title is only the PDF's file name, waiting for the real one.
    pub title_from_file: bool,
    /// Each author as the note's text writes them ("Ana Silva").
    pub authors: Vec<String>,
    /// The journal, book or proceedings.
    pub journal: String,
    pub year: Option<i32>,
    pub doi: String,
    /// The DOI field holds something that does not read as a DOI
    /// ("pending"): it counts as empty, and a reading may fill it.
    pub doi_invalid: bool,
    /// The kind of study, by code ("intervention"), once known.
    pub study: Option<String>,
    /// The details a registry fills (Crossref, OpenAlex); the model never
    /// reads them from the pages.
    pub volume: String,
    pub issue: String,
    pub pages: String,
    pub publisher: String,
}

impl ReferenceView {
    /// The record as the reference panel shows it, with trimmed fields and a DOI that does
    /// not read as one marked as such.
    fn of(r: &qn_cite::Reference) -> Self {
        Self {
            title: r.title.trim().to_owned(),
            title_from_file: r.extra.get(qn_core::TITLE_FROM_FILE)
                == Some(&serde_json::Value::Bool(true)),
            authors: r.authors.iter().map(qn_cite::Name::display).collect(),
            journal: r.container.trim().to_owned(),
            year: r.issued.map(|d| d.year),
            doi: r.doi.clone(),
            doi_invalid: !r.doi.trim().is_empty() && qn_cite::normalize_doi(&r.doi).is_none(),
            study: r
                .extra
                .get(qn_core::STUDY_KEY)
                .and_then(|v| v.as_str())
                .and_then(qn_ask::metadata::Study::parse)
                .map(|s| s.code().to_owned()),
            volume: r.volume.trim().to_owned(),
            issue: r.issue.trim().to_owned(),
            pages: r.pages.trim().to_owned(),
            publisher: r.publisher.trim().to_owned(),
        }
    }

    /// Whether every field GROBID could fill is already there (it knows no
    /// kind of study).
    fn has_header(&self) -> bool {
        !self.title.is_empty()
            && !self.title_from_file
            && !self.authors.is_empty()
            && !self.journal.is_empty()
            && self.year.is_some()
            && !self.doi.trim().is_empty()
            && !self.doi_invalid
    }

    /// Whether every field the model could fill is already there.
    fn complete(&self) -> bool {
        !self.title.is_empty()
            && !self.title_from_file
            && !self.authors.is_empty()
            && !self.journal.is_empty()
            && self.year.is_some()
            // A DOI that does not read as one is filled as if empty.
            && !self.doi.trim().is_empty()
            && !self.doi_invalid
            && self.study.is_some()
    }
}

/// What filling a record did: the fields set and, for a reading, the
/// values the model gave that the pages do not print, both by code
/// ("title", "authors", "journal", "year", "doi", "study"), and the record
/// as it now is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReferenceFilled {
    pub set: Vec<&'static str>,
    pub dropped: Vec<&'static str>,
    pub reference: ReferenceView,
    /// For a reading, a DOI the pages print that the model took for the
    /// article's, while the record has none: offered, never written, since
    /// the first pages also print the DOIs of the articles they cite.
    pub doi_to_check: Option<String>,
}

/// The longest draft a new note is made from, in bytes: well past what a
/// tool writes, so a window cannot hand in a book in its place.
const DRAFT_BYTES: usize = 20_000;

/// The longest title the window may give the minutes of a meeting, in
/// characters: a date and a few words, never a note's worth.
const MINUTES_TITLE_CHARS: usize = 200;
/// The longest local day, in milliseconds: 25 hours, on the day the clock
/// goes back an hour.
const MAX_DAY_MS: u64 = 25 * 3_600_000;

impl Backend {
    /// "Assistente": the note `id` read by the local model with one of the
    /// text tools (`summary`, `tasks`, `passage`); a passage also takes the
    /// person's `request`. Shares the model with questions, translations
    /// and diagrams, one at a time; [`Backend::ask_cancel`] stops it.
    pub fn note_tool(
        self: &Arc<Self>,
        id: &str,
        tool: &str,
        request: Option<&str>,
    ) -> CmdResult<ToolOutcome> {
        self.note_tool_as(id, tool, request, None)
    }

    /// [`Backend::note_tool`], tagged by the window, which
    /// [`Backend::ask_cancel_job`] then stops while it holds the model.
    pub fn note_tool_as(
        self: &Arc<Self>,
        id: &str,
        tool: &str,
        request: Option<&str>,
        tag: Option<u64>,
    ) -> CmdResult<ToolOutcome> {
        let tool =
            Tool::parse(tool).ok_or_else(|| Msg::new("invalid_input").with("detail", tool))?;
        // Known before the model is asked for: a passage needs words of the
        // person's own, and no more than a request's worth.
        let request = if tool.needs_request() {
            match request.map(qn_ask::tools::request_line) {
                Some(Some(line)) => Some(line),
                Some(None) if request.is_some_and(|r| !r.trim().is_empty()) => {
                    return Err(Msg::new("tools_request_too_long")
                        .with("max", qn_ask::tools::REQUEST_CHARS));
                }
                _ => return Err(Msg::new("tools_request_missing")),
            }
        } else {
            None
        };
        let (cancelled, session) = self.admit_job(Job::Writing, tag)?;
        let result = self.tool_in(id, tool, request.as_deref(), &cancelled, session);
        drop(self.release_job());
        result
    }

    /// The body of [`Backend::note_tool_as`]: the model writes a draft from a text note
    /// outside the trash. Nothing is written.
    fn tool_in(
        self: &Arc<Self>,
        id: &str,
        tool: Tool,
        request: Option<&str>,
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<ToolOutcome> {
        let keep_going = || !cancelled.load(Ordering::Relaxed);
        let (note, sensitive) = self.note_for_model(session, id)?;
        if note.note.kind != NoteKind::Doc.as_str() {
            return Err(Msg::new("tools_only_text"));
        }
        if note.note.trashed {
            return Err(Msg::new("tools_in_trash"));
        }
        // Known without the model: a note with no words loads nothing.
        if !qn_ask::diagram::drawable(&note.body) {
            return Err(Msg::new("tools_nothing"));
        }
        let llm = self.engine_for(&keep_going, session, sensitive, id, None)?;
        // The title is the note's first line, already in the body.
        let writing =
            qn_ask::tools::write(llm.as_ref(), tool, "", &note.body, request, &keep_going);
        // A stop pressed as the reply came in still counts: no draft.
        self.still_wanted(cancelled, session)?;
        // Nor once the sensitive notes closed as the model read a guarded
        // one, even if they opened again: the draft is the note's content
        // (phase 20, 8b2). Guarded as read or as marked since.
        self.sensitive_still_for(sensitive, [id])?;
        match writing.map_err(ask_error)? {
            Writing::Done { text, cut } => Ok(ToolOutcome { text, cut }),
            Writing::Nothing => Err(Msg::new("tools_no_tasks")),
            Writing::Failed { .. } => Err(Msg::new("tools_failed")),
        }
    }

    /// "Resumir numa nota": the minutes of meeting `id` (summary, decisions
    /// and tasks, each with the moment it was said) written by the model on
    /// this computer, never the cloud, into a new text note at the top of
    /// the vault, which is returned. `title` is the note's title as the
    /// window wrote it in its language, `locale`; `day` ("YYYY-MM-DD") and
    /// `ms_of_day` say when the meeting began on the person's calendar, so
    /// each task carries the day it was said; `tag` lets the window stop
    /// it with [`Backend::ask_cancel_job`]. Shares the model with the other
    /// jobs, one at a time.
    pub fn meeting_summarize(
        self: &Arc<Self>,
        id: &str,
        title: &str,
        locale: &str,
        (day, ms_of_day): (&str, u64),
        tag: Option<u64>,
    ) -> CmdResult<NoteSummary> {
        if !crate::locale::LOCALES.contains(&locale) {
            return Err(Msg::new("invalid_input").with("detail", locale));
        }
        let title = title.trim();
        if title.is_empty() || title.chars().count() > MINUTES_TITLE_CHARS || title.contains('\n') {
            return Err(Msg::new("invalid_input").with("detail", "title"));
        }
        // A local day runs at most 25 hours (the day the clock goes back).
        let began = match day.parse() {
            Ok(day) if ms_of_day < MAX_DAY_MS => qn_ask::minutes::Began { day, ms_of_day },
            _ => return Err(Msg::new("invalid_input").with("detail", "began")),
        };
        let (cancelled, session) = self.admit_job(Job::Writing, tag)?;
        let result = self.minutes_in(id, title, locale, began, &cancelled, session);
        drop(self.release_job());
        result
    }

    /// The body of [`Backend::meeting_summarize`]: reads the transcript of
    /// a meeting that has ended, has the local model write the minutes and
    /// keeps them as a new note once nothing stopped the job.
    fn minutes_in(
        self: &Arc<Self>,
        id: &str,
        title: &str,
        locale: &str,
        began: qn_ask::minutes::Began,
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<NoteSummary> {
        let keep_going = || !cancelled.load(Ordering::Relaxed);
        // The meeting and its transcript are read in one hold of the vault,
        // so no clean-up or deadline slips between the two reads.
        let (meeting, transcript) = self.in_session(session, |ws| {
            let meeting = ws
                .meeting(id)?
                .ok_or_else(|| qn_core::CoreError::NotFound(id.to_owned()))?;
            let transcript = match meeting.ended_at {
                Some(_) => Some(ws.meeting_transcript(id)?),
                None => None,
            };
            Ok((meeting, transcript))
        })?;
        // Known without the model: a meeting still recording has no end
        // to sum up, and one with no lines has nothing to read.
        let Some(transcript) = transcript else {
            return Err(Msg::new("minutes_still_recording"));
        };
        // A transcript past its day is never summed up into a note, even
        // before the clean-up's next round takes it: the clock is read
        // after the lines were, so lines read before the day count only if
        // the day has still not come.
        if meeting
            .transcript_delete_after
            .is_some_and(|d| d <= qn_core::now_ms())
        {
            return Err(Msg::new("minutes_no_lines"));
        }
        if transcript.lines.iter().all(|l| l.text.trim().is_empty()) {
            return Err(Msg::new("minutes_no_lines"));
        }
        // Each voice by the name the person gave it, or as the meeting
        // window calls it before that.
        let mut who: HashMap<(u8, u8), Zeroizing<String>> = HashMap::new();
        for s in &transcript.speakers {
            if !s.name.trim().is_empty() {
                who.insert(
                    (s.source, s.speaker),
                    Zeroizing::new(s.name.trim().to_owned()),
                );
            }
        }
        for l in &transcript.lines {
            who.entry((l.source, l.speaker)).or_insert_with(|| {
                Zeroizing::new(qn_ask::minutes::unnamed(locale, l.source, l.speaker))
            });
        }
        let said: Vec<qn_ask::minutes::Said<'_>> = transcript
            .lines
            .iter()
            .map(|l| qn_ask::minutes::Said {
                at_ms: l.start_ms,
                who: who.get(&(l.source, l.speaker)).map_or("", |w| w.as_str()),
                text: &l.text,
            })
            .collect();
        let llm = self.local_engine(&keep_going, session, false)?;
        let writing = qn_ask::minutes::write(llm.as_ref(), &said, &keep_going);
        // A stop pressed as the reply came in still counts: no note.
        self.still_wanted(cancelled, session)?;
        let mut minutes = writing.map_err(ask_error)?;
        if minutes.is_empty() {
            return Err(Msg::new("minutes_nothing"));
        }
        minutes.gaps = meeting.transcript_incomplete;
        let body = minutes.markdown(locale, title, began);
        let made = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            self.point_of_no_return(cancelled, session)?;
            let made = ws.create_note(None, NoteKind::Doc).map_err(user_error)?;
            match ws.set_note_text(&made.id, &body) {
                Ok(summary) => Ok(summary),
                Err(e) => {
                    // An empty note would only confuse: it goes, as with a
                    // draft that could not be written.
                    let _ = ws
                        .trash_note(&made.id)
                        .and_then(|_| ws.purge_note(&made.id));
                    Err(user_error(e))
                }
            }
        };
        self.poke();
        made
    }

    /// A new note, in the folder of note `id`, made from a draft of `tool`
    /// that the person chose to keep apart: a first line naming the tool
    /// and the original, the draft, and a last line saying the local model
    /// wrote it from that note. `locale` is the window's language, which
    /// those two lines are written in. The original is not touched.
    pub fn note_tool_save(
        &self,
        id: &str,
        tool: &str,
        text: &str,
        locale: &str,
    ) -> CmdResult<NoteSummary> {
        let tool =
            Tool::parse(tool).ok_or_else(|| Msg::new("invalid_input").with("detail", tool))?;
        if !crate::locale::LOCALES.contains(&locale) {
            return Err(Msg::new("invalid_input").with("detail", locale));
        }
        let text = text.trim();
        if text.is_empty() || text.len() > DRAFT_BYTES {
            return Err(Msg::new("invalid_input").with("detail", "draft"));
        }
        // A block the draft leaves open would swallow the closing lines.
        let close = qn_ask::translate::closing_line(text)
            .map(|c| format!("\n{c}"))
            .unwrap_or_default();
        let made = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            // Its row alone: the draft needs no word of the note's text,
            // and reading it could set the text right before the guard
            // below lets the draft in (phase 20, 8b2).
            let source = ws.note_info(id).map_err(user_error)?;
            // The window only offers the tools on an open text note; a
            // hand-made call is held to the same, so no draft lands beside
            // a board or in a folder the note was thrown out of.
            if source.kind != NoteKind::Doc.as_str() {
                return Err(Msg::new("tools_only_text"));
            }
            if source.trashed {
                return Err(Msg::new("tools_in_trash"));
            }
            let title = &source.title;
            let body = format!(
                "{}\n\n{text}{close}\n\n---\n\n{}\n",
                tool.heading(locale, title),
                qn_ask::tools::footer(locale, title),
            );
            // A draft of a guarded note is kept apart only while the
            // sensitive notes are open (phase 20, 8b2): the new note
            // names the original and holds its content, and the window
            // could otherwise ask for one with the drawer closed.
            self.sensitive_commit_for(ws, id, GuardedRead::OPEN, |ws| {
                let made = ws
                    .create_note(source.folder_id.as_deref(), NoteKind::Doc)
                    .map_err(user_error)?;
                // Marked like the original before the draft goes in: a
                // draft of a sensitive note is that note's content.
                match ws
                    .mark_like(id, &made.id)
                    .and_then(|()| ws.set_note_text(&made.id, &body))
                {
                    Ok(summary) => Ok(summary),
                    Err(e) => {
                        // An empty note would only confuse: it goes, as
                        // with a translation that could not be written.
                        let _ = ws
                            .trash_note(&made.id)
                            .and_then(|_| ws.purge_note(&made.id));
                        Err(user_error(e))
                    }
                }
            })
        };
        self.poke();
        made
    }

    /// The library view of `folder` and the folders inside it (`Some("")`
    /// for the notes outside any folder, `None` for the whole vault).
    pub fn library_list(&self, folder: Option<&str>) -> CmdResult<Vec<LibraryRow>> {
        self.library_list_as(folder, false)
    }

    /// [`Self::library_list`], with each guarded article's record held
    /// back while the drawer is closed, or while the window shows it closed
    /// (`shut`): the row keeps the note's title, which the note list shows
    /// anyway, and how many PDFs it has, but none of the record (authors,
    /// journal, DOI…), like a folder spine read from the shelf without
    /// opening it. Read under the vault's lock, so a drawer that closes
    /// meanwhile is seen.
    pub fn library_list_as(&self, folder: Option<&str>, shut: bool) -> CmdResult<Vec<LibraryRow>> {
        self.with(|ws| {
            let rows = ws.library(folder)?;
            let closed = shut || !self.sensitive_open();
            Ok(rows
                .into_iter()
                .map(|e| {
                    let held = closed && e.note.guarded;
                    let reference = if held {
                        ReferenceView {
                            title: e.note.title.clone(),
                            ..ReferenceView::default()
                        }
                    } else {
                        ReferenceView::of(&e.reference)
                    };
                    LibraryRow {
                        reference,
                        note: e.note,
                        pdfs: e.pdfs,
                        held,
                    }
                })
                .collect())
        })
    }

    /// Note `id`'s article record, or none when the note has none.
    pub fn reference_get(&self, id: &str) -> CmdResult<Option<ReferenceView>> {
        let r = self.with_note(id, |ws| ws.reference(id))?;
        Ok(r.as_ref().map(ReferenceView::of))
    }

    /// Puts `doi`, the one the window showed as printed in the PDF, on
    /// note `id`'s record when the record has none yet. A DOI the record
    /// already has is kept.
    pub fn reference_use_doi(&self, id: &str, doi: &str) -> CmdResult<ReferenceFilled> {
        let doi = qn_cite::normalize_doi(doi)
            .ok_or_else(|| Msg::new("invalid_input").with("detail", "doi"))?;
        let found = qn_cite::Reference {
            doi,
            ..Default::default()
        };
        self.fill(id, &found, None, Vec::new())
    }

    /// Looks note `id`'s DOI up in `service` ("crossref" or "openalex")
    /// and fills the fields of its record that are still empty with what
    /// the service records for it. The window calls this only after the
    /// person said yes to sending that DOI to that service, every time;
    /// `doi` is the one the window showed them. When the record's DOI is
    /// no longer that one (changed elsewhere meanwhile), nothing is sent,
    /// since that is not what they agreed to.
    pub fn reference_lookup(
        &self,
        id: &str,
        service: &str,
        doi: &str,
    ) -> CmdResult<ReferenceFilled> {
        let service = LookupService::parse(service)
            .filter(|s| !s.takes_pmid())
            .ok_or_else(|| Msg::new("invalid_input").with("detail", service))?;
        let shown = qn_cite::normalize_doi(doi)
            .ok_or_else(|| Msg::new("invalid_input").with("detail", "doi"))?;
        let moment = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            writable_tool_target(ws, id)?;
            // A guarded note's record is looked up only while the
            // sensitive notes are open (phase 20, 8b2): nothing is sent
            // for one the person cannot see.
            let moment = self.sensitive_read(ws.note_guarded(id).map_err(user_error)?)?;
            let record = reference_of(ws, id)?;
            if qn_cite::normalize_doi(&record.doi).as_deref() != Some(shown.as_str()) {
                return Err(Msg::new("reference_doi_changed"));
            }
            moment
        };
        // The vault stays usable while the service answers.
        let found = self.find_online(service, &shown)?;
        // Checked again under the lock that fills: a DOI changed while the
        // service answered (sync, an edit) does not take another article's
        // details.
        self.fill_for(id, &found, None, Vec::new(), Some(&shown), moment)
    }

    /// What `service` records for `id` (a DOI, or a PMID for PubMed),
    /// asked on the network; the caller holds no lock, so the vault stays
    /// usable while the service answers. Only for an identifier the person
    /// just agreed to send there.
    pub(crate) fn find_online(
        &self,
        service: LookupService,
        id: &str,
    ) -> CmdResult<qn_cite::Reference> {
        let finder = self.ask_state().finder.clone();
        match finder {
            Some(find) => find(service, id),
            None => qn_ask::doi_lookup::Lookup::new().find(service, id),
        }
        .map_err(|p| {
            Msg::new(match p {
                LookupProblem::BadId => "invalid_input",
                LookupProblem::Unreachable => "reference_lookup_unreachable",
                LookupProblem::NotFound => "reference_lookup_not_found",
                LookupProblem::Busy => "reference_lookup_busy",
                LookupProblem::Unreadable => "reference_lookup_unreadable",
            })
            .with("service", service.name())
        })
    }

    /// Fills the record and reads it back, telling sync when it changed.
    fn fill(
        &self,
        id: &str,
        found: &qn_cite::Reference,
        study: Option<&str>,
        dropped: Vec<&'static str>,
    ) -> CmdResult<ReferenceFilled> {
        self.fill_for(id, found, study, dropped, None, GuardedRead::OPEN)
    }

    /// [`Self::fill`], only while the record's DOI is still `doi` when one
    /// is given. A guarded note is filled only while the sensitive notes
    /// are open (phase 20, 8b2), and one read as guarded (`read`) only
    /// while they stayed open since: the record read back is its content.
    fn fill_for(
        &self,
        id: &str,
        found: &qn_cite::Reference,
        study: Option<&str>,
        dropped: Vec<&'static str>,
        doi: Option<&str>,
        read: GuardedRead,
    ) -> CmdResult<ReferenceFilled> {
        let (set, r) = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            // Sent to the trash while the model read its PDF: a note there
            // is not filled.
            if ws.note_info(id).map_err(user_error)?.trashed {
                return Err(Msg::new("tools_in_trash"));
            }
            // Filled, and read back, with the drawer held open till done.
            self.sensitive_commit_for(ws, id, read, |ws| {
                if let Some(doi) = doi {
                    let now = ws.reference(id).map_err(user_error)?;
                    if now.and_then(|r| qn_cite::normalize_doi(&r.doi)).as_deref() != Some(doi) {
                        return Err(Msg::new("reference_doi_changed"));
                    }
                }
                let set = ws.fill_reference(id, found, study).map_err(user_error)?;
                Ok((set, ws.reference(id).map_err(user_error)?))
            })?
        };
        if !set.is_empty() {
            self.poke();
        }
        let reference = r
            .as_ref()
            .map(ReferenceView::of)
            .ok_or_else(|| Msg::new("reference_none"))?;
        Ok(ReferenceFilled {
            set,
            dropped,
            reference,
            doi_to_check: None,
        })
    }

    /// The GROBID server set on this device, if any.
    pub fn grobid_get(&self) -> CmdResult<Option<GrobidView>> {
        let s = self.with(|ws| ws.grobid_server())?;
        Ok(s.as_ref().map(GrobidView::of))
    }

    /// Keeps `url` as this device's GROBID server, or forgets it when `url`
    /// is none or blank. Plain http only reaches this computer.
    pub fn grobid_set(&self, url: Option<&str>) -> CmdResult<Option<GrobidView>> {
        if let Some(u) = url.filter(|u| !u.trim().is_empty())
            && let Err(p) = qn_core::parse_grobid_url(u)
        {
            return Err(Msg::new(match p {
                GrobidUrlProblem::Invalid => "grobid_url_invalid",
                GrobidUrlProblem::NeedsHttps => "grobid_url_needs_https",
            }));
        }
        let s = self.with(|ws| ws.set_grobid_server(url))?;
        Ok(s.as_ref().map(GrobidView::of))
    }

    /// Note `id`'s PDF read by the person's GROBID server, which fills the
    /// fields of its record that are still empty, keeping only what the
    /// pages print ([`qn_ask::metadata::ground`]). Only a copy of the first
    /// two pages is sent ([`qn_leitor::first_pages_pdf`], cut in the isolated
    /// reader). For a server on
    /// another computer the window asks first, every time, naming it;
    /// `host` is the one it named, and nothing is sent when the server set
    /// now is another.
    pub fn reference_grobid(&self, id: &str, host: Option<&str>) -> CmdResult<ReferenceFilled> {
        use qn_ask::metadata;
        let (server, bytes, moment, pdf) = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            writable_tool_target(ws, id)?;
            let server = ws
                .grobid_server()
                .map_err(user_error)?
                .ok_or_else(|| Msg::new("grobid_off"))?;
            if !server.local
                && host.map(str::to_ascii_lowercase).as_deref() != Some(server.host.as_str())
            {
                return Err(Msg::new("grobid_server_changed"));
            }
            // A guarded note's PDF goes only to a GROBID on this computer,
            // and only while the sensitive notes are open (phase 20, 8b2),
            // as with a model: another machine is the cloud.
            let guarded = ws.note_guarded(id).map_err(user_error)?;
            let moment = self.sensitive_read(guarded)?;
            if guarded && !server.local {
                return Err(Msg::new("sensitive_grobid_remote").with("server", &server.host));
            }
            let record = reference_of(ws, id)?;
            let pdf = first_pdf(ws, id, Msg::new("reference_no_pdf"))?;
            let record = ReferenceView::of(&record);
            if record.has_header() {
                return Ok(ReferenceFilled {
                    set: Vec::new(),
                    dropped: Vec::new(),
                    doi_to_check: None,
                    reference: record,
                });
            }
            let bytes = ws.attachment_file(&pdf.id).map_err(user_error)?.1;
            (server, bytes, moment, pdf.id)
        };
        let text = qn_leitor::first_pages_text(&bytes, metadata::PAGES, GROUND_CHARS);
        // A scan with no text layer: GROBID reads text too, so nothing is
        // sent for it.
        if qn_cite::fold(&text).is_empty() {
            return Err(Msg::new("reference_no_text"));
        }
        let pages = qn_leitor::first_pages_pdf(&bytes, metadata::PAGES)
            .ok_or_else(|| Msg::new("reference_grobid_cannot_cut"))?;
        drop(bytes);
        let moment = self.grobid_may_read(id, &pdf, &server, moment)?;
        // The vault stays usable while the server reads.
        let reader = self.ask_state().grobid.clone();
        let got = match reader {
            Some(read) => read(&server, &pages),
            None => qn_ask::grobid::Grobid::new(&server).header(&pages),
        }
        .map_err(|p| {
            Msg::new(match p {
                GrobidProblem::Unreachable => "reference_grobid_unreachable",
                GrobidProblem::Busy => "reference_grobid_busy",
                GrobidProblem::Nothing => "reference_grobid_nothing",
                GrobidProblem::Unreadable => "reference_grobid_unreadable",
            })
            .with("server", &server.host)
        })?;
        let found = metadata::ground(&got, &text);
        // Written, and read back, only while the sensitive notes stayed
        // open since a guarded note's pages were read (phase 20, 8b2).
        let mut out = self.fill_for(id, &found.reference, None, found.dropped, None, moment)?;
        if out.reference.doi.trim().is_empty() || out.reference.doi_invalid {
            out.doi_to_check = found.printed_doi;
        }
        Ok(out)
    }

    /// Whether the first pages of note `id`'s PDF `pdf`, read at `moment`,
    /// may go to GROBID `server` now, looked at again right before they
    /// leave (phase 20, 8b2), as a parcel checked again at the door: a
    /// note or PDF marked while they were cut goes to no other machine,
    /// and to the one here only while the drawer stayed open since they
    /// were read. Gives the moment as it stands for what the pages hold.
    pub(crate) fn grobid_may_read(
        &self,
        id: &str,
        pdf: &str,
        server: &GrobidServer,
        moment: GuardedRead,
    ) -> CmdResult<GuardedRead> {
        let guard = self.lock_ws();
        let ws = guard.as_ref().ok_or_else(crate::backend::locked)?;
        let marked = ws.note_guarded_or_gone(id).map_err(user_error)?
            || ws.attachment_guarded_or_gone(pdf).map_err(user_error)?;
        if marked && !server.local {
            return Err(Msg::new("sensitive_grobid_remote").with("server", &server.host));
        }
        let moment = moment.holding(moment.guarded || marked);
        self.sensitive_still(moment)?;
        Ok(moment)
    }

    /// The model reads the first pages of note `id`'s PDF and fills the
    /// fields of its record that are still empty, keeping only what the
    /// pages print ([`qn_ask::metadata`]). One job at a time, like the
    /// text tools; `tag` is the window's, which
    /// [`Backend::ask_cancel_job`] then stops.
    pub fn reference_read_as(
        self: &Arc<Self>,
        id: &str,
        tag: Option<u64>,
    ) -> CmdResult<ReferenceFilled> {
        // Known before the model is asked for. A guarded note's record is
        // its content, handed back only while the sensitive notes are
        // open (phase 20, 8b2), complete or not.
        let (record, pdf) = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            self.sensitive_pass(ws.note_guarded(id).map_err(user_error)?)?;
            let (record, pdf) = record_and_pdf(ws, id)?;
            (ReferenceView::of(&record), pdf)
        };
        if record.complete() {
            return Ok(ReferenceFilled {
                set: Vec::new(),
                dropped: Vec::new(),
                doi_to_check: None,
                reference: record,
            });
        }
        let (cancelled, session) = self.admit_job(Job::Reading, tag)?;
        let result = self.read_in(id, &pdf.id, &cancelled, session);
        drop(self.release_job());
        result
    }

    /// The body of [`Backend::reference_read_as`]: the model reads the first pages of PDF
    /// `pdf` and fills the record's empty fields. A DOI printed in the pages comes back to be
    /// checked when the record has none.
    fn read_in(
        self: &Arc<Self>,
        id: &str,
        pdf: &str,
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<ReferenceFilled> {
        use qn_ask::metadata::{self, Reading};
        let keep_going = || !cancelled.load(Ordering::Relaxed);
        let (bytes, sensitive) = self.pdf_for_model(session, id, pdf)?;
        let text = qn_leitor::first_pages_text(&bytes, metadata::PAGES, metadata::TEXT_CHARS);
        drop(bytes);
        // A scan with no text layer: nothing for the model, which is not
        // started for it.
        if qn_cite::fold(&text).is_empty() {
            return Err(Msg::new("reference_no_text"));
        }
        let llm = self.engine_for(&keep_going, session, sensitive, id, Some(pdf))?;
        let reading = metadata::read(llm.as_ref(), &text, &keep_going);
        // A stop pressed as the reply came in still counts: nothing is
        // written.
        self.still_wanted(cancelled, session)?;
        match reading.map_err(ask_error)? {
            Reading::Done(found) => {
                let found = *found;
                // Written, and read back, only while the sensitive notes
                // are still open (phase 20, 8b2), checked under the lock
                // that fills.
                let mut out = self.fill_for(
                    id,
                    &found.reference,
                    found.study.map(qn_ask::metadata::Study::code),
                    found.dropped,
                    None,
                    sensitive,
                )?;
                if out.reference.doi.trim().is_empty() || out.reference.doi_invalid {
                    out.doi_to_check = found.printed_doi;
                }
                Ok(out)
            }
            Reading::NoText => Err(Msg::new("reference_no_text")),
            Reading::Failed { .. } => Err(Msg::new("reference_failed")),
        }
    }
}

/// A note's structured summary as the window shows it: the outline by its
/// code ("picot") and one field per key, in the outline's order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SummaryView {
    pub outline: String,
    pub fields: Vec<qn_core::SummaryField>,
}

impl SummaryView {
    /// The summary as the window shows it: the outline's code and its fields.
    fn of(s: &qn_core::Summary) -> Self {
        Self {
            outline: s.outline.code().to_owned(),
            fields: s.fields.clone(),
        }
    }
}

/// What a reading of the PDF into a summary came to: the summary as kept,
/// the keys whose text the pages did not back up, the keys the person had
/// corrected and that stayed as they were, and the kind of study when the
/// model was asked it (it also went on the record if the record had none).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SummaryMade {
    pub summary: SummaryView,
    pub dropped: Vec<&'static str>,
    pub kept_yours: Vec<String>,
    pub study: Option<String>,
}

impl Backend {
    /// The structured summary of note `id`, if it has one.
    pub fn summary_get(&self, id: &str) -> CmdResult<Option<SummaryView>> {
        let s = self.with_note(id, |ws| ws.summary(id))?;
        Ok(s.as_ref().map(SummaryView::of))
    }

    /// The person's correction of one field of note `id`'s summary. The
    /// whole summary comes back, so a guarded note's needs the drawer open,
    /// as reading it does (phase 20, 8b2b).
    pub fn summary_correct(&self, id: &str, key: &str, text: &str) -> CmdResult<SummaryView> {
        if text.len() > DRAFT_BYTES {
            return Err(Msg::new("invalid_input").with("detail", "text"));
        }
        let s = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            if ws.note_info(id).map_err(user_error)?.trashed {
                return Err(Msg::new("tools_in_trash"));
            }
            self.sensitive_pass(ws.note_guarded(id).map_err(user_error)?)?;
            match ws.correct_summary(id, key, text) {
                Err(qn_core::CoreError::NotFound(_)) => return Err(Msg::new("summary_none")),
                r => r.map_err(user_error)?,
            }
        };
        self.poke();
        Ok(SummaryView::of(&s))
    }

    /// "Resumir pelo PDF": the local model reads the first pages of note
    /// `id`'s PDF into a structured summary. The outline is `outline` when
    /// the window names one; otherwise the one for the kind of study on
    /// the record; otherwise the model is asked the kind of study first.
    /// Shares the model with the other tools, one at a time; `tag` is the
    /// window's, which [`Backend::ask_cancel_job`] then stops.
    pub fn summary_make_as(
        self: &Arc<Self>,
        id: &str,
        outline: Option<&str>,
        tag: Option<u64>,
    ) -> CmdResult<SummaryMade> {
        let chosen = match outline {
            Some(code) => Some(
                qn_core::Outline::parse(code)
                    .ok_or_else(|| Msg::new("invalid_input").with("detail", "outline"))?,
            ),
            None => None,
        };
        let (study, pdf, had) = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            let (record, pdf) = record_and_pdf(ws, id)?;
            // With no outline asked for, a summary already there keeps its
            // own, so the person's corrections are never thrown away
            // without the window asking first (a window that has not read
            // the summary yet asks for none).
            let had = ws.summary(id).map_err(user_error)?.map(|s| s.outline);
            (ReferenceView::of(&record).study, pdf, had)
        };
        let outline = chosen.or(had).or_else(|| {
            study
                .as_deref()
                .map(|s| qn_core::Outline::for_study(Some(s)))
        });
        let (cancelled, session) = self.admit_job(Job::Summarizing, tag)?;
        let result = self.summarize_in(id, &pdf.id, outline, &cancelled, session);
        drop(self.release_job());
        result
    }

    /// The body of [`Backend::summary_make_as`]: the model reads the first pages of PDF
    /// `pdf` into a summary in `outline` (or the one the kind of study it finds calls for) and
    /// keeps it, leaving the fields the person corrected as they are.
    fn summarize_in(
        self: &Arc<Self>,
        id: &str,
        pdf: &str,
        outline: Option<qn_core::Outline>,
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<SummaryMade> {
        use qn_ask::summary::{self, Summarizing};
        let keep_going = || !cancelled.load(Ordering::Relaxed);
        let (bytes, sensitive) = self.pdf_for_model(session, id, pdf)?;
        let pages = qn_leitor::first_pages_texts(&bytes, summary::PAGES, summary::TEXT_CHARS);
        drop(bytes);
        // A scan with no text layer: the model is not started for it.
        if pages.iter().all(|(_, t)| qn_cite::fold(t).is_empty()) {
            return Err(Msg::new("summary_no_text"));
        }
        let llm = self.engine_for(&keep_going, session, sensitive, id, Some(pdf))?;
        let mut classified = None;
        let outline = match outline {
            Some(o) => o,
            None => {
                let study = summary::classify(llm.as_ref(), &pages, &keep_going);
                self.still_wanted(cancelled, session)?;
                classified = study.map_err(ask_error)?;
                qn_core::Outline::for_study(classified.map(qn_ask::metadata::Study::code))
            }
        };
        let reading = summary::read(llm.as_ref(), &pages, outline, &keep_going);
        // A stop pressed as the reply came in still counts: nothing is
        // written.
        self.still_wanted(cancelled, session)?;
        let read = match reading.map_err(ask_error)? {
            Summarizing::Done(read) => *read,
            Summarizing::NoText => return Err(Msg::new("summary_no_text")),
            Summarizing::Failed { .. } => return Err(Msg::new("summary_failed")),
        };
        let kept = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            // Sent to the trash while the model read its PDF: a note there
            // is not written.
            if ws.note_info(id).map_err(user_error)?.trashed {
                return Err(Msg::new("tools_in_trash"));
            }
            // A drawer closed while the model read a guarded note's PDF
            // keeps the summary out of it, and one that closes now waits
            // until it is written (phase 20, 8b2).
            self.sensitive_commit_for(ws, id, sensitive, |ws| {
                if let Some(study) = classified {
                    // The record's kind of study, when it has none yet; one
                    // the person set is kept, and then the window is not
                    // told of one the record does not show.
                    let set = ws
                        .fill_reference(id, &qn_cite::Reference::default(), Some(study.code()))
                        .map_err(user_error)?;
                    if !set.contains(&"study") {
                        classified = None;
                    }
                }
                ws.keep_summary(id, &read.summary).map_err(user_error)
            })?
        };
        self.poke();
        let kept_yours = kept
            .fields
            .iter()
            .filter(|f| f.by_person)
            .map(|f| f.key.clone())
            .collect();
        // A field the person corrected stays theirs: the model's text for
        // it was not kept, so it is not named as dropped either.
        let dropped = read
            .dropped
            .into_iter()
            .filter(|k| kept.field(k).is_none_or(|f| !f.by_person))
            .collect();
        Ok(SummaryMade {
            summary: SummaryView::of(&kept),
            dropped,
            kept_yours,
            study: classified.map(|s| s.code().to_owned()),
        })
    }
}

/// What filling one row of an extraction matrix with the model came to
/// (phase 16, deliverable 2b): the matrix note as listed, how many empty
/// cells were asked, and the variables (by id) whose answer was kept,
/// whose answer the page did not back up, which the model said the pages
/// do not mention, and whose group of questions the model twice answered
/// with something that could not be read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MatrixFilled {
    pub summary: NoteSummary,
    pub asked: usize,
    pub found: Vec<String>,
    pub dropped: Vec<String>,
    pub absent: Vec<String>,
    pub failed: Vec<String>,
}

impl Backend {
    /// "Preencher pelo modelo": the local model reads the first pages of
    /// the PDF of the article in row `row` of matrix `id` and answers each
    /// variable whose cell is still empty. Each answer is kept only when
    /// its excerpt is printed on the page it cites and backs it up
    /// ([`qn_ask::extract`]); the rest stays empty. A reading goes under
    /// the person's entry, never over it. Shares the model with the other
    /// tools, one at a time; `tag` is the window's, which
    /// [`Backend::ask_cancel_job`] then stops.
    pub fn matrix_fill_as(
        self: &Arc<Self>,
        id: &str,
        row: &str,
        tag: Option<u64>,
    ) -> CmdResult<MatrixFilled> {
        let (variables, pdf) = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            writable_tool_target(ws, id)?;
            let view = ws.matrix_read(id).map_err(user_error)?;
            let r = view
                .rows
                .iter()
                .find(|r| r.id == row)
                .ok_or_else(|| Msg::new("matrix_row_gone"))?;
            let variables: Vec<qn_ask::extract::Variable> = view
                .columns
                .iter()
                .filter(|c| !r.cells.contains_key(&c.id))
                .map(|c| qn_ask::extract::Variable {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    ask: c.ask.clone(),
                })
                .collect();
            if variables.is_empty() {
                return Err(Msg::new("matrix_fill_full"));
            }
            if r.article.missing {
                return Err(Msg::new("matrix_article_missing"));
            }
            let pdf = first_pdf(ws, &r.note, Msg::new("matrix_no_pdf"))?;
            (variables, pdf)
        };
        let (cancelled, session) = self.admit_job(Job::Filling, tag)?;
        let result = self.fill_in(id, row, &pdf.id, &variables, &cancelled, session);
        drop(self.release_job());
        result
    }

    /// The body of [`Backend::matrix_fill_as`]: the model reads the first
    /// pages of PDF `pdf` for `variables`, and the answers the pages back
    /// up go on the row, under whatever the person wrote meanwhile. A
    /// variable removed while the model read is left out; a row removed
    /// meanwhile keeps nothing.
    fn fill_in(
        self: &Arc<Self>,
        id: &str,
        row: &str,
        pdf: &str,
        variables: &[qn_ask::extract::Variable],
        cancelled: &AtomicBool,
        session: u64,
    ) -> CmdResult<MatrixFilled> {
        use qn_ask::extract::{self, Extracting};
        use qn_ask::summary::{PAGES, TEXT_CHARS};
        let keep_going = || !cancelled.load(Ordering::Relaxed);
        // The matrix's questions and the article's pages both go to the
        // model: either guarded keeps it on this computer (phase 20, 8b2).
        // The PDF's own guard as read is kept apart: the readings carry it
        // to the matrix even if the article's mark comes off meanwhile.
        let mut pdf_was_guarded = false;
        let ((_, bytes), sensitive) = self.in_session_guarded(
            session,
            |ws| {
                pdf_was_guarded = ws.attachment_guarded(pdf)?;
                Ok(pdf_was_guarded || ws.note_guarded(id)?)
            },
            |ws| ws.attachment_file(pdf),
        )?;
        let pages = qn_leitor::first_pages_texts(&bytes, PAGES, TEXT_CHARS);
        drop(bytes);
        // A scan with no text layer: the model is not started for it.
        if pages.iter().all(|(_, t)| qn_cite::fold(t).is_empty()) {
            return Err(Msg::new("matrix_no_text"));
        }
        let llm = self.engine_for(&keep_going, session, sensitive, id, Some(pdf))?;
        let reading = extract::read(llm.as_ref(), &pages, variables, &keep_going);
        // A stop pressed as the reply came in still counts: nothing is
        // written.
        self.still_wanted(cancelled, session)?;
        let got = match reading.map_err(ask_error)? {
            Extracting::Done(got) => got,
            Extracting::NoText => return Err(Msg::new("matrix_no_text")),
            Extracting::Failed { .. } => return Err(Msg::new("matrix_fill_failed")),
        };
        let (summary, found) = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            // Its row alone: its text is not set right before the guard
            // below lets the readings in (phase 20, 8b2).
            let note = ws.note_info(id).map_err(user_error)?;
            // Sent to the trash while the model read its PDF: a note there
            // is not written.
            if note.trashed {
                return Err(Msg::new("tools_in_trash"));
            }
            let view = ws.matrix_read(id).map_err(user_error)?;
            let Some(article) = view
                .rows
                .iter()
                .find(|r| r.id == row)
                .map(|r| r.note.clone())
            else {
                return Err(Msg::new("matrix_row_gone"));
            };
            // A variable removed, renamed or asked another way while the
            // model read was not what the model answered: its answer is
            // left out, as if the column had never been asked.
            let kept: Vec<&extract::Found> = got
                .found
                .iter()
                .filter(|f| {
                    let asked = variables.iter().find(|v| v.id == f.id);
                    view.columns.iter().any(|c| {
                        c.id == f.id && asked.is_some_and(|v| v.name == c.name && v.ask == c.ask)
                    })
                })
                .collect();
            let ops: Vec<qn_core::MatrixOp> = kept
                .iter()
                .map(|f| qn_core::MatrixOp::Reading {
                    row: row.to_owned(),
                    col: f.id.clone(),
                    text: f.text.clone(),
                    page: f.page,
                    quote: f.quote.clone(),
                })
                .collect();
            let found: Vec<String> = kept.iter().map(|f| f.id.clone()).collect();
            // So does a drawer closed while the model read a guarded
            // note's PDF (phase 20, 8b2): the matrix's own mark, and the
            // mark of the article whose PDF it was, each as it stands now,
            // since either can be set while the model reads. A PDF gone
            // meanwhile counts as guarded.
            // Either one marked meanwhile needs the drawer open since the
            // job began, as one read guarded does: a close and a new
            // opening in between keep the readings back.
            let read = sensitive.now_for(ws, id)?;
            // The readings quote the article's PDF: when it is guarded, so
            // are they, and the matrix takes the article's mark before they
            // land in it, as a translation does (phase 20, 8b2b). Without
            // it, the matrix's search text would hold them for anyone.
            // The article's guard, now or when its PDF was read, gives the
            // matrix its mark; a PDF gone meanwhile only asks for the drawer,
            // as its owner may have been guarded, but marks nothing: the
            // article still says whether it is.
            let article_guarded =
                pdf_was_guarded || ws.note_guarded_or_gone(&article).map_err(user_error)?;
            let from_guarded =
                article_guarded || ws.attachment_guarded_or_gone(pdf).map_err(user_error)?;
            let read = read.holding(read.guarded || from_guarded);
            // A stop pressed while the row was checked still keeps it back.
            self.point_of_no_return(cancelled, session)?;
            let summary = self.sensitive_commit(read, || {
                if ops.is_empty() {
                    return Ok(note);
                }
                if article_guarded {
                    // An article gone meanwhile counts as marked itself: its
                    // mark can no longer be read. So does one guarded when
                    // its PDF was read and by nothing now: a folder that
                    // guards the matrix shares no guard with it any more,
                    // and the readings would lose theirs with that folder's.
                    let own = ws.note_info(&article).map_or(true, |n| n.sensitive)
                        || !ws.note_guarded_or_gone(&article).map_err(user_error)?;
                    ws.keep_mark(id, &article, own, true).map_err(user_error)?;
                }
                // Done once stored: a title or search text that could not
                // be remade stays owed and is remade later, so an error
                // here means the readings were not written.
                ws.matrix_apply_kept(id, &ops).map_err(user_error)?;
                // Written from here on: a note that can't be read back
                // just now keeps the summary from before, and the fill
                // still counts (and still goes to sync below).
                Ok(ws.read_note(id).map_or(note, |n| n.note))
            })?;
            (summary, found)
        };
        // Readings were written exactly when some were found.
        if !found.is_empty() {
            self.poke();
        }
        Ok(MatrixFilled {
            summary,
            asked: variables.len(),
            found,
            dropped: got.dropped,
            absent: got.absent,
            failed: got.failed,
        })
    }
}

impl Llm for Engine {
    llm_through!(llm);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_failed_download_says_why_in_words_the_window_translates() {
        let net = super::download_cause(super::AskError::Download("timed out".into()));
        assert_eq!(net.code, "download_interrupted");
        assert!(net.param("detail").is_some_and(|d| d.contains("timed out")));
    }

    use super::*;

    use crate::backend::backend_at;

    /// While the drawer is closed, a conversation whose messages cannot be
    /// read is listed with no last line and marked so, never with the one
    /// kept in the vault; one that ends on a held answer shows none; the
    /// others show theirs, made again from their messages.
    #[test]
    fn a_conversation_that_cannot_be_read_stays_listed_with_no_line() {
        let row = || ChatSummary {
            id: "c".into(),
            title: "Pergunta".into(),
            excerpt: "180 por 110".into(),
            created_at: 0,
            updated_at: 0,
            unreadable: false,
        };
        let mut broken = row();
        excerpt_while_closed(
            &mut broken,
            Err(qn_core::CoreError::Invalid("ilegível".into())),
            |_| Ok(false),
        );
        assert!(broken.unreadable && broken.excerpt.is_empty(), "{broken:?}");

        let mut failing_mark = row();
        let answer = ChatMessage {
            sources: vec![ChatSource {
                n: 1,
                note_id: "n".into(),
                title: "Nota".into(),
                seq: 0,
            }],
            ..ChatMessage::assistant("180 por 110 [1].")
        };
        excerpt_while_closed(
            &mut failing_mark,
            Ok(vec![ChatMessage::user("Pergunta"), answer.clone()]),
            |_| Err(qn_core::CoreError::Invalid("marca".into())),
        );
        assert!(failing_mark.unreadable && failing_mark.excerpt.is_empty());

        let mut held = row();
        excerpt_while_closed(
            &mut held,
            Ok(vec![ChatMessage::user("Pergunta"), answer.clone()]),
            |_| Ok(true),
        );
        assert!(!held.unreadable && held.excerpt.is_empty(), "{held:?}");

        let mut open = row();
        excerpt_while_closed(
            &mut open,
            Ok(vec![ChatMessage::user("Pergunta"), answer]),
            |_| Ok(false),
        );
        assert!(!open.unreadable);
        assert!(open.excerpt.contains("180 por 110"), "{open:?}");
    }

    /// Pages cut from a guarded PDF go to the GROBID here only while the
    /// drawer stayed open since they were read: a close, even with a new
    /// opening before they leave, keeps them back. Pages read with the
    /// drawer closed whose PDF turns out guarded go nowhere, and never to
    /// another machine.
    #[test]
    fn pages_cut_while_the_drawer_closed_go_to_no_grobid() {
        let tmp = tempfile::tempdir().unwrap();
        let b = backend_at(&tmp);
        let pw = "senha da gaveta de teste";
        b.create(pw).unwrap();
        let id = b.create_note(None, "doc").unwrap().id;
        b.note_sensitive_set(&id, true).unwrap();
        let server = |local: bool| GrobidServer {
            base: "http://localhost:8070".into(),
            host: "localhost:8070".into(),
            local,
        };
        // A PDF gone since counts as guarded.
        let pdf = "pdf-que-sumiu";
        b.sensitive_unlock(pw).unwrap();
        let read = b.sensitive_read(true).unwrap();
        assert!(b.grobid_may_read(&id, pdf, &server(true), read).is_ok());
        b.sensitive_lock();
        b.sensitive_unlock(pw).unwrap();
        let err = b
            .grobid_may_read(&id, pdf, &server(true), read)
            .unwrap_err();
        assert_eq!(err.code, "sensitive_locked");

        b.sensitive_lock();
        let (_, closed) = b.sensitive_moment();
        let err = b
            .grobid_may_read(&id, pdf, &server(true), closed)
            .unwrap_err();
        assert_eq!(err.code, "sensitive_locked");
        let err = b
            .grobid_may_read(&id, pdf, &server(false), closed)
            .unwrap_err();
        assert_eq!(err.code, "sensitive_grobid_remote");
    }

    #[test]
    fn a_start_cut_off_by_a_lock_shows_nothing_and_goes_no_further() {
        let tmp = tempfile::tempdir().unwrap();
        let b = backend_at(&tmp);
        b.set_models_dir(tmp.path().join("modelos"));
        b.create("pão de queijo às três da tarde").unwrap();
        let dir = tmp.path().join("modelos/llm");
        std::fs::create_dir_all(&dir).unwrap();
        // Counts as downloaded; a start that went on would read it.
        std::fs::File::create(dir.join("Qwen3-1.7B-Q8_0.gguf"))
            .unwrap()
            .set_len(1_834_426_016)
            .unwrap();
        b.ask_choose("qwen3-1.7b-q8_0").unwrap();
        let heard = Arc::new(std::sync::Mutex::new(Vec::new()));
        let h = Arc::clone(&heard);
        b.set_ask_notifier(move |e| h.lock().unwrap().push(e));
        let (session, generation) = {
            let st = b.ask_state();
            (st.session, st.generation)
        };
        // A session that a lock has already ended.
        match b.start_engine(generation, session + 1, &|| true) {
            Err(e) => assert_eq!(e.code, "vault_was_locked", "{e}"),
            Ok(_) => panic!("a start after the lock went on"),
        }
        assert!(heard.lock().unwrap().is_empty(), "{:?}", heard.lock());
    }

    #[test]
    fn a_memory_saved_is_reported_even_when_the_conversation_cannot_be_written() {
        let tmp = tempfile::tempdir().unwrap();
        let b = backend_at(&tmp);
        b.create("pão de queijo às três da tarde").unwrap();
        b.lock_ws()
            .as_ref()
            .unwrap()
            .store()
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_chat BEFORE INSERT ON note_updates \
                 WHEN (SELECT kind FROM notes WHERE id = NEW.note_id) = 'chat' \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        let r = b.ask_in("Lembre que moro em Campinas.", None).unwrap();
        assert_eq!(r.remembered.unwrap().text, "Moro em Campinas");
        // Not kept in a conversation, and no empty one left behind.
        assert!(r.conversation.is_empty());
        assert!(b.ask_conversations().unwrap().is_empty());
        assert_eq!(b.memory_list().unwrap().len(), 1);
    }

    #[test]
    fn a_memory_forgotten_leaves_the_conversation_that_saved_it() {
        let tmp = tempfile::tempdir().unwrap();
        let b = backend_at(&tmp);
        b.create("pão de queijo às três da tarde").unwrap();
        let r = b.ask_in("Lembre que moro em Campinas.", None).unwrap();
        let fact = r.remembered.unwrap();
        // The saving answer names its memory, so the exchange can go.
        let kept = b.ask_conversation(&r.conversation).unwrap();
        assert_eq!(kept[1].fact.as_deref(), Some(fact.id.as_str()));
        b.memory_delete(&fact.id).unwrap();
        assert!(b.ask_conversation(&r.conversation).unwrap().is_empty());
    }

    #[test]
    fn a_conversation_that_cannot_be_kept_never_reaches_the_list() {
        let tmp = tempfile::tempdir().unwrap();
        let b = backend_at(&tmp);
        b.create("pão de queijo às três da tarde").unwrap();
        // The messages cannot be kept, and the manifest takes only two more
        // changes: one for the memory, one that a new conversation would
        // use before its messages, and none to take it back out.
        let guard = b.lock_ws();
        let store = guard.as_ref().unwrap().store();
        for sql in [
            "CREATE TEMP TRIGGER fail_chat BEFORE INSERT ON note_updates \
             WHEN (SELECT kind FROM notes WHERE id = NEW.note_id) = 'chat' \
             BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            "CREATE TEMP TABLE temp_limit AS SELECT count(*) + 2 AS value FROM manifest_updates",
            "CREATE TEMP TRIGGER fail_later BEFORE INSERT ON manifest_updates \
             WHEN (SELECT count(*) FROM manifest_updates) >= (SELECT value FROM temp_limit) \
             BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
        ] {
            store.run_sql_for_tests(sql).unwrap();
        }
        drop(guard);
        let r = b.ask_in("Lembre que moro em Campinas.", None).unwrap();
        assert!(r.remembered.is_some());
        assert!(r.conversation.is_empty());
        assert!(b.ask_conversations().unwrap().is_empty());
    }

    #[test]
    fn a_reply_longer_than_the_vault_keeps_is_cut_to_fit() {
        let max = qn_core::MAX_MESSAGE_CHARS;
        assert_eq!(stored_answer("curta"), "curta");
        let fits = "é".repeat(max);
        assert_eq!(stored_answer(&fits), fits);
        let long = stored_answer(&"é".repeat(max + 50));
        assert_eq!(long.chars().count(), max);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn asking_to_remember_is_read_in_the_app_s_languages() {
        let r = |q: &str| remember_request(q);
        assert_eq!(
            r("lembre que moro em Campinas."),
            Some("Moro em Campinas".into())
        );
        assert_eq!(
            r("Lembre-se de que sou alérgico a camarão"),
            Some("Sou alérgico a camarão".into())
        );
        assert_eq!(r("REMEMBER THAT I like tea!"), Some("I like tea".into()));
        assert_eq!(r("recuerda que é ótimo"), Some("É ótimo".into()));
        assert_eq!(r("lembre que   "), None);
        assert_eq!(r("você lembra que dia é a consulta?"), None);
        assert_eq!(r("Lembra que dia é a consulta?"), None);
        assert_eq!(r("recuerda que hora es la cita ?  "), None);
        assert_eq!(r("lembrete do médico"), None);
    }

    #[test]
    fn remember_and_forgotten_turns_are_left_out_of_the_history() {
        let mut saved = ChatMessage::assistant("x");
        saved.remembered = Some("x".into());
        let mut forgotten = ChatMessage::assistant("");
        forgotten.forgotten = true;
        let (turns, _, _) = turns_of(&[
            ChatMessage::user("lembre que x"),
            saved,
            ChatMessage::user("e a nota apagada?"),
            forgotten,
            ChatMessage::user("q"),
            ChatMessage::assistant("a"),
            ChatMessage::user("sem resposta"),
        ]);
        assert_eq!(
            turns,
            [Turn {
                question: "q".into(),
                answer: "a".into()
            }]
        );
    }

    #[test]
    fn only_the_turns_the_model_reads_pass_their_notes_on() {
        let answer = |text: &str, note: &str| {
            let mut m = ChatMessage::assistant(text);
            m.sources = vec![ChatSource {
                n: 1,
                note_id: note.into(),
                title: note.into(),
                seq: 0,
            }];
            m
        };
        let mut chat = Vec::new();
        for (i, note) in ["velha", "a", "b", "c"].into_iter().enumerate() {
            chat.push(ChatMessage::user(&format!("pergunta {i}")));
            chat.push(answer(&format!("resposta {i}"), note));
        }
        // Read through an earlier answer, by the last turn sent.
        chat[7].inherited = vec!["herdada".into()];
        // Only guessed: kept apart, once, and never as a recorded note;
        // a turn left out passes no guess on either.
        chat[5].guessed = vec!["suposta".into(), "a".into()];
        chat[7].guessed = vec!["suposta".into()];
        chat[1].guessed = vec!["fora".into()];
        let (turns, notes, guessed) = turns_of(&chat);
        assert_eq!(turns.len(), qn_ask::prompt::HISTORY_TURNS);
        assert_eq!(turns[0].question, "pergunta 1");
        assert_eq!(notes, ["a", "b", "c", "herdada"]);
        assert_eq!(guessed, ["suposta"]);
    }

    #[test]
    fn merged_passages_keep_the_first_ranking_and_drop_repeats() {
        let p = |id: &str, seq: u32| Passage {
            note_id: id.into(),
            title: String::new(),
            seq,
            text: String::new(),
        };
        let out = merge_passages(
            vec![p("a", 0), p("b", 1)],
            vec![p("b", 1), p("c", 0), p("d", 0)],
            3,
        );
        let keys: Vec<_> = out.iter().map(|p| (p.note_id.as_str(), p.seq)).collect();
        assert_eq!(keys, [("a", 0), ("b", 1), ("c", 0)]);
    }
}
