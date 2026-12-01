//! "Diagrama a partir da nota" through the window's commands, with a
//! scripted model in place of llama-server.

use std::sync::{Arc, Mutex};

use qn_ask::ScriptedLlm;
use qn_core::KdfParams;
use qn_engine_client::EngineClient;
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

const FLOW: &str = "flowchart TD\n  A[Consulta] --> B{Exame normal?}\n  B -->|sim| C[Alta]\n  B -->|não| D[Retorno]";

#[test]
fn a_note_comes_back_as_a_flowchart_the_canvas_reads_and_nothing_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(
        &n.id,
        "# Consulta\n\nSe o exame for normal, alta; senão, retorno.",
    )
    .unwrap();
    let before = b.notes(None).unwrap();
    let llm = ScriptedLlm::new(&format!("```mermaid\n{FLOW}\n```"));
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));

    let out = b.note_diagram(&n.id).unwrap();
    assert_eq!(out.mermaid, FLOW);
    assert!(!out.cut);
    assert!(qn_canvas::mermaid::parse(&out.mermaid).is_ok());
    // The model read the note once, with its title said once.
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert_eq!(user.matches("Consulta").count(), 1, "{user}");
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
fn a_sketch_the_canvas_turns_down_twice_is_reported_not_guessed_at() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Etapas do projeto").unwrap();
    b.use_llm(Arc::new(Replies(Mutex::new(vec![
        "sequenceDiagram\nA->>B: oi",
        "pie title Etapas",
    ]))));
    assert_eq!(b.note_diagram(&n.id).unwrap_err().code, "diagram_failed");

    // A first reply turned down and a second one that reads is used.
    b.use_llm(Arc::new(Replies(Mutex::new(vec!["nada aqui", FLOW]))));
    assert_eq!(b.note_diagram(&n.id).unwrap().mermaid, FLOW);
}

#[test]
fn what_cannot_be_drawn_is_turned_down_before_a_model_is_needed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    // No model at all: these must not get as far as asking for one.
    let empty = b.create_note(None, "doc").unwrap();
    b.set_note_text(&empty.id, "  \n---\n").unwrap();
    assert_eq!(
        b.note_diagram(&empty.id).unwrap_err().code,
        "diagram_nothing"
    );
    let board = b.create_note(None, "canvas").unwrap();
    assert_eq!(
        b.note_diagram(&board.id).unwrap_err().code,
        "diagram_only_text"
    );
    b.lock();
    assert_eq!(b.note_diagram(&empty.id).unwrap_err().code, "vault_locked");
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
        // Waits for "go"; once the test drops its end, it waits no more.
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            self.go.lock().unwrap().recv_timeout(WAIT)
        {
            panic!("the test never said go to the model");
        }
        if !keep_going() || sink(FLOW).is_break() {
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
fn a_diagram_holds_the_model_alone_and_a_stop_hands_nothing_to_the_board() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta\nVoltar ao cardiologista em março")
        .unwrap();
    let (started, on_start) = std::sync::mpsc::channel();
    let (go, on_go) = std::sync::mpsc::channel();
    b.use_llm(Arc::new(Waits {
        started,
        go: Mutex::new(on_go),
    }));

    let b2 = Arc::clone(&b);
    let id = n.id.clone();
    let job = std::thread::spawn(move || b2.note_diagram(&id));
    on_start
        .recv_timeout(WAIT)
        .expect("the model was never asked");
    assert_eq!(
        b.ask_question("cardiologista").unwrap_err().code,
        "model_busy_drawing"
    );
    assert_eq!(
        b.note_translate(&n.id, "en").unwrap_err().code,
        "model_busy_drawing"
    );
    assert_eq!(
        b.note_diagram(&n.id).unwrap_err().code,
        "model_busy_drawing"
    );
    b.ask_cancel();
    go.send(()).unwrap();
    assert_eq!(job.join().unwrap().unwrap_err().code, "question_cancelled");

    // Free again once it ended, and a translation running keeps a diagram out.
    let b3 = Arc::clone(&b);
    let id = n.id.clone();
    let job = std::thread::spawn(move || b3.note_translate(&id, "en"));
    on_start
        .recv_timeout(WAIT)
        .expect("the translation never asked the model");
    assert_eq!(
        b.note_diagram(&n.id).unwrap_err().code,
        "model_busy_translating"
    );
    drop(go);
    let _ = job.join().unwrap();
    b.use_llm(Arc::new(ScriptedLlm::new(FLOW)));
    assert_eq!(b.note_diagram(&n.id).unwrap().mermaid, FLOW);
}

#[test]
fn a_stop_tagged_for_another_job_leaves_the_diagram_running() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta\nVoltar em março").unwrap();
    let (started, on_start) = std::sync::mpsc::channel();
    let (go, on_go) = std::sync::mpsc::channel();
    b.use_llm(Arc::new(Waits {
        started,
        go: Mutex::new(on_go),
    }));

    // A late stop from translation 7 must not end diagram 8.
    let b2 = Arc::clone(&b);
    let id = n.id.clone();
    let job = std::thread::spawn(move || b2.note_diagram_as(&id, Some(8)));
    on_start
        .recv_timeout(WAIT)
        .expect("the model was never asked");
    b.ask_cancel_job(7);
    go.send(()).unwrap();
    assert_eq!(job.join().unwrap().unwrap().mermaid, FLOW);

    // Its own tag stops it.
    let b3 = Arc::clone(&b);
    let id = n.id.clone();
    let job = std::thread::spawn(move || b3.note_diagram_as(&id, Some(9)));
    on_start
        .recv_timeout(WAIT)
        .expect("the model was never asked");
    b.ask_cancel_job(9);
    go.send(()).unwrap();
    assert_eq!(job.join().unwrap().unwrap_err().code, "question_cancelled");
}

#[test]
fn a_stop_pressed_before_the_diagram_got_the_model_still_stops_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta\nVoltar em março").unwrap();
    let llm = ScriptedLlm::new(FLOW);
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));

    // "Parar" right after "Desenhar": the stop arrives first.
    b.ask_cancel_job(5);
    assert_eq!(
        b.note_diagram_as(&n.id, Some(5)).unwrap_err().code,
        "question_cancelled"
    );
    assert!(seen.lock().unwrap().is_none(), "the model was asked anyway");

    // The stop is used up: the next diagram runs, and so does one after a
    // stop that named another job.
    assert_eq!(b.note_diagram_as(&n.id, Some(6)).unwrap().mermaid, FLOW);
    b.ask_cancel_job(41);
    assert_eq!(b.note_diagram_as(&n.id, Some(42)).unwrap().mermaid, FLOW);
    // That other job passing did not throw the stop away: job 41, coming
    // in after it, is still stopped, and only then is the stop used up.
    assert_eq!(
        b.note_diagram_as(&n.id, Some(41)).unwrap_err().code,
        "question_cancelled"
    );
    assert_eq!(b.note_diagram_as(&n.id, Some(41)).unwrap().mermaid, FLOW);
}
