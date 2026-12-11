//! The code note (phase 11): code kept with its name and language, listed
//! and searched like any note, kept across a restart, and merged when two
//! devices change it at once. Nothing in it is ever run.

mod common;

use common::{PW, fresh};
use qn_core::*;
use serde_json::{Value, json};

/// Changes read from JSON, the way the app sends them.
fn code_ops(v: Value) -> Vec<CodeOp> {
    serde_json::from_value(v).unwrap()
}

/// Types `text` at the start of code note `id`, on the version it shows.
fn type_code(ws: &mut Workspace, id: &str, text: &str) -> NoteSummary {
    let base = ws.code_read(id).unwrap().version;
    let typed = TextEdit {
        from: 0,
        to: 0,
        insert: text.into(),
    };
    ws.edit_note_at(id, &base, &[typed]).unwrap().0
}

#[test]
fn a_code_note_is_listed_searched_and_kept_across_a_restart() {
    let (dir, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Code).unwrap().id;
    let code = "def media(xs):\n    return sum(xs) / len(xs)\n";
    let typed = type_code(&mut ws, &id, code);
    // With no name yet, the first line of code names the note.
    assert_eq!(
        (typed.title.as_str(), typed.kind),
        ("def media(xs):", "code")
    );
    let named = ws
        .code_apply(
            &id,
            &code_ops(json!([
                {"op": "setTitle", "title": "Média simples"},
                {"op": "setLang", "lang": "Python"},
            ])),
        )
        .unwrap();
    assert_eq!(named.title, "Média simples");
    assert_eq!(
        named.excerpt,
        "Python · def media(xs): return sum(xs) / len(xs)"
    );
    // The code is searched as a text note's text is.
    assert_eq!(ws.search("media").unwrap().len(), 1);
    drop(ws);
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    let v = ws.code_read(&id).unwrap();
    assert_eq!(
        (v.title.as_str(), v.lang.as_str(), v.body.as_str()),
        ("Média simples", "Python", code)
    );
    assert_eq!(ws.notes(None).unwrap().len(), 1);
}

#[test]
fn a_refused_name_or_language_saves_nothing_of_its_batch() {
    let (_vault, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Code).unwrap().id;
    ws.code_apply(&id, &code_ops(json!([{"op": "setLang", "lang": "R"}])))
        .unwrap();
    // The language is fine, the name holds a line break: both refused.
    let batch = code_ops(json!([
        {"op": "setLang", "lang": "Julia"},
        {"op": "setTitle", "title": "dois\nnomes"},
    ]));
    assert!(matches!(
        ws.code_apply(&id, &batch),
        Err(CoreError::Invalid(_))
    ));
    assert_eq!(ws.code_read(&id).unwrap().lang, "R");
    // A text note takes no code changes, and too many at once are refused.
    let doc = ws.create_note(None, NoteKind::Doc).unwrap().id;
    assert!(ws.code_read(&doc).is_err());
    assert!(ws.code_apply(&doc, &batch[..1]).is_err());
    let many = vec![batch[0].clone(); MAX_CODE_OPS + 1];
    assert!(ws.code_apply(&id, &many).is_err());
}

#[test]
fn code_typed_here_and_a_language_set_elsewhere_are_both_kept() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Code).unwrap().id;
    type_code(&mut ws, &id, "SELECT 1;\n");
    // Another device starts from the same note and sets the language while
    // this one types more code.
    let other = NoteDoc::load(79, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    type_code(&mut ws, &id, "-- teste\n");
    let up = other
        .canvas_apply(&[("lang".to_owned(), r#""SQL""#.to_owned())], &[])
        .unwrap()
        .unwrap();
    ws.import_update(&id, &up).unwrap();
    let v = ws.code_read(&id).unwrap();
    assert_eq!(
        (v.lang.as_str(), v.body.as_str()),
        ("SQL", "-- teste\nSELECT 1;\n")
    );
}
