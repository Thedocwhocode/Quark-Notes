//! The manuscript note (phase 17, deliverable 1): chapters kept as text
//! notes of their own, in an order and at a level the manuscript keeps,
//! with word goals counted from what the notes say now, and put together
//! into one text when exported.

mod common;

use common::{PW, fresh, note};
use qn_core::*;
use serde_json::{Value, json};

/// Changes read from JSON, the way the app sends them.
fn changes(v: Value) -> Vec<ManuscriptOp> {
    serde_json::from_value(v).unwrap()
}

/// The view's section ids, in order.
fn ids(v: &ManuscriptView) -> Vec<&str> {
    v.sections.iter().map(|s| s.id.as_str()).collect()
}

/// A manuscript "Tese" with an introduction (3 words) and methods (4
/// words) at level 2 after it; gives the manuscript and both notes.
fn thesis(ws: &mut Workspace) -> (String, String, String) {
    let id = ws.create_note(None, NoteKind::Manuscript).unwrap().id;
    let intro = note(ws, "# Introdução\n\nO sono importa.\n");
    let methods = note(ws, "# Métodos\n\n## Coleta\n\nDiários de sono.\n");
    ws.manuscript_apply(
        &id,
        &changes(json!([
            {"op": "setTitle", "title": "Tese"},
            {"op": "setGoal", "words": 100},
            {"op": "addSection", "id": "a", "note": intro},
            {"op": "addSection", "id": "b", "note": methods, "after": "a", "depth": 2},
            {"op": "setSectionGoal", "id": "b", "words": 40},
        ])),
    )
    .unwrap();
    (id, intro, methods)
}

#[test]
fn a_manuscript_counts_its_chapters_and_is_kept_across_a_restart() {
    let (dir, mut ws) = fresh();
    let (id, intro, _) = thesis(&mut ws);
    let s = ws.read_note(&id).unwrap().note;
    assert_eq!((s.title.as_str(), s.kind), ("Tese", "manuscript"));
    // Introdução, O, sono, importa. / Métodos, Coleta, Diários, de, sono.
    let v = ws.manuscript_read(&id).unwrap();
    assert_eq!(ids(&v), ["a", "b"]);
    assert_eq!((v.words, v.goal), (9, 100));
    assert_eq!(
        (v.sections[0].title.as_str(), v.sections[0].words),
        ("Introdução", 4)
    );
    assert_eq!((v.sections[1].depth, v.sections[1].goal), (2, 40));
    // A chapter written to gives its new words at the next read.
    ws.set_note_text(&intro, "# Introdução\n\nO sono importa muito.\n")
        .unwrap();
    assert_eq!(ws.manuscript_read(&id).unwrap().words, 10);
    drop(ws);
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    let v = ws.manuscript_read(&id).unwrap();
    assert_eq!(ids(&v), ["a", "b"]);
    assert_eq!(
        v.sections.iter().map(|s| s.state).collect::<Vec<_>>(),
        [SectionState::Ready, SectionState::Ready]
    );
}

#[test]
fn only_a_text_note_outside_the_trash_can_be_a_section() {
    let (_d, mut ws) = fresh();
    let (id, _, _) = thesis(&mut ws);
    let table = ws.create_note(None, NoteKind::Table).unwrap().id;
    let gone = note(&mut ws, "# Velho\n");
    ws.trash_note(&gone).unwrap();
    for target in [table.as_str(), gone.as_str(), id.as_str(), "nao-existe"] {
        let op = changes(json!([{"op": "addSection", "id": "x", "note": target}]));
        let err = ws.manuscript_apply(&id, &op).unwrap_err().to_string();
        assert!(err.contains("not a text note"), "{target}: {err}");
    }
    // A refused change saves nothing of its batch.
    let fresh_note = note(&mut ws, "# Anexo\n");
    let batch = changes(json!([
        {"op": "addSection", "id": "x", "note": fresh_note},
        {"op": "setDepth", "id": "x", "depth": 4},
    ]));
    assert!(ws.manuscript_apply(&id, &batch).is_err());
    assert_eq!(ids(&ws.manuscript_read(&id).unwrap()), ["a", "b"]);
}

#[test]
fn a_chapter_in_the_trash_or_deleted_is_flagged_and_left_out_of_the_export() {
    let (_d, mut ws) = fresh();
    let (id, intro, methods) = thesis(&mut ws);
    ws.trash_note(&intro).unwrap();
    let v = ws.manuscript_read(&id).unwrap();
    assert_eq!(v.sections[0].state, SectionState::Trashed);
    assert_eq!(v.words, 5);
    let out = ws.manuscript_export(&id).unwrap();
    assert_eq!(out.skipped, 1);
    assert_eq!(out.text, "## Métodos\n\n### Coleta\n\nDiários de sono.\n");
    ws.trash_note(&methods).unwrap();
    ws.purge_note(&intro).unwrap();
    ws.purge_note(&methods).unwrap();
    let v = ws.manuscript_read(&id).unwrap();
    assert!(v.sections.iter().all(|s| s.state == SectionState::Missing));
    assert_eq!(v.words, 0);
    let out = ws.manuscript_export(&id).unwrap();
    assert_eq!((out.text.as_str(), out.skipped), ("", 2));
}

#[test]
fn the_export_puts_the_chapters_together_in_order() {
    let (_d, mut ws) = fresh();
    let (id, _, _) = thesis(&mut ws);
    // Methods move first and become a chapter: their headings stay.
    ws.manuscript_apply(
        &id,
        &changes(json!([
            {"op": "moveSection", "id": "b"},
            {"op": "setDepth", "id": "b", "depth": 1},
        ])),
    )
    .unwrap();
    let out = ws.manuscript_export(&id).unwrap();
    assert_eq!(out.title, "Tese");
    assert_eq!(out.skipped, 0);
    assert_eq!(
        out.text,
        "# Métodos\n\n## Coleta\n\nDiários de sono.\n\n# Introdução\n\nO sono importa.\n"
    );
}

#[test]
fn a_new_chapter_is_a_text_note_in_the_manuscripts_folder() {
    let (_d, mut ws) = fresh();
    let folder = ws.create_folder("Doutorado", None).unwrap().id;
    let id = ws
        .create_note(Some(&folder), NoteKind::Manuscript)
        .unwrap()
        .id;
    let made = ws
        .manuscript_add_chapter(&id, "c1", "  Revisão  ", None, 1)
        .unwrap();
    assert_eq!((made.kind, made.title.as_str()), ("doc", "Revisão"));
    assert_eq!(ws.read_note(&made.id).unwrap().body, "# Revisão\n\n");
    assert_eq!(
        ws.notes(Some(&folder))
            .unwrap()
            .iter()
            .filter(|n| n.id == made.id)
            .count(),
        1
    );
    let v = ws.manuscript_read(&id).unwrap();
    assert_eq!(ids(&v), ["c1"]);
    assert_eq!(v.sections[0].note, made.id);
    // A chapter the manuscript would refuse makes no note at all.
    let before = ws.notes(None).unwrap().len();
    for (section, title, depth) in [("c1", "Outra", 1), ("c2", "Outra", 4), ("c2", "a\nb", 1)] {
        assert!(
            ws.manuscript_add_chapter(&id, section, title, None, depth)
                .is_err()
        );
    }
    assert_eq!(ws.notes(None).unwrap().len(), before);
    assert!(ws.trashed().unwrap().is_empty());
}

#[test]
fn two_devices_changing_one_section_keep_both_changes() {
    let (_d, mut ws) = fresh();
    let (id, _, _) = thesis(&mut ws);
    // Another device starts from the same manuscript and sets the methods'
    // goal while this one moves them up a level.
    let other = NoteDoc::load(78, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    ws.manuscript_apply(
        &id,
        &changes(json!([{"op": "setDepth", "id": "b", "depth": 1}])),
    )
    .unwrap();
    let up = other
        .canvas_apply(&[("s:b:goal".to_owned(), "900".to_owned())], &[])
        .unwrap()
        .unwrap();
    ws.import_update(&id, &up).unwrap();
    let b = ws.manuscript_read(&id).unwrap().sections[1].clone();
    assert_eq!((b.depth, b.goal), (1, 900));
}
