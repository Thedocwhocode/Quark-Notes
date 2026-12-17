//! "Organizar o quadro" through the window's commands, with a scripted
//! model in place of llama-server.

mod common;

use std::sync::Arc;

use common::{WAIT, backend, board, replies, shapes, waiting};
use qn_ask::ScriptedLlm;
use quark_notes_desktop::ask::BoardShape;

#[test]
fn a_request_comes_back_as_actions_the_canvas_reads_and_nothing_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = board(&b);
    let before = b.notes(None).unwrap();
    let llm = ScriptedLlm::new("Claro:\nconnect 1 2 \"depois\"\nalign top 1 2");
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));

    let out = b
        .board_arrange(
            &id,
            &shapes(),
            "ligue a coleta à análise e alinhe pelo topo",
        )
        .unwrap();
    assert_eq!(out.actions, "connect 1 2 \"depois\"\nalign top 1 2");
    assert!(qn_canvas::actions::parse(&out.actions, 2).is_ok());
    // The model saw the list, numbered, and the request last.
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert!(user.contains("1. box: Coleta\n2. box: Análise"), "{user}");
    assert!(user.ends_with("Request: ligue a coleta à análise e alinhe pelo topo"));
    // Only the board changes, later, through its own history.
    assert_eq!(b.notes(None).unwrap(), before);
}

#[test]
fn actions_the_canvas_turns_down_twice_are_reported_not_guessed_at() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = board(&b);
    // Shape 3 is not on a list of two, twice.
    b.use_llm(Arc::new(replies(vec!["connect 1 3", "align left 1 3"])));
    assert_eq!(
        b.board_arrange(&id, &shapes(), "ligue").unwrap_err().code,
        "board_failed"
    );
    // A first reply turned down and a second one that reads is used.
    b.use_llm(Arc::new(replies(vec!["connect 1 3", "connect 1 2"])));
    assert_eq!(
        b.board_arrange(&id, &shapes(), "ligue").unwrap().actions,
        "connect 1 2"
    );
}

#[test]
fn what_cannot_be_asked_is_turned_down_before_a_model_is_needed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = board(&b);
    // No model at all: these must not get as far as asking for one.
    assert_eq!(
        b.board_arrange(&id, &shapes(), " ?! ").unwrap_err().code,
        "board_nothing"
    );
    let long = "a".repeat(qn_ask::board::REQUEST_CHARS + 1);
    assert_eq!(
        b.board_arrange(&id, &shapes(), &long).unwrap_err().code,
        "board_request_too_long"
    );
    let many: Vec<BoardShape> = (0..=qn_canvas::actions::MAX_SHAPES)
        .map(|i| BoardShape {
            kind: "box".into(),
            label: format!("Forma {i}"),
        })
        .collect();
    assert_eq!(
        b.board_arrange(&id, &many, "alinhe").unwrap_err().code,
        "board_too_many_shapes"
    );
    b.lock();
    assert_eq!(
        b.board_arrange(&id, &shapes(), "alinhe").unwrap_err().code,
        "vault_locked"
    );
}

#[test]
fn arranging_holds_the_model_alone_and_a_stop_hands_nothing_to_the_board() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let id = board(&b);
    let id2 = id.clone();
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta de retorno").unwrap();
    let (on_start, go) = waiting(&b, "connect 1 2");

    let b2 = Arc::clone(&b);
    let job = std::thread::spawn(move || b2.board_arrange(&id2, &shapes(), "ligue"));
    on_start
        .recv_timeout(WAIT)
        .expect("the model was never asked");
    assert_eq!(
        b.ask_question("retorno").unwrap_err().code,
        "model_busy_arranging"
    );
    assert_eq!(
        b.note_diagram(&n.id).unwrap_err().code,
        "model_busy_arranging"
    );
    assert_eq!(
        b.board_arrange(&id, &shapes(), "ligue").unwrap_err().code,
        "model_busy_arranging"
    );
    b.ask_cancel();
    go.send(()).unwrap();
    assert_eq!(job.join().unwrap().unwrap_err().code, "question_cancelled");
}
