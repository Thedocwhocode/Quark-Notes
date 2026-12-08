//! The table note (phase 11, deliverable 1): typed columns and rows saved
//! cell by cell, listed and searched like any note, kept across a restart,
//! and merged cell by cell when two devices edit at once.

mod common;

use common::{FAST, PW, fresh};
use qn_core::*;
use serde_json::{Value, json};

/// Ops read from JSON, the way the app sends them.
fn ops(v: Value) -> Vec<TableOp> {
    serde_json::from_value(v).unwrap()
}

/// A table with a text column "a" (Autor), a number column "b" (Ano) and
/// one row "r".
fn base_ops() -> Vec<TableOp> {
    ops(json!([
        {"op": "setTitle", "title": "Leituras da tese"},
        {"op": "addColumn", "id": "a", "name": "Autor", "type": "text"},
        {"op": "addColumn", "id": "b", "name": "Ano", "type": "number", "after": "a"},
        {"op": "addRow", "id": "r"},
    ]))
}

#[test]
fn a_table_is_listed_searched_and_kept_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let id;
    {
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        id = ws.create_note(None, NoteKind::Table).unwrap().id;
        let mut all = base_ops();
        all.extend(ops(json!([
            {"op": "setCell", "row": "r", "col": "a", "value": "Thomas Kuhn"},
            {"op": "setCell", "row": "r", "col": "b", "value": 1962},
        ])));
        let s = ws.table_apply(&id, &all).unwrap();
        assert_eq!(s.title, "Leituras da tese");
        assert_eq!(s.kind, "table");
        assert_eq!(s.excerpt, "Autor · Ano");
        assert_eq!(ws.search("Kuhn").unwrap().len(), 1);
    }
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    let t = ws.table_read(&id).unwrap();
    assert_eq!(t.title, "Leituras da tese");
    let names: Vec<_> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Autor", "Ano"]);
    assert_eq!(t.rows[0].cells["a"], json!("Thomas Kuhn"));
    assert_eq!(t.rows[0].cells["b"], json!(1962));
    assert_eq!(ws.notes(None).unwrap().len(), 1);
}

#[test]
fn a_refused_op_saves_nothing_of_its_batch() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Table).unwrap().id;
    ws.table_apply(&id, &base_ops()).unwrap();
    let before = ws.table_read(&id).unwrap();
    let batch = ops(json!([
        {"op": "setCell", "row": "r", "col": "a", "value": "Popper"},
        {"op": "setCell", "row": "r", "col": "b", "value": "mil novecentos"},
    ]));
    assert!(matches!(
        ws.table_apply(&id, &batch),
        Err(CoreError::Invalid(_))
    ));
    assert_eq!(ws.table_read(&id).unwrap(), before);
}

#[test]
fn only_table_notes_take_table_changes() {
    let (_d, mut ws) = fresh();
    let doc = ws.create_note(None, NoteKind::Doc).unwrap().id;
    assert!(matches!(ws.table_read(&doc), Err(CoreError::Invalid(_))));
    assert!(matches!(
        ws.table_apply(&doc, &base_ops()),
        Err(CoreError::Invalid(_))
    ));
}

#[test]
fn two_devices_editing_one_table_keep_both_changes() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Table).unwrap().id;
    let mut setup = base_ops();
    setup.extend(ops(json!([{"op": "addRow", "id": "s", "after": "r"}])));
    ws.table_apply(&id, &setup).unwrap();
    // Another device starts from the same table.
    let other = NoteDoc::load(77, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    // Here: a cell of row "r" and one of row "s".
    ws.table_apply(
        &id,
        &ops(json!([
            {"op": "setCell", "row": "r", "col": "a", "value": "Kuhn"},
            {"op": "setCell", "row": "s", "col": "a", "value": "Lakatos"},
        ])),
    )
    .unwrap();
    // There, at the same time: the other cell of "r", the column renamed,
    // and row "s" removed for good (the cell written here goes with it).
    let up = other
        .canvas_apply(
            &[
                ("v:r:b".to_owned(), "1962".to_owned()),
                ("c:a:name".to_owned(), "\"Autoria\"".to_owned()),
                ("r:s:gone".to_owned(), "true".to_owned()),
            ],
            &["r:s:rank".to_owned()],
        )
        .unwrap()
        .unwrap();
    ws.import_update(&id, &up).unwrap();
    let t = ws.table_read(&id).unwrap();
    assert_eq!(t.columns[0].name, "Autoria");
    assert_eq!(t.rows.len(), 1);
    assert_eq!(t.rows[0].cells["a"], json!("Kuhn"));
    assert_eq!(t.rows[0].cells["b"], json!(1962));
    // The removed row's id is never taken again.
    assert!(
        ws.table_apply(&id, &ops(json!([{"op": "addRow", "id": "s"}])))
            .is_err()
    );
}
