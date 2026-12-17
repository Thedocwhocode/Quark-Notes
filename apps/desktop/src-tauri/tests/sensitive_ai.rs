//! Notes marked sensitive and the models (phase 20, deliverable 8b2): a
//! guarded note's words go only to the model on this computer, never to
//! the cloud, and only while the sensitive notes are open; what the models
//! made from it stays as guarded as the note; and the search bar and the
//! conversations show none of it while the drawer is closed.

mod common;

use std::sync::{Arc, Mutex};

use common::{PW, backend, board, model, shapes};
use qn_ask::ScriptedLlm;
use qn_semantic::HashEmbedder;
use quark_notes_desktop::backend::Backend;

const KEY: &str = "sk-ant-api03-chave-de-teste-ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const FLOW: &str = "flowchart TD\n  A[Consulta] --> B{Exame normal?}\n  B -->|sim| C[Alta]\n  B -->|não| D[Retorno]";
const CLOUD_FLOW: &str = "flowchart TD\n  N[Nuvem] --> M{Resposta?}\n  M -->|sim| O[Fim]";

/// A model's reply holding `flow` as the diagram jobs expect it.
fn fenced(flow: &str) -> String {
    format!("```mermaid\n{flow}\n```")
}

/// What each model was asked: every user message, in order.
type Heard = Arc<Mutex<Vec<String>>>;

/// A model that answers `reply` to everything and keeps what it was asked.
fn hearing(reply: impl Into<String>) -> (impl qn_ask::Llm, Heard) {
    let reply = reply.into();
    let heard: Heard = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&heard);
    let llm = model(move |user, sink, _| {
        kept.lock().unwrap().push(user.to_owned());
        let _ = sink(&reply);
        Ok(())
    });
    (llm, heard)
}

/// Switches the cloud on, played by a model that answers `reply`: what it
/// was asked, across every model the app builds with the key.
fn cloud_on(b: &Backend, reply: impl Into<String>) -> Heard {
    let reply: Arc<str> = reply.into().into();
    let heard: Heard = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&heard);
    b.use_cloud_maker(move |_| {
        let kept = Arc::clone(&kept);
        let reply = Arc::clone(&reply);
        Arc::new(model(move |user, sink, _| {
            kept.lock().unwrap().push(user.to_owned());
            let _ = sink(&reply);
            Ok(())
        }))
    });
    b.cloud_set_key(KEY.to_owned().into()).unwrap();
    b.cloud_use(true).unwrap();
    heard
}

/// A text note holding `text`, marked sensitive when `marked`.
fn note(b: &Backend, text: &str, marked: bool) -> String {
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, text).unwrap();
    if marked {
        b.note_sensitive_set(&n.id, true).unwrap();
    }
    n.id
}

/// Indexes every note for the questions, with the drawer open so the
/// guarded ones are read too, and leaves the drawer as it found it.
fn indexed(b: &Backend) {
    let was_open = b.sensitive_open();
    b.sensitive_unlock(PW).unwrap();
    b.use_embedder(Arc::new(HashEmbedder::default()));
    while b.index_step().unwrap() > 0 {}
    if !was_open {
        b.sensitive_lock();
    }
}

#[test]
fn a_guarded_note_goes_to_the_model_here_even_with_the_cloud_on() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (here, heard_here) = hearing(fenced(FLOW));
    b.use_llm(Arc::new(here));
    let heard_cloud = cloud_on(&b, fenced(CLOUD_FLOW));
    let secret = note(
        &b,
        "# Prontuário\n\nConsulta de Silva, depois retorno.",
        true,
    );
    let open = note(&b, "# Protocolo\n\nConsulta e retorno.", false);
    b.sensitive_unlock(PW).unwrap();

    assert_eq!(b.note_diagram(&secret).unwrap().mermaid, FLOW);
    assert!(
        heard_cloud.lock().unwrap().is_empty(),
        "the guarded note reached the cloud"
    );
    assert!(heard_here.lock().unwrap()[0].contains("Silva"));
    // The same job on an open note follows the person's choice.
    assert_eq!(b.note_diagram(&open).unwrap().mermaid, CLOUD_FLOW);
    assert_eq!(heard_cloud.lock().unwrap().len(), 1);
    assert!(!heard_cloud.lock().unwrap()[0].contains("Silva"));

    // A guarded board's words, too.
    let quadro = board(&b);
    b.note_sensitive_set(&quadro, true).unwrap();
    let (here, _) = hearing("connect 1 2");
    b.use_llm(Arc::new(here));
    assert_eq!(
        b.board_arrange(&quadro, &shapes(), "ligue")
            .unwrap()
            .actions,
        "connect 1 2"
    );
    assert_eq!(
        heard_cloud.lock().unwrap().len(),
        1,
        "the board reached the cloud"
    );
}

#[test]
fn with_the_drawer_closed_no_model_reads_a_guarded_note() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (here, heard) = hearing("connect 1 2");
    b.use_llm(Arc::new(here));
    let secret = note(
        &b,
        "# Prontuário\n\nConsulta de Silva, depois retorno.",
        true,
    );
    let quadro = board(&b);
    b.note_sensitive_set(&quadro, true).unwrap();
    assert!(!b.sensitive_open());

    assert_eq!(
        b.note_diagram(&secret).unwrap_err().code,
        "sensitive_locked"
    );
    assert_eq!(
        b.note_tool(&secret, "summary", None).unwrap_err().code,
        "sensitive_locked"
    );
    assert_eq!(
        b.note_translate(&secret, "en").unwrap_err().code,
        "sensitive_locked"
    );
    assert_eq!(
        b.board_arrange(&quadro, &shapes(), "ligue")
            .unwrap_err()
            .code,
        "sensitive_locked"
    );
    assert!(heard.lock().unwrap().is_empty(), "a model read it");
    // Nothing was made from it either.
    assert_eq!(b.notes(None).unwrap().len(), 2);
}

#[test]
fn a_drawer_that_closes_while_the_model_reads_keeps_its_draft_back() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = note(
        &b,
        "# Prontuário\n\nConsulta de Silva, depois retorno.",
        true,
    );
    b.sensitive_unlock(PW).unwrap();
    let closer = Arc::clone(&b);
    b.use_llm(Arc::new(model(move |_, sink, _| {
        // The person closes the drawer while the model writes.
        closer.sensitive_lock();
        let _ = sink(&fenced(FLOW));
        Ok(())
    })));
    assert_eq!(
        b.note_diagram(&secret).unwrap_err().code,
        "sensitive_locked"
    );
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(
        b.note_tool(&secret, "summary", None).unwrap_err().code,
        "sensitive_locked"
    );
    let quadro = board(&b);
    b.note_sensitive_set(&quadro, true).unwrap();
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(
        b.board_arrange(&quadro, &shapes(), "ligue")
            .unwrap_err()
            .code,
        "sensitive_locked"
    );
}

/// A model that closes the sensitive notes as it answers, as the person
/// would by hand while it writes, then answers `reply`.
fn closing(b: &Arc<Backend>, reply: &'static str) -> impl qn_ask::Llm + use<> {
    let closer = Arc::clone(b);
    model(move |_, sink, _| {
        closer.sensitive_lock();
        let _ = sink(reply);
        Ok(())
    })
}

#[test]
fn an_answer_from_a_guarded_note_is_not_kept_if_the_drawer_closed_meanwhile() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = note(&b, "Pressão arterial de Silva: 180 por 110.", true);
    note(&b, "Café: duas xícaras por dia.", false);
    indexed(&b);
    b.sensitive_unlock(PW).unwrap();

    b.use_llm(Arc::new(closing(&b, "Silva tem 180 por 110 [1].")));
    let err = b.ask_in("pressão arterial", None).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    assert!(b.ask_conversations().unwrap().is_empty(), "it was kept");

    // A follow-up that reads an earlier guarded answer is held the same,
    // though its own passages are open.
    b.sensitive_unlock(PW).unwrap();
    b.use_llm(Arc::new(ScriptedLlm::new("Silva tem 180 por 110 [1].")));
    let first = b.ask_in("pressão arterial", None).unwrap();
    // In the bin, the guarded note gives the follow-up no passage: only
    // the earlier answer carries its words.
    b.trash_note(&secret).unwrap();
    b.use_llm(Arc::new(closing(&b, "Duas xícaras [1].")));
    let err = b
        .ask_in("e o café?", Some(&first.conversation))
        .unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(b.ask_conversation(&first.conversation).unwrap().len(), 2);
}

#[test]
fn with_no_model_here_and_the_cloud_on_the_person_hears_why() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let heard_cloud = cloud_on(&b, "qualquer coisa");
    let secret = note(&b, "# Prontuário\n\nConsulta de Silva.", true);
    b.sensitive_unlock(PW).unwrap();
    let err = b.note_diagram(&secret).unwrap_err();
    assert_eq!(err.code, "sensitive_needs_local");
    assert_eq!(err.cause.as_ref().unwrap().code, "model_none_chosen");
    assert!(heard_cloud.lock().unwrap().is_empty());
}

#[test]
fn what_a_model_makes_from_a_marked_note_is_marked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_llm(Arc::new(model(|user, sink, _| {
        let _ = sink(&user.to_uppercase());
        Ok(())
    })));
    let secret = note(&b, "Consulta de Silva\nVoltar em março", true);
    b.sensitive_unlock(PW).unwrap();

    let out = b.note_translate(&secret, "en").unwrap();
    let made = b.read_note(&out.note_id).unwrap();
    assert!(made.note.sensitive && made.note.guarded, "{:?}", made.note);
    let draft = b
        .note_tool_save(&secret, "summary", "Silva volta em março.", "pt-BR")
        .unwrap();
    assert!(draft.sensitive && draft.guarded);
    // Closed again, neither opens.
    b.sensitive_lock();
    assert_eq!(
        b.read_note(&out.note_id).unwrap_err().code,
        "sensitive_locked"
    );
    assert_eq!(b.read_note(&draft.id).unwrap_err().code, "sensitive_locked");
}

#[test]
fn a_question_leaves_out_guarded_notes_for_the_cloud_and_while_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (here, heard_here) = hearing("Pressão alta [1].");
    b.use_llm(Arc::new(here));
    let secret = note(&b, "Pressão arterial de Silva: 180 por 110.", true);
    note(&b, "Pressão arterial: protocolo de medida.", false);
    indexed(&b);

    // Closed: the question is answered from the other note alone.
    b.ask_question("pressão arterial").unwrap();
    let asked = heard_here.lock().unwrap().last().unwrap().clone();
    assert!(
        asked.contains("protocolo") && !asked.contains("Silva"),
        "{asked}"
    );

    // Open, on this computer: the guarded note is read.
    b.sensitive_unlock(PW).unwrap();
    let kept = b.ask_in("pressão arterial", None).unwrap();
    let asked = heard_here.lock().unwrap().last().unwrap().clone();
    assert!(asked.contains("Silva"), "{asked}");
    assert!(kept.answer.sources.iter().any(|s| s.note_id == secret));

    // Open, with the cloud on: the cloud never hears of it, neither from
    // the notes nor from the earlier answer that drew on it.
    let heard_cloud = cloud_on(&b, "Pela nuvem [1].");
    b.ask_in("e a pressão arterial?", Some(&kept.conversation))
        .unwrap();
    let asked = heard_cloud.lock().unwrap().last().unwrap().clone();
    assert!(!asked.contains("Silva"), "{asked}");
    assert!(!asked.contains("Pressão alta"), "{asked}");
    assert!(asked.contains("protocolo"), "{asked}");
}

#[test]
fn an_answer_from_a_guarded_note_is_held_while_the_drawer_is_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_llm(Arc::new(ScriptedLlm::new("Silva tem 180 por 110 [1].")));
    note(&b, "Pressão arterial de Silva: 180 por 110.", true);
    indexed(&b);
    b.sensitive_unlock(PW).unwrap();
    let kept = b.ask_in("pressão arterial", None).unwrap();
    let shown = b.ask_conversation(&kept.conversation).unwrap();
    assert!(shown.iter().any(|m| m.text.contains("Silva")));

    b.sensitive_lock();
    let shown = b.ask_conversation(&kept.conversation).unwrap();
    let answer = shown.last().unwrap();
    assert!(answer.held && answer.text.is_empty() && answer.sources.is_empty());
    assert_eq!(shown[0].text, "pressão arterial", "the question stays");
    let listed = b.ask_conversations().unwrap();
    assert_eq!(listed[0].excerpt, "", "{listed:?}");

    // Open again, all of it is back, and nothing held was ever kept.
    b.sensitive_unlock(PW).unwrap();
    let shown = b.ask_conversation(&kept.conversation).unwrap();
    assert!(!shown.last().unwrap().held);
    assert!(shown.last().unwrap().text.contains("Silva"));
    assert!(b.ask_conversations().unwrap()[0].excerpt.contains("Silva"));
}

#[test]
fn search_finds_a_guarded_note_only_by_its_title_while_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = note(&b, "# Diário de Silva\n\nHipertensão grave.", true);
    note(&b, "# Protocolo\n\nHipertensão: como medir.", false);

    let hits = b.search("hipertensão").unwrap();
    assert!(hits.iter().all(|h| h.note.id != secret), "{hits:?}");
    assert_eq!(hits.len(), 1);
    let hits = b.search("diário silva").unwrap();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].note.id, secret);
    assert_eq!(hits[0].snippet, "", "a word of the content showed");

    b.sensitive_unlock(PW).unwrap();
    let hits = b.search("hipertensão").unwrap();
    assert!(
        hits.iter()
            .any(|h| h.note.id == secret && !h.snippet.is_empty())
    );
}

/// An article: a reference note with a one-page PDF.
fn article(b: &Backend) -> String {
    common::reference_note(
        b,
        "prontuario.pdf",
        &common::pages_pdf(&[&["Silva: pressao 180 por 110."]]),
    )
}

#[test]
fn with_the_drawer_closed_no_model_reads_a_guarded_pdf() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = article(&b);
    b.note_sensitive_set(&secret, true).unwrap();
    let matrix = b.create_note(None, "matrix").unwrap().id;
    let ops: Vec<qn_core::MatrixOp> = serde_json::from_value(serde_json::json!([
        {"op": "addColumn", "id": "pop", "name": "Amostra"},
        {"op": "addRow", "id": "r1", "note": secret},
    ]))
    .unwrap();
    b.matrix_apply(&matrix, ops).unwrap();
    b.use_llm(Arc::new(common::never()));

    assert_eq!(
        b.summary_make_as(&secret, None, None).unwrap_err().code,
        "sensitive_locked"
    );
    assert_eq!(
        b.reference_read_as(&secret, None).unwrap_err().code,
        "sensitive_locked"
    );
    // The matrix is not marked: its row's article is.
    assert_eq!(
        b.matrix_fill_as(&matrix, "r1", None).unwrap_err().code,
        "sensitive_locked"
    );
}
