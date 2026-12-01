//! "Organizar o quadro" through the window's commands, with a scripted
//! model in place of llama-server.

use std::sync::{Arc, Mutex};

use qn_ask::ScriptedLlm;
use qn_core::KdfParams;
use qn_engine_client::EngineClient;
use quark_notes_desktop::ask::BoardShape;
use quark_notes_desktop::backend::{Backend, engine_path};

const PW: &str = "pão de queijo às três da tarde";

fn backend(dir: &std::path::Path) -> Arc<Backend> {
    let b = Arc::new(Backend::new(
        dir.join("vault"),
        EngineClient::new(engine_path()),
        KdfParams::insecure_fast(),
    ));
    b.set_models_dir(dir.join("modelos"));
    b.create(PW).unwrap();
    b
}

fn shapes() -> Vec<BoardShape> {
    vec![
        BoardShape {
            kind: "box".into(),
            label: "Coleta".into(),
        },
        BoardShape {
            kind: "box".into(),
            label: "Análise".into(),
        },
    ]
}

#[test]
fn a_request_comes_back_as_actions_the_canvas_reads_and_nothing_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let before = b.notes(None).unwrap();
    let llm = ScriptedLlm::new("Claro:\nconnect 1 2 \"depois\"\nalign top 1 2");
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));

    let out = b
        .board_arrange(&shapes(), "ligue a coleta à análise e alinhe pelo topo")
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

/// Answers each call with the next reply in the list.
struct Replies(Mutex<Vec<&'static str>>);

impl qn_ask::Llm for Replies {
    fn complete(
        &self,
        _system: &str,
        _user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        _keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        let reply = self.0.lock().unwrap().remove(0);
        let _ = sink(reply);
        Ok(())
    }

    fn complete_long(
        &self,
        _max_tokens: u64,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<qn_ask::Ended> {
        self.complete(system, user, sink, keep_going)?;
        Ok(qn_ask::Ended::Whole)
    }
}

#[test]
fn actions_the_canvas_turns_down_twice_are_reported_not_guessed_at() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    // Shape 3 is not on a list of two, twice.
    b.use_llm(Arc::new(Replies(Mutex::new(vec![
        "connect 1 3",
        "align left 1 3",
    ]))));
    assert_eq!(
        b.board_arrange(&shapes(), "ligue").unwrap_err().code,
        "board_failed"
    );
    // A first reply turned down and a second one that reads is used.
    b.use_llm(Arc::new(Replies(Mutex::new(vec![
        "connect 1 3",
        "connect 1 2",
    ]))));
    assert_eq!(
        b.board_arrange(&shapes(), "ligue").unwrap().actions,
        "connect 1 2"
    );
}

#[test]
fn what_cannot_be_asked_is_turned_down_before_a_model_is_needed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    // No model at all: these must not get as far as asking for one.
    assert_eq!(
        b.board_arrange(&shapes(), " ?! ").unwrap_err().code,
        "board_nothing"
    );
    let long = "a".repeat(qn_ask::board::REQUEST_CHARS + 1);
    assert_eq!(
        b.board_arrange(&shapes(), &long).unwrap_err().code,
        "board_request_too_long"
    );
    let many: Vec<BoardShape> = (0..=qn_canvas::actions::MAX_SHAPES)
        .map(|i| BoardShape {
            kind: "box".into(),
            label: format!("Forma {i}"),
        })
        .collect();
    assert_eq!(
        b.board_arrange(&many, "alinhe").unwrap_err().code,
        "board_too_many_shapes"
    );
    b.lock();
    assert_eq!(
        b.board_arrange(&shapes(), "alinhe").unwrap_err().code,
        "vault_locked"
    );
}

struct Waits {
    started: std::sync::mpsc::Sender<()>,
    go: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl qn_ask::Llm for Waits {
    fn complete(
        &self,
        _system: &str,
        _user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        let _ = self.started.send(());
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            self.go.lock().unwrap().recv_timeout(WAIT)
        {
            panic!("the test never said go to the model");
        }
        if !keep_going() || sink("connect 1 2").is_break() {
            return Err(qn_ask::AskError::Cancelled);
        }
        Ok(())
    }

    fn complete_long(
        &self,
        _max_tokens: u64,
        system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<qn_ask::Ended> {
        self.complete(system, user, sink, keep_going)?;
        Ok(qn_ask::Ended::Whole)
    }
}

const WAIT: std::time::Duration = std::time::Duration::from_secs(30);

#[test]
fn arranging_holds_the_model_alone_and_a_stop_hands_nothing_to_the_board() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta de retorno").unwrap();
    let (started, on_start) = std::sync::mpsc::channel();
    let (go, on_go) = std::sync::mpsc::channel();
    b.use_llm(Arc::new(Waits {
        started,
        go: Mutex::new(on_go),
    }));

    let b2 = Arc::clone(&b);
    let job = std::thread::spawn(move || b2.board_arrange(&shapes(), "ligue"));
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
        b.board_arrange(&shapes(), "ligue").unwrap_err().code,
        "model_busy_arranging"
    );
    b.ask_cancel();
    go.send(()).unwrap();
    assert_eq!(job.join().unwrap().unwrap_err().code, "question_cancelled");
}
