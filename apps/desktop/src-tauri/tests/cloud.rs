//! The cloud through the window's commands: a key kept in the vault, a
//! choice the user makes, and every job following that choice. A
//! stand-in plays Anthropic, so nothing leaves the machine.

use std::sync::{Arc, Mutex};

use qn_ask::{AskError, CloudProblem, ScriptedLlm};
use qn_core::KdfParams;
use qn_engine_client::EngineClient;
use quark_notes_desktop::ask::BoardShape;
use quark_notes_desktop::backend::{Backend, engine_path};

const PW: &str = "pão de queijo às três da tarde";
const KEY: &str = "sk-ant-api03-chave-de-teste-ABCDEFGHIJKLMNOPQRSTUVWXYZ";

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

/// Plays Anthropic: answers with `reply` and keeps every key it was
/// built with.
fn fake_cloud(b: &Backend, reply: &'static str) -> Arc<Mutex<Vec<String>>> {
    let keys = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&keys);
    b.use_cloud_maker(move |key| {
        kept.lock().unwrap().push(key.to_string());
        Arc::new(ScriptedLlm::new(reply))
    });
    keys
}

#[test]
fn every_job_follows_the_users_choice_and_only_then_gets_the_key() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_llm(Arc::new(ScriptedLlm::new("connect 1 2")));
    let keys = fake_cloud(&b, "align top 1 2");

    // A key kept but not chosen: the model on this computer answers.
    b.cloud_set_key(KEY.to_owned().into()).unwrap();
    let st = b.cloud_status().unwrap();
    assert!(st.has_key && !st.on);
    assert_eq!(st.model, "claude-opus-5-5");
    assert_eq!(
        b.board_arrange(&shapes(), "ligue").unwrap().actions,
        "connect 1 2"
    );
    assert!(
        keys.lock().unwrap().is_empty(),
        "the key left before the choice"
    );
    assert!(!b.ask_status().unwrap().cloud);

    // Chosen: the cloud answers, built with the key from the vault.
    b.cloud_use(true).unwrap();
    assert!(b.ask_status().unwrap().cloud);
    assert!(b.ask_status().unwrap().ready);
    assert_eq!(
        b.board_arrange(&shapes(), "alinhe").unwrap().actions,
        "align top 1 2"
    );
    assert_eq!(keys.lock().unwrap().as_slice(), [KEY]);

    // Off again: back to this computer, and the cloud is not asked.
    b.cloud_use(false).unwrap();
    assert_eq!(
        b.board_arrange(&shapes(), "ligue").unwrap().actions,
        "connect 1 2"
    );
    assert_eq!(keys.lock().unwrap().len(), 1);
}

#[test]
fn the_window_never_reads_the_key_back() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.cloud_set_key(KEY.to_owned().into()).unwrap();
    b.cloud_use(true).unwrap();
    let shown = format!(
        "{}{}",
        serde_json::to_string(&b.cloud_status().unwrap()).unwrap(),
        serde_json::to_string(&b.ask_status().unwrap()).unwrap()
    );
    assert!(!shown.contains("sk-ant-"), "{shown}");
}

#[test]
fn a_bad_paste_a_missing_key_and_a_locked_vault_are_turned_down() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    assert_eq!(b.cloud_use(true).unwrap_err().code, "cloud_key_missing");
    assert_eq!(
        b.cloud_set_key("sk-proj-isso-nao-e-da-anthropic".to_owned().into())
            .unwrap_err()
            .code,
        "cloud_key_invalid"
    );
    assert!(!b.cloud_status().unwrap().has_key);
    // The spaces and line break a copy drags along are dropped.
    b.cloud_set_key(format!("  {KEY}\n").into()).unwrap();
    let keys = fake_cloud(&b, "connect 1 2");
    b.cloud_use(true).unwrap();
    b.board_arrange(&shapes(), "ligue").unwrap();
    assert_eq!(keys.lock().unwrap().as_slice(), [KEY]);

    b.lock();
    assert_eq!(b.cloud_status().unwrap_err().code, "vault_locked");
    assert_eq!(
        b.cloud_set_key(KEY.to_owned().into()).unwrap_err().code,
        "vault_locked"
    );
    assert_eq!(b.cloud_use(false).unwrap_err().code, "vault_locked");
    assert!(!b.ask_status().unwrap().cloud);
    // Unlocked again, the choice is still there.
    b.unlock(PW).unwrap();
    assert!(b.cloud_status().unwrap().on);
}

#[test]
fn forgetting_the_key_brings_the_answers_home() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_llm(Arc::new(ScriptedLlm::new("connect 1 2")));
    let keys = fake_cloud(&b, "align top 1 2");
    b.cloud_set_key(KEY.to_owned().into()).unwrap();
    b.cloud_use(true).unwrap();
    b.cloud_forget_key().unwrap();
    let st = b.cloud_status().unwrap();
    assert!(!st.has_key && !st.on);
    assert_eq!(
        b.board_arrange(&shapes(), "ligue").unwrap().actions,
        "connect 1 2"
    );
    assert!(keys.lock().unwrap().is_empty());
}

/// Fails the way Anthropic can.
struct Fails(CloudProblem);

impl qn_ask::Llm for Fails {
    fn complete(
        &self,
        _system: &str,
        _user: &str,
        _sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        _keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        Err(AskError::Cloud(self.0))
    }

    fn complete_long(
        &self,
        _max_tokens: u64,
        _system: &str,
        _user: &str,
        _sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        _keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<qn_ask::Ended> {
        Err(AskError::Cloud(self.0))
    }
}

#[test]
fn what_went_wrong_in_the_cloud_reaches_the_window_as_advice() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.cloud_set_key(KEY.to_owned().into()).unwrap();
    b.cloud_use(true).unwrap();
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta de retorno").unwrap();
    for (problem, code) in [
        (CloudProblem::KeyRejected, "cloud_key_rejected"),
        (CloudProblem::NoCredit, "cloud_no_credit"),
        (CloudProblem::NotAllowed, "cloud_not_allowed"),
        (CloudProblem::RateLimited, "cloud_rate_limited"),
        (CloudProblem::Busy, "cloud_busy"),
        (CloudProblem::Refused, "cloud_refused"),
        (CloudProblem::Unreachable, "cloud_unreachable"),
        (CloudProblem::Unexpected, "cloud_failed"),
    ] {
        b.use_cloud_maker(move |_| Arc::new(Fails(problem)));
        assert_eq!(b.board_arrange(&shapes(), "ligue").unwrap_err().code, code);
        assert_eq!(b.ask_question("retorno").unwrap_err().code, code);
    }
}
