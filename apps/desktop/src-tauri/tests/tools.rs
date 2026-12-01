//! "Assistente" (the text tools) through the window's commands, with a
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
fn a_draft_comes_back_and_nothing_is_written_until_it_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let folder = b.create_folder("Trabalho", None).unwrap();
    let n = b.create_note(Some(&folder.id), "doc").unwrap();
    b.set_note_text(&n.id, "# Reunião\n\nAna envia o relatório até sexta.")
        .unwrap();
    let llm = ScriptedLlm::new("Tarefas:\n1. Enviar o relatório até sexta");
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));
    let before = b.notes(None).unwrap();

    let out = b.note_tool(&n.id, "tasks", None).unwrap();
    assert_eq!(out.text, "- [ ] Enviar o relatório até sexta");
    assert!(!out.cut);
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert_eq!(user.matches("Reunião").count(), 1, "{user}");
    assert_eq!(b.notes(None).unwrap(), before);

    // Kept apart: a new note beside the original, which is not touched.
    let made = b
        .note_tool_save(&n.id, "tasks", &out.text, "pt-BR")
        .unwrap();
    assert_eq!(made.folder_id.as_deref(), Some(folder.id.as_str()));
    assert_eq!(made.title, "Tarefas: Reunião");
    let body = b.read_note(&made.id).unwrap().body;
    assert_eq!(
        body,
        "# Tarefas: Reunião\n\n- [ ] Enviar o relatório até sexta\n\n---\n\n*Escrito pelo modelo local a partir da nota “Reunião”.*\n"
    );
    assert_eq!(
        b.read_note(&n.id).unwrap().body,
        "# Reunião\n\nAna envia o relatório até sexta."
    );
}

#[test]
fn a_kept_draft_that_leaves_a_block_open_cannot_swallow_the_last_line() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Plano").unwrap();
    let made = b
        .note_tool_save(&n.id, "passage", "Exemplo:\n```\ncódigo", "en")
        .unwrap();
    let body = b.read_note(&made.id).unwrap().body;
    assert!(body.contains("código\n```\n\n---\n\n*Written by"), "{body}");
}

#[test]
fn what_a_window_hands_in_is_checked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Plano").unwrap();
    let bad = |tool: &str, text: &str, locale: &str| {
        b.note_tool_save(&n.id, tool, text, locale)
            .unwrap_err()
            .code
    };
    assert_eq!(bad("delete", "x", "en"), "invalid_input");
    assert_eq!(bad("summary", "  ", "en"), "invalid_input");
    assert_eq!(bad("summary", "x", "fr"), "invalid_input");
    assert_eq!(bad("summary", &"a".repeat(20_001), "en"), "invalid_input");
    // Nothing was made by any of them.
    assert_eq!(b.notes(None).unwrap().len(), 1);
}

#[test]
fn a_passage_needs_a_request_of_the_persons_own_before_a_model_is_needed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Plano do projeto").unwrap();
    // No model at all: these must not get as far as asking for one.
    assert_eq!(
        b.note_tool(&n.id, "passage", None).unwrap_err().code,
        "tools_request_missing"
    );
    assert_eq!(
        b.note_tool(&n.id, "passage", Some(" \n "))
            .unwrap_err()
            .code,
        "tools_request_missing"
    );
    let long = "a".repeat(qn_ask::tools::REQUEST_CHARS + 1);
    let err = b.note_tool(&n.id, "passage", Some(&long)).unwrap_err();
    assert_eq!(err.code, "tools_request_too_long");
    assert_eq!(
        b.note_tool(&n.id, "poem", None).unwrap_err().code,
        "invalid_input"
    );
    let empty = b.create_note(None, "doc").unwrap();
    b.set_note_text(&empty.id, "  \n---\n").unwrap();
    assert_eq!(
        b.note_tool(&empty.id, "summary", None).unwrap_err().code,
        "tools_nothing"
    );
    let board = b.create_note(None, "canvas").unwrap();
    assert_eq!(
        b.note_tool(&board.id, "summary", None).unwrap_err().code,
        "tools_only_text"
    );
    b.lock();
    assert_eq!(
        b.note_tool(&n.id, "summary", None).unwrap_err().code,
        "vault_locked"
    );
}

#[test]
fn a_passage_carries_the_request_and_bad_drafts_are_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Plano do projeto").unwrap();
    let llm = ScriptedLlm::new("O plano tem três etapas.");
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));
    let out = b
        .note_tool(&n.id, "passage", Some("explique\n as etapas"))
        .unwrap();
    assert_eq!(out.text, "O plano tem três etapas.");
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert!(user.ends_with("Request: explique as etapas"), "{user}");

    b.use_llm(Arc::new(Replies(Mutex::new(vec!["NONE"]))));
    assert_eq!(
        b.note_tool(&n.id, "tasks", None).unwrap_err().code,
        "tools_no_tasks"
    );
    b.use_llm(Arc::new(Replies(Mutex::new(vec!["---", "***"]))));
    assert_eq!(
        b.note_tool(&n.id, "summary", None).unwrap_err().code,
        "tools_failed"
    );
}

#[test]
fn a_stop_sent_before_the_draft_starts_ends_that_draft_only() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Plano do projeto").unwrap();
    b.use_llm(Arc::new(ScriptedLlm::new("- Ponto")));
    // A stop sent for this tag before the job starts ends it at once.
    b.ask_cancel_job(7);
    assert_eq!(
        b.note_tool_as(&n.id, "summary", None, Some(7))
            .unwrap_err()
            .code,
        "question_cancelled"
    );
    assert_eq!(
        b.note_tool_as(&n.id, "summary", None, Some(7))
            .unwrap()
            .text,
        "- Ponto"
    );
}

#[test]
fn a_board_or_a_note_in_the_trash_gets_no_draft_kept_beside_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let board = b.create_note(None, "canvas").unwrap();
    assert_eq!(
        b.note_tool_save(&board.id, "summary", "- Ponto", "en")
            .unwrap_err()
            .code,
        "tools_only_text"
    );
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Plano do projeto").unwrap();
    b.use_llm(Arc::new(ScriptedLlm::new("- Ponto")));
    b.trash_note(&n.id).unwrap();
    assert_eq!(
        b.note_tool(&n.id, "summary", None).unwrap_err().code,
        "tools_in_trash"
    );
    assert_eq!(
        b.note_tool_save(&n.id, "summary", "- Ponto", "en")
            .unwrap_err()
            .code,
        "tools_in_trash"
    );
    // Nothing was made: only the two notes, one of them in the trash.
    assert_eq!(b.notes(None).unwrap().len(), 1);
}
