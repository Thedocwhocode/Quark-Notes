//! The extraction matrix (phase 16, deliverable 2): rows for the library's
//! articles only, cells with their page and words, kept across a restart,
//! merged when two devices fill different cells, and exported to CSV and
//! to a spreadsheet.

mod common;

use common::{PW, fresh};
use qn_core::*;
use serde_json::{Value, json};

/// Changes read from JSON, the way the app sends them.
fn changes(v: Value) -> Vec<MatrixOp> {
    serde_json::from_value(v).unwrap()
}

/// Two invented articles, imported into the library.
const BIB: &str = r#"@article{lima2023,
  title = {Caminhada e glicemia em adultos},
  author = {Lima, Clara},
  journal = {Revista Inventada},
  year = {2023},
  doi = {10.1000/abc}
}
@article{rocha2025,
  title = {Sono e pressão arterial},
  author = {Rocha, Davi},
  journal = {Revista Inventada},
  year = {2025}
}"#;

/// A matrix "Revisão" with two variables and both articles, one cell filled.
fn review(ws: &mut Workspace) -> (String, Vec<String>) {
    let report = ws.import_references(None, BIB).unwrap();
    let ids: Vec<String> = report.added.into_iter().map(|n| n.id).collect();
    let id = ws.create_note(None, NoteKind::Matrix).unwrap().id;
    ws.matrix_apply(
        &id,
        &changes(json!([
            {"op": "setTitle", "title": "Revisão"},
            {"op": "addColumn", "id": "amostra", "name": "Amostra",
             "ask": "Quem foi estudado e quantos"},
            {"op": "addColumn", "id": "desfecho", "name": "Desfecho", "after": "amostra"},
            {"op": "addRow", "id": "r1", "note": ids[0]},
            {"op": "addRow", "id": "r2", "note": ids[1], "after": "r1"},
            {"op": "setCell", "row": "r1", "col": "amostra", "text": "84 adultos",
             "page": 2, "quote": "foram incluídos 84 adultos"},
        ])),
    )
    .unwrap();
    (id, ids)
}

#[test]
fn a_matrix_names_its_articles_and_is_kept_across_a_restart() {
    let (dir, mut ws) = fresh();
    let (id, ids) = review(&mut ws);
    let s = &ws.notes(None).unwrap()[0];
    assert_eq!((s.title.as_str(), s.kind), ("Revisão", "matrix"));
    assert_eq!(s.excerpt, "Amostra · Desfecho");
    // The cells are searched like any note's text.
    assert!(
        ws.search("adultos")
            .unwrap()
            .iter()
            .any(|h| h.note.id == id)
    );
    drop(ws);
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    let v = ws.matrix_read(&id).unwrap();
    assert_eq!(v.columns[0].ask, "Quem foi estudado e quantos");
    let a = &v.rows[0].article;
    assert_eq!(a.title, "Caminhada e glicemia em adultos");
    assert_eq!(
        (a.key.as_str(), a.year, a.doi.as_str()),
        ("lima2023", Some(2023), "10.1000/abc")
    );
    let cell = &v.rows[0].cells["amostra"];
    assert_eq!(
        (cell.page, cell.quote.as_str()),
        (Some(2), "foram incluídos 84 adultos")
    );
    // An article sent to the trash stays in its row, marked missing.
    ws.trash_note(&ids[1]).unwrap();
    assert!(ws.matrix_read(&id).unwrap().rows[1].article.missing);
}

#[test]
fn only_articles_of_the_library_get_a_row() {
    let (_d, mut ws) = fresh();
    let (id, ids) = review(&mut ws);
    let before = ws.matrix_read(&id).unwrap();
    let plain = ws.create_note(None, NoteKind::Doc).unwrap().id;
    let table = ws.create_note(None, NoteKind::Table).unwrap().id;
    for note in [plain.as_str(), table.as_str(), "no-such-note"] {
        let batch = changes(json!([
            {"op": "setTitle", "title": "Outra"},
            {"op": "addRow", "id": "r9", "note": note},
        ]));
        assert!(matches!(
            ws.matrix_apply(&id, &batch),
            Err(CoreError::Invalid(_))
        ));
    }
    // The same article twice is refused too, and nothing of the batch stays.
    let twice = changes(json!([
        {"op": "setTitle", "title": "Outra"},
        {"op": "addRow", "id": "r9", "note": ids[0]},
    ]));
    assert!(ws.matrix_apply(&id, &twice).is_err());
    assert_eq!(ws.matrix_read(&id).unwrap(), before);
    // A text note takes no matrix changes.
    assert!(ws.matrix_read(&plain).is_err());
}

#[test]
fn two_devices_filling_different_cells_keep_both() {
    let (_d, mut ws) = fresh();
    let (id, _) = review(&mut ws);
    let other = NoteDoc::load(78, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    ws.matrix_apply(
        &id,
        &changes(json!([{"op": "setCell", "row": "r2", "col": "amostra", "text": "40 idosos"}])),
    )
    .unwrap();
    let up = other
        .canvas_apply(
            &[(
                "m:r1:desfecho".to_owned(),
                r#"{"text":"glicemia menor","page":5,"quote":"a glicemia caiu"}"#.to_owned(),
            )],
            &[],
        )
        .unwrap()
        .unwrap();
    ws.import_update(&id, &up).unwrap();
    let v = ws.matrix_read(&id).unwrap();
    assert_eq!(v.rows[1].cells["amostra"].text, "40 idosos");
    assert_eq!(v.rows[0].cells["desfecho"].page, Some(5));
}

/// The headings of an exported matrix, in Portuguese.
fn labels() -> MatrixLabels {
    MatrixLabels {
        article: "Artigo".into(),
        key: "Chave".into(),
        year: "Ano".into(),
        doi: "DOI".into(),
        page: "página".into(),
        quote: "trecho".into(),
        none: "Não consta".into(),
    }
}

#[test]
fn a_matrix_exports_to_csv_and_to_a_spreadsheet() {
    let (_d, mut ws) = fresh();
    let (id, _) = review(&mut ws);
    let labels = labels();
    let out = ws
        .matrix_export(&id, MatrixFormat::Csv, &labels, false)
        .unwrap();
    assert_eq!(out.title, "Revisão");
    assert_eq!(out.left_out, 0);
    let csv = String::from_utf8(out.bytes).unwrap();
    let lines: Vec<&str> = csv.split("\r\n").collect();
    assert_eq!(
        lines[0],
        "Artigo,Chave,Ano,DOI,Amostra,Amostra (página),Amostra (trecho),Desfecho,Desfecho (página),Desfecho (trecho)"
    );
    assert_eq!(
        lines[1],
        "Caminhada e glicemia em adultos,lima2023,2023,10.1000/abc,84 adultos,2,foram incluídos 84 adultos,,,"
    );
    assert_eq!(lines[2], "Sono e pressão arterial,rocha2025,2025,,,,,,,");
    let xlsx = ws
        .matrix_export(&id, MatrixFormat::Xlsx, &labels, false)
        .unwrap()
        .bytes;
    // A zip, starting with its first file's header.
    assert_eq!(&xlsx[..4], b"PK\x03\x04");
    assert_eq!(MatrixFormat::Xlsx.extension(), "xlsx");
}

/// A row whose article is guarded (phase 20, 8b2b): read with the drawer
/// closed, it keeps its place and its note's title but none of the record
/// or of its cells; an export leaves it out unless the person said yes,
/// and counts it.
#[test]
fn a_guarded_article_is_held_back_and_exported_only_when_asked() {
    let (_d, mut ws) = fresh();
    let (id, ids) = review(&mut ws);
    ws.set_note_sensitive(&ids[0], true).unwrap();

    let open = ws.matrix_read_held(&id, false).unwrap();
    assert!(open.rows[0].article.guarded && !open.rows[0].article.held);
    assert_eq!(open.rows[0].article.doi, "10.1000/abc");
    assert!(!open.rows[0].cells.is_empty());
    assert!(!open.rows[1].article.guarded);

    let closed = ws.matrix_read_held(&id, true).unwrap();
    let held = &closed.rows[0];
    assert!(held.article.guarded && held.article.held);
    let title = ws.note_info(&ids[0]).unwrap().title;
    assert_eq!(held.article.title, title);
    assert!(held.article.doi.is_empty() && held.article.key.is_empty());
    assert_eq!(held.article.year, None);
    assert!(held.cells.is_empty(), "a held row sent its cells");
    // The other row is read whole.
    assert_eq!(closed.rows[1].article.key, "rocha2025");

    let labels = labels();
    let without = ws
        .matrix_export(&id, MatrixFormat::Csv, &labels, false)
        .unwrap();
    assert_eq!(without.left_out, 1);
    let csv = String::from_utf8(without.bytes).unwrap();
    assert!(!csv.contains("lima2023") && !csv.contains("84 adultos"));
    assert!(csv.contains("rocha2025"));

    let with = ws
        .matrix_export(&id, MatrixFormat::Csv, &labels, true)
        .unwrap();
    assert_eq!(with.left_out, 0);
    let csv = String::from_utf8(with.bytes).unwrap();
    assert!(csv.contains("lima2023") && csv.contains("84 adultos"));
}

#[test]
fn an_article_gone_from_this_device_is_held_as_guarded() {
    let (_d, mut ws) = fresh();
    let (id, ids) = review(&mut ws);
    ws.trash_note(&ids[0]).unwrap();
    ws.purge_note(&ids[0]).unwrap();
    // Whether it was guarded can no longer be read: its cells stay back.
    let closed = ws.matrix_read_held(&id, true).unwrap();
    let gone = closed.rows.iter().find(|r| r.id == "r1").unwrap();
    assert!(gone.article.missing && gone.article.guarded && gone.article.held);
    assert!(gone.cells.is_empty());
    let out = ws
        .matrix_export(&id, MatrixFormat::Csv, &labels(), false)
        .unwrap();
    assert_eq!(out.left_out, 1);
    assert!(!String::from_utf8(out.bytes).unwrap().contains("84 adultos"));
    // Open, the person's cells are there.
    let open = ws.matrix_read_held(&id, false).unwrap();
    assert!(
        !open
            .rows
            .iter()
            .find(|r| r.id == "r1")
            .unwrap()
            .cells
            .is_empty()
    );
}

/// The cells of a guarded article's row never find the matrix in a search
/// (phase 20, 8b2b3), whatever the drawer: they quote the article. A mark
/// on the article or on a folder above it takes them out of the matrix's
/// search text, taking the mark off brings them back, a deleted folder's
/// guard stays with its notes, and an article erased from this device
/// keeps them out. The variables' names still find the matrix.
#[test]
fn a_guarded_articles_cells_stay_out_of_the_matrix_search() {
    let (_d, mut ws) = fresh();
    let (id, ids) = review(&mut ws);
    // "incluídos" is only in the excerpt of row 1's cell.
    let found =
        |ws: &Workspace, word: &str| ws.search(word).unwrap().iter().any(|h| h.note.id == id);
    assert!(found(&ws, "incluídos"));

    ws.set_note_sensitive(&ids[0], true).unwrap();
    assert!(
        !found(&ws, "incluídos"),
        "a marked article's cells found the matrix"
    );
    assert!(found(&ws, "Desfecho"), "the matrix itself is still found");
    ws.set_note_sensitive(&ids[0], false).unwrap();
    assert!(found(&ws, "incluídos"));

    let folder = ws.create_folder("Pacientes", None).unwrap();
    ws.rename_note_folder(&ids[0], Some(&folder.id)).unwrap();
    assert!(found(&ws, "incluídos"));
    ws.set_folder_sensitive(&folder.id, true).unwrap();
    assert!(
        !found(&ws, "incluídos"),
        "a marked folder's article found the matrix"
    );
    // Out of the marked folder, it is open again.
    ws.rename_note_folder(&ids[0], None).unwrap();
    assert!(found(&ws, "incluídos"));
    ws.rename_note_folder(&ids[0], Some(&folder.id)).unwrap();
    assert!(!found(&ws, "incluídos"));
    // The folder goes and its note keeps the guard as a mark of its own
    // (the store's rule), so its cells stay out.
    ws.delete_folder(&folder.id).unwrap();
    assert!(ws.note_guarded(&ids[0]).unwrap());
    assert!(!found(&ws, "incluídos"));

    // Open again, then erased from this device: a gone article counts as
    // guarded.
    ws.set_note_sensitive(&ids[0], false).unwrap();
    assert!(found(&ws, "incluídos"));
    ws.trash_note(&ids[0]).unwrap();
    assert!(
        found(&ws, "incluídos"),
        "the trash keeps an article as it was"
    );
    ws.purge_note(&ids[0]).unwrap();
    assert!(
        !found(&ws, "incluídos"),
        "an erased article's cells found the matrix"
    );
}

/// "Exportar tudo" counts a matrix as guarded while a row's article is
/// guarded or gone from this device (phase 20, 8d): its cells quote the
/// article, so the matrix stays out unless the person says to put the
/// sensitive notes in. With no such row it goes as any note.
#[test]
fn a_matrix_about_a_guarded_article_counts_as_guarded_for_the_export() {
    let (_d, mut ws) = fresh();
    let (id, ids) = review(&mut ws);
    assert_eq!(ws.portable_guarded(&id).unwrap(), Some(false));
    ws.set_note_sensitive(&ids[1], true).unwrap();
    assert_eq!(ws.portable_guarded(&id).unwrap(), Some(true));
    ws.set_note_sensitive(&ids[1], false).unwrap();
    assert_eq!(ws.portable_guarded(&id).unwrap(), Some(false));
    ws.trash_note(&ids[0]).unwrap();
    ws.purge_note(&ids[0]).unwrap();
    assert_eq!(ws.portable_guarded(&id).unwrap(), Some(true));
}
