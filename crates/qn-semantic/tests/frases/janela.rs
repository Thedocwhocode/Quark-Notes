//! The score-window check every embedding model is held to, shared by
//! qn-semantic's `modelo_real.rs` (e5) and qn-ask's `embeddings_real.rs`
//! (EmbeddingGemma 2), so both models face the same three notes.

use qn_semantic::Embedder;
use qn_semantic::knn::dot;

/// Searches "hipertensão" among a chapter summary, a cardiology visit that
/// says "pressão alta" (a synonym) and a cake recipe. The visit must stay
/// inside the model's score window and the recipe must fall outside it.
/// Prints the scores first, so a failing run still shows them.
pub fn the_window_keeps_the_synonym_and_drops_the_recipe<E: Embedder + ?Sized>(e: &E) {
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
    let w = e.score_window();
    eprintln!("janela {w:.3}: notas {s:?}");
    let best = s.iter().copied().fold(f32::MIN, f32::max);
    assert!(
        s[1] >= best - w,
        "synonym note fell outside the window: {s:?}"
    );
    assert!(
        s[2] < best - w,
        "unrelated note stayed inside the window: {s:?}"
    );
}
