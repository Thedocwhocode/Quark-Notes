//! The dashboard note (phase 11, deliverable 1c): blocks on a 12-column
//! grid, saved block by block, listed and searched like any note, kept
//! across a restart, and merged when two devices edit at once.

mod common;

use common::{PW, fresh};
use qn_core::*;
use serde_json::{Value, json};

/// Changes read from JSON, the way the app sends them.
fn changes(v: Value) -> Vec<DashboardOp> {
    serde_json::from_value(v).unwrap()
}

/// "Semana" with a tasks block, a counter after it and a note block first.
fn week() -> Vec<DashboardOp> {
    changes(json!([
        {"op": "setTitle", "title": "Semana"},
        {"op": "addBlock", "id": "t", "kind": "tasks"},
        {"op": "setBlockTitle", "id": "t", "title": "A fazer"},
        {"op": "addBlock", "id": "c", "kind": "counter", "after": "t",
         "source": {"count": "dueWeek"}},
        {"op": "addBlock", "id": "n", "kind": "note", "w": 12, "h": 1},
        {"op": "setBlockTitle", "id": "n", "title": "Capítulo 2"},
    ]))
}

/// The view's block ids, in order.
fn ids(v: &DashboardView) -> Vec<&str> {
    v.blocks.iter().map(|b| b.id.as_str()).collect()
}

#[test]
fn a_dashboard_is_listed_searched_and_kept_across_a_restart() {
    let (dir, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Dashboard).unwrap().id;
    let s = ws.dashboard_apply(&id, &week()).unwrap();
    assert_eq!((s.title.as_str(), s.kind), ("Semana", "dashboard"));
    assert_eq!(s.excerpt, "Capítulo 2 · A fazer");
    assert_eq!(ws.search("Capítulo").unwrap().len(), 1);
    drop(ws);
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    let v = ws.dashboard_read(&id).unwrap();
    assert_eq!(ids(&v), ["n", "t", "c"]);
    assert_eq!((v.blocks[0].w, v.blocks[0].h), (12, 1));
    assert_eq!(ws.notes(None).unwrap().len(), 1);
    assert_eq!(v.blocks[2].source, json!({"count": "dueWeek"}));
}

#[test]
fn a_refused_block_change_saves_nothing_of_its_batch() {
    let (_vault, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Dashboard).unwrap().id;
    ws.dashboard_apply(&id, &week()).unwrap();
    let before = ws.dashboard_read(&id).unwrap();
    // The second change makes the counter 13 columns wide: all refused.
    let batch = changes(json!([
        {"op": "setTitle", "title": "Mês"},
        {"op": "resize", "id": "c", "w": 13, "h": 1},
    ]));
    assert!(matches!(
        ws.dashboard_apply(&id, &batch),
        Err(CoreError::Invalid(_))
    ));
    assert_eq!(ws.dashboard_read(&id).unwrap(), before);
    // A text note takes no dashboard changes.
    let doc = ws.create_note(None, NoteKind::Doc).unwrap().id;
    assert!(ws.dashboard_read(&doc).is_err());
    assert!(ws.dashboard_apply(&doc, &week()).is_err());
}

#[test]
fn two_devices_changing_one_block_keep_both_changes() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Dashboard).unwrap().id;
    ws.dashboard_apply(&id, &week()).unwrap();
    // Another device starts from the same dashboard and widens the tasks
    // block while this one renames it.
    let other = NoteDoc::load(78, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    ws.dashboard_apply(
        &id,
        &changes(json!([{"op": "setBlockTitle", "id": "t", "title": "Hoje"}])),
    )
    .unwrap();
    let up = other
        .canvas_apply(
            &[
                ("b:t:w".to_owned(), "12".to_owned()),
                ("b:t:h".to_owned(), "2".to_owned()),
            ],
            &[],
        )
        .unwrap()
        .unwrap();
    ws.import_update(&id, &up).unwrap();
    let v = ws.dashboard_read(&id).unwrap();
    let t = v.blocks.iter().find(|b| b.id == "t").unwrap();
    assert_eq!((t.title.as_str(), t.w, t.h), ("Hoje", 12, 2));
}
