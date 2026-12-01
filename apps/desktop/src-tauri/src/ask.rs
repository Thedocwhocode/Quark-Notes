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

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use qn_ask::model::{self, LlmModel, MODELS};
use qn_ask::sidecar::{LlamaServer, ServerConfig};
use qn_ask::{Answer, AskError, Llm, RigLlm, Source, hardware};
use qn_core::QueryVector;
use serde::{Deserialize, Serialize};

use crate::backend::{Backend, CmdResult, user_error};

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
    _server: LlamaServer,
    model: &'static str,
}

#[derive(Default)]
pub struct AskState {
    settings: Option<Settings>,
    engine: Option<Arc<Engine>>,
    /// For tests: a model that needs no server.
    stand_in: Option<Arc<dyn Llm>>,
    starting: bool,
    downloading: Option<(String, u64, u64)>,
    stop_download: Arc<AtomicBool>,
    asking: Option<Arc<AtomicBool>>,
    last_used: Option<Instant>,
    error: Option<String>,
    /// Bumped when the server must go (lock, removal, new choice), so a
    /// start that finishes late is thrown away.
    generation: u64,
    reaper: bool,
    notifier: Option<AskNotifier>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AskModelInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    pub bytes: u64,
    pub min_ram: u64,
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
    /// The model is loaded and answering.
    pub ready: bool,
    pub starting: bool,
    pub downloading: Option<(String, u64, u64)>,
    pub asking: bool,
    pub error: Option<String>,
}

fn find(id: &str) -> CmdResult<&'static LlmModel> {
    model::find(id).ok_or_else(|| format!("Modelo desconhecido: {id}"))
}

fn ask_error(e: AskError) -> String {
    match e {
        AskError::Cancelled => "Pergunta cancelada.".into(),
        AskError::NotInstalled => "O modelo ainda não foi baixado.".into(),
        AskError::Server(m) => format!("O modelo local não respondeu: {m}"),
        AskError::Llm(m) => format!("O modelo local falhou ao responder: {m}"),
        other => other.to_string(),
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

impl Backend {
    fn ask_state(&self) -> std::sync::MutexGuard<'_, AskState> {
        self.ask.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn set_ask_notifier(&self, f: impl Fn(AskEvent) + Send + Sync + 'static) {
        self.ask_state().notifier = Some(Arc::new(f));
    }

    /// For tests: answer with `llm` instead of a llama-server.
    pub fn use_llm(&self, llm: Arc<dyn Llm>) {
        self.ask_state().stand_in = Some(llm);
    }

    fn ask_notify(&self, e: AskEvent) {
        let n = self.ask_state().notifier.clone();
        if let Some(n) = n {
            n(e);
        }
    }

    /// GGUF files sit beside the other models, outside the vault.
    fn llm_dir(&self) -> PathBuf {
        self.models_root().join("llm")
    }

    fn ask_settings(&self) -> Settings {
        let mut st = self.ask_state();
        st.settings
            .get_or_insert_with(|| {
                std::fs::read(self.models_root().join(SETTINGS_FILE))
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default()
            })
            .clone()
    }

    fn save_ask_settings(&self, s: Settings) -> CmdResult<()> {
        let root = self.models_root();
        let bytes = serde_json::to_vec(&s).map_err(|e| e.to_string())?;
        self.ask_state().settings = Some(s);
        std::fs::create_dir_all(&root)
            .and_then(|()| std::fs::write(root.join(SETTINGS_FILE), bytes))
            .map_err(|e| format!("Não consegui guardar a escolha do modelo: {e}"))
    }

    pub fn ask_status(&self) -> CmdResult<AskStatus> {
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
                    installed: m.is_installed(&dir),
                })
                .collect(),
            recommended: model::recommend(machine.ram).id,
            ram: machine.ram,
            cpus: machine.cpus,
            chosen,
            server_found: st.stand_in.is_some() || llama_server_path().is_some(),
            ready: st.stand_in.is_some() || st.engine.is_some(),
            starting: st.starting,
            downloading: st.downloading.clone(),
            asking: st.asking.is_some(),
            error: st.error.clone(),
        })
    }

    /// Downloads a model in the background, checks it against its pinned
    /// SHA-256, then chooses it.
    pub fn ask_download(self: &Arc<Self>, id: &str) -> CmdResult<()> {
        let m = find(id)?;
        let stop = {
            let mut st = self.ask_state();
            if st.downloading.is_some() {
                return Err("Já há um modelo baixando.".into());
            }
            st.downloading = Some((m.id.to_owned(), 0, m.file.bytes));
            st.error = None;
            st.stop_download = Arc::new(AtomicBool::new(false));
            Arc::clone(&st.stop_download)
        };
        let b = Arc::clone(self);
        std::thread::spawn(move || {
            let result = model::download(
                &m.file,
                &b.llm_dir(),
                |done, total| b.ask_state().downloading = Some((m.id.to_owned(), done, total)),
                || !stop.load(Ordering::Relaxed),
            );
            b.ask_state().downloading = None;
            match result {
                Ok(()) => {
                    if let Err(e) = b.ask_choose(m.id) {
                        b.ask_state().error = Some(e);
                    }
                }
                Err(AskError::Cancelled) => {}
                Err(e) => {
                    b.ask_state().error = Some(format!("O download não terminou: {}", ask_error(e)))
                }
            }
        });
        Ok(())
    }

    pub fn ask_cancel_download(&self) {
        self.ask_state()
            .stop_download
            .store(true, Ordering::Relaxed);
    }

    /// Switches to a model that is already on disk. A running server with
    /// another model leaves; the next question starts the new one.
    pub fn ask_choose(&self, id: &str) -> CmdResult<()> {
        let m = find(id)?;
        if !m.is_installed(&self.llm_dir()) {
            return Err("Esse modelo ainda não foi baixado.".into());
        }
        {
            let mut st = self.ask_state();
            if st.engine.as_ref().is_some_and(|e| e.model != m.id) {
                st.engine = None;
                st.generation += 1;
            }
            st.error = None;
        }
        self.save_ask_settings(Settings {
            model: Some(m.id.to_owned()),
        })
    }

    /// Deletes a model's file; if it was the chosen one, nothing is chosen.
    pub fn ask_remove(&self, id: &str) -> CmdResult<()> {
        let m = find(id)?;
        let mut s = self.ask_settings();
        let saved = if s.model.as_deref() == Some(m.id) {
            self.ask_stop();
            s.model = None;
            self.save_ask_settings(s)
        } else {
            Ok(())
        };
        match std::fs::remove_file(m.path(&self.llm_dir())) {
            Ok(()) => saved,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => saved,
            Err(e) => Err(format!("Não consegui apagar o modelo: {e}")),
        }
    }

    /// Stops the server now. Called when the vault locks.
    pub fn ask_stop(&self) {
        let mut st = self.ask_state();
        st.engine = None;
        st.generation += 1;
        if let Some(flag) = &st.asking {
            flag.store(true, Ordering::Relaxed);
        }
    }

    /// Loads the chosen model in the background, so the first question
    /// does not wait for it. Does nothing if it is loaded or loading.
    pub fn ask_prepare(self: &Arc<Self>) -> CmdResult<()> {
        let b = Arc::clone(self);
        std::thread::spawn(move || {
            if let Err(e) = b.engine(&|| true) {
                b.ask_state().error = Some(e);
            }
        });
        Ok(())
    }

    /// The model to answer with, starting the server if needed. Waits for
    /// a start already under way.
    fn engine(self: &Arc<Self>, keep_going: &dyn Fn() -> bool) -> CmdResult<Arc<dyn Llm>> {
        let generation = loop {
            let mut st = self.ask_state();
            if let Some(llm) = &st.stand_in {
                return Ok(Arc::clone(llm));
            }
            if let Some(e) = &st.engine {
                let e: Arc<Engine> = Arc::clone(e);
                return Ok(e as Arc<dyn Llm>);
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
        let started = self.start_engine(generation, keep_going);
        let mut st = self.ask_state();
        st.starting = false;
        let engine = started?;
        if st.generation != generation {
            return Err("O modelo foi trocado ou o cofre foi trancado.".into());
        }
        st.engine = Some(Arc::clone(&engine));
        st.last_used = Some(Instant::now());
        drop(st);
        self.ask_notify(AskEvent::Pronto);
        self.start_reaper();
        Ok(engine as Arc<dyn Llm>)
    }

    fn start_engine(
        &self,
        generation: u64,
        keep_going: &dyn Fn() -> bool,
    ) -> CmdResult<Arc<Engine>> {
        let id = self
            .ask_settings()
            .model
            .ok_or("Escolha e baixe um modelo antes de perguntar.")?;
        let m = find(&id)?;
        let dir = self.llm_dir();
        if !m.is_installed(&dir) {
            return Err(ask_error(AskError::NotInstalled));
        }
        let exe = llama_server_path()
            .ok_or("Esta instalação não trouxe o llama-server, que roda o modelo.")?;
        self.ask_notify(AskEvent::Carregando);
        let cfg = ServerConfig::new(exe, m.path(&dir), hardware::threads(&hardware::measure()));
        let server = LlamaServer::start(&cfg, || {
            keep_going() && self.ask_state().generation == generation
        })
        .map_err(ask_error)?;
        let llm = RigLlm::connect(&server.base_url(), server.token()).map_err(ask_error)?;
        Ok(Arc::new(Engine {
            llm,
            _server: server,
            model: m.id,
        }))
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
                        st.engine = None;
                        st.generation += 1;
                    }
                }
            })
            .expect("start the idle watcher");
    }

    /// Answers `question` from the vault's notes. The text also arrives
    /// piece by piece as [`AskEvent::Texto`]; [`Backend::ask_cancel`]
    /// stops it.
    pub fn ask_question(self: &Arc<Self>, question: &str) -> CmdResult<Answer> {
        let question = question.trim();
        if question.is_empty() {
            return Err("Escreva uma pergunta.".into());
        }
        let cancelled = {
            let mut st = self.ask_state();
            if st.asking.is_some() {
                return Err("Ainda estou respondendo a pergunta anterior.".into());
            }
            let flag = Arc::new(AtomicBool::new(false));
            st.asking = Some(Arc::clone(&flag));
            flag
        };
        let result = self.answer_question(question, &cancelled);
        let mut st = self.ask_state();
        st.asking = None;
        st.last_used = Some(Instant::now());
        result
    }

    fn answer_question(
        self: &Arc<Self>,
        question: &str,
        cancelled: &AtomicBool,
    ) -> CmdResult<Answer> {
        let keep_going = || !cancelled.load(Ordering::Relaxed);
        // The passages first: a locked vault or empty notes answer
        // without waking the model.
        let e = self.embedder();
        let qv = e.as_ref().and_then(|e| e.embed_query(question).ok());
        let passages = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or("O cofre está trancado.")?;
            let meaning = e.as_ref().zip(qv.as_ref()).map(|(e, v)| QueryVector {
                model: e.model_id(),
                vector: v,
                window: e.score_window(),
            });
            ws.ask_passages(question, meaning).map_err(user_error)?
        };
        let llm: Arc<dyn Llm> = if passages.is_empty() {
            // Not asked: `answer` says "not in your notes" by itself.
            Arc::new(qn_ask::ScriptedLlm::default())
        } else {
            self.engine(&keep_going)?
        };
        self.ask_notify(AskEvent::Fontes {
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
        });
        qn_ask::answer(
            question,
            passages,
            llm.as_ref(),
            |piece| {
                self.ask_notify(AskEvent::Texto {
                    texto: piece.to_owned(),
                });
                std::ops::ControlFlow::Continue(())
            },
            &keep_going,
        )
        .map_err(ask_error)
    }

    /// Stops the answer being written.
    pub fn ask_cancel(&self) {
        if let Some(flag) = &self.ask_state().asking {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

impl Llm for Engine {
    fn complete(
        &self,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        self.llm.complete(system, user, sink, keep_going)
    }
}
