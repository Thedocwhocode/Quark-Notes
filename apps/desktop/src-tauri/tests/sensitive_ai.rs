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

/// A guarded note on Silva's blood pressure and an open one on coffee,
/// both indexed, with the drawer left open: the guarded note's id.
fn silva_and_coffee(b: &Backend) -> String {
    let secret = note(b, "Pressão arterial de Silva: 180 por 110.", true);
    note(b, "Café: duas xícaras por dia.", false);
    indexed(b);
    b.sensitive_unlock(PW).unwrap();
    secret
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
    let secret = silva_and_coffee(&b);
    b.use_llm(Arc::new(ScriptedLlm::new("Silva tem 180 por 110 [1].")));
    let first = b.ask_in("pressão arterial", None).unwrap();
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
    cloud_on(&b, "Uma xícara de chá verde [1].");
    let second = b
        .ask_in("e o chá verde à noite?", Some(&first.conversation))
        .unwrap();
    assert!(
        second.answer.sources.iter().all(|s| s.note_id != cafe),
        "{:?}",
        second.answer.sources
    );
    assert!(second.answer.sources.iter().any(|s| s.note_id == cha));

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
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let article = common::reference_note(&b, "trial.pdf", &common::pages_pdf(TRIAL));
    let matrix = matrix_of(&b, &article);
    let marker = Arc::clone(&b);
    b.use_llm(Arc::new(model(move |_, sink, _| {
        marker.note_sensitive_set(&article, true).unwrap();
        marker.sensitive_lock();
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
