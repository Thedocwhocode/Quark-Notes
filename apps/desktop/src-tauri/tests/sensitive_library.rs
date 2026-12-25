//! Notes marked sensitive in the reference library (phase 20, deliverable
//! 8b2b): a guarded article's record, its matrix and screening rows, and
//! the citations that name it show only the note's title while the drawer
//! is closed; an export leaves them out until the person says to put them
//! in, which needs the drawer open; and citing it by DOI or PMID waits for
//! the drawer rather than looking the work up online.

mod common;

use std::path::Path;

use common::{PW, backend, finder, only_file};
use quark_notes_desktop::backend::Backend;

/// Two articles in CSL-JSON: Lima's is the one each test marks.
const LIBRARY: &str = r#"[
  {"id": "lima2023", "type": "article-journal", "title": "Dieta e pressão",
   "author": [{"family": "Lima", "given": "Ana"}], "container-title": "Revista",
   "issued": {"date-parts": [[2023]]}, "DOI": "10.5555/lima", "PMID": "4242"},
  {"id": "rocha2025", "type": "article-journal", "title": "Sono e humor",
   "author": [{"family": "Rocha", "given": "Bia"}], "container-title": "Revista",
   "issued": {"date-parts": [[2025]]}, "DOI": "10.5555/rocha"}
]"#;

/// A vault holding [`LIBRARY`] with Lima's note marked sensitive and the
/// drawer closed: Lima's note id, then Rocha's.
fn library(dir: &Path) -> (std::sync::Arc<Backend>, String, String) {
    let b = backend(dir);
    let report = b.import_references(None, LIBRARY).unwrap();
    let id = |title: &str| {
        report
            .added
            .iter()
            .find(|n| n.title.contains(title))
            .unwrap_or_else(|| panic!("{title} not imported"))
            .id
            .clone()
    };
    let (lima, rocha) = (id("Dieta"), id("Sono"));
    b.note_sensitive_set(&lima, true).unwrap();
    assert!(!b.sensitive_open());
    (b, lima, rocha)
}

/// A matrix with one column and a row for each of Lima and Rocha, each
/// with a cell the person wrote.
fn matrix(b: &Backend, lima: &str, rocha: &str) -> String {
    let id = b.create_note(None, "matrix").unwrap().id;
    let ops: Vec<qn_core::MatrixOp> = serde_json::from_value(serde_json::json!([
        {"op": "setTitle", "title": "Revisão"},
        {"op": "addColumn", "id": "pop", "name": "Amostra"},
        {"op": "addRow", "id": "r1", "note": lima},
        {"op": "addRow", "id": "r2", "note": rocha},
        {"op": "setCell", "row": "r1", "col": "pop", "text": "84 hipertensos"},
        {"op": "setCell", "row": "r2", "col": "pop", "text": "60 estudantes"},
    ]))
    .unwrap();
    b.matrix_apply(&id, ops).unwrap();
    id
}

/// Export headings of type `T`, each its own field's name in capitals:
/// the tests here look at what the rows hold, not at the headings.
fn labels<T: serde::de::DeserializeOwned>(fields: &[&str]) -> T {
    let named: serde_json::Map<String, serde_json::Value> = fields
        .iter()
        .map(|f| ((*f).to_owned(), f.to_uppercase().into()))
        .collect();
    serde_json::from_value(named.into()).unwrap()
}

/// The matrix headings.
fn matrix_labels() -> qn_core::MatrixLabels {
    labels(&["article", "key", "year", "doi", "page", "quote", "none"])
}

/// The screening headings.
fn screening_labels() -> qn_core::ScreeningLabels {
    labels(&[
        "article",
        "key",
        "year",
        "doi",
        "sources",
        "duplicate",
        "titleAbstract",
        "fullText",
        "reason",
        "include",
        "exclude",
        "maybe",
        "missing",
        "conflict",
        "pending",
        "yes",
    ])
}

#[test]
fn a_guarded_reference_is_listed_by_its_title_alone_while_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, lima, rocha) = library(tmp.path());
    let row = |rows: &[quark_notes_desktop::ask::LibraryRow], id: &str| {
        rows.iter().find(|r| r.note.id == id).cloned().unwrap()
    };

    let closed = b.library_list_as(None, false).unwrap();
    let held = row(&closed, &lima);
    assert!(held.held);
    assert_eq!(held.reference.title, held.note.title);
    assert!(held.reference.doi.is_empty() && held.reference.authors.is_empty());
    assert_eq!(held.reference.year, None);
    let whole = row(&closed, &rocha);
    assert!(!whole.held);
    assert_eq!(whole.reference.doi, "10.5555/rocha");

    b.sensitive_unlock(PW).unwrap();
    let open = row(&b.library_list_as(None, false).unwrap(), &lima);
    assert!(!open.held);
    assert_eq!(open.reference.doi, "10.5555/lima");
    // The window still shows the drawer closed: read as closed.
    assert!(row(&b.library_list_as(None, true).unwrap(), &lima).held);
}

#[test]
fn a_guarded_work_is_cited_by_its_doi_only_while_open_and_never_looked_up() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, lima, _) = library(tmp.path());
    let asked = finder(&b, Ok(qn_cite::Reference::default()));

    for (kind, id) in [("doi", "10.5555/lima"), ("pmid", "4242")] {
        let err = b.reference_find_id(kind, id).unwrap_err();
        assert_eq!(err.code, "sensitive_locked", "{kind}");
        let service = if kind == "doi" { "crossref" } else { "pubmed" };
        let err = b.reference_cite_id(kind, id, service).unwrap_err();
        assert_eq!(err.code, "sensitive_locked", "{kind}");
    }
    assert!(asked.lock().unwrap().is_empty(), "nothing was looked up");
    // An unmarked work is found as before.
    assert!(
        b.reference_find_id("doi", "10.5555/rocha")
            .unwrap()
            .is_some()
    );

    b.sensitive_unlock(PW).unwrap();
    let found = b.reference_find_id("doi", "10.5555/lima").unwrap().unwrap();
    assert_eq!(
        (found.note_id.as_str(), found.added),
        (lima.as_str(), false)
    );
    let cited = b.reference_cite_id("pmid", "4242", "pubmed").unwrap();
    assert_eq!(cited.note_id, lima);
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn an_exported_library_leaves_a_guarded_record_out_until_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, lima, _) = library(tmp.path());

    let out = b.export_references(None, "bibtex", false).unwrap();
    assert_eq!(out.left_out, 1);
    assert!(!out.text.contains("lima") && !out.text.contains("Dieta"));
    assert!(out.text.contains("rocha2025"));
    // Putting it in needs the drawer open.
    assert_eq!(
        b.export_references(None, "bibtex", true).unwrap_err().code,
        "sensitive_locked"
    );

    b.sensitive_unlock(PW).unwrap();
    // Open, a plain export still leaves it out: only the yes puts it in.
    assert_eq!(b.export_references(None, "ris", false).unwrap().left_out, 1);
    let out = b.export_references(None, "bibtex", true).unwrap();
    assert_eq!(out.left_out, 0);
    assert!(out.text.contains("lima2023") && out.text.contains("rocha2025"));
    // Only the guarded record that went out is in the diary, once, after
    // the opening; the plain exports wrote nothing (phase 20, 8c).
    let lines = b.access_log(None, 10).unwrap();
    let seen: Vec<_> = lines
        .iter()
        .map(|l| (l.action.as_str(), l.target.as_str(), l.detail.as_str()))
        .collect();
    assert_eq!(
        seen,
        [("export", lima.as_str(), "references"), ("drawer", "", "")]
    );
}

#[test]
fn a_matrix_row_of_a_guarded_article_is_held_and_saved_only_when_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, lima, rocha) = library(tmp.path());
    let id = matrix(&b, &lima, &rocha);

    let view = b.matrix_read_as(&id, false).unwrap();
    let held = view.rows.iter().find(|r| r.note == lima).unwrap();
    assert!(held.article.held && held.article.guarded);
    assert!(held.article.doi.is_empty() && held.article.key.is_empty());
    assert!(held.cells.is_empty());
    let whole = view.rows.iter().find(|r| r.note == rocha).unwrap();
    assert!(!whole.article.held && !whole.cells.is_empty());

    let out = tmp.path().join("fora");
    std::fs::create_dir(&out).unwrap();
    let labels = matrix_labels();
    let saved = b
        .matrix_save(&out, &id, qn_core::MatrixFormat::Csv, &labels, false)
        .unwrap();
    assert_eq!(saved.left_out, 1);
    let csv = only_file(&out);
    assert!(!csv.contains("84 hipertensos") && !csv.contains("lima2023"));
    assert!(csv.contains("60 estudantes"));
    assert_eq!(
        b.matrix_save(&out, &id, qn_core::MatrixFormat::Csv, &labels, true)
            .unwrap_err()
            .code,
        "sensitive_locked"
    );

    b.sensitive_unlock(PW).unwrap();
    let open = b.matrix_read_as(&id, false).unwrap();
    assert!(
        open.rows
            .iter()
            .all(|r| !r.article.held && !r.cells.is_empty())
    );
    assert!(
        b.matrix_read_as(&id, true)
            .unwrap()
            .rows
            .iter()
            .any(|r| r.article.held)
    );
    let all = tmp.path().join("tudo");
    std::fs::create_dir(&all).unwrap();
    let saved = b
        .matrix_save(&all, &id, qn_core::MatrixFormat::Csv, &labels, true)
        .unwrap();
    assert_eq!(saved.left_out, 0);
    assert!(only_file(&all).contains("84 hipertensos"));
}

#[test]
fn a_screening_names_a_guarded_article_by_its_title_until_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = b.create_note(None, "screening").unwrap().id;
    let ris = "TY  - JOUR\nTI  - Dieta e pressão\nAU  - Lima, Ana\nPY  - 2023\nDO  - 10.5555/lima\nAB  - Resumo da Lima.\nER  - \n\n\
               TY  - JOUR\nTI  - Sono e humor\nAB  - Resumo da Rocha.\nAU  - Rocha, Bia\nPY  - 2025\nDO  - 10.5555/rocha\nER  - \n\n";
    b.screening_import(&id, "PubMed", "", ris).unwrap();
    let records = b.screening_read(&id).unwrap().records;
    let lima = records
        .iter()
        .find(|r| r.article.doi == "10.5555/lima")
        .unwrap()
        .note
        .clone();
    b.note_sensitive_set(&lima, true).unwrap();

    let view = b.screening_read_as(&id, false).unwrap();
    let held = view.records.iter().find(|r| r.note == lima).unwrap();
    assert!(held.article.held && held.article.doi.is_empty());
    assert_eq!(held.article.title, "Dieta e pressão");
    let ids: Vec<String> = view.records.iter().map(|r| r.id.clone()).collect();
    let abstracts = |shut| -> Vec<String> {
        let got = b.screening_abstracts(&id, &ids, shut).unwrap();
        got.into_values().collect()
    };
    assert_eq!(abstracts(false), ["Resumo da Rocha."]);

    let out = tmp.path().join("fora");
    std::fs::create_dir(&out).unwrap();
    let labels = screening_labels();
    let saved = b.screening_save_csv(&out, &id, &labels, false).unwrap();
    assert_eq!(saved.left_out, 1);
    let csv = only_file(&out);
    assert!(!csv.contains("10.5555/lima") && csv.contains("10.5555/rocha"));
    assert_eq!(
        b.screening_save_csv(&out, &id, &labels, true)
            .unwrap_err()
            .code,
        "sensitive_locked"
    );

    b.sensitive_unlock(PW).unwrap();
    assert!(
        b.screening_read_as(&id, false)
            .unwrap()
            .records
            .iter()
            .all(|r| !r.article.held)
    );
    // Its text on screen is an opening of the article: one line in the
    // diary for each time the drawer opens, none for the title in the list.
    let opened = || {
        let lines = b.access_log(None, 50).unwrap();
        lines
            .iter()
            .filter(|l| l.action == "open" && l.target == lima)
            .count()
    };
    // The window shows the drawer closed: held back, and nothing to write.
    assert_eq!(abstracts(true), ["Resumo da Rocha."]);
    assert_eq!(opened(), 0);
    assert_eq!(abstracts(false).len(), 2);
    assert_eq!(opened(), 1);
    assert_eq!(abstracts(false).len(), 2);
    assert_eq!(opened(), 1, "one line for each opening of the drawer");
    let all = tmp.path().join("tudo");
    std::fs::create_dir(&all).unwrap();
    let saved = b.screening_save_csv(&all, &id, &labels, true).unwrap();
    assert_eq!(saved.left_out, 0);
    assert!(only_file(&all).contains("10.5555/lima"));
}

#[test]
fn a_citation_check_counts_a_guarded_work_without_naming_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, _, _) = library(tmp.path());
    let text = "Como mostram .cite {lima2023} e .cite {rocha2025}.";

    let check = b.check_citations(text, None, false).unwrap();
    assert_eq!(check.held, 1);
    assert!(
        check.unknown.is_empty(),
        "a guarded key still counts as known"
    );
    let listed = format!("{:?}", check);
    assert!(
        !listed.contains("lima") && !listed.contains("Dieta"),
        "{listed}"
    );

    b.sensitive_unlock(PW).unwrap();
    let check = b.check_citations(text, None, false).unwrap();
    assert_eq!(check.held, 0);
    assert!(format!("{check:?}").contains("lima2023"));
    assert_eq!(b.check_citations(text, None, true).unwrap().held, 1);
}

#[test]
fn a_guarded_article_s_summary_waits_for_the_drawer() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, lima, rocha) = library(tmp.path());
    let correct = |id: &str| {
        b.summary_correct(id, "population", "Adultos")
            .unwrap_err()
            .code
    };

    // Closed: refused before the summary is looked for.
    assert_eq!(correct(&lima), "sensitive_locked");
    // An unmarked article answers as before.
    assert_eq!(correct(&rocha), "summary_none");
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(correct(&lima), "summary_none");
}
