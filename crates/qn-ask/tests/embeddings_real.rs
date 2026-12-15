//! The app's EmbeddingGemma 2 embedder with the real model, through the
//! real llama-server (phase 20, deliverable 2b). They need the server and
//! the model file, so they run only when QN_LLAMA_SERVER and QN_EMBED_DIR
//! point at them (the CI job "embeddings" in medicao.yml sets both):
//!
//! QN_LLAMA_SERVER=/path/llama-server QN_EMBED_DIR=/path \
//!     cargo test -p qn-ask --test embeddings_real -- --ignored --nocapture
//!
//! Each prints its scores before it judges, so a failing run still shows
//! where the model put them.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use qn_ask::embedder::LlamaEmbedder;
use qn_ask::sidecar::ServerConfig;
use qn_semantic::Embedder;
use qn_semantic::knn::dot;
use qn_semantic::model::EMBEDDING_GEMMA_2;
use serde::Deserialize;

#[path = "../../qn-semantic/tests/frases/janela.rs"]
mod janela;

/// The battery of the path test (deliverable 2a): twelve notes, fifteen
/// questions in four languages that share no word with their note.
const FRASES: &str = include_str!("../../qn-semantic/tests/frases/frases.json");

#[derive(Deserialize)]
struct Frases {
    documentos: Vec<Documento>,
    perguntas: Vec<Pergunta>,
}

#[derive(Deserialize)]
struct Documento {
    id: String,
    titulo: String,
    texto: String,
}

#[derive(Deserialize)]
struct Pergunta {
    lingua: String,
    texto: String,
    documento: String,
}

/// Pairs of the battery's notes about the same subject; every other pair
/// is about different things.
const RELATED: [(&str, &str); 3] = [
    ("hipertensao", "diabetes"),
    ("bolo", "pao"),
    ("abnt", "prisma"),
];

/// The embedder over the pinned file, checked first, and the switch its
/// gate reads.
fn embedder() -> (LlamaEmbedder, Arc<AtomicBool>) {
    let exe = PathBuf::from(std::env::var("QN_LLAMA_SERVER").expect("set QN_LLAMA_SERVER"));
    let dir = PathBuf::from(std::env::var("QN_EMBED_DIR").expect("set QN_EMBED_DIR"));
    EMBEDDING_GEMMA_2
        .verify(&dir)
        .expect("the model file matches its pinned checksum");
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let cfg = ServerConfig::for_embeddings(exe, dir.join(EMBEDDING_GEMMA_2.files[0].name), threads);
    let open = Arc::new(AtomicBool::new(true));
    let gate = Arc::clone(&open);
    let e = LlamaEmbedder::new(
        cfg,
        EMBEDDING_GEMMA_2.id,
        EMBEDDING_GEMMA_2.dim,
        Arc::new(move || gate.load(Ordering::SeqCst)),
    );
    (e, open)
}

/// A note as the app cuts it: its title, then its text.
fn passage(d: &Documento) -> String {
    format!("{}\n{}", d.titulo, d.texto)
}

#[test]
#[ignore = "needs llama-server and the model file"]
fn the_battery_finds_every_note_by_meaning_in_four_languages() {
    let (e, _) = embedder();
    let f: Frases = serde_json::from_str(FRASES).unwrap();
    let docs = e
        .embed_passages(&f.documentos.iter().map(passage).collect::<Vec<_>>())
        .unwrap();
    assert!(
        docs.iter()
            .all(|v| v.len() == 768 && (dot(v, v) - 1.0).abs() < 1e-3)
    );
    let mut wrong = Vec::new();
    let mut inside = 0;
    for p in &f.perguntas {
        let q = e.embed_query(&p.texto).unwrap();
        let s: Vec<f32> = docs.iter().map(|d| dot(&q, d)).collect();
        let want = f
            .documentos
            .iter()
            .position(|d| d.id == p.documento)
            .unwrap();
        let best_wrong = (0..s.len())
            .filter(|&i| i != want)
            .map(|i| s[i])
            .fold(f32::MIN, f32::max);
        // Wrong notes the search bar would still bring by meaning.
        inside += (0..s.len())
            .filter(|&i| i != want && s[i] >= s[want] - e.score_window())
            .count();
        eprintln!(
            "pergunta {} ({}): certa {:.3}, melhor errada {:.3}",
            p.documento, p.lingua, s[want], best_wrong
        );
        if s[want] <= best_wrong {
            wrong.push(&p.texto);
        }
    }
    eprintln!(
        "janela {:.3}: {inside} notas erradas dentro dela em {} perguntas",
        e.score_window(),
        f.perguntas.len()
    );
    assert!(wrong.is_empty(), "not found first: {wrong:?}");
}

#[test]
#[ignore = "needs llama-server and the model file"]
fn the_score_window_keeps_synonyms_beside_exact_matches_and_drops_noise() {
    // The same three notes the e5 model is held to, with this model's window.
    janela::the_window_keeps_the_synonym_and_drops_the_recipe(&embedder().0);
}

#[test]
#[ignore = "needs llama-server and the model file"]
fn the_related_floor_joins_notes_on_one_subject_and_no_others() {
    let (e, _) = embedder();
    let f: Frases = serde_json::from_str(FRASES).unwrap();
    let v = e
        .embed_passages(&f.documentos.iter().map(passage).collect::<Vec<_>>())
        .unwrap();
    // The pair of the desktop's own test: two notes on heart failure.
    let pair = e
        .embed_passages(&[
            "Insuficiência cardíaca\nTratamento da insuficiência cardíaca com diuréticos".into(),
            "Diuréticos\nDiuréticos no tratamento da insuficiência cardíaca".into(),
        ])
        .unwrap();
    let same_subject = dot(&pair[0], &pair[1]);
    let id = |i: usize| f.documentos[i].id.as_str();
    let mut unrelated = f32::MIN;
    for i in 0..v.len() {
        for j in i + 1..v.len() {
            let s = dot(&v[i], &v[j]);
            let related = RELATED
                .iter()
                .any(|&(a, b)| (a, b) == (id(i), id(j)) || (b, a) == (id(i), id(j)));
            if related {
                eprintln!("mesmo assunto {} e {}: {s:.3}", id(i), id(j));
            } else {
                unrelated = unrelated.max(s);
            }
        }
    }
    let floor = e.related_floor();
    eprintln!(
        "piso {floor:.3}: insuficiência cardíaca {same_subject:.3}, maior entre assuntos diferentes {unrelated:.3}"
    );
    assert!(
        same_subject >= floor,
        "two notes on one subject fell under the floor"
    );
    assert!(
        unrelated < floor,
        "notes on different subjects reached the floor"
    );
}

#[test]
#[ignore = "needs llama-server and the model file"]
fn a_released_server_starts_again_and_a_closed_gate_keeps_it_stopped() {
    let (e, open) = embedder();
    let first = e.embed_query("pressão alta").unwrap();
    // The vault locks: the server goes, with what it read.
    open.store(false, Ordering::SeqCst);
    e.release();
    let err = e.embed_query("pressão alta").unwrap_err();
    assert!(err.to_string().contains("trancado"), "{err}");
    // It opens again: a new server, the same vector.
    open.store(true, Ordering::SeqCst);
    let again = e.embed_query("pressão alta").unwrap();
    assert!(dot(&first, &again) > 0.999);
}
