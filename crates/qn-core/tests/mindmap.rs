//! The mind map note (phase 11, deliverable 2): a central idea with
//! branches, saved node by node, listed and searched like any note, kept
//! across a restart, merged when two devices edit at once, and turned into
//! a text note as an outline.

mod common;

use common::{PW, fresh};
use qn_core::*;
use serde_json::{Value, json};

/// Changes read from JSON, the way the app sends them.
fn changes(v: Value) -> Vec<MindmapOp> {
    serde_json::from_value(v).unwrap()
}

/// "Tese" with two branches, "Método" (holding "Entrevistas") and "Dados".
fn thesis() -> Vec<MindmapOp> {
    changes(json!([
        {"op": "setText", "id": "root", "text": "Tese"},
        {"op": "addNode", "id": "m", "parent": "root", "text": "Método"},
        {"op": "addNode", "id": "d", "parent": "root", "after": "m", "text": "Dados"},
        {"op": "addNode", "id": "e", "parent": "m", "text": "Entrevistas"},
    ]))
}

/// The view's texts, depth first.
fn texts(v: &MindmapView) -> Vec<&str> {
    v.nodes.iter().map(|n| n.text.as_str()).collect()
}

#[test]
fn a_map_is_listed_searched_and_kept_across_a_restart() {
    let (dir, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Mindmap).unwrap().id;
    let s = ws.mindmap_apply(&id, &thesis()).unwrap();
    assert_eq!((s.title.as_str(), s.kind), ("Tese", "mindmap"));
    assert_eq!(s.excerpt, "Método · Dados");
    assert_eq!(ws.search("Entrevistas").unwrap().len(), 1);
    // Closing the vault and opening it again finds the same map.
    drop(ws);
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    let v = ws.mindmap_read(&id).unwrap();
    assert_eq!(texts(&v), ["Tese", "Método", "Entrevistas", "Dados"]);
    assert_eq!(v.nodes[2].parent.as_deref(), Some("m"));
    assert_eq!(ws.notes(None).unwrap().len(), 1);
}

#[test]
fn a_refused_change_saves_nothing_of_its_batch() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Mindmap).unwrap().id;
    ws.mindmap_apply(&id, &thesis()).unwrap();
    let before = ws.mindmap_read(&id).unwrap();
    // The second change hangs "Método" below its own child: all refused.
    let batch = changes(json!([
        {"op": "setText", "id": "d", "text": "Resultados"},
        {"op": "moveNode", "id": "m", "parent": "e"},
    ]));
    assert!(matches!(
        ws.mindmap_apply(&id, &batch),
        Err(CoreError::Invalid(_))
    ));
    assert_eq!(ws.mindmap_read(&id).unwrap(), before);
    // A text note takes no map changes.
    let doc = ws.create_note(None, NoteKind::Doc).unwrap().id;
    assert!(ws.mindmap_read(&doc).is_err());
    assert!(ws.mindmap_apply(&doc, &thesis()).is_err());
}

#[test]
fn a_branch_added_elsewhere_under_a_removed_node_is_kept() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Mindmap).unwrap().id;
    ws.mindmap_apply(&id, &thesis()).unwrap();
    // Another device starts from the same map and adds a node under
    // "Entrevistas" while this one removes "Método" with its branches.
    let other = NoteDoc::load(78, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    ws.mindmap_apply(&id, &changes(json!([{"op": "removeNode", "id": "m"}])))
        .unwrap();
    let up = other
        .canvas_apply(
            &[
                ("n:q:text".to_owned(), "\"Roteiro\"".to_owned()),
                ("n:q:parent".to_owned(), "\"e\"".to_owned()),
                ("n:q:rank".to_owned(), "\"m\"".to_owned()),
            ],
            &[],
        )
        .unwrap()
        .unwrap();
    ws.import_update(&id, &up).unwrap();
    // "Roteiro" climbs past the removed nodes to the central idea.
    let v = ws.mindmap_read(&id).unwrap();
    assert_eq!(texts(&v), ["Tese", "Dados", "Roteiro"]);
    assert_eq!(v.nodes[2].parent.as_deref(), Some(MINDMAP_ROOT));
}

#[test]
fn a_map_becomes_a_text_note_in_its_folder() {
    let (_d, mut ws) = fresh();
    let folder = ws.create_folder("Doutorado", None).unwrap().id;
    let id = ws.create_note(Some(&folder), NoteKind::Mindmap).unwrap().id;
    ws.mindmap_apply(&id, &thesis()).unwrap();
    let note = ws.mindmap_to_note(&id).unwrap();
    assert_eq!(note.kind, "doc");
    assert_eq!(note.folder_id.as_deref(), Some(folder.as_str()));
    let body = ws.read_note(&note.id).unwrap().body;
    assert_eq!(body, "# Tese\n\n- Método\n  - Entrevistas\n- Dados\n");
    // The map itself stays as it was.
    assert_eq!(ws.mindmap_read(&id).unwrap().nodes.len(), 4);
}
