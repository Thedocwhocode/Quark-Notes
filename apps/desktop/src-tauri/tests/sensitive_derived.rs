//! What leaves a sensitive note by other ways than its own text (phase 20,
//! deliverable 8b2b3): a diagram sketched from it gives the board its
//! mark; its boxes never become tasks, which show with no drawer; sharing
//! it needs the drawer open, as exporting does; and the look at what the
//! server sees of a manuscript whose versions copy a sensitive chapter
//! waits for the drawer too.

mod common;

use std::sync::Arc;

use common::{PW, backend, board, model, text_note as note};
use quark_notes_desktop::backend::Backend;

const FLOW: &str = "flowchart TD\n  A[Consulta] --> B{Exame normal?}\n  B -->|sim| C[Alta]\n  B -->|não| D[Retorno]";

/// A model that sketches every note as [`FLOW`].
fn sketcher(b: &Backend) {
    b.use_llm(Arc::new(model(|_, sink, _| {
        let _ = sink(&format!("```mermaid\n{FLOW}\n```"));
        Ok(())
    })));
}

#[test]
fn a_diagram_of_a_sensitive_note_gives_the_board_its_mark() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    sketcher(&b);
    let secret = note(
        &b,
        "# Prontuário\n\nConsulta de Silva, depois retorno.",
        true,
    );
    let open = note(&b, "# Rotina\n\nConsulta, depois retorno.", false);
    let quadro = board(&b);

    // An open note's sketch leaves the board as it was.
    let out = b.note_diagram_for(&open, Some(&quadro), None).unwrap();
    assert_eq!(out.mermaid, FLOW);
    let plain = b.read_note(&quadro).unwrap().note;
    assert!(!plain.sensitive && !plain.guarded);
    assert_eq!(out.board.as_ref(), Some(&plain));

    // A sensitive one's marks the board before the sketch comes back, and
    // the answer says so, for the window to guard the board at once.
    b.sensitive_unlock(PW).unwrap();
    let out = b.note_diagram_for(&secret, Some(&quadro), None).unwrap();
    assert_eq!(out.mermaid, FLOW);
    let marked = b.read_note(&quadro).unwrap().note;
    assert!(marked.sensitive && marked.guarded, "{marked:?}");
    assert_eq!(out.board.as_ref(), Some(&marked));
    b.sensitive_lock();
    assert_eq!(b.read_note(&quadro).unwrap_err().code, "sensitive_locked");
    // A note is never its own board.
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(
        b.note_diagram_for(&secret, Some(&secret), None)
            .unwrap_err()
            .code,
        "diagram_only_text"
    );
}

#[test]
fn a_drawer_that_closes_while_the_sketch_is_made_leaves_the_board_unmarked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = note(
        &b,
        "# Prontuário\n\nConsulta de Silva, depois retorno.",
        true,
    );
    let quadro = board(&b);
    let closer = Arc::clone(&b);
    b.use_llm(Arc::new(model(move |_, sink, _| {
        closer.sensitive_lock();
        let _ = sink(&format!("```mermaid\n{FLOW}\n```"));
        Ok(())
    })));
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(
        b.note_diagram_for(&secret, Some(&quadro), None)
            .unwrap_err()
            .code,
        "sensitive_locked"
    );
    let board_now = b.read_note(&quadro).unwrap().note;
    assert!(
        !board_now.sensitive,
        "the board took a mark for a sketch it never got"
    );
}

#[test]
fn a_sensitive_notes_boxes_never_become_tasks() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let boxes = "# Plantão\n\n- [ ] Ligar para Silva sobre o exame\n";
    let secret = note(&b, boxes, true);
    let open = note(&b, boxes, false);
    let today = "2026-12-20";
    // Closed or open, the planner would show the box's words with no drawer.
    assert_eq!(
        b.tasks_from_note(&secret, boxes, today, "pt-BR")
            .unwrap_err()
            .code,
        "tasks_note_sensitive"
    );
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(
        b.tasks_from_note(&secret, boxes, today, "pt-BR")
            .unwrap_err()
            .code,
        "tasks_note_sensitive"
    );
    assert!(
        b.tasks_list(today).unwrap().tasks.is_empty(),
        "a task was made"
    );
    // An open note's boxes still do.
    let made = b.tasks_from_note(&open, boxes, today, "pt-BR").unwrap();
    assert_eq!(made.added.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sensitive_note_is_shared_only_with_the_drawer_open() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let secret = note(&b, "# Prontuário\n\nSilva.", true);
    let open = note(&b, "# Pauta\n\nitem 1", false);
    let code = "codigo-de-teste";
    // Closed, the guard answers before anything else is tried.
    assert_eq!(
        b.share_note(&secret, code, "editor")
            .await
            .unwrap_err()
            .code,
        "sensitive_locked"
    );
    // Open (and an open note at any time), it goes on to need sync.
    assert_eq!(
        b.share_note(&open, code, "editor").await.unwrap_err().code,
        "sync_needed_to_share"
    );
    b.sensitive_unlock(PW).unwrap();
    assert_eq!(
        b.share_note(&secret, code, "editor")
            .await
            .unwrap_err()
            .code,
        "sync_needed_to_share"
    );
}
