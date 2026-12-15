//! EmbeddingGemma 2 for the semantic search, run by the local llama-server
//! in embedding mode (phase 20, deliverable 2b).
//!
//! The server is the same program, with the same locked door, as the one
//! behind "Pergunte às notas" (see [`crate::sidecar`]): a Unix socket in a
//! private folder, a token read once from a pipe, and the process on the
//! other end checked before every request. It is started the first time a
//! text needs a vector, and stopped by [`Embedder::release`] when the
//! vault locks, since its memory holds the last passages it read.
//!
//! Think of a translator who works in a booth: we open the booth only
//! when there is something to translate, hand each page through the slot
//! after checking it is the same translator, and when we leave the
//! building we close the booth with whatever pages are still on the desk.
//!
//! The model was trained with a task in front of every text: questions
//! read "task: search result | query: …" and passages "title: … | text:
//! …". The app's passages already carry their note's title in the first
//! one, so each passage goes as "title: none | text: …", the form the
//! model card gives for a text with no separate title.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use qn_semantic::{Embedder, SemanticError, knn::normalize};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::AskError;
use crate::sidecar::{EMBED_CTX, LlamaServer, ServerConfig};

/// Texts sent in one request: enough to keep the server busy, few enough
/// that one slow request on a slow computer stays under [`DEADLINE`].
const BATCH: usize = 8;
/// Images sent in one request: each is hundreds of tokens and a few
/// seconds of work on four cores, so two keep a request well under
/// [`DEADLINE`] on a slow computer.
const IMAGE_BATCH: usize = 2;
/// Longest wait for one request's vectors.
const DEADLINE: Duration = Duration::from_secs(120);
/// Most bytes one answer may have: eight vectors of 768 numbers written
/// as text take about 100 KB.
const MAX_ANSWER: usize = 4 * 1024 * 1024;
/// The prefix the model expects in front of a question.
const QUERY_PREFIX: &str = "task: search result | query: ";
/// The prefix the model expects in front of a passage with no separate title.
const PASSAGE_PREFIX: &str = "title: none | text: ";
/// Room left for the tokens the server adds at the start and the end.
const SPECIAL_TOKENS: usize = 8;
/// Most bytes of text in one input. A token never covers less than one
/// byte (the tokenizer falls back to single bytes for what it does not
/// know), so a text of this many bytes, prefix included, never has more
/// tokens than the server reads at once. The app's passages are about
/// 120 words, under a thousand bytes, so only an odd one is cut.
const MAX_INPUT_BYTES: usize = EMBED_CTX as usize - SPECIAL_TOKENS;

/// How far below the best match a note may score and still count as found
/// by meaning, for this model (see [`Embedder::score_window`]). Measured in
/// CI (crates/qn-ask/tests/embeddings_real.rs, 15/12/2026): searching
/// "hipertensão", the note that says "pressão alta" scores 0.030 under the
/// best and a cake recipe 0.230 under it; on the four-language battery the
/// closest wrong note sits 0.003 to 0.15 under the right one, and a window
/// of 0.08 let 16 wrong notes in over 15 questions. 0.05 keeps the synonym
/// with room to spare and lets fewer of those in.
pub const GEMMA_WINDOW: f32 = 0.05;
/// The least two passages must score to count as about the same thing,
/// for this model (see [`Embedder::related_floor`]). Measured the same way:
/// two notes on heart failure and diuretics score 0.973, while the highest
/// pair on different subjects in the battery scores 0.716 (and notes that
/// only share a field, such as hypertension and diabetes, 0.67 to 0.76).
/// 0.8 sits between them, as e5's does.
pub const GEMMA_RELATED_FLOOR: f32 = 0.8;

/// Who may start the server: the app says no while the vault is locked,
/// so a passage taken out just before the lock never reaches a server
/// started after it.
pub type Gate = Arc<dyn Fn() -> bool + Send + Sync>;

/// Why an embedding was refused when the gate closed.
const STOPPED: &str =
    "o servidor do modelo foi parado (cofre trancado, busca desligada ou outro modelo escolhido)";

/// The server, when one is running, and how many times it was let go.
#[derive(Default)]
struct Slot {
    server: Option<Arc<LlamaServer>>,
    /// Raised by every release: a start begun before it is thrown away.
    releases: u64,
    /// Set once the server in the slot has loaded its model and answered
    /// its health check, cleared by a release: a server still loading is
    /// already in the slot (so a lock can kill it) but not yet ready.
    ready: bool,
}

/// An [`Embedder`] backed by llama-server in embedding mode.
pub struct LlamaEmbedder {
    cfg: ServerConfig,
    id: String,
    dim: usize,
    gate: Gate,
    slot: Mutex<Slot>,
    /// Held while a server is being started, so two indexing steps never
    /// start two servers.
    starting: Mutex<()>,
    /// Raised while a warm-up runs, so searches typed during the load ask
    /// for no second one (see [`Embedder::warm_up`]).
    warming: AtomicBool,
    /// The id image vectors are stored under, when the server was given
    /// the projector (see [`LlamaEmbedder::with_images`]).
    image_id: Option<String>,
}

/// The request the server's OpenAI-shaped `/v1/embeddings` takes: texts,
/// or images as [`ImageInput`]s.
#[derive(Serialize)]
struct Request<'a, T> {
    input: &'a [T],
}

/// One image as an embedding input: a single part, the picture itself.
#[derive(Serialize)]
struct ImageInput<'a> {
    content: [ImagePart<'a>; 1],
}

/// The picture part of an [`ImageInput`], in the shape the server reads.
#[derive(Serialize)]
struct ImagePart<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    image_url: ImageUrl<'a>,
}

/// Where the picture is: always a `data:` address holding it.
#[derive(Serialize)]
struct ImageUrl<'a> {
    url: &'a str,
}

/// The answer: one vector for each input, with the input's place.
#[derive(Deserialize)]
struct Answer {
    data: Vec<Item>,
}

/// One input's vector and its place in the request.
#[derive(Deserialize)]
struct Item {
    index: usize,
    embedding: Vec<f32>,
}

/// Any failure as the semantic search's model error.
fn model_err(e: impl std::fmt::Display) -> SemanticError {
    SemanticError::Model(e.to_string())
}

/// Locks a mutex, even one a panic elsewhere left poisoned.
fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `prefix` and `text`, cut on a character boundary so the whole stays
/// within [`MAX_INPUT_BYTES`].
fn input(prefix: &str, text: &str) -> String {
    let room = MAX_INPUT_BYTES.saturating_sub(prefix.len());
    let mut end = text.len().min(room);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{prefix}{}", &text[..end])
}

impl LlamaEmbedder {
    /// An embedder for the model in `cfg` (which must be an embedding
    /// config), stored under `id` with vectors of `dim` numbers. Nothing
    /// starts until the first text; `gate` is asked before every start.
    pub fn new(cfg: ServerConfig, id: &str, dim: usize, gate: Gate) -> Self {
        Self {
            cfg,
            id: id.to_owned(),
            dim,
            gate,
            slot: Mutex::new(Slot::default()),
            starting: Mutex::new(()),
            warming: AtomicBool::new(false),
            image_id: None,
        }
    }

    /// The same embedder, reading images too under the id `image_id`. The
    /// config must carry the projector ([`ServerConfig::with_mmproj`]);
    /// without it the server would refuse every picture.
    pub fn with_images(mut self, image_id: &str) -> Self {
        self.image_id = Some(image_id.to_owned());
        self
    }

    /// The running server, started now if there is none. The start is
    /// recorded in the slot before the model loads, so a release during
    /// the load kills it there; a start the gate refuses creates nothing.
    /// A closed gate refuses a running server too, so no text reaches it
    /// between the gate closing and the release that stops it.
    fn server(&self) -> Result<Arc<LlamaServer>, SemanticError> {
        let _one = guard(&self.starting);
        let releases = {
            let slot = guard(&self.slot);
            if !(self.gate)() {
                return Err(model_err(STOPPED));
            }
            match &slot.server {
                Some(s) if s.is_running() => return Ok(Arc::clone(s)),
                _ => slot.releases,
            }
        };
        let still_wanted = || (self.gate)() && guard(&self.slot).releases == releases;
        let s = LlamaServer::start_with(&self.cfg, still_wanted, |spawn| {
            let mut slot = guard(&self.slot);
            if slot.releases != releases || !(self.gate)() {
                return Err(AskError::Cancelled);
            }
            let s = Arc::new(spawn()?);
            slot.server = Some(Arc::clone(&s));
            slot.ready = false;
            Ok(s)
        })
        .map_err(|e| match e {
            AskError::Cancelled => model_err(STOPPED),
            other => model_err(other),
        })?;
        // Ready only if no release came while the model loaded: a released
        // start is no longer the one in the slot.
        let mut slot = guard(&self.slot);
        if slot.releases == releases && slot.server.as_ref().is_some_and(|k| Arc::ptr_eq(k, &s)) {
            slot.ready = true;
        }
        Ok(s)
    }

    /// The vectors of `inputs` (texts with their prefixes on, or images),
    /// `batch` to a request, in their order, each scaled to length 1. The
    /// request is wiped from memory once sent, since it holds the text.
    fn embed<T: Serialize>(
        &self,
        inputs: &[T],
        batch: usize,
    ) -> Result<Vec<Vec<f32>>, SemanticError> {
        let mut out = Vec::with_capacity(inputs.len());
        for batch in inputs.chunks(batch) {
            let server = self.server()?;
            let body = request_body(batch)?;
            let (code, answer) = server
                .post_json("/v1/embeddings", &body, MAX_ANSWER, DEADLINE)
                .map_err(model_err)?;
            if code != 200 {
                return Err(model_err(format!(
                    "o servidor de vetores respondeu {code}: {}",
                    server_message(&answer)
                )));
            }
            out.extend(self.vectors(&answer, batch.len())?);
        }
        Ok(out)
    }

    /// The vectors of one answer, put back in the order of the request.
    /// An answer with a vector missing, repeated or of the wrong length is
    /// refused whole: a wrong vector would be stored for good.
    fn vectors(&self, answer: &[u8], n: usize) -> Result<Vec<Vec<f32>>, SemanticError> {
        let a: Answer = serde_json::from_slice(answer).map_err(model_err)?;
        let mut slots: Vec<Option<Vec<f32>>> = vec![None; n];
        for item in a.data {
            if item.embedding.len() != self.dim {
                return Err(model_err(format!(
                    "vetor com {} números, esperava {}",
                    item.embedding.len(),
                    self.dim
                )));
            }
            match slots.get_mut(item.index) {
                Some(s @ None) => *s = Some(item.embedding),
                _ => return Err(model_err("resposta com vetores fora de ordem")),
            }
        }
        slots
            .into_iter()
            .map(|v| {
                let mut v = v.ok_or_else(|| model_err("resposta com vetores faltando"))?;
                normalize(&mut v);
                Ok(v)
            })
            .collect()
    }
}

/// The body of one request, written straight into memory that is wiped
/// on drop. Its length is counted first, so the buffer is reserved whole
/// and never grows: a growing buffer would leave copies of the text or
/// the pictures behind, in memory nobody wipes.
fn request_body<T: Serialize>(input: &[T]) -> Result<Zeroizing<Vec<u8>>, SemanticError> {
    let request = Request { input };
    let mut count = Count(0);
    serde_json::to_writer(&mut count, &request).map_err(model_err)?;
    let mut body = Zeroizing::new(Vec::with_capacity(count.0));
    serde_json::to_writer(&mut *body, &request).map_err(model_err)?;
    Ok(body)
}

/// A writer that only counts the bytes it is given.
struct Count(usize);

impl std::io::Write for Count {
    /// Counts the bytes and keeps none of them.
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    /// Nothing is held, so there is nothing to flush.
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The image as the `data:` address the server reads: the PNG read
/// strictly and written again first, so only plain pixels leave the app,
/// whatever the vault held. A picture that will not read is refused.
fn image_address(png: &[u8]) -> Result<Zeroizing<String>, SemanticError> {
    let clean = Zeroizing::new(qn_imagem::sanitize(png).map_err(model_err)?);
    let mut url = Zeroizing::new(String::with_capacity(22 + clean.len() * 4 / 3 + 4));
    url.push_str("data:image/png;base64,");
    STANDARD.encode_string(clean.as_slice(), &mut url);
    Ok(url)
}

/// The server's own short reason for an error, at most 200 characters;
/// never more than that, in case it repeats part of the text it read.
fn server_message(body: &[u8]) -> String {
    let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    v["error"]["message"]
        .as_str()
        .unwrap_or("sem detalhe")
        .chars()
        .take(200)
        .collect()
}

impl Embedder for LlamaEmbedder {
    fn model_id(&self) -> &str {
        &self.id
    }

    fn dim(&self) -> usize {
        self.dim
    }

    fn embed_passages(&self, texts: &[String]) -> qn_semantic::Result<Vec<Vec<f32>>> {
        let inputs: Vec<String> = texts.iter().map(|t| input(PASSAGE_PREFIX, t)).collect();
        self.embed(&inputs, BATCH)
    }

    fn embed_query(&self, query: &str) -> qn_semantic::Result<Vec<f32>> {
        self.embed(&[input(QUERY_PREFIX, query)], BATCH)?
            .pop()
            .ok_or_else(|| model_err("resposta vazia"))
    }

    fn score_window(&self) -> f32 {
        GEMMA_WINDOW
    }

    fn related_floor(&self) -> f32 {
        GEMMA_RELATED_FLOOR
    }

    fn image_model_id(&self) -> Option<&str> {
        self.image_id.as_deref()
    }

    /// The images' vectors, each picture cleaned and sent as a `data:`
    /// address with no prefix; refused when the projector is not on.
    fn embed_images(&self, images: &[Vec<u8>]) -> qn_semantic::Result<Vec<Vec<f32>>> {
        if self.image_id.is_none() || self.cfg.mmproj.is_none() {
            return Err(model_err("o leitor de imagens não está ligado"));
        }
        let urls = images
            .iter()
            .map(|png| image_address(png))
            .collect::<Result<Vec<_>, _>>()?;
        let inputs: Vec<ImageInput<'_>> = urls
            .iter()
            .map(|url| ImageInput {
                content: [ImagePart {
                    kind: "image_url",
                    image_url: ImageUrl { url },
                }],
            })
            .collect();
        self.embed(&inputs, IMAGE_BATCH)
    }

    /// Ready when the gate is open and its server has finished loading the
    /// model and still runs: only then does a query's vector come without
    /// waiting for the load (a server still loading does not count).
    fn is_ready(&self) -> bool {
        let slot = guard(&self.slot);
        (self.gate)() && slot.ready && slot.server.as_ref().is_some_and(|s| s.is_running())
    }

    /// Starts the server for the searches, unless a warm-up is already
    /// under way; like the indexer's starts, it asks the gate first.
    fn warm_up(&self) -> qn_semantic::Result<()> {
        if self.warming.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let started = self.server().map(|_| ());
        self.warming.store(false, Ordering::SeqCst);
        started
    }

    /// Kills the server, with the passages still in its memory; a start
    /// under way is thrown away when its model finishes loading.
    fn release(&self) {
        let mut slot = guard(&self.slot);
        slot.releases += 1;
        slot.ready = false;
        if let Some(s) = slot.server.take() {
            s.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn embedder(dim: usize) -> LlamaEmbedder {
        let cfg = ServerConfig::for_embeddings("/nao/existe".into(), "/nao/existe".into(), 1);
        LlamaEmbedder::new(cfg, "teste", dim, Arc::new(|| true))
    }

    #[test]
    fn inputs_carry_the_models_prefixes_and_stay_within_one_batch() {
        assert_eq!(
            input(QUERY_PREFIX, "pressão alta"),
            "task: search result | query: pressão alta"
        );
        let long = "ção".repeat(2000);
        let cut = input(PASSAGE_PREFIX, &long);
        assert!(cut.len() <= MAX_INPUT_BYTES);
        assert!(format!("{PASSAGE_PREFIX}{long}").starts_with(&cut));
        assert!(
            cut.len() > MAX_INPUT_BYTES - 4,
            "cut only to the last whole character"
        );
    }

    #[test]
    fn an_answer_is_put_back_in_order_and_scaled_to_length_one() {
        let e = embedder(2);
        let body = br#"{"data":[{"index":1,"embedding":[0,2]},{"index":0,"embedding":[3,4]}]}"#;
        let v = e.vectors(body, 2).unwrap();
        assert_eq!(v[1], vec![0.0, 1.0]);
        assert!((v[0][0] - 0.6).abs() < 1e-6 && (v[0][1] - 0.8).abs() < 1e-6);
    }

    #[test]
    fn a_wrong_answer_is_refused_whole() {
        let e = embedder(2);
        let short = br#"{"data":[{"index":0,"embedding":[1]}]}"#;
        assert!(e.vectors(short, 1).is_err());
        let twice = br#"{"data":[{"index":0,"embedding":[1,0]},{"index":0,"embedding":[0,1]}]}"#;
        assert!(e.vectors(twice, 2).is_err());
        let missing = br#"{"data":[{"index":0,"embedding":[1,0]}]}"#;
        assert!(e.vectors(missing, 2).is_err());
        let outside = br#"{"data":[{"index":5,"embedding":[1,0]}]}"#;
        assert!(e.vectors(outside, 1).is_err());
    }

    /// A 2×2 PNG of one colour, as the app writes it.
    fn png() -> Vec<u8> {
        let image = qn_imagem::Image::filled(2, 2, [200, 10, 10]).unwrap();
        qn_imagem::encode(&image).unwrap()
    }

    #[test]
    fn an_image_goes_cleaned_as_a_data_address_with_no_prefix() {
        let url = image_address(&png()).unwrap();
        let b64 = url.strip_prefix("data:image/png;base64,").unwrap();
        assert_eq!(
            STANDARD.decode(b64).unwrap(),
            png(),
            "already clean, same bytes"
        );
        let input = [ImageInput {
            content: [ImagePart {
                kind: "image_url",
                image_url: ImageUrl { url: &url },
            }],
        }];
        let raw = request_body(&input).unwrap();
        // Reserved whole beforehand: the buffer never grew and left copies.
        assert_eq!(raw.len(), raw.capacity());
        let body: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(body["input"][0]["content"][0]["type"], "image_url");
        assert_eq!(
            body["input"][0]["content"][0]["image_url"]["url"],
            url.as_str()
        );
        assert!(image_address(b"not a picture").is_err());
    }

    #[test]
    fn images_are_refused_without_the_projector() {
        let e = embedder(2);
        assert_eq!(e.image_model_id(), None);
        let e = e.with_images("teste+img");
        assert_eq!(e.image_model_id(), Some("teste+img"));
        let err = e.embed_images(&[png()]).unwrap_err();
        assert!(err.to_string().contains("imagens"), "{err}");
    }

    #[test]
    fn the_servers_reason_is_kept_short() {
        let long = format!(r#"{{"error":{{"message":"{}"}}}}"#, "x".repeat(500));
        assert_eq!(server_message(long.as_bytes()).len(), 200);
        assert_eq!(server_message(b"nada"), "sem detalhe");
    }

    #[cfg(unix)]
    #[test]
    fn a_closed_gate_starts_nothing() {
        let cfg = ServerConfig::for_embeddings("/bin/true".into(), "/bin/true".into(), 1);
        let e = LlamaEmbedder::new(cfg, "teste", 2, Arc::new(|| false));
        let err = e.embed_query("oi").unwrap_err();
        assert!(err.to_string().contains("trancado"), "{err}");
        assert!(guard(&e.slot).server.is_none());
        assert!(!e.is_ready(), "no server, no vector without a load");
        assert!(e.warm_up().is_err(), "the warm-up asks the gate too");
        assert!(
            !e.warming.load(Ordering::SeqCst),
            "a failed warm-up lets the next one try"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_server_still_loading_is_not_ready() {
        let dir = tempfile::tempdir().unwrap();
        // Never answers its health check: a model that is still loading.
        let cfg = crate::sidecar::fake_server(dir.path(), "#!/bin/sh\nexec sleep 30\n");
        let e = Arc::new(LlamaEmbedder::new(cfg, "teste", 2, Arc::new(|| true)));
        let warming = {
            let e = Arc::clone(&e);
            std::thread::spawn(move || e.warm_up())
        };
        let t = std::time::Instant::now();
        while guard(&e.slot).server.is_none() {
            assert!(
                t.elapsed() < std::time::Duration::from_secs(10),
                "never spawned"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // The process runs and sits in the slot, but the model is not in.
        assert!(guard(&e.slot).server.as_ref().unwrap().is_running());
        for _ in 0..3 {
            assert!(!e.is_ready(), "a search must not wait for this load");
        }
        e.release();
        assert!(
            warming.join().unwrap().is_err(),
            "the released load is thrown away"
        );
        assert!(!e.is_ready());
    }
}
