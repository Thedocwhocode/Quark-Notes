//! Checks with the real model. They need the files, so they run only when
//! QN_MODELO_DIR points at a folder holding them (the CI job "modelo"
//! downloads them):
//!
//! QN_MODELO_DIR=/path cargo test -p qn-semantic --features modelo -- --ignored
#![cfg(feature = "modelo")]

use qn_semantic::knn::{dot, top_k};
use qn_semantic::model::E5_SMALL;
use qn_semantic::{E5Embedder, Embedder};
use std::path::PathBuf;

fn embedder() -> E5Embedder {
    let dir = PathBuf::from(std::env::var("QN_MODELO_DIR").expect("set QN_MODELO_DIR"));
    E5_SMALL
        .verify(&dir)
        .expect("model files match their pinned checksums");
    E5Embedder::load(&E5_SMALL, &dir).expect("model loads")
}

fn best(e: &E5Embedder, query: &str, notes: &[&str]) -> usize {
    let notes: Vec<String> = notes.iter().map(std::string::ToString::to_string).collect();
    let vecs = e.embed_passages(&notes).unwrap();
    let q = e.embed_query(query).unwrap();
    top_k(&q, vecs.iter().map(Vec::as_slice), 1)[0].0
}

#[test]
#[ignore = "needs the model files"]
fn finds_a_note_by_a_synonym_it_does_not_contain() {
    let e = embedder();
    let notes = [
        "Receita de bolo de cenoura com cobertura de chocolate",
        "Consulta com o cardiologista: pressão alta, voltar em três meses",
        "Trocar o óleo do carro e calibrar os pneus",
    ];
    assert_eq!(best(&e, "hipertensão", &notes), 1);
    assert_eq!(best(&e, "manutenção do automóvel", &notes), 2);
    assert_eq!(best(&e, "sobremesa", &notes), 0);
}

#[test]
#[ignore = "needs the model files"]
fn works_across_languages_and_gives_unit_vectors() {
    let e = embedder();
    let v = e.embed_query("heart doctor appointment").unwrap();
    assert_eq!(v.len(), 384);
    assert!((dot(&v, &v) - 1.0).abs() < 1e-3);
    let notes = [
        "Lista de compras: arroz, feijão, café",
        "Consulta com o cardiologista na quinta",
    ];
    assert_eq!(best(&e, "heart doctor appointment", &notes), 1);
}

#[test]
#[ignore = "needs the model files"]
fn the_score_window_keeps_synonyms_beside_exact_matches_and_drops_noise() {
    let e = embedder();
    let notes: Vec<String> = [
        "Hipertensão arterial: resumo do capítulo",
        "Consulta com o cardiologista: pressão alta, voltar em três meses",
        "Receita de bolo de cenoura com cobertura de chocolate",
    ]
    .iter()
    .map(std::string::ToString::to_string)
    .collect();
    let v = e.embed_passages(&notes).unwrap();
    let q = e.embed_query("hipertensão").unwrap();
    let s: Vec<f32> = v.iter().map(|p| dot(&q, p)).collect();
    eprintln!("scores: {s:?}");
    let best = s.iter().copied().fold(f32::MIN, f32::max);
    let w = e.score_window();
    assert!(
        s[1] >= best - w,
        "synonym note fell outside the window: {s:?}"
    );
    assert!(
        s[2] < best - w,
        "unrelated note stayed inside the window: {s:?}"
    );
}
