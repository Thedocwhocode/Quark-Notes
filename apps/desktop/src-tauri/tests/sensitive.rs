//! Notes marked sensitive (phase 20, deliverable 8b): the drawer that
//! opens with the vault password, its window of use, and the commands
//! that refuse a guarded note's content while it is closed.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{PW, after, backend};
use qn_core::NoteSummary;
use quark_notes_desktop::backend::Backend;
use quark_notes_desktop::idle::IdleClock;
use quark_notes_desktop::sensitive::SENSITIVE_WINDOW;

/// A fresh vault with one text note, already marked sensitive.
fn vault_with_marked_note() -> (tempfile::TempDir, Arc<Backend>, NoteSummary) {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.note_sensitive_set(&n.id, true).unwrap();
    (tmp, b, n)
}

/// A fresh vault with its drawer just opened, and the moment after.
fn vault_with_drawer_open() -> (tempfile::TempDir, Arc<Backend>, IdleClock) {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.sensitive_unlock(PW).unwrap();
    (tmp, b, IdleClock::now())
}

/// A PDF of one page printing `line`, added as a new note: the note and
/// the file's id.
fn pdf_note(b: &Backend, name: &str, line: &str) -> (NoteSummary, String) {
    let bytes = common::pages_pdf(&[&[line]]);
    let qn_core::PdfAdded::Kept {
        note, attachment, ..
    } = b.add_pdf(None, name, &bytes).unwrap()
    else {
        panic!("the PDF was not kept")
    };
    (note, attachment.id)
}

/// Marks `text` on page 1 of file `file`, as the reader does.
fn highlight(b: &Backend, file: &str, text: &str) -> qn_core::HighlightMade {
    let rect = qn_core::HighlightRect {
        x: 0.1,
        y: 0.1,
        w: 0.5,
        h: 0.02,
    };
    b.add_pdf_highlight(file, 1, &[rect], text).unwrap()
}

/// The code of a refusal, for the asserts.
fn refused<T: std::fmt::Debug>(r: Result<T, quark_notes_desktop::msg::Msg>) -> &'static str {
    r.unwrap_err().code
}

#[test]
fn a_marked_note_is_refused_until_the_password_is_given() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "pressão 12 por 8").unwrap();
    let marked = b.note_sensitive_set(&n.id, true).unwrap();
    assert!(marked.sensitive && marked.guarded);
    assert!(marked.excerpt.is_empty(), "the list shows no passage of it");

    assert!(!b.sensitive_open());
    assert_eq!(refused(b.read_note(&n.id)), "sensitive_locked");
    assert_eq!(refused(b.attachments(&n.id)), "sensitive_locked");

    assert_eq!(refused(b.sensitive_unlock("não é esta")), "wrong_password");
    assert!(!b.sensitive_open(), "a wrong password opens nothing");

    b.sensitive_unlock(PW).unwrap();
    assert!(b.sensitive_open());
    assert_eq!(b.read_note(&n.id).unwrap().body, "pressão 12 por 8");

    b.sensitive_lock();
    assert_eq!(refused(b.read_note(&n.id)), "sensitive_locked");
}

#[test]
fn a_note_without_a_mark_reads_as_before() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "lista de compras").unwrap();
    assert!(!b.sensitive_open());
    assert_eq!(b.read_note(&n.id).unwrap().body, "lista de compras");
}

#[test]
fn a_marked_folder_guards_the_notes_below_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let top = b.create_folder("Pacientes", None).unwrap();
    let sub = b.create_folder("Ambulatório", Some(&top.id)).unwrap();
    let n = b.create_note(Some(&sub.id), "doc").unwrap();
    let marked = b.folder_sensitive_set(&top.id, true).unwrap();
    assert!(marked.sensitive);
    assert_eq!(refused(b.read_note(&n.id)), "sensitive_locked");
    let listed = b.notes(Some(&sub.id)).unwrap();
    assert!(listed.iter().all(|s| s.guarded && !s.sensitive));
}

#[test]
fn writing_to_a_guarded_note_is_never_refused() {
    let (_tmp, b, n) = vault_with_marked_note();
    // An edit in flight as the drawer closes still lands, and its answer
    // carries no text.
    let saved = b
        .set_note_text(&n.id, "escrito com a gaveta fechada")
        .unwrap();
    assert!(saved.excerpt.is_empty());
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(
        b.read_note(&n.id).unwrap().body,
        "escrito com a gaveta fechada"
    );
}

#[test]
fn the_drawer_closes_after_its_window_with_nothing_done() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let before = IdleClock::now();
    b.sensitive_unlock(PW).unwrap();
    let opened = IdleClock::now();
    // Opened at a moment between `before` and `opened`.
    assert!(!b.sensitive_expire_at(after(before, SENSITIVE_WINDOW - Duration::from_secs(1))));
    assert!(b.sensitive_open());
    assert!(b.sensitive_expire_at(after(opened, SENSITIVE_WINDOW)));
    assert!(!b.sensitive_open());
    assert!(
        !b.sensitive_expire_at(after(opened, 2 * SENSITIVE_WINDOW)),
        "a closed drawer is not closed twice"
    );
}

#[test]
fn use_of_the_app_keeps_the_drawer_open() {
    let (_tmp, b, opened) = vault_with_drawer_open();
    let used = after(opened, SENSITIVE_WINDOW - Duration::from_secs(10));
    b.sensitive_touch_at(used);
    assert!(!b.sensitive_expire_at(after(opened, SENSITIVE_WINDOW + Duration::from_secs(10))));
    assert!(b.sensitive_expire_at(after(used, SENSITIVE_WINDOW)));
}

/// The first touch after the window ran out (a computer that just woke)
/// does not open it again: the close comes all the same.
#[test]
fn a_touch_after_the_window_ran_out_does_not_reopen_it() {
    let (_tmp, b, opened) = vault_with_drawer_open();
    let woke = after(opened, SENSITIVE_WINDOW + Duration::from_secs(1));
    b.sensitive_touch_at(woke);
    assert!(b.sensitive_expire_at(woke));
}

#[test]
fn closing_the_vault_closes_the_drawer() {
    let (_tmp, b, n) = vault_with_marked_note();
    b.sensitive_unlock(PW).unwrap();
    b.lock();
    b.unlock(PW).unwrap();
    assert!(!b.sensitive_open(), "a vault opened again starts closed");
    assert_eq!(refused(b.read_note(&n.id)), "sensitive_locked");
}

/// The key is derived with the vault let go, so the drawer can close
/// meanwhile (by hand, or by the vault closing and opening again): the
/// password typed before that opens nothing.
#[test]
fn a_close_while_the_password_is_checked_wins() {
    let (_tmp, b, n) = vault_with_marked_note();
    assert!(
        b.sensitive_unlock_then(PW, || b.sensitive_lock()).is_err(),
        "closed by hand meanwhile"
    );
    assert!(!b.sensitive_open());
    assert!(
        b.sensitive_unlock_then(PW, || {
            b.lock();
            b.unlock(PW).unwrap();
        })
        .is_err(),
        "the same vault closed and opened again meanwhile"
    );
    assert!(!b.sensitive_open());
    assert_eq!(refused(b.read_note(&n.id)), "sensitive_locked");
    b.sensitive_unlock(PW).unwrap();
    assert!(b.sensitive_open(), "a fresh try opens it");
}

#[test]
fn taking_a_mark_off_needs_the_drawer_open() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let folder = b.create_folder("Diário", None).unwrap();
    let n = b.create_note(None, "doc").unwrap();
    b.note_sensitive_set(&n.id, true).unwrap();
    b.folder_sensitive_set(&folder.id, true).unwrap();

    assert_eq!(
        refused(b.note_sensitive_set(&n.id, false)),
        "sensitive_locked"
    );
    assert_eq!(
        refused(b.folder_sensitive_set(&folder.id, false)),
        "sensitive_locked"
    );
    // Marking again is never refused: it only closes more.
    assert!(b.note_sensitive_set(&n.id, true).unwrap().sensitive);

    b.sensitive_unlock(PW).unwrap();
    assert!(!b.note_sensitive_set(&n.id, false).unwrap().guarded);
    assert!(!b.folder_sensitive_set(&folder.id, false).unwrap().sensitive);
}

#[test]
fn moving_a_note_out_of_a_marked_folder_needs_the_drawer_open() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let marked = b.create_folder("Pacientes", None).unwrap();
    let other = b.create_folder("Aulas", None).unwrap();
    b.folder_sensitive_set(&marked.id, true).unwrap();
    let n = b.create_note(Some(&marked.id), "doc").unwrap();

    assert_eq!(
        refused(b.move_note(&n.id, Some(&other.id))),
        "sensitive_locked"
    );
    assert_eq!(refused(b.move_note(&n.id, None)), "sensitive_locked");
    // Into a marked folder is never refused.
    let loose = b.create_note(None, "doc").unwrap();
    assert!(b.move_note(&loose.id, Some(&marked.id)).unwrap().guarded);

    b.sensitive_unlock(PW).unwrap();
    assert!(!b.move_note(&n.id, Some(&other.id)).unwrap().guarded);
}

#[test]
fn a_mind_map_is_not_copied_out_of_its_mark_while_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let map = b.create_note(None, "mindmap").unwrap();
    b.note_sensitive_set(&map.id, true).unwrap();
    assert_eq!(refused(b.mindmap_read(&map.id)), "sensitive_locked");
    assert_eq!(refused(b.mindmap_to_note(&map.id)), "sensitive_locked");
}

/// A comment made on a guarded note is kept, but the view handed back
/// while the drawer is closed holds none of its threads: otherwise an
/// empty change would read what `comments_read` refuses.
#[test]
fn a_change_to_comments_does_not_read_them_while_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "dor torácica há duas horas")
        .unwrap();
    let at = b.read_note(&n.id).unwrap().version;
    let comment = qn_core::CommentOp::Comment {
        seen: None,
        id: "c1".into(),
        from: 0,
        to: 3,
        text: "rever o ECG".into(),
    };
    let open = b.comments_apply(&n.id, vec![comment], &at).unwrap();
    assert_eq!(open.threads.len(), 1, "an open note shows its threads");

    b.note_sensitive_set(&n.id, true).unwrap();
    assert!(!b.sensitive_open());
    assert_eq!(refused(b.comments_read(&n.id, &at)), "sensitive_locked");
    let closed = b.comments_apply(&n.id, vec![], &at).unwrap();
    assert!(closed.threads.is_empty() && closed.suggestions.is_empty());
    assert!(closed.unread, "the window reads them again once open");

    b.sensitive_unlock(PW).unwrap();
    assert_eq!(b.comments_read(&n.id, &at).unwrap().threads.len(), 1);
}

/// A guarded note that links to an open one is listed among its
/// backlinks by title, without the passage around the link, while the
/// drawer is closed.
#[test]
fn backlinks_from_a_guarded_note_show_no_passage_while_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let target = b.create_note(None, "doc").unwrap();
    b.set_note_text(&target.id, "# Protocolo de sepse").unwrap();
    let from = b.create_note(None, "doc").unwrap();
    let link = format!("# Paciente\nseguiu o [[qn:{}]] na triagem", target.id);
    b.set_note_text(&from.id, &link).unwrap();
    let open = b.linked_references(&target.id).unwrap();
    assert!(!open.notes[0].snippets.is_empty(), "{open:?}");

    b.note_sensitive_set(&from.id, true).unwrap();
    let closed = b.linked_references(&target.id).unwrap();
    assert_eq!(closed.notes.len(), 1, "the note is still named");
    assert!(closed.notes[0].snippets.is_empty(), "{closed:?}");

    b.sensitive_unlock(PW).unwrap();
    let again = b.linked_references(&target.id).unwrap();
    assert!(!again.notes[0].snippets.is_empty());
}

/// A review card from a PDF on a guarded note leaves the queue while the
/// drawer is closed, and comes back when it opens: a card shows the
/// marked passage.
#[test]
fn review_cards_of_a_guarded_note_wait_for_the_drawer() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let line = "Lactato acima de 4 mmol/L.";
    let (note, file) = pdf_note(&b, "sepse.pdf", line);
    let made = highlight(&b, &file, line);
    b.set_review(&file, &made.highlight.id, true).unwrap();
    assert_eq!(b.review_queue().unwrap().due.len(), 1);

    b.note_sensitive_set(&note.id, true).unwrap();
    let closed = b.review_queue().unwrap();
    assert!(closed.due.is_empty(), "{closed:?}");
    assert_eq!(closed.due_count, 0);

    b.sensitive_unlock(PW).unwrap();
    assert_eq!(b.review_queue().unwrap().due.len(), 1);
}

/// The note a PDF mark makes from a note guarded by its own mark takes
/// the mark too, so the passage it holds is never open.
#[test]
fn a_note_made_from_a_marked_pdf_is_marked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let line = "Troponina elevada.";
    let (note, file) = pdf_note(&b, "iam.pdf", line);
    b.note_sensitive_set(&note.id, true).unwrap();
    b.sensitive_unlock(PW).unwrap();
    let made = highlight(&b, &file, line);
    assert!(made.note.sensitive && made.note.guarded, "{:?}", made.note);
    b.sensitive_lock();
    assert_eq!(refused(b.read_note(&made.note.id)), "sensitive_locked");
}
