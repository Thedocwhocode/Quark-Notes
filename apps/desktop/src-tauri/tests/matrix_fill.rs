//! The extraction matrix filled by the model through the window's commands
//! (phase 16, deliverable 2b): the model reads the first pages of the PDF
//! of a row's article and answers each empty cell; only answers whose
//! excerpt is printed on the page they cite are kept, under whatever the
//! person wrote. A scripted model stands in for llama-server.

mod common;

use std::sync::Arc;

use common::{backend, held, never, pages_pdf, reference_note};
use qn_ask::{ScriptedLlm, ScriptedReplies};
use qn_core::MatrixOp;
use quark_notes_desktop::ask::MatrixFilled;
use quark_notes_desktop::backend::{Backend, Msg};

const PAGE_1: &[&str] = &[
    "Statins after stroke: a randomised trial",
    "We enrolled 240 adults after ischaemic stroke in four hospitals.",
    "Patients received atorvastatin 80 mg daily or placebo.",
];
const PAGE_2: &[&str] = &[
    "Results",
    "Recurrent stroke at 12 months occurred in 8.1% versus 11.6%.",
];

/// The model's answer for the two empty cells: the sample, backed up by
/// page 1, and an intervention whose excerpt no page prints.
const ANSWER: &str = r#"{
  "v1": {"text": "240 adults after ischaemic stroke", "page": 1,
         "quote": "We enrolled 240 adults after ischaemic stroke"},
  "v2": {"text": "Simvastatin 40 mg", "page": 1,
         "quote": "Patients received simvastatin 40 mg daily"}
}"#;

/// The trial's article: a reference note with its two-page PDF.
fn article(b: &Backend) -> String {
    reference_note(b, "statins_trial.pdf", &pages_pdf(&[PAGE_1, PAGE_2]))
}

/// A vault with the trial's article and a matrix for it. Returns the
/// vault's folder (kept while the test runs), the backend, the article's
/// note and the matrix's id.
fn vault() -> (tempfile::TempDir, Arc<Backend>, String, String) {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let note = article(&b);
    let id = matrix(&b, &note);
    (tmp, b, note, id)
}

/// Starts filling row "r1" of matrix `id` on another thread, with a model
/// that holds the job once it is asked, until the test sends on the
/// returned "go"; returns once the model has been asked.
fn fill_held(
    b: &Arc<Backend>,
    id: &str,
) -> (
    std::thread::JoinHandle<Result<MatrixFilled, Msg>>,
    std::sync::mpsc::Sender<()>,
) {
    let (go, wait) = std::sync::mpsc::channel();
    let (started, asked) = std::sync::mpsc::channel();
    b.use_llm(Arc::new(held(wait, started, ANSWER)));
    let filling = {
        let b = Arc::clone(b);
        let id = id.to_owned();
        std::thread::spawn(move || b.matrix_fill_as(&id, "r1", None))
    };
    asked.recv().unwrap();
    (filling, go)
}

/// A matrix with three variables and one row, for `note`, whose outcome
/// the person already wrote. Returns the matrix's id.
fn matrix(b: &Backend, note: &str) -> String {
    let id = b.create_note(None, "matrix").unwrap().id;
    let ops: Vec<MatrixOp> = serde_json::from_value(serde_json::json!([
        {"op": "addColumn", "id": "pop", "name": "Sample", "ask": "who took part"},
        {"op": "addColumn", "id": "int", "name": "Intervention", "after": "pop"},
        {"op": "addColumn", "id": "out", "name": "Outcome", "after": "int"},
        {"op": "addRow", "id": "r1", "note": note},
        {"op": "setCell", "row": "r1", "col": "out", "text": "Recurrent stroke",
         "page": 2, "quote": "Recurrent stroke at 12 months"},
    ]))
    .unwrap();
    b.matrix_apply(&id, ops).unwrap();
    id
}

#[test]
fn the_model_fills_the_empty_cells_and_only_what_the_page_prints_is_kept() {
    let (_tmp, b, _, id) = vault();

    let llm = ScriptedReplies::new(&[ANSWER]);
    let asked = Arc::clone(&llm.asked);
    b.use_llm(Arc::new(llm));
    let out = b.matrix_fill_as(&id, "r1", None).unwrap();

    assert_eq!(out.summary.id, id);
    assert_eq!(out.asked, 2);
    assert_eq!(out.found, ["pop"]);
    assert_eq!(out.dropped, ["int"]);
    assert!(out.failed.is_empty());
    // Only the empty cells were asked, the outcome the person wrote was not.
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].1.contains("\"Sample\", asking \"who took part\""));
    assert!(asked[0].1.contains("\"v2\": \"Intervention\""));
    assert!(!asked[0].1.contains("\"Outcome\""));

    let view = b.matrix_read(&id).unwrap();
    let cells = &view.rows[0].cells;
    let pop = &cells["pop"];
    assert_eq!(pop.text, "240 adults after ischaemic stroke");
    assert_eq!(pop.page, Some(1));
    assert!(!pop.by_person && pop.has_reading);
    // What the page did not print stays empty, never a guess.
    assert!(!cells.contains_key("int"));
    assert!(cells["out"].by_person && !cells["out"].has_reading);

    // The row is full now: there is nothing left to ask.
    b.use_llm(Arc::new(never()));
    let silent = serde_json::json!([{"op": "setCell", "row": "r1", "col": "int", "text": ""}]);
    b.matrix_apply(&id, serde_json::from_value(silent).unwrap())
        .unwrap();
    assert_eq!(
        b.matrix_fill_as(&id, "r1", None).unwrap_err().code,
        "matrix_fill_full"
    );
}

#[test]
fn what_is_missing_is_said_before_the_model_is_asked() {
    let (_tmp, b, note, id) = vault();
    b.use_llm(Arc::new(never()));
    assert_eq!(
        b.matrix_fill_as(&id, "nope", None).unwrap_err().code,
        "matrix_row_gone"
    );

    // An article imported from a reference list, with no PDF attached.
    let imported = b
        .import_references(
            None,
            r#"[{"id": "lima2020", "type": "article-journal",
                 "title": "Aspirin after stroke", "issued": {"date-parts": [[2020]]}}]"#,
        )
        .unwrap();
    let no_pdf = matrix(&b, &imported.added[0].id);
    assert_eq!(
        b.matrix_fill_as(&no_pdf, "r1", None).unwrap_err().code,
        "matrix_no_pdf"
    );

    let scan = reference_note(&b, "scan.pdf", &pages_pdf(&[&[]]));
    let of_scan = matrix(&b, &scan);
    assert_eq!(
        b.matrix_fill_as(&of_scan, "r1", None).unwrap_err().code,
        "matrix_no_text"
    );

    b.trash_note(&note).unwrap();
    assert_eq!(
        b.matrix_fill_as(&id, "r1", None).unwrap_err().code,
        "matrix_article_missing"
    );
    b.trash_note(&id).unwrap();
    assert_eq!(
        b.matrix_fill_as(&id, "r1", None).unwrap_err().code,
        "tools_in_trash"
    );
}

#[test]
fn a_reply_that_cannot_be_read_twice_writes_nothing() {
    let (_tmp, b, _, id) = vault();
    b.use_llm(Arc::new(ScriptedLlm::new("The sample was 240 adults.")));
    assert_eq!(
        b.matrix_fill_as(&id, "r1", None).unwrap_err().code,
        "matrix_fill_failed"
    );
    let view = b.matrix_read(&id).unwrap();
    assert_eq!(view.rows[0].cells.len(), 1);
}

#[test]
fn a_fill_holds_the_model_and_a_row_removed_meanwhile_keeps_nothing() {
    let (_tmp, b, note, id) = vault();
    let (filling, go) = fill_held(&b, &id);
    assert_eq!(
        b.summary_make_as(&note, Some("picot"), None)
            .unwrap_err()
            .code,
        "model_busy_filling"
    );
    let remove = serde_json::from_value(serde_json::json!([{"op": "removeRow", "id": "r1"}]));
    b.matrix_apply(&id, remove.unwrap()).unwrap();
    go.send(()).unwrap();
    assert_eq!(filling.join().unwrap().unwrap_err().code, "matrix_row_gone");
    assert!(b.matrix_read(&id).unwrap().rows.is_empty());
}

#[test]
fn a_variable_asked_another_way_while_the_model_read_keeps_no_answer() {
    let (_tmp, b, _, id) = vault();
    // The sample's answer is backed up by page 1; the intervention's is not.
    let (filling, go) = fill_held(&b, &id);
    // The person now asks the sample's column something else: the model
    // answered the old question, so its answer does not fit.
    let reask =
        serde_json::json!([{"op": "setColumn", "id": "pop", "ask": "how many were excluded"}]);
    b.matrix_apply(&id, serde_json::from_value(reask).unwrap())
        .unwrap();
    go.send(()).unwrap();
    let out = filling.join().unwrap().unwrap();
    assert!(out.found.is_empty(), "{:?}", out.found);
    let view = b.matrix_read(&id).unwrap();
    assert!(!view.rows[0].cells.contains_key("pop"));
}

/// A reading from a guarded article's pages makes the matrix as guarded
/// as the article (phase 20, 8b2b): the cell holds words of the PDF, and an
/// unmarked matrix would show them with the drawer closed.
#[test]
fn a_reading_from_a_guarded_article_marks_the_matrix() {
    let (_tmp, b, note, id) = vault();
    b.note_sensitive_set(&note, true).unwrap();
    b.sensitive_unlock(common::PW).unwrap();
    b.use_llm(Arc::new(ScriptedReplies::new(&[ANSWER])));
    let out = b.matrix_fill_as(&id, "r1", None).unwrap();
    assert_eq!(out.found, ["pop"]);
    let summary = summary_of(&b, &id);
    assert!(summary.sensitive && summary.guarded);

    // Closed, the row's article and its cells are held back.
    b.sensitive_lock();
    assert_eq!(b.matrix_read(&id).unwrap_err().code, "sensitive_locked");
}

/// A fill that found nothing on a guarded article's pages wrote nothing,
/// so the matrix keeps no mark it did not have.
#[test]
fn a_reading_that_kept_nothing_leaves_the_matrix_unmarked() {
    let (_tmp, b, note, id) = vault();
    b.note_sensitive_set(&note, true).unwrap();
    b.sensitive_unlock(common::PW).unwrap();
    b.use_llm(Arc::new(ScriptedReplies::new(&[
        r#"{"v2": {"text": "x", "page": 1, "quote": "nada disso"}}"#,
    ])));
    let out = b.matrix_fill_as(&id, "r1", None).unwrap();
    assert!(out.found.is_empty());
    let summary = summary_of(&b, &id);
    assert!(!summary.sensitive);
}

/// A PDF removed while the model reads it asks for the drawer, as its
/// article might have been guarded, but an unmarked article passes no mark
/// to the matrix: only the article says whether it is guarded.
#[test]
fn a_pdf_removed_meanwhile_marks_nothing() {
    let (_tmp, b, note, id) = vault();
    b.sensitive_unlock(common::PW).unwrap();
    let pdf = b.attachments(&note).unwrap()[0].id.clone();
    let (filling, go) = fill_held(&b, &id);
    b.remove_attachment(&pdf).unwrap();
    go.send(()).unwrap();
    let _ = filling.join().unwrap();
    let summary = summary_of(&b, &id);
    assert!(!summary.sensitive && !summary.guarded);
}

/// A reading taken from a guarded PDF keeps its mark even when the
/// article's own mark comes off while the model reads: the words it holds
/// were the guarded article's.
#[test]
fn a_reading_from_a_pdf_guarded_when_read_marks_the_matrix() {
    let (_tmp, b, note, id) = vault();
    fill_while_unmarked(&b, note, &id);
    let summary = summary_of(&b, &id);
    assert!(summary.sensitive);
}

/// A matrix guarded by its folder alone still takes a mark of its own when
/// the article whose PDF the model read was guarded then and is guarded by
/// nothing now: unmarking the folder must not bare the readings.
#[test]
fn a_folder_guarded_matrix_keeps_a_mark_for_an_article_unmarked_while_read() {
    let (_tmp, b, note, id) = vault();
    let folder = b.create_folder("Pacientes", None).unwrap();
    b.folder_sensitive_set(&folder.id, true).unwrap();
    b.move_note(&id, Some(&folder.id)).unwrap();
    fill_while_unmarked(&b, note, &id);
    assert!(summary_of(&b, &id).sensitive);
}

/// Marks article `note`, opens the drawer and fills row "r1" of matrix `id`
/// with a model that takes the article's mark off while it reads.
fn fill_while_unmarked(b: &Arc<Backend>, note: String, id: &str) {
    b.note_sensitive_set(&note, true).unwrap();
    b.sensitive_unlock(common::PW).unwrap();
    let marker = Arc::clone(b);
    b.use_llm(Arc::new(common::model(move |_, sink, _| {
        marker.note_sensitive_set(&note, false).unwrap();
        let _ = sink(ANSWER);
        Ok(())
    })));
    let out = b.matrix_fill_as(id, "r1", None).unwrap();
    assert_eq!(out.found, ["pop"]);
}

/// Note `id` as the note list shows it: its marks.
fn summary_of(b: &Backend, id: &str) -> qn_core::NoteSummary {
    b.notes(None)
        .unwrap()
        .into_iter()
        .find(|n| n.id == id)
        .unwrap()
}
