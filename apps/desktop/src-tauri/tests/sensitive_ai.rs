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
use quark_notes_desktop::ask::{AskEvent, AskReply};
use quark_notes_desktop::backend::Backend;
use quark_notes_desktop::idle::IdleClock;
use quark_notes_desktop::sensitive::SENSITIVE_WINDOW;

/// A patient record: the guarded note most tests here read.
const RECORD: &str = "# Prontuário\n\nConsulta de Silva, depois retorno.";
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
    let secret = note(&b, RECORD, true);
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
    let secret = note(&b, RECORD, true);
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
    // The person closes the drawer while the model writes.
    let (_tmp, b, secret) = diagram_refused_while(Backend::sensitive_lock);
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

/// A guarded note on Silva's blood pressure and an open one on coffee,
/// both indexed, with the drawer left open: the guarded note's id.
fn silva_and_coffee(b: &Backend) -> String {
    let secret = note(b, "Pressão arterial de Silva: 180 por 110.", true);
    note(b, "Café: duas xícaras por dia.", false);
    indexed(b);
    b.sensitive_unlock(PW).unwrap();
    secret
}

/// [`silva_and_coffee`], then a question whose answer reads the guarded
/// note: its id and that answer, the first turn of a conversation.
fn silva_asked(b: &Arc<Backend>) -> (String, AskReply) {
    let secret = silva_and_coffee(b);
    b.use_llm(Arc::new(ScriptedLlm::new("Silva tem 180 por 110 [1].")));
    let first = b.ask_in("pressão arterial", None).unwrap();
    (secret, first)
}

#[test]
fn an_answer_from_a_guarded_note_is_not_kept_if_the_drawer_closed_meanwhile() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = silva_and_coffee(&b);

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

/// Many guarded notes on the question never crowd the open one out: they
/// are left out before the best passages are picked (phase 20, 8b2).
#[test]
fn guarded_notes_never_crowd_an_open_note_out_of_a_question() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (here, heard_here) = hearing("Pelo protocolo [1].");
    b.use_llm(Arc::new(here));
    for i in 0..22 {
        note(
            &b,
            &format!("Diário {i}: pressão arterial alta, pressão arterial de Silva."),
            true,
        );
    }
    note(
        &b,
        "Protocolo: medir a pressão arterial no braço, sentado, depois de \
         cinco minutos de repouso, com o manguito do tamanho certo.",
        false,
    );
    indexed(&b);

    // Closed, and then open with the cloud on: the open note is read.
    let kept = b.ask_in("pressão arterial", None).unwrap();
    let asked = heard_here.lock().unwrap().last().unwrap().clone();
    assert!(
        asked.contains("manguito") && !asked.contains("Silva"),
        "{asked}"
    );
    assert!(!kept.answer.sources.is_empty());
    b.sensitive_unlock(PW).unwrap();
    let heard_cloud = cloud_on(&b, "Pela nuvem [1].");
    b.ask_in("pressão arterial", None).unwrap();
    let asked = heard_cloud.lock().unwrap().last().unwrap().clone();
    assert!(
        asked.contains("manguito") && !asked.contains("Silva"),
        "{asked}"
    );
}

#[test]
fn an_answer_that_read_a_guarded_answer_is_held_as_that_answer_is() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (secret, first) = silva_asked(&b);
    // In the bin, the guarded note gives the follow-up no passage: its
    // answer repeats what it read in the earlier one, citing only coffee.
    b.trash_note(&secret).unwrap();
    b.use_llm(Arc::new(ScriptedLlm::new(
        "Silva segue com 180 por 110, e duas xícaras [1].",
    )));
    let second = b.ask_in("e o café?", Some(&first.conversation)).unwrap();
    assert!(second.answer.sources.iter().all(|s| s.note_id != secret));

    b.sensitive_lock();
    let shown = b.ask_conversation(&first.conversation).unwrap();
    assert!(shown[3].held && shown[3].text.is_empty(), "{shown:?}");
    assert!(shown.iter().all(|m| !m.text.contains("Silva")));

    // Nor does the cloud hear it with a later question.
    b.sensitive_unlock(PW).unwrap();
    let heard_cloud = cloud_on(&b, "Pela nuvem [1].");
    b.ask_in("e o café?", Some(&first.conversation)).unwrap();
    let asked = heard_cloud.lock().unwrap().last().unwrap().clone();
    assert!(!asked.contains("Silva"), "{asked}");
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

    // Asked as closed while the drawer is open, as the window does when it
    // shows it closed: held, as if it were.
    let shown = b.ask_conversation_as(&kept.conversation, true).unwrap();
    let answer = shown.last().unwrap();
    assert!(answer.held && answer.text.is_empty() && answer.sources.is_empty());
    let listed = b.ask_conversations_as(true).unwrap();
    assert_eq!(listed[0].excerpt, "", "{listed:?}");
    assert!(
        b.ask_conversations_as(false).unwrap()[0]
            .excerpt
            .contains("Silva")
    );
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

/// The library's search inside the PDFs, and the search bar, never find
/// a guarded note by its PDF while the drawer is closed (phase 20, 8b2).
#[test]
fn a_guarded_pdf_is_searched_only_while_the_drawer_is_open() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = article(&b);
    indexed(&b);

    assert!(b.search_pdfs("pressao").unwrap().is_empty());
    let found = b.search("pressao").unwrap();
    assert!(found.iter().all(|h| h.note.id != secret), "{found:?}");

    b.sensitive_unlock(PW).unwrap();
    let hits = b.search_pdfs("pressao").unwrap();
    assert!(hits.iter().any(|h| h.note_id == secret), "{hits:?}");
    let found = b.search("pressao").unwrap();
    assert!(
        found
            .iter()
            .any(|h| h.note.id == secret && h.page == Some(1))
    );
}

/// A search asked "as closed" by the window, whose drawer shows closed
/// after a close that failed on its way, reads like a closed drawer even
/// though Rust's is still open: titles only, and no guarded PDF.
#[test]
fn a_search_asked_as_closed_reads_like_a_closed_drawer() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = note(&b, "# Diário de Silva\n\nHipertensão grave.", true);
    let pdf = article(&b);
    indexed(&b);
    b.sensitive_unlock(PW).unwrap();

    let hits = b.search_as("hipertensão", true).unwrap();
    assert!(hits.iter().all(|h| h.note.id != secret), "{hits:?}");
    let hits = b.search_as("diário silva", true).unwrap();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].snippet, "", "a word of the content showed");
    assert!(b.search_pdfs_as("pressao", true).unwrap().is_empty());

    // Asked as open, the same drawer gives what it holds.
    assert!(
        b.search_as("hipertensão", false)
            .unwrap()
            .iter()
            .any(|h| h.note.id == secret)
    );
    assert!(
        b.search_pdfs_as("pressao", false)
            .unwrap()
            .iter()
            .any(|h| h.note_id == pdf)
    );
}

/// A guarded article: a reference note with a PDF of `pages`, marked
/// sensitive.
fn guarded_article(b: &Backend, name: &str, pages: &[&[&str]]) -> String {
    let id = common::reference_note(b, name, &common::pages_pdf(pages));
    b.note_sensitive_set(&id, true).unwrap();
    id
}

/// A guarded article whose one page holds Silva's blood pressure.
fn article(b: &Backend) -> String {
    guarded_article(b, "prontuario.pdf", &[&["Silva: pressao 180 por 110."]])
}

/// A matrix with one column and a row for the article `secret`: its id.
fn matrix_of(b: &Backend, secret: &str) -> String {
    let matrix = b.create_note(None, "matrix").unwrap().id;
    let ops: Vec<qn_core::MatrixOp> = serde_json::from_value(serde_json::json!([
        {"op": "addColumn", "id": "pop", "name": "Amostra"},
        {"op": "addRow", "id": "r1", "note": secret},
    ]))
    .unwrap();
    b.matrix_apply(&matrix, ops).unwrap();
    matrix
}

#[test]
fn with_the_drawer_closed_no_model_reads_a_guarded_pdf() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = article(&b);
    let matrix = matrix_of(&b, &secret);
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

/// The trial's two pages, which the replies below quote.
const TRIAL: &[&[&str]] = &[
    &[
        "Statins after stroke: a randomised trial",
        "We enrolled 240 adults after ischaemic stroke in four hospitals.",
    ],
    &["The primary outcome was recurrent stroke at 12 months."],
];

/// A summary in the PICOT outline that the trial's pages back up.
const PICOT: &str = r#"{
  "population": {"text": "240 adults after ischaemic stroke", "page": 1,
                 "quote": "We enrolled 240 adults after ischaemic stroke"},
  "outcome": {"text": "Recurrent stroke at 12 months", "page": 2,
              "quote": "The primary outcome was recurrent stroke at 12 months"}
}"#;

#[test]
fn a_drawer_closed_while_the_model_reads_a_guarded_pdf_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = guarded_article(&b, "trial.pdf", TRIAL);
    let matrix = matrix_of(&b, &secret);
    b.sensitive_unlock(PW).unwrap();
    let record = b.reference_get(&secret).unwrap();
    let notes = b.notes(None).unwrap().len();

    // The record: a title the page prints would have been kept.
    b.use_llm(Arc::new(closing(
        &b,
        r#"{"title": "Statins after stroke: a randomised trial"}"#,
    )));
    let err = b.reference_read_as(&secret, None).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");

    // The summary.
    b.sensitive_unlock(PW).unwrap();
    b.use_llm(Arc::new(closing(&b, PICOT)));
    let err = b.summary_make_as(&secret, Some("picot"), None).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");

    // The matrix's reading of the guarded article.
    b.sensitive_unlock(PW).unwrap();
    b.use_llm(Arc::new(closing(
        &b,
        r#"{"pop": {"text": "240 adults after ischaemic stroke", "page": 1,
                    "quote": "We enrolled 240 adults after ischaemic stroke"}}"#,
    )));
    let err = b.matrix_fill_as(&matrix, "r1", None).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");

    // The translation of a guarded note.
    b.sensitive_unlock(PW).unwrap();
    let text = note(&b, "Consulta de Silva.\n\nRetorno em maio.", true);
    let notes = notes + 1;
    b.use_llm(Arc::new(closing(&b, "Silva's appointment.")));
    let err = b.note_translate(&text, "en").unwrap_err();
    assert_eq!(err.code, "sensitive_locked");

    // None of it reached the vault.
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(b.reference_get(&secret).unwrap(), record);
    assert_eq!(b.summary_get(&secret).unwrap(), None);
    assert!(b.matrix_read(&matrix).unwrap().rows[0].cells.is_empty());
    assert_eq!(
        b.notes(None).unwrap().len(),
        notes,
        "a translation was made"
    );
}

#[test]
fn a_guarded_pdf_goes_to_grobid_only_here_and_only_while_open() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = guarded_article(&b, "trial.pdf", TRIAL);
    let sent = Arc::new(Mutex::new(0));
    let count = Arc::clone(&sent);
    b.use_grobid(move |_, _| {
        *count.lock().unwrap() += 1;
        Ok(qn_cite::Reference {
            title: "Statins after stroke: a randomised trial".into(),
            ..Default::default()
        })
    });

    // Closed: neither GROBID nor a DOI service hears of it, and no DOI
    // goes on its record.
    b.grobid_set(Some("http://localhost:8070")).unwrap();
    for err in [
        b.reference_grobid(&secret, None).unwrap_err(),
        b.reference_lookup(&secret, "crossref", "10.5555/statins.2021")
            .unwrap_err(),
        b.reference_use_doi(&secret, "10.5555/statins.2021")
            .unwrap_err(),
    ] {
        assert_eq!(err.code, "sensitive_locked");
    }
    assert_eq!(*sent.lock().unwrap(), 0);

    // Open, another machine is the cloud: nothing is sent there.
    b.sensitive_unlock(PW).unwrap();
    b.grobid_set(Some("https://grobid.example.org")).unwrap();
    let err = b
        .reference_grobid(&secret, Some("grobid.example.org"))
        .unwrap_err();
    assert_eq!(err.code, "sensitive_grobid_remote");
    assert_eq!(*sent.lock().unwrap(), 0);

    // The one on this computer reads it.
    b.grobid_set(Some("http://localhost:8070")).unwrap();
    let out = b.reference_grobid(&secret, None).unwrap();
    assert_eq!(out.set, ["title"]);
    assert_eq!(*sent.lock().unwrap(), 1);
}

/// A model that closes the sensitive notes and opens them again as it
/// answers, as the person would by hand while it writes, then answers
/// `reply`.
fn reopening(b: &Arc<Backend>, reply: String) -> impl qn_ask::Llm + use<> {
    let closer = Arc::clone(b);
    model(move |_, sink, _| {
        closer.sensitive_lock();
        closer.sensitive_unlock(PW).unwrap();
        let _ = sink(&reply);
        Ok(())
    })
}

/// A drawer that closes while the model reads, even to open again before
/// it ends, keeps the job's result back: the close is what counts, as a
/// door closed and opened again still let no one stay inside.
#[test]
fn a_drawer_closed_and_opened_again_while_the_model_reads_keeps_it_back() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = silva_and_coffee(&b);
    b.use_llm(Arc::new(reopening(&b, "Silva tem 180 por 110 [1].".into())));
    let err = b.ask_in("pressão arterial", None).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    assert!(b.ask_conversations().unwrap().is_empty(), "it was kept");

    b.use_llm(Arc::new(reopening(&b, fenced(FLOW))));
    assert_eq!(
        b.note_diagram(&secret).unwrap_err().code,
        "sensitive_locked"
    );
    let notes = b.notes(None).unwrap().len();
    b.use_llm(Arc::new(reopening(&b, "Silva's appointment.".into())));
    assert_eq!(
        b.note_translate(&secret, "en").unwrap_err().code,
        "sensitive_locked"
    );
    assert_eq!(
        b.notes(None).unwrap().len(),
        notes,
        "a translation was made"
    );
}

/// An answer passes on every note its conversation read, open or not: a
/// note marked sensitive later holds every answer that read it, directly
/// or through an earlier answer, even one the cloud wrote.
#[test]
fn a_note_marked_later_holds_every_answer_that_read_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let cafe = note(&b, "Café: duas xícaras por dia.", false);
    let cha = note(&b, "Chá verde: uma xícara à noite.", false);
    indexed(&b);
    b.use_llm(Arc::new(ScriptedLlm::new("Duas xícaras por dia [1].")));
    let first = b.ask_in("café", None).unwrap();
    assert!(first.answer.sources.iter().any(|s| s.note_id == cafe));
    // The follow-up comes from the cloud and cites only the tea (the
    // coffee note is in the bin meanwhile), but it read the earlier answer
    // on coffee.
    b.trash_note(&cafe).unwrap();
    let heard_cloud = cloud_on(&b, "Uma xícara de chá verde [1].");
    let second = b
        .ask_in("e o chá verde à noite?", Some(&first.conversation))
        .unwrap();
    assert!(
        second.answer.sources.iter().all(|s| s.note_id != cafe),
        "{:?}",
        second.answer.sources
    );
    assert!(second.answer.sources.iter().any(|s| s.note_id == cha));
    // The cloud read the earlier answer on coffee with the question.
    assert!(
        heard_cloud.lock().unwrap()[0].contains("Duas xícaras por dia"),
        "{:?}",
        heard_cloud.lock().unwrap()
    );

    b.restore_note(&cafe).unwrap();
    b.note_sensitive_set(&cafe, true).unwrap();
    b.sensitive_lock();
    let shown = b.ask_conversation(&first.conversation).unwrap();
    assert!(shown[1].held && shown[3].held, "{shown:?}");
    assert!(
        shown.iter().all(|m| !m.text.contains("xícara")),
        "{shown:?}"
    );
}

#[test]
fn a_draft_is_not_saved_from_a_guarded_note_while_the_drawer_is_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = note(&b, "Consulta de Silva\nVoltar em março", true);
    let notes = b.notes(None).unwrap().len();
    let err = b
        .note_tool_save(&secret, "summary", "Silva volta em março.", "pt-BR")
        .unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(b.notes(None).unwrap().len(), notes, "a draft was made");
}

/// The article behind a matrix row may be marked while the model reads
/// it: its guard is read again before the reading is written, though the
/// matrix itself is not marked.
#[test]
fn an_article_marked_while_the_model_reads_it_keeps_the_matrix_unchanged() {
    article_marked_while_read(false);
}

/// The article behind a matrix row marked, and the drawer closed and
/// opened again, while the model reads it: the reading is not written,
/// as the close in between counts.
#[test]
fn an_article_marked_and_the_drawer_reopened_keeps_the_matrix_unchanged() {
    article_marked_while_read(true);
}

/// Fills a matrix row while the model marks its article and closes the
/// drawer (opening it again when `reopen`): the fill is refused and the
/// row stays empty either way.
fn article_marked_while_read(reopen: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let article = common::reference_note(&b, "trial.pdf", &common::pages_pdf(TRIAL));
    let matrix = matrix_of(&b, &article);
    if reopen {
        b.sensitive_unlock(PW).unwrap();
    }
    let marker = Arc::clone(&b);
    b.use_llm(Arc::new(model(move |_, sink, _| {
        marker.note_sensitive_set(&article, true).unwrap();
        marker.sensitive_lock();
        if reopen {
            marker.sensitive_unlock(PW).unwrap();
        }
        let _ = sink(
            r#"{"pop": {"text": "240 adults after ischaemic stroke", "page": 1,
                        "quote": "We enrolled 240 adults after ischaemic stroke"}}"#,
        );
        Ok(())
    })));
    let err = b.matrix_fill_as(&matrix, "r1", None).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    assert!(b.matrix_read(&matrix).unwrap().rows[0].cells.is_empty());
}

/// The reference record a guarded article already has whole is its
/// content too: read again with the drawer closed, it is refused before
/// anything is looked at, though no model would be woken for it.
#[test]
fn a_whole_record_of_a_guarded_article_is_refused_while_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let printed: &[&[&str]] = &[&[
        "Statins after stroke: a randomised trial",
        "Maria Silva",
        "Journal of Vascular Tests 2021",
        "We enrolled 240 adults after ischaemic stroke in four hospitals.",
    ]];
    let id = common::reference_note(&b, "trial.pdf", &common::pages_pdf(printed));
    b.use_llm(Arc::new(ScriptedLlm::new(
        r#"{"title": "Statins after stroke: a randomised trial",
            "authors": [{"family": "Silva", "given": "Maria"}],
            "journal": "Journal of Vascular Tests", "year": 2021,
            "doi": null, "study_type": "intervention"}"#,
    )));
    b.reference_read_as(&id, None).unwrap();
    b.reference_use_doi(&id, "10.5555/statins.2021").unwrap();
    b.use_llm(Arc::new(common::never()));
    // Whole: read again, the record comes back without a model.
    assert!(b.reference_read_as(&id, None).unwrap().set.is_empty());

    b.note_sensitive_set(&id, true).unwrap();
    assert!(!b.sensitive_open());
    assert_eq!(
        b.reference_read_as(&id, None).unwrap_err().code,
        "sensitive_locked"
    );
}

/// Thirty short lines: more than a translation sends at once, so the
/// model is asked at least twice.
fn long_text() -> String {
    (1..=30)
        .map(|i| format!("Linha {i} do protocolo."))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A note marked while the cloud translates it: the next piece is not
/// sent, and the person hears why, as a letter held back once the
/// envelope is stamped confidential.
#[test]
fn a_note_marked_while_the_cloud_works_sends_it_nothing_more() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = note(&b, &long_text(), false);
    let heard: Heard = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&heard);
    let marker = Arc::clone(&b);
    let target = id.clone();
    b.use_cloud_maker(move |_| {
        let kept = Arc::clone(&kept);
        let marker = Arc::clone(&marker);
        let target = target.clone();
        Arc::new(model(move |user, sink, _| {
            kept.lock().unwrap().push(user.to_owned());
            // The person marks the note while the first piece is out.
            marker.note_sensitive_set(&target, true).unwrap();
            let _ = sink(&user.to_uppercase());
            Ok(())
        }))
    });
    b.cloud_set_key(KEY.to_owned().into()).unwrap();
    b.cloud_use(true).unwrap();
    let notes = b.notes(None).unwrap().len();

    let err = b.note_translate(&id, "en").unwrap_err();
    assert_eq!(err.code, "sensitive_marked_meanwhile");
    assert_eq!(heard.lock().unwrap().len(), 1, "more went to the cloud");
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(
        b.notes(None).unwrap().len(),
        notes,
        "a translation was made"
    );
}

/// A drawer closed while a guarded answer streams stops it at the next
/// piece: what was not yet shown is not shown.
#[test]
fn a_streaming_answer_stops_when_the_drawer_closes() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    silva_and_coffee(&b);
    let closer = Arc::clone(&b);
    stopped_midway(&b, move || closer.sensitive_lock());
}

/// A close by hand that comes while the sources of a guarded answer are
/// being handed to the window waits until they are handed over: it never
/// lands between the check of the drawer and the handing over.
#[test]
fn a_close_waits_while_the_sources_are_handed_over() {
    close_waits_while_handed(|e| matches!(e, AskEvent::Fontes { .. }));
}

/// The same for a piece of a guarded answer as it is handed over.
#[test]
fn a_close_waits_while_a_piece_is_handed_over() {
    close_waits_while_handed(|e| matches!(e, AskEvent::Texto { .. }));
}

/// Asks about Silva's blood pressure; as the first event `which` picks
/// reaches the window, another thread closes the drawer. The close must
/// still be waiting when the window has the event (it waits for the
/// handing over to end), and once it is done no more of the answer goes
/// out. A close that slipped in between would finish while the window
/// still held the event.
fn close_waits_while_handed(which: fn(&AskEvent) -> bool) {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    silva_and_coffee(&b);
    // Set once the close was asked for; the model waits for the close to
    // end before its next piece, so the order is the same on every run.
    let closing = Arc::new(Mutex::new(false));
    let (closed_tx, closed_rx) = std::sync::mpsc::channel::<()>();
    let closed_rx = Arc::new(Mutex::new(Some(closed_rx)));
    let (asked, wait) = (Arc::clone(&closing), Arc::clone(&closed_rx));
    let after_close = move || {
        if *asked.lock().unwrap()
            && let Some(rx) = wait.lock().unwrap().take()
        {
            let _ = rx.recv_timeout(std::time::Duration::from_secs(30));
        }
    };
    b.use_llm(Arc::new(model(move |_, sink, _| {
        after_close();
        let _ = sink("Silva tem ");
        after_close();
        let _ = sink("180 por 110 [1].");
        Ok(())
    })));
    // Whether the close finished while the window still held the event,
    // and every event handed over after the close was asked for.
    let slipped = Arc::new(Mutex::new(None));
    let after = Arc::new(Mutex::new(Vec::new()));
    let (seen, later, asked) = (
        Arc::clone(&slipped),
        Arc::clone(&after),
        Arc::clone(&closing),
    );
    let closer = Arc::clone(&b);
    b.set_ask_notifier(move |e| {
        if *asked.lock().unwrap() {
            later.lock().unwrap().push(format!("{e:?}"));
            return;
        }
        if !which(&e) {
            return;
        }
        *asked.lock().unwrap() = true;
        let (done, finished) = std::sync::mpsc::channel();
        let (closer, closed_tx) = (Arc::clone(&closer), closed_tx.clone());
        std::thread::spawn(move || {
            closer.sensitive_lock();
            let _ = done.send(());
            let _ = closed_tx.send(());
        });
        // A close that does not wait finishes well within this.
        let slipped_in = finished
            .recv_timeout(std::time::Duration::from_millis(300))
            .is_ok();
        *seen.lock().unwrap() = Some(slipped_in);
    });
    let err = b.ask_in("pressão arterial", None).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    assert_eq!(
        *slipped.lock().unwrap(),
        Some(false),
        "the close slipped in"
    );
    assert!(
        after.lock().unwrap().is_empty(),
        "{:?}",
        after.lock().unwrap()
    );
    assert!(!b.sensitive_open());
}

/// Asks about Silva's blood pressure with a model that streams one piece,
/// runs `between`, then tries the next piece: the answer must be refused
/// as sensitive and the second piece must not go on.
fn stopped_midway(b: &Arc<Backend>, between: impl Fn() + Send + Sync + 'static) {
    let went_on = Arc::new(Mutex::new(None));
    let seen = Arc::clone(&went_on);
    b.use_llm(Arc::new(model(move |_, sink, _| {
        let _ = sink("Silva tem ");
        between();
        *seen.lock().unwrap() = Some(sink("180 por 110 [1].").is_continue());
        Ok(())
    })));
    let err = b.ask_in("pressão arterial", None).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    assert_eq!(*went_on.lock().unwrap(), Some(false), "the answer went on");
}

/// A drawer whose time ran out with no one there to close it, then
/// opened again while the model read a guarded note, keeps the job's
/// result back: it had closed, even if nobody saw it close.
#[test]
fn an_unlock_after_a_silent_expiry_keeps_the_job_back() {
    diagram_refused_while(|closer| {
        // Last used a whole window ago by the wall clock: run out, though
        // nothing has looked at it since.
        let now = IdleClock::now();
        let window = i64::try_from(SENSITIVE_WINDOW.as_millis()).unwrap();
        closer.sensitive_touch_at(IdleClock {
            steady: now.steady,
            wall_ms: now.wall_ms - window - 1_000,
        });
        assert!(!closer.sensitive_open());
        closer.sensitive_unlock(PW).unwrap();
    });
}

/// Asks for the diagram of a guarded record with the drawer open, while
/// the model does `meanwhile` to the drawer before it answers: the
/// diagram is refused. The folder, backend and record, for what the test
/// checks next.
fn diagram_refused_while(
    meanwhile: impl Fn(&Backend) + Send + Sync + 'static,
) -> (tempfile::TempDir, Arc<Backend>, String) {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = note(&b, RECORD, true);
    b.sensitive_unlock(PW).unwrap();
    let closer = Arc::clone(&b);
    b.use_llm(Arc::new(model(move |_, sink, _| {
        meanwhile(&closer);
        let _ = sink(&fenced(FLOW));
        Ok(())
    })));
    assert_eq!(
        b.note_diagram(&secret).unwrap_err().code,
        "sensitive_locked"
    );
    (tmp, b, secret)
}

/// A translation lands in the folder the note was in when it was read.
/// The note moved meanwhile into a marked folder, or its own mark came
/// off after it was read guarded: either way the translation is marked.
#[test]
fn a_translation_follows_the_guard_its_note_had_or_has() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let folder = b.create_folder("Pacientes", None).unwrap();
    b.folder_sensitive_set(&folder.id, true).unwrap();
    let moved = note(&b, "Consulta de Silva\nVoltar em março", false);
    b.sensitive_unlock(PW).unwrap();
    let mover = Arc::clone(&b);
    let (target, into) = (moved.clone(), folder.id);
    b.use_llm(Arc::new(model(move |user, sink, _| {
        mover.move_note(&target, Some(&into)).unwrap();
        let _ = sink(&user.to_uppercase());
        Ok(())
    })));
    let out = b.note_translate(&moved, "en").unwrap();
    let made = b.read_note(&out.note_id).unwrap();
    assert!(made.note.folder_id.is_none(), "{:?}", made.note);
    assert!(
        made.note.sensitive,
        "the translation of a note now guarded is open"
    );

    let unmarked = note(&b, "Consulta de Costa\nVoltar em abril", true);
    unmarking_translator(&b, &unmarked);
    let out = b.note_translate(&unmarked, "en").unwrap();
    let made = b.read_note(&out.note_id).unwrap();
    assert!(made.note.sensitive, "a translation read guarded is open");
}

/// An answer that found nothing woke no model, so it read none of the
/// earlier turns: a guarded note behind them does not hold it.
#[test]
fn an_answer_that_found_nothing_inherits_no_guard() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (secret, first) = silva_asked(&b);
    // Nothing left to find: every note in the bin.
    let all: Vec<String> = b.notes(None).unwrap().into_iter().map(|n| n.id).collect();
    for id in &all {
        b.trash_note(id).unwrap();
    }
    b.use_llm(Arc::new(common::never()));
    let second = b.ask_in("e amanhã?", Some(&first.conversation)).unwrap();
    assert!(second.answer.sources.is_empty());
    for id in &all {
        b.restore_note(id).unwrap();
    }
    assert!(b.read_note(&secret).is_ok());

    b.sensitive_lock();
    let shown = b.ask_conversation(&first.conversation).unwrap();
    assert!(shown[1].held, "{shown:?}");
    assert!(
        !shown[3].held,
        "an answer that read nothing is held: {shown:?}"
    );
}

/// What a job on an open note gave while the model marked that note as
/// it answered `reply`: the guard the note has at the end is the one that
/// counts. `make` makes the note; `open` leaves the drawer open.
fn marked_while_read<T>(
    open: bool,
    reply: String,
    make: impl Fn(&Backend) -> String,
    job: impl Fn(&Arc<Backend>, &str) -> quark_notes_desktop::backend::CmdResult<T>,
) -> Result<T, &'static str> {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = make(&b);
    if open {
        b.sensitive_unlock(PW).unwrap();
    }
    let marker = Arc::clone(&b);
    let target = id.clone();
    b.use_llm(Arc::new(model(move |_, sink, _| {
        marker.note_sensitive_set(&target, true).unwrap();
        let _ = sink(&reply);
        Ok(())
    })));
    job(&b, &id).map_err(|e| e.code)
}

/// A note marked while a model writes from it is held as it now is: with
/// the drawer closed, the diagram, the tool's text and the board's moves
/// are all refused; with it open, they come back.
#[test]
fn a_note_marked_while_the_model_writes_holds_what_it_wrote() {
    let record = |b: &Backend| note(b, RECORD, false);
    for open in [false, true] {
        let diagram = marked_while_read(open, fenced(FLOW), record, Backend::note_diagram);
        let tool = marked_while_read(open, "Silva volta.".into(), record, |b, id| {
            b.note_tool(id, "summary", None)
        });
        let arrange = marked_while_read(open, "connect 1 2".into(), board, |b, id| {
            b.board_arrange(id, &shapes(), "ligue")
        });
        if open {
            assert_eq!(diagram.unwrap().mermaid, FLOW);
            assert_eq!(tool.unwrap().text, "Silva volta.");
            assert_eq!(arrange.unwrap().actions, "connect 1 2");
        } else {
            assert_eq!(diagram.err(), Some("sensitive_locked"));
            assert_eq!(tool.err(), Some("sensitive_locked"));
            assert_eq!(arrange.err(), Some("sensitive_locked"));
        }
    }
}

/// An answer from an open note that is marked while the answer streams,
/// with the drawer closed, stops at the next piece and is not kept.
#[test]
fn a_streaming_answer_stops_when_its_note_is_marked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = note(&b, "Pressão arterial de Silva: 180 por 110.", false);
    indexed(&b);
    assert!(!b.sensitive_open());
    let marker = Arc::clone(&b);
    stopped_midway(&b, move || {
        marker.note_sensitive_set(&id, true).unwrap();
    });
    assert!(b.ask_conversations().unwrap().is_empty(), "it was kept");
}

/// A note with its own mark, in a marked folder, read for a translation
/// while the model takes its own mark off: the translation keeps a mark
/// of its own, so unmarking the folder later leaves it guarded.
#[test]
fn a_translation_keeps_the_own_mark_its_note_had() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let folder = b.create_folder("Pacientes", None).unwrap();
    let id = note(&b, "Consulta de Silva\nVoltar em março", true);
    b.move_note(&id, Some(&folder.id)).unwrap();
    b.folder_sensitive_set(&folder.id, true).unwrap();
    b.sensitive_unlock(PW).unwrap();
    unmarking_translator(&b, &id);
    let out = b.note_translate(&id, "en").unwrap();
    b.folder_sensitive_set(&folder.id, false).unwrap();
    let made = b.read_note(&out.note_id).unwrap();
    assert!(made.note.sensitive, "the translation lost its note's mark");
    assert!(made.note.guarded, "{:?}", made.note);
}

/// A model that takes the mark off `target` while it translates, then
/// answers with the text in capitals.
fn unmarking_translator(b: &Arc<Backend>, target: &str) {
    let unmarker = Arc::clone(b);
    let target = target.to_string();
    b.use_llm(Arc::new(model(move |user, sink, _| {
        unmarker.note_sensitive_set(&target, false).unwrap();
        let _ = sink(&user.to_uppercase());
        Ok(())
    })));
}
