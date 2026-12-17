//! Semantic search for the window: the model's download, loading and
//! settings, the background indexer, and the query vector for the search
//! bar. Like the rest of the backend it has no Tauri types.
//!
//! The indexer is a librarian filing cards between visitors: it takes a
//! small batch of notes from the vault, lets go of it while the model
//! works, and takes it again only to store the vectors.
//!
//! Two models can do the work (phase 20, deliverable 2b): EmbeddingGemma 2,
//! the default where the computer runs the bundled llama-server, and
//! multilingual-e5-small, which runs inside the app on any computer. Each
//! model keeps its own vectors in the vault, so switching models re-indexes
//! in the background and switching back finds the old vectors waiting
//! (except for notes edited since, which that model reads again).
//!
//! EmbeddingGemma 2 can also read the notes' images (phase 20,
//! deliverable 3c), once the person downloads its projector and turns
//! images on: the same server then starts with it, and the indexer reads
//! each picture once after the notes and before the PDFs.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use qn_ask::embedder::{Gate, LlamaEmbedder};
use qn_ask::hardware;
use qn_ask::sidecar::ServerConfig;
use qn_core::{Guarded, PdfHit, QueryVector, Related, SearchHit};
use qn_semantic::model::{E5_SMALL, EMBEDDING_GEMMA_2, EMBEDDING_GEMMA_2_IMAGES, ModelSpec};
use qn_semantic::{E5Embedder, Embedder};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::backend::{Backend, CmdResult, user_error};
use crate::msg::Msg;

/// The models semantic search can use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SemanticModel {
    /// EmbeddingGemma 2 in the bundled llama-server: the default.
    #[default]
    Gemma,
    /// multilingual-e5-small inside the app: for computers the server does
    /// not run on, and for vaults indexed before phase 20.
    E5,
}

impl SemanticModel {
    /// Both, in the order the window lists them.
    pub const ALL: [Self; 2] = [Self::Gemma, Self::E5];

    /// Its files: where they come from and what they must hash to.
    pub fn spec(self) -> ModelSpec {
        match self {
            Self::Gemma => EMBEDDING_GEMMA_2,
            Self::E5 => E5_SMALL,
        }
    }

    /// Whether it can run on this computer: e5 always; EmbeddingGemma 2
    /// where the bundled llama-server is present and the processor runs
    /// it, outside Windows (the server has no private channel there yet).
    pub fn runs_here(self) -> bool {
        match self {
            Self::E5 => true,
            Self::Gemma => {
                cfg!(unix) && crate::ask::llama_server_path().is_some() && hardware::cpu_supported()
            }
        }
    }
}

const SETTINGS_FILE: &str = "busca-semantica.json";
/// Notes taken from the vault per batch.
const BATCH: u32 = 16;
/// PDFs read per batch: one, since a PDF can have hundreds of passages.
const PDF_BATCH: u32 = 1;
/// Images read per batch: each takes seconds on a slow computer.
const IMAGE_BATCH: u32 = 2;
/// PDFs whose figures are read per batch: one, since a PDF can have up
/// to [`qn_core::MAX_FIGURE_PAGES`] of them.
const FIGURE_BATCH: u32 = 1;
/// Notes the library's search inside the PDFs brings by meaning.
const PDF_HITS: usize = 50;

/// Whether semantic search is on, and which loading of the model is the
/// live one. Kept in atomics because an EmbeddingGemma 2 server reads
/// them before it starts, under its own lock, while the vault's and this
/// state's locks may be held by whoever is turning it off (see
/// [`Backend::gemma_gate`]). Like a building's badge: switching the model
/// or turning search off cancels the old badge before the guard (the
/// server) is sent home, so it cannot let itself back in.
#[derive(Default)]
struct Activation {
    enabled: AtomicBool,
    /// Bumped when the model is removed or another is chosen, so a load
    /// that finishes after that is thrown away instead of bringing the old
    /// model back, and the old model's server never starts again.
    generation: AtomicU64,
}

#[derive(Default)]
pub struct SemanticState {
    pub(crate) models_dir: Option<PathBuf>,
    /// The model chosen; the one loaded, when one is.
    model: SemanticModel,
    embedder: Option<Arc<dyn Embedder>>,
    loading: bool,
    downloading: Option<(u64, u64)>,
    error: Option<Msg>,
    worker: bool,
    activation: Arc<Activation>,
    /// How many times the person flipped the switch. A download turns
    /// search on when it ends only if nobody flipped it meanwhile: the
    /// person's last word wins over a download they started earlier.
    switch_turns: u64,
    /// PDFs the isolated reader failed on since the app started. They keep
    /// the passages they had and are left out until the next start, so a
    /// file that always kills the reader does not hold up the others.
    pdf_unread: HashSet<String>,
    /// Whether the person wants EmbeddingGemma 2 to read the images too.
    images: bool,
    /// (bytes done, bytes total) while the image projector downloads.
    images_downloading: Option<(u64, u64)>,
    /// Images the model failed on since the app started, left out until
    /// the next start like the PDFs above, so one picture the server
    /// refuses does not hold up the PDFs behind it.
    image_unread: HashSet<String>,
    /// PDFs whose figures the reader or the model failed on since the app
    /// started (deliverable 3d), left out until the next start likewise.
    figure_unread: HashSet<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    enabled: bool,
    /// Missing in files written before phase 20: see [`Backend::saved_model`].
    #[serde(default)]
    model: Option<SemanticModel>,
    /// Whether EmbeddingGemma 2 reads the images too (deliverable 3c);
    /// off in files written before it.
    #[serde(default)]
    images: bool,
}

/// One model as the dialog lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModelChoice {
    pub model: SemanticModel,
    pub installed: bool,
    pub runs_here: bool,
    pub download_bytes: u64,
}

/// The images in the search by meaning, as the dialog shows them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ImageStatus {
    /// EmbeddingGemma 2 runs here, so its projector can too.
    pub available: bool,
    /// The projector is on disk.
    pub installed: bool,
    /// The person turned images on.
    pub enabled: bool,
    /// The model loaded reads images now.
    pub ready: bool,
    pub download_bytes: u64,
    /// (bytes done, bytes total) while the projector downloads.
    pub downloading: Option<(u64, u64)>,
    /// Images read for the model loaded, and images to read.
    pub indexed: u64,
    pub total: u64,
    /// Images the model failed on, set aside until the next start: they
    /// count in `total` but are not being read now.
    pub set_aside: u64,
    /// PDFs whose figures were read for the model loaded, PDFs to read,
    /// and PDFs set aside until the next start (deliverable 3d).
    pub pdf_indexed: u64,
    pub pdf_total: u64,
    pub pdf_set_aside: u64,
}

/// What the "Busca por sentido" dialog shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SemanticStatus {
    /// The model chosen, and both models with what the dialog needs.
    pub model: SemanticModel,
    pub models: Vec<ModelChoice>,
    pub installed: bool,
    pub enabled: bool,
    /// The model is loaded and answering.
    pub ready: bool,
    pub loading: bool,
    /// (bytes done, bytes total) while downloading.
    pub downloading: Option<(u64, u64)>,
    pub indexed: u64,
    pub total: u64,
    /// PDFs whose text is indexed, and PDFs to index.
    pub pdf_indexed: u64,
    pub pdf_total: u64,
    pub download_bytes: u64,
    pub images: ImageStatus,
    pub error: Option<Msg>,
}

impl SemanticState {
    /// Whether semantic search is on.
    fn enabled(&self) -> bool {
        self.activation.enabled.load(Ordering::SeqCst)
    }

    /// Turns semantic search on or off. Off takes effect for a server
    /// about to start before this returns.
    fn set_enabled(&self, on: bool) {
        self.activation.enabled.store(on, Ordering::SeqCst);
    }

    /// The current loading of the model (see [`Activation::generation`]).
    fn generation(&self) -> u64 {
        self.activation.generation.load(Ordering::SeqCst)
    }
}

impl Backend {
    /// The semantic search state, behind its lock; a panic elsewhere never poisons it.
    fn semantic_state(&self) -> std::sync::MutexGuard<'_, SemanticState> {
        self.semantic
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Where model files go: beside the vault folder, never inside it, so
    /// copying the vault does not copy half a gigabyte of model.
    pub fn set_models_dir(&self, dir: impl Into<PathBuf>) {
        self.semantic_state().models_dir = Some(dir.into());
    }

    /// The folder all model files go in: the one the app set, or ".modelos" inside the
    /// vault folder when none was set.
    pub(crate) fn models_root(&self) -> PathBuf {
        self.semantic_state()
            .models_dir
            .clone()
            .unwrap_or_else(|| self.dir().join(".modelos"))
    }

    /// A semantic model's own folder, named after its repository.
    fn model_dir(&self, model: SemanticModel) -> PathBuf {
        self.models_root()
            .join(model.spec().repo.replace('/', "--"))
    }

    /// The model chosen and whether semantic search is on.
    fn choice(&self) -> (SemanticModel, bool) {
        let st = self.semantic_state();
        (st.model, st.enabled())
    }

    /// Writes whether semantic search is on, with which model and whether
    /// it reads images, beside the models.
    fn save_settings(&self) -> CmdResult<()> {
        let root = self.models_root();
        let (model, enabled) = self.choice();
        let settings = Settings {
            enabled,
            model: Some(model),
            images: self.semantic_state().images,
        };
        let bytes = serde_json::to_vec(&settings).map_err(Msg::internal)?;
        std::fs::create_dir_all(&root)
            .and_then(|()| std::fs::write(root.join(SETTINGS_FILE), bytes))
            .map_err(|e| Msg::new("semantic_settings_save_failed").with("detail", e))
    }

    /// The saved semantic search setting; off when missing or unreadable.
    fn read_settings(root: &Path) -> Settings {
        std::fs::read(root.join(SETTINGS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// The model, when semantic search is on and loaded.
    pub(crate) fn embedder(&self) -> Option<Arc<dyn Embedder>> {
        let st = self.semantic_state();
        st.enabled().then(|| st.embedder.clone()).flatten()
    }

    /// For tests: an embedder that needs no files.
    pub fn use_embedder(&self, e: Arc<dyn Embedder>) {
        let mut st = self.semantic_state();
        st.set_enabled(true);
        st.embedder = Some(e);
    }

    /// The model a saved setting means. A file from before phase 20 names
    /// none: a vault already using e5 keeps it (its vectors are e5's), and
    /// a new one starts with EmbeddingGemma 2 where it runs.
    fn saved_model(&self, settings: &Settings) -> SemanticModel {
        let wanted = settings.model.unwrap_or_else(|| {
            if SemanticModel::E5
                .spec()
                .is_installed(&self.model_dir(SemanticModel::E5))
            {
                SemanticModel::E5
            } else {
                SemanticModel::Gemma
            }
        });
        if wanted.runs_here() {
            wanted
        } else {
            SemanticModel::E5
        }
    }

    /// Reads the saved setting and, if semantic search is on, loads the
    /// model and starts the indexer. Called once when the app starts.
    pub fn start_semantic(self: &Arc<Self>) {
        let settings = Self::read_settings(&self.models_root());
        let model = self.saved_model(&settings);
        {
            let mut st = self.semantic_state();
            st.set_enabled(settings.enabled);
            st.model = model;
            st.images = settings.images;
        }
        if settings.enabled && model.spec().is_installed(&self.model_dir(model)) {
            self.load_model();
        }
        self.start_worker();
    }

    /// Starts the indexer thread once. It indexes in small steps, waits when there is
    /// nothing to do, and keeps the last error for the status.
    fn start_worker(self: &Arc<Self>) {
        let mut st = self.semantic_state();
        if st.worker {
            return;
        }
        st.worker = true;
        drop(st);
        let b = Arc::clone(self);
        std::thread::Builder::new()
            .name("indexador".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(b.index_round());
                }
            })
            .expect("start the indexer thread");
    }

    /// One round of the indexer: one step, with its error kept for the
    /// window. Returns how long to wait before the next: little when there
    /// is more to do, longer when there is nothing or the model failed.
    #[doc(hidden)]
    pub fn index_round(&self) -> Duration {
        match self.index_step() {
            Ok(0) => Duration::from_secs(2),
            Ok(_) => {
                // The model works again: a failure it had is over.
                let mut st = self.semantic_state();
                if st
                    .error
                    .as_ref()
                    .is_some_and(|e| e.code == "semantic_model_failed")
                {
                    st.error = None;
                }
                Duration::from_millis(5)
            }
            Err(e) => {
                self.semantic_state().error = Some(e);
                Duration::from_secs(10)
            }
        }
    }

    /// Loads the chosen semantic model on a thread of its own, unless it is loaded or loading.
    fn load_model(self: &Arc<Self>) {
        let Some((generation, model)) = self.begin_load() else {
            return;
        };
        let b = Arc::clone(self);
        std::thread::spawn(move || {
            let loaded = b
                .open_model(model, generation)
                .map_err(|e| Msg::new("semantic_model_load_failed").with("detail", e));
            b.finish_load(generation, loaded);
        });
    }

    /// The embedder for `model`. e5 loads its weights into the app now;
    /// EmbeddingGemma 2 checks its file against the pinned SHA-256 (as
    /// "Pergunte às notas" does before every start) and starts its server
    /// only when a text first needs a vector (the indexer's or a search's),
    /// and only while `generation` is the live loading (see `gemma_gate`).
    fn open_model(
        &self,
        model: SemanticModel,
        generation: u64,
    ) -> Result<Arc<dyn Embedder>, String> {
        let spec = model.spec();
        let dir = self.model_dir(model);
        match model {
            SemanticModel::E5 => E5Embedder::load(&spec, &dir)
                .map(|e| Arc::new(e) as Arc<dyn Embedder>)
                .map_err(|e| e.to_string()),
            SemanticModel::Gemma => {
                spec.verify(&dir).map_err(|e| e.to_string())?;
                let exe = crate::ask::llama_server_path()
                    .ok_or_else(|| "o servidor de modelo não está no app".to_string())?;
                // Half the cores: the indexer works in the background and
                // must leave room for the person and for "Pergunte às notas".
                let threads = (hardware::threads(&hardware::measure()) / 2).max(1);
                let file = dir.join(spec.files[0].name);
                let cfg = ServerConfig::for_embeddings(exe, file, threads);
                let gate = self.gemma_gate(generation);
                Ok(match self.projector(&dir) {
                    Some(proj) => Arc::new(
                        LlamaEmbedder::new(cfg.with_mmproj(proj), spec.id, spec.dim, gate)
                            .with_images(EMBEDDING_GEMMA_2_IMAGES.id),
                    ),
                    None => Arc::new(LlamaEmbedder::new(cfg, spec.id, spec.dim, gate)),
                })
            }
        }
    }

    /// The image projector in `dir`, when the person turned images on and
    /// it is there and matches its pinned SHA-256. A projector that fails
    /// the check is left out and said in the dialog: the text search goes
    /// on without the pictures instead of stopping for them.
    fn projector(&self, dir: &Path) -> Option<PathBuf> {
        let spec = EMBEDDING_GEMMA_2_IMAGES;
        if !self.semantic_state().images || !spec.is_installed(dir) {
            return None;
        }
        match spec.verify(dir) {
            Ok(()) => Some(dir.join(spec.files[0].name)),
            Err(e) => {
                self.semantic_state().error =
                    Some(Msg::new("semantic_images_load_failed").with("detail", e));
                None
            }
        }
    }

    /// What an EmbeddingGemma 2 server of loading `generation` asks before
    /// it starts: the vault is open, semantic search is on, and that
    /// loading is still the live one. Read under the server's own lock
    /// from atomics only, never from the vault's or this state's lock
    /// (whoever turns it off may hold them, and waits for that lock).
    /// Every way to turn it off flips its atomic first and only then stops
    /// the server, so a start already past the check is recorded and
    /// killed, and one not yet past it is refused: a model swapped out, or
    /// search turned off, can never start its server again.
    #[doc(hidden)]
    pub fn gemma_gate(&self, generation: u64) -> Gate {
        let open = Arc::clone(&self.vault_open);
        let activation = Arc::clone(&self.semantic_state().activation);
        Arc::new(move || {
            open.load(Ordering::SeqCst)
                && activation.enabled.load(Ordering::SeqCst)
                && activation.generation.load(Ordering::SeqCst) == generation
        })
    }

    /// Whether `e` is still the model in use, on, with the vault open. An
    /// embedding of `e` that fails when it is not was cut off on purpose
    /// (the vault locked, search turned off or another model chosen) and
    /// is no failure of the model.
    fn still_in_use(&self, e: &Arc<dyn Embedder>) -> bool {
        let st = self.semantic_state();
        self.vault_open.load(Ordering::SeqCst)
            && st.enabled()
            && st.embedder.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, e))
    }

    /// The vectors of `texts` for the indexing steps. `None` means the
    /// model was cut off on purpose while it worked (see `still_in_use`):
    /// the step stops quietly, like a librarian told to close the shelf
    /// mid-card, who files nothing and reports no fault.
    fn embed_for_index(
        &self,
        e: &Arc<dyn Embedder>,
        texts: &[String],
    ) -> CmdResult<Option<Vec<Vec<f32>>>> {
        match e.embed_passages(texts) {
            Ok(v) => Ok(Some(v)),
            Err(_) if !self.still_in_use(e) => Ok(None),
            Err(err) => Err(model_failed(err)),
        }
    }

    /// Stops the model's server, if it has one, with the passages it
    /// still holds: the vault locked or search went off. The model stays
    /// loaded and starts its server again when the vault is open, search
    /// is on and a text needs a vector.
    pub(crate) fn semantic_release(&self) {
        let e = self.semantic_state().embedder.clone();
        if let Some(e) = e {
            e.release();
        }
    }

    /// Drops the loaded model (a removal or another choice): a load under
    /// way is thrown away when it ends, and the old model's server stops
    /// and can never start again (its loading is no longer the live one).
    fn drop_model(st: &mut SemanticState) {
        st.activation.generation.fetch_add(1, Ordering::SeqCst);
        st.loading = false;
        if let Some(e) = st.embedder.take() {
            e.release();
        }
    }

    /// Marks a load of the chosen model as under way and says which
    /// loading it is, and of which model; `None` when the model is loaded
    /// or already loading. Its end goes to `finish_load`.
    #[doc(hidden)]
    pub fn begin_load(&self) -> Option<(u64, SemanticModel)> {
        let mut st = self.semantic_state();
        if st.loading || st.embedder.is_some() {
            return None;
        }
        st.loading = true;
        st.error = None;
        Some((st.generation(), st.model))
    }

    /// Which removal the current load belongs to (see `finish_load`).
    #[doc(hidden)]
    pub fn load_generation(&self) -> u64 {
        self.semantic_state().generation()
    }

    /// Publishes a finished load, unless the model was removed or
    /// another chosen while it was loading: then the result is dropped and
    /// nothing else changes, not even the "loading" mark, which by then
    /// belongs to the load of the model chosen since. Like a reply to a
    /// letter already withdrawn: it is filed away, and the letter sent in
    /// its place is still awaited.
    #[doc(hidden)]
    pub fn finish_load(&self, generation: u64, loaded: Result<Arc<dyn Embedder>, Msg>) {
        let mut st = self.semantic_state();
        if st.generation() != generation {
            return;
        }
        st.loading = false;
        match loaded {
            Ok(e) => st.embedder = Some(e),
            Err(e) => st.error = Some(e),
        }
    }

    /// Indexes one batch of notes, or, once every note is done, a few
    /// images, or, once those are done too, one PDF's text, and last one
    /// PDF's figures. Returns how many it looked at; 0 means nothing to do
    /// (or semantic search is off, or the vault is locked). The notes come
    /// first: they are what the person writes and searches most; a picture
    /// takes seconds, a PDF minutes, and its figures more minutes still.
    pub fn index_step(&self) -> CmdResult<usize> {
        let steps: [fn(&Self) -> CmdResult<usize>; 4] = [
            Self::index_notes_step,
            Self::index_images_step,
            Self::index_pdfs_step,
            Self::index_figures_step,
        ];
        for step in steps {
            let n = step(self)?;
            if n > 0 {
                return Ok(n);
            }
        }
        Ok(0)
    }

    /// Makes the vectors of the next batch of notes. The vault is let go while the model
    /// works and taken again to store each note's vectors; returns how many notes it did.
    fn index_notes_step(&self) -> CmdResult<usize> {
        let Some(e) = self.embedder() else {
            return Ok(0);
        };
        let jobs = {
            let guard = self.lock_ws();
            let Some(ws) = guard.as_ref() else {
                return Ok(0);
            };
            ws.semantic_jobs(e.model_id(), BATCH).map_err(user_error)?
        };
        for job in &jobs {
            // The vault is not held here: this is the slow part.
            let Some(vectors) = self.embed_for_index(&e, &job.chunks)? else {
                return Ok(0);
            };
            let mut guard = self.lock_ws();
            let Some(ws) = guard.as_mut() else {
                return Ok(0);
            };
            ws.semantic_save(e.model_id(), job, vectors)
                .map_err(user_error)?;
        }
        Ok(jobs.len())
    }

    /// Makes the vectors of the next images, when the model reads them.
    /// The vault is held only to take a picture out and to store its
    /// vector. A picture that no longer opens is done with no vector; one
    /// the model failed on (while it still reads text) is left out until
    /// the next start and the failure is reported, so the PDFs behind it
    /// are not held up.
    fn index_images_step(&self) -> CmdResult<usize> {
        let Some((e, model, ids)) = self.pictures_to_read(
            |st| &st.image_unread,
            IMAGE_BATCH,
            qn_core::Workspace::image_semantic_pending,
        )?
        else {
            return Ok(0);
        };
        for id in &ids {
            let Some(bytes) = self.file_to_read(id)? else {
                return Ok(0);
            };
            // The vault is not held here: this is the slow part.
            let vector = match bytes {
                None => None,
                Some(b) => {
                    let set_aside = |st: &mut SemanticState| st.image_unread.insert(id.clone());
                    match self.embed_picture(&e, &b, set_aside)? {
                        Some(vector) => vector,
                        None => return Ok(0),
                    }
                }
            };
            let mut guard = self.lock_ws();
            let Some(ws) = guard.as_mut() else {
                return Ok(0);
            };
            ws.image_semantic_save(&model, id, vector)
                .map_err(user_error)?;
        }
        Ok(ids.len())
    }

    /// The vector of one picture for the indexing steps: `Some(vector)`
    /// (`Some(None)` when the model gave none), or `None` when the model
    /// was cut off on purpose while it worked, so the step stops quietly.
    /// A model that fails on the picture but still reads a word failed on
    /// it alone: `set_aside` puts the file aside until the next start and
    /// the failure is reported. One that does not read a word is down, and
    /// every file waits for it instead of being set aside one by one.
    fn embed_picture(
        &self,
        e: &Arc<dyn Embedder>,
        png: &Zeroizing<Vec<u8>>,
        set_aside: impl FnOnce(&mut SemanticState) -> bool,
    ) -> CmdResult<Option<Option<Vec<f32>>>> {
        // Lent as it is, not copied: a copy would outlive the call
        // without being wiped.
        match e.embed_images(std::slice::from_ref(&**png)) {
            Ok(mut v) => Ok(Some(v.pop())),
            Err(_) if !self.still_in_use(e) => Ok(None),
            Err(err) => {
                if e.embed_query("imagem").is_ok() {
                    set_aside(&mut self.semantic_state());
                }
                Err(model_failed(err))
            }
        }
    }

    /// Draws and reads the figures of the next PDF, when the model reads
    /// images (deliverable 3d). The vault is held only to take the file
    /// out and to store the vectors. A file that no longer opens is done
    /// with no figures; one the reader or the model failed on is left out
    /// until the next start, as the PDFs' text and the images are.
    fn index_figures_step(&self) -> CmdResult<usize> {
        let Some((e, model, ids)) = self.pictures_to_read(
            |st| &st.figure_unread,
            FIGURE_BATCH,
            qn_core::Workspace::pdf_semantic_pending,
        )?
        else {
            return Ok(0);
        };
        for id in &ids {
            let Some(bytes) = self.file_to_read(id)? else {
                return Ok(0);
            };
            // The vault is not held here: drawing and reading are slow.
            let pictures = match bytes {
                None => Vec::new(),
                Some(b) => match qn_core::pdf_figure_pictures(&b) {
                    Some(pictures) => pictures,
                    None => {
                        self.semantic_state().figure_unread.insert(id.clone());
                        continue;
                    }
                },
            };
            let mut pages = Vec::with_capacity(pictures.len());
            for (page, png) in &pictures {
                let set_aside = |st: &mut SemanticState| st.figure_unread.insert(id.clone());
                match self.embed_picture(&e, png, set_aside)? {
                    Some(Some(vector)) => pages.push((*page, vector)),
                    Some(None) => {}
                    None => return Ok(0),
                }
            }
            let mut guard = self.lock_ws();
            let Some(ws) = guard.as_mut() else {
                return Ok(0);
            };
            ws.figure_semantic_save(&model, id, pages)
                .map_err(user_error)?;
        }
        Ok(ids.len())
    }

    /// What a picture step reads next: the embedder, its image model and
    /// the next `batch` files that `pending` lists for that model, leaving
    /// out the ones `unread` keeps aside. `None` when the model reads no
    /// pictures, the search is off or the vault is locked.
    fn pictures_to_read(
        &self,
        unread: impl FnOnce(&SemanticState) -> &HashSet<String>,
        batch: u32,
        pending: impl FnOnce(&qn_core::Workspace, &str, u32) -> qn_core::Result<Vec<String>>,
    ) -> CmdResult<Option<PictureBatch>> {
        let Some(e) = self.embedder() else {
            return Ok(None);
        };
        let Some(model) = e.image_model_id().map(str::to_owned) else {
            return Ok(None);
        };
        let unread = unread(&self.semantic_state()).clone();
        let ids = self.next_to_read(&unread, batch, |ws, n| pending(ws, &model, n))?;
        Ok(ids.map(|ids| (e, model, ids)))
    }

    /// The next `batch` files that `pending` lists for the indexer, leaving
    /// out the ones in `unread` (those the model or the reader failed on
    /// since the app started); `None` when the vault is locked. More are
    /// asked for than the batch so that the failed ones do not fill it.
    fn next_to_read(
        &self,
        unread: &HashSet<String>,
        batch: u32,
        pending: impl FnOnce(&qn_core::Workspace, u32) -> qn_core::Result<Vec<String>>,
    ) -> CmdResult<Option<Vec<String>>> {
        let guard = self.lock_ws();
        let Some(ws) = guard.as_ref() else {
            return Ok(None);
        };
        let wanted = batch.saturating_add(u32::try_from(unread.len()).unwrap_or(u32::MAX));
        let ids = pending(ws, wanted).map_err(user_error)?;
        Ok(Some(
            ids.into_iter()
                .filter(|id| !unread.contains(id))
                .take(batch as usize)
                .collect(),
        ))
    }

    /// File `id` taken out of the vault for the indexer: `None` when the
    /// vault is locked, `Some(None)` when the file no longer opens. The
    /// vault is let go before the slow part starts.
    fn file_to_read(&self, id: &str) -> CmdResult<Option<Option<Zeroizing<Vec<u8>>>>> {
        let guard = self.lock_ws();
        let Some(ws) = guard.as_ref() else {
            return Ok(None);
        };
        ws.attachment_for_index(id).map(Some).map_err(user_error)
    }

    /// Reads, cuts and indexes the next PDFs. The vault is held only to
    /// take a file out and to store its vectors; reading the text and
    /// making the vectors run with it let go.
    fn index_pdfs_step(&self) -> CmdResult<usize> {
        let Some(e) = self.embedder() else {
            return Ok(0);
        };
        let unread = self.semantic_state().pdf_unread.clone();
        let Some(ids) = self.next_to_read(&unread, PDF_BATCH, |ws, n| {
            ws.pdf_semantic_pending(e.model_id(), n)
        })?
        else {
            return Ok(0);
        };
        for id in &ids {
            let Some(bytes) = self.file_to_read(id)? else {
                return Ok(0);
            };
            // A file that no longer opens is saved with no passages; one the
            // reader failed on keeps what it had and waits for the next start.
            let passages = match bytes {
                None => Vec::new(),
                Some(b) => match qn_core::pdf_passages(&b) {
                    Some(passages) => passages,
                    None => {
                        self.semantic_state().pdf_unread.insert(id.clone());
                        continue;
                    }
                },
            };
            let texts: Vec<String> = passages.iter().map(|p| p.1.clone()).collect();
            let Some(vectors) = self.embed_for_index(&e, &texts)? else {
                return Ok(0);
            };
            let mut guard = self.lock_ws();
            let Some(ws) = guard.as_mut() else {
                return Ok(0);
            };
            ws.pdf_semantic_save(e.model_id(), id, &passages, vectors)
                .map_err(user_error)?;
        }
        Ok(ids.len())
    }

    /// The library's search inside the PDFs: the best passage of each
    /// note's PDFs, by words, and by meaning too when the model is ready.
    /// A guarded note's PDFs are searched only while the sensitive notes
    /// are open (phase 20, 8b2).
    pub fn search_pdfs(&self, query: &str) -> CmdResult<Vec<PdfHit>> {
        self.search_pdfs_as(query, false)
    }

    /// [`Backend::search_pdfs`] for a window that shows the drawer closed
    /// when `shut` ([`Backend::guarded_scope`]).
    pub fn search_pdfs_as(&self, query: &str, shut: bool) -> CmdResult<Vec<PdfHit>> {
        let e = self.embedder();
        let qv = query_vector(e.as_ref(), query);
        self.guarded_scope(Guarded::Left, shut, |scope| {
            self.with(|ws| {
                let meaning = e
                    .as_ref()
                    .zip(qv.as_deref())
                    .map(|(e, v)| QueryVector::of(e.as_ref(), v));
                ws.search_pdfs(query, meaning, PDF_HITS, scope)
            })
        })
    }

    /// The notes that read like text note `id` and are not linked with it
    /// yet (phase 18, deliverable 5); none while semantic search is off or
    /// its model is not loaded, since only it can tell what reads alike.
    pub fn related_notes(&self, id: &str) -> CmdResult<Option<Related>> {
        let Some(e) = self.embedder() else {
            return Ok(None);
        };
        let mut found = self
            .with(|ws| ws.related_notes(id, e.model_id(), e.related_floor()))
            .map(Some)?;
        // With the drawer closed, a guarded note is suggested by its title
        // alone (phase 20, deliverable 8b).
        self.hide_guarded_suggestions(&mut found);
        Ok(found)
    }

    /// Stops suggesting note `other` as a link for note `id` on this device.
    pub fn dismiss_related(&self, id: &str, other: &str) -> CmdResult<()> {
        self.with(|ws| ws.dismiss_related(id, other))
    }

    /// The search bar: words, and meaning too when the model is ready
    /// (the notes' images included, when the model reads them). With the
    /// sensitive notes closed, a guarded note is found by its title alone,
    /// with nothing of its content (phase 20, 8b2): the title is what the
    /// notes list already shows.
    pub fn search(&self, query: &str) -> CmdResult<Vec<SearchHit>> {
        self.search_as(query, false)
    }

    /// [`Backend::search`] for a window that shows the drawer closed when
    /// `shut` ([`Backend::guarded_scope`]).
    pub fn search_as(&self, query: &str, shut: bool) -> CmdResult<Vec<SearchHit>> {
        let e = self.embedder();
        let qv = query_vector(e.as_ref(), query);
        self.guarded_scope(Guarded::ByTitle, shut, |scope| {
            self.with(|ws| match (&e, &qv) {
                (Some(e), Some(v)) => {
                    ws.search_hybrid(query, Some(QueryVector::of(e.as_ref(), v)), scope)
                }
                _ => ws.search_scoped(query, scope),
            })
        })
    }

    /// Where semantic search stands: the model chosen and the ones on disk, on, ready,
    /// loading or downloading, and how many notes and PDFs are indexed for it.
    pub fn semantic_status(&self) -> CmdResult<SemanticStatus> {
        let models: Vec<ModelChoice> = SemanticModel::ALL
            .iter()
            .map(|&m| ModelChoice {
                model: m,
                installed: m.spec().is_installed(&self.model_dir(m)),
                runs_here: m.runs_here(),
                download_bytes: m.spec().bytes(),
            })
            .collect();
        let e = self.embedder();
        let reads_images = e.as_ref().is_some_and(|e| e.image_model_id().is_some());
        let (unread, figure_unread): (Vec<String>, Vec<String>) = {
            let st = self.semantic_state();
            (
                st.image_unread.iter().cloned().collect(),
                st.figure_unread.iter().cloned().collect(),
            )
        };
        let ((indexed, total), (pdf_indexed, pdf_total), pictures) = {
            let guard = self.lock_ws();
            match (guard.as_ref(), &e) {
                (Some(ws), Some(e)) => (
                    ws.semantic_progress(e.model_id()).map_err(user_error)?,
                    ws.pdf_semantic_progress(e.model_id()).map_err(user_error)?,
                    match e.image_model_id() {
                        Some(m) => {
                            picture_progress(ws, m, &unread, &figure_unread).map_err(user_error)?
                        }
                        None => PictureProgress::default(),
                    },
                ),
                _ => ((0, 0), (0, 0), PictureProgress::default()),
            }
        };
        let images_installed =
            EMBEDDING_GEMMA_2_IMAGES.is_installed(&self.model_dir(SemanticModel::Gemma));
        let st = self.semantic_state();
        let chosen = models
            .iter()
            .find(|c| c.model == st.model)
            .cloned()
            .ok_or_else(|| Msg::internal("modelo fora da lista"))?;
        Ok(SemanticStatus {
            model: st.model,
            installed: chosen.installed,
            download_bytes: chosen.download_bytes,
            models,
            enabled: st.enabled(),
            ready: st.enabled() && st.embedder.is_some(),
            loading: st.loading,
            downloading: st.downloading,
            indexed,
            total,
            pdf_indexed,
            pdf_total,
            images: ImageStatus {
                available: SemanticModel::Gemma.runs_here(),
                installed: images_installed,
                enabled: st.images,
                ready: st.enabled() && reads_images,
                download_bytes: EMBEDDING_GEMMA_2_IMAGES.bytes(),
                downloading: st.images_downloading,
                indexed: pictures.images.0,
                total: pictures.images.1,
                set_aside: pictures.images.2,
                pdf_indexed: pictures.figures.0,
                pdf_total: pictures.figures.1,
                pdf_set_aside: pictures.figures.2,
            },
            error: st.error.clone(),
        })
    }

    /// Downloads `model` (the chosen one when none is named) in the
    /// background, checks every file against its pinned SHA-256, then
    /// turns semantic search on with it.
    pub fn semantic_download(self: &Arc<Self>, model: Option<SemanticModel>) -> CmdResult<()> {
        let model = model.unwrap_or_else(|| self.choice().0);
        if !model.runs_here() {
            return Err(Msg::new("semantic_model_unavailable"));
        }
        let spec = model.spec();
        let Some(turns) = self.begin_download(model) else {
            return Ok(());
        };
        let b = Arc::clone(self);
        std::thread::spawn(move || {
            let dir = b.model_dir(model);
            let result = qn_semantic::model::download(&spec, &dir, |done, total| {
                b.semantic_state().downloading = Some((done, total));
            });
            let Some(on) = b.finish_download(model, turns, result) else {
                return;
            };
            if let Err(e) = b.save_settings() {
                b.semantic_state().error = Some(e);
            }
            if on {
                b.load_model();
                b.start_worker();
            }
        });
        Ok(())
    }

    /// Marks a download of `model` as under way and says how many times
    /// the switch was flipped so far; `None` when one is already running.
    #[doc(hidden)]
    pub fn begin_download(&self, model: SemanticModel) -> Option<u64> {
        let mut st = self.semantic_state();
        if st.downloading.is_some() {
            return None;
        }
        st.downloading = Some((0, model.spec().bytes()));
        st.error = None;
        Some(st.switch_turns)
    }

    /// Ends a download begun when the switch had been flipped `turns`
    /// times: a model downloaded becomes the chosen one, and search turns
    /// on with it unless the person flipped the switch meanwhile (then
    /// their last word stands). Returns whether search is on, or `None`
    /// when the download failed (the error is kept for the dialog).
    #[doc(hidden)]
    pub fn finish_download(
        &self,
        model: SemanticModel,
        turns: u64,
        result: qn_semantic::Result<()>,
    ) -> Option<bool> {
        let mut st = self.semantic_state();
        st.downloading = None;
        if let Err(e) = result {
            st.error = Some(Msg::new("download_failed").because(download_cause(e)));
            return None;
        }
        if st.model != model {
            Self::drop_model(&mut st);
            st.model = model;
        }
        if st.switch_turns == turns {
            st.set_enabled(true);
        }
        Some(st.enabled())
    }

    /// Switches to `model`, which must be on disk: the old one is let go
    /// (its server stopped before this returns), the new one loads, and
    /// the notes it has no current vectors for are indexed in the
    /// background. Those it indexed before, and not edited since, are found
    /// as they were. Until it loads, the search bar searches by words.
    pub fn semantic_choose(self: &Arc<Self>, model: SemanticModel) -> CmdResult<()> {
        if !model.runs_here() {
            return Err(Msg::new("semantic_model_unavailable"));
        }
        if !model.spec().is_installed(&self.model_dir(model)) {
            return Err(Msg::new("semantic_model_not_installed"));
        }
        let enabled = {
            let mut st = self.semantic_state();
            if st.model != model {
                Self::drop_model(&mut st);
                st.model = model;
                st.error = None;
            }
            st.enabled()
        };
        let saved = self.save_settings();
        if enabled {
            self.load_model();
            self.start_worker();
        }
        saved
    }

    /// Switches semantic search on or off; on, with the model on disk, loads it and
    /// starts the indexer. The switch holds for the session even if it cannot be saved.
    pub fn semantic_enable(self: &Arc<Self>, on: bool) -> CmdResult<()> {
        // The switch works for this session even if the preference
        // cannot be written; the error says it will not survive a restart.
        let model = {
            let mut st = self.semantic_state();
            st.switch_turns += 1;
            st.set_enabled(on);
            st.model
        };
        if !on {
            // Off: the server, if the model has one, stops now, and cannot
            // start again (the switch above is what its start checks).
            self.semantic_release();
        }
        let saved = self.save_settings();
        if on && model.spec().is_installed(&self.model_dir(model)) {
            self.load_model();
            self.start_worker();
        }
        saved
    }

    /// Turns semantic search off and deletes the files of the chosen
    /// model, the one the dialog shows (with EmbeddingGemma 2, its image
    /// projector too, which lives in its folder); the other model, if it
    /// is on disk too, stays there. The vectors stay in the vault, so
    /// turning it back on with the same model does not index everything
    /// again.
    pub fn semantic_remove(&self) -> CmdResult<()> {
        let model = {
            let mut st = self.semantic_state();
            st.set_enabled(false);
            Self::drop_model(&mut st);
            if st.model == SemanticModel::Gemma {
                st.images = false;
            }
            st.model
        };
        let saved = self.save_settings();
        gone(std::fs::remove_dir_all(self.model_dir(model)))?;
        saved
    }
}

impl Backend {
    /// Lets go of the model loaded and loads it again, when search is on:
    /// how turning images on or off takes effect, since the projector is
    /// given to the server when it starts. The old server stops before
    /// this returns and can never start again (see `drop_model`).
    fn reload_model(self: &Arc<Self>) {
        let enabled = {
            let mut st = self.semantic_state();
            Self::drop_model(&mut st);
            st.error = None;
            st.enabled()
        };
        if enabled {
            self.load_model();
            self.start_worker();
        }
    }

    /// Turns the reading of images on or off. On needs the projector on
    /// disk; with EmbeddingGemma 2 loaded, its server starts again with or
    /// without it. The vectors stay in the vault either way.
    pub fn semantic_images_enable(self: &Arc<Self>, on: bool) -> CmdResult<()> {
        if on && !EMBEDDING_GEMMA_2_IMAGES.is_installed(&self.model_dir(SemanticModel::Gemma)) {
            return Err(Msg::new("semantic_images_not_installed"));
        }
        let reload = {
            let mut st = self.semantic_state();
            let changed = st.images != on;
            st.images = on;
            // Saved "on" with the projector missing at the start loads a
            // model that reads text only; once the projector is back, that
            // model starts again with it even though the choice is the same.
            let blind = on
                && st
                    .embedder
                    .as_ref()
                    .is_some_and(|e| e.image_model_id().is_none());
            (changed || blind) && st.model == SemanticModel::Gemma
        };
        let saved = self.save_settings();
        if reload {
            self.reload_model();
        }
        saved
    }

    /// Downloads EmbeddingGemma 2's image projector in the background,
    /// checks it against its pinned SHA-256, then turns images on.
    pub fn semantic_images_download(self: &Arc<Self>) -> CmdResult<()> {
        if !SemanticModel::Gemma.runs_here() {
            return Err(Msg::new("semantic_model_unavailable"));
        }
        let spec = EMBEDDING_GEMMA_2_IMAGES;
        {
            let mut st = self.semantic_state();
            if st.images_downloading.is_some() {
                return Ok(());
            }
            st.images_downloading = Some((0, spec.bytes()));
            st.error = None;
        }
        let b = Arc::clone(self);
        std::thread::spawn(move || {
            let dir = b.model_dir(SemanticModel::Gemma);
            let result = qn_semantic::model::download(&spec, &dir, |done, total| {
                b.semantic_state().images_downloading = Some((done, total));
            });
            b.semantic_state().images_downloading = None;
            let turned_on = match result {
                Ok(()) => b.semantic_images_enable(true),
                Err(e) => Err(Msg::new("download_failed").because(download_cause(e))),
            };
            if let Err(e) = turned_on {
                b.semantic_state().error = Some(e);
            }
        });
        Ok(())
    }

    /// Turns images off and deletes the projector; EmbeddingGemma 2 itself
    /// stays. The images' vectors stay in the vault for a later return.
    pub fn semantic_images_remove(self: &Arc<Self>) -> CmdResult<()> {
        let saved = self.semantic_images_enable(false);
        let file = self
            .model_dir(SemanticModel::Gemma)
            .join(EMBEDDING_GEMMA_2_IMAGES.files[0].name);
        gone(std::fs::remove_file(file))?;
        saved
    }
}

/// The vector of `query` for the two searches, when the model can make it
/// now. A model not ready yet (EmbeddingGemma 2's server, when the vault
/// was just opened and no indexing started it) is warmed up on a thread of
/// its own, and this search goes by words: the shop opens its counter
/// while the oven heats, instead of keeping the door shut until it does.
fn query_vector(e: Option<&Arc<dyn Embedder>>, query: &str) -> Option<Vec<f32>> {
    let e = e?;
    if query.trim().is_empty() {
        return None;
    }
    if !e.is_ready() {
        let e = Arc::clone(e);
        std::thread::spawn(move || {
            // A failed start is no failure of this search, which went by
            // words; the indexer reports the model's failures.
            let _ = e.warm_up();
        });
        return None;
    }
    e.embed_query(query).ok()
}

/// A model's file or folder deleted, or already gone; any other failure
/// is said in the dialog's words.
fn gone(removed: std::io::Result<()>) -> CmdResult<()> {
    match removed {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Msg::new("semantic_model_delete_failed").with("detail", e)),
    }
}

/// How far the image model has read, for the dialog: (read, to read, set
/// aside) for the images and for the PDFs' figures.
#[derive(Default)]
struct PictureProgress {
    images: (u64, u64, u64),
    figures: (u64, u64, u64),
}

/// What a picture step reads next: the embedder, its image model's id
/// and the files to read.
type PictureBatch = (Arc<dyn Embedder>, String, Vec<String>);

/// [`PictureProgress`] for image model `model`, with `images` and `pdfs`
/// the files set aside since the start. Only the set-aside files that
/// still wait count: one sent to the trash or erased meanwhile does not
/// stand in for another that is being read.
fn picture_progress(
    ws: &qn_core::Workspace,
    model: &str,
    images: &[String],
    pdfs: &[String],
) -> qn_core::Result<PictureProgress> {
    // The set-aside ids as the store's queries take them.
    fn ids(set: &[String]) -> Vec<&str> {
        set.iter().map(String::as_str).collect()
    }
    let (image_done, image_all) = ws.image_semantic_progress(model)?;
    let (pdf_done, pdf_all) = ws.pdf_semantic_progress(model)?;
    Ok(PictureProgress {
        images: (
            image_done,
            image_all,
            ws.image_semantic_pending_among(model, &ids(images))?,
        ),
        figures: (
            pdf_done,
            pdf_all,
            ws.pdf_semantic_pending_among(model, &ids(pdfs))?,
        ),
    })
}

/// The error the indexer keeps when the model fails on a text or a picture.
fn model_failed(detail: impl std::fmt::Display) -> Msg {
    Msg::new("semantic_model_failed").with("detail", detail)
}

/// Why a model download stopped: a file that does not match its pinned
/// checksum, or the connection or the disk (with the library's words).
fn download_cause(e: qn_semantic::SemanticError) -> Msg {
    match e {
        qn_semantic::SemanticError::Checksum { .. } => Msg::new("model_checksum"),
        other => Msg::new("download_interrupted").with("detail", other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_download_says_why_in_words_the_window_translates() {
        let bad = download_cause(qn_semantic::SemanticError::Checksum {
            file: "model.safetensors".into(),
            got: "00".into(),
        });
        assert_eq!(bad.code, "model_checksum");
        let net = download_cause(qn_semantic::SemanticError::Download("timed out".into()));
        assert_eq!(net.code, "download_interrupted");
        assert!(net.param("detail").is_some_and(|d| d.contains("timed out")));
    }
}
