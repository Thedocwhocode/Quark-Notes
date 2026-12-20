//! Notes marked sensitive in a manuscript (phase 20, deliverable 8b2b): a
//! sensitive chapter shows only its title while the drawer is closed; the
//! Markdown file, the thesis PDF and the Word document leave it out until
//! the person says to put it in, which needs the drawer open; and a version
//! that copies its text needs the drawer and gives the manuscript its mark.

mod common;

use std::path::Path;

use common::{PW, backend, only_file};
use quark_notes_desktop::backend::Backend;

/// A manuscript "Tese" with a sensitive chapter "Casos" and a plain one
/// "Métodos", the drawer closed: the backend and the manuscript's id.
fn manuscript(dir: &Path) -> (std::sync::Arc<Backend>, String) {
    let b = backend(dir);
    let chapter = |title: &str, body: &str| {
        let n = b.create_note(None, "doc").unwrap().id;
        b.set_note_text(&n, &format!("# {title}\n\n{body}\n"))
            .unwrap();
        n
    };
    let cases = chapter("Casos", "Paciente de 54 anos.");
    let methods = chapter("Métodos", "Diários de sono.");
    let id = b.create_note(None, "manuscript").unwrap().id;
    let ops: Vec<qn_core::ManuscriptOp> = serde_json::from_value(serde_json::json!([
        {"op": "setTitle", "title": "Tese"},
        {"op": "addSection", "id": "a", "note": cases},
        {"op": "addSection", "id": "b", "note": methods, "after": "a"},
    ]))
    .unwrap();
    b.manuscript_apply(&id, ops).unwrap();
    b.note_sensitive_set(&cases, true).unwrap();
    assert!(!b.sensitive_open());
    (b, id)
}

/// A new empty folder `name` in `tmp`, for one file to land in.
fn folder(tmp: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
    let dir = tmp.path().join(name);
    std::fs::create_dir(&dir).unwrap();
    dir
}

#[test]
fn a_sensitive_chapter_is_held_while_the_drawer_is_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, id) = manuscript(tmp.path());
    let held = b.manuscript_read(&id).unwrap();
    let a = &held.sections[0];
    assert_eq!(
        (a.state, a.title.as_str(), a.words),
        (qn_core::SectionState::Held, "Casos", 0)
    );
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(
        b.manuscript_read(&id).unwrap().sections[0].state,
        qn_core::SectionState::Ready
    );
    // The window still shows the drawer closed: held as it shows it.
    assert_eq!(
        b.manuscript_read_as(&id, true).unwrap().sections[0].state,
        qn_core::SectionState::Held
    );
}

#[test]
fn the_markdown_file_leaves_a_sensitive_chapter_out_until_asked_for() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, id) = manuscript(tmp.path());
    let out = folder(&tmp, "plain");
    let saved = b.manuscript_save(&out, &id, None, false).unwrap();
    assert_eq!((saved.left_out, saved.skipped), (1, 0));
    let text = only_file(&out);
    assert!(
        !text.contains("Paciente") && text.contains("Diários"),
        "{text}"
    );
    // The yes needs the drawer open.
    let asked = folder(&tmp, "asked");
    let err = b.manuscript_save(&asked, &id, None, true).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(
        b.manuscript_save(&asked, &id, None, true).unwrap().left_out,
        0
    );
    assert!(only_file(&asked).contains("Paciente"));
}

#[test]
fn a_version_with_a_sensitive_chapter_needs_the_drawer_and_marks_the_manuscript() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, id) = manuscript(tmp.path());
    let err = b.manuscript_save_version(&id, "v1", "Antes").unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    assert!(b.manuscript_read(&id).unwrap().versions.is_empty());
    b.sensitive_unlock(PW).unwrap();
    let kept = b.manuscript_save_version(&id, "v1", "Antes").unwrap();
    assert!(kept.summary.sensitive);
    // Its text, now under the manuscript's own mark, waits for the drawer.
    b.sensitive_lock();
    let out = folder(&tmp, "versao");
    let err = b.manuscript_save(&out, &id, Some("v1"), false).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
}

#[test]
fn the_word_document_leaves_a_sensitive_chapter_out_until_asked_for() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, id) = manuscript(tmp.path());
    let out = folder(&tmp, "plain");
    let saved = b.manuscript_docx(&out, &id, false).unwrap();
    assert_eq!(saved.left_out, 1);
    let err = b.manuscript_docx(&out, &id, true).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(b.manuscript_docx(&out, &id, true).unwrap().left_out, 0);
}

/// A version kept before its chapter was marked still holds the chapter's
/// words, so exporting it or comparing with it waits for the drawer, even
/// though the manuscript itself carries no mark; and while the window
/// shows the drawer closed, the comparison is refused even with it open.
#[test]
fn a_version_kept_before_its_chapter_was_marked_waits_for_the_drawer() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let chapter = b.create_note(None, "doc").unwrap().id;
    b.set_note_text(&chapter, "# Casos\n\nPaciente de 54 anos.\n")
        .unwrap();
    let id = b.create_note(None, "manuscript").unwrap().id;
    let ops: Vec<qn_core::ManuscriptOp> = serde_json::from_value(serde_json::json!([
        {"op": "addSection", "id": "a", "note": chapter},
    ]))
    .unwrap();
    b.manuscript_apply(&id, ops).unwrap();
    b.manuscript_save_version(&id, "v1", "Antes").unwrap();
    b.note_sensitive_set(&chapter, true).unwrap();
    assert!(!b.sensitive_open());

    let out = folder(&tmp, "versao");
    let err = b.manuscript_save(&out, &id, Some("v1"), false).unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    let err = b
        .manuscript_compare(&id, Some("v1"), None, true)
        .unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    // The text now alone holds the chapter back instead.
    assert!(b.manuscript_compare(&id, None, None, true).is_ok());

    b.sensitive_unlock(PW).unwrap();
    // Open here, but shown closed in the window: still refused.
    let err = b
        .manuscript_compare(&id, Some("v1"), None, true)
        .unwrap_err();
    assert_eq!(err.code, "sensitive_locked");
    assert!(b.manuscript_compare(&id, Some("v1"), None, false).is_ok());
    b.manuscript_save(&out, &id, Some("v1"), false).unwrap();
    assert!(only_file(&out).contains("Paciente"));
}

/// "O que o servidor vê" of a manuscript shows its versions, which copy
/// their chapters' text: with a sensitive chapter it waits for the drawer
/// (phase 20, 8b2b3). One with no sensitive chapter opens any time.
#[test]
fn the_look_at_a_manuscript_with_a_sensitive_chapter_waits_for_the_drawer() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, id) = manuscript(tmp.path());
    assert_eq!(b.playground(&id).unwrap_err().code, "sensitive_locked");
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(b.playground(&id).unwrap().note_id, id);
    b.sensitive_lock();
    let plain = b.create_note(None, "manuscript").unwrap().id;
    assert_eq!(b.playground(&plain).unwrap().note_id, plain);
}
