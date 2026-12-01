//! "Pergunte às notas" through the window's commands, with a scripted
//! model in place of llama-server and the hashing stand-in for meaning.

use std::sync::{Arc, Mutex};

use qn_ask::ScriptedLlm;
use qn_core::KdfParams;
use qn_engine_client::EngineClient;
use qn_semantic::HashEmbedder;
use quark_notes_desktop::ask::AskEvent;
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

#[test]
fn the_answer_streams_and_cites_the_note_it_came_from() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let cardio = b.create_note(None, "doc").unwrap();
    b.set_note_text(&cardio.id, "Consulta\nVoltar ao cardiologista em março")
        .unwrap();
    let cake = b.create_note(None, "doc").unwrap();
    b.set_note_text(&cake.id, "Bolo\nReceita de bolo de cenoura")
        .unwrap();
    b.use_embedder(Arc::new(HashEmbedder::default()));
    while b.index_step().unwrap() > 0 {}

    // Nothing chosen and no stand-in: the dialog offers the models.
    let st = b.ask_status().unwrap();
    assert_eq!(st.models.len(), 3);
    assert!(st.models.iter().all(|m| !m.installed));
    assert!(st.chosen.is_none() && !st.ready);
    assert!(st.models.iter().any(|m| m.id == st.recommended));
    assert!(b.ask_choose("qwen3-1.7b-q8_0").is_err(), "not downloaded");

    let llm = ScriptedLlm::new("Você volta ao cardiologista em março [1].");
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));
    let heard = Arc::new(Mutex::new(String::new()));
    let sources = Arc::new(Mutex::new(Vec::new()));
    let (h, s) = (Arc::clone(&heard), Arc::clone(&sources));
    b.set_ask_notifier(move |e| match e {
        AskEvent::Texto { texto } => h.lock().unwrap().push_str(&texto),
        AskEvent::Fontes { fontes } => {
            // Before any text, so the window can link [1] as it appears.
            assert!(h.lock().unwrap().is_empty());
            *s.lock().unwrap() = fontes;
        }
        _ => {}
    });

    let a = b.ask_question("quando volto ao cardiologista?").unwrap();
    assert_eq!(a.cited_notes(), vec![cardio.id.as_str()]);
    assert_eq!(*heard.lock().unwrap(), a.text);
    assert_eq!(*sources.lock().unwrap(), a.sources);
    assert!(!a.not_found);
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert!(user.contains("Voltar ao cardiologista em março"));
    assert!(user.contains("quando volto ao cardiologista?"));

    assert!(b.ask_question("   ").is_err());

    // Locked: no passages, no answer.
    b.lock();
    assert!(b.ask_question("cardiologista").is_err());
}

#[test]
fn trashed_notes_are_never_handed_to_the_model() {
    // Without the meaning model only words count, and the only note with
    // them is in the trash: the answer is "not in your notes" and the
    // model is never woken.
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let gone = b.create_note(None, "doc").unwrap();
    b.set_note_text(&gone.id, "Senha\nA senha do cofre antigo é girassol")
        .unwrap();
    b.trash_note(&gone.id).unwrap();
    let llm = ScriptedLlm::new("girassol [1]");
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));
    let a = b.ask_question("senha do cofre antigo").unwrap();
    assert!(a.not_found);
    assert!(seen.lock().unwrap().is_none());
}

/// A model that writes one piece, then has the vault locked under it, then
/// tries to write another.
struct LockedMidway {
    backend: Mutex<Option<Arc<Backend>>>,
}

impl qn_ask::Llm for LockedMidway {
    fn complete(
        &self,
        _system: &str,
        _user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        _keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        if sink("Antes do cofre trancar ").is_break() {
            return Err(qn_ask::AskError::Cancelled);
        }
        let b = self.backend.lock().unwrap().take().unwrap();
        b.lock();
        if sink("e depois [1].").is_break() {
            return Err(qn_ask::AskError::Cancelled);
        }
        Ok(())
    }
}

#[test]
fn locking_cuts_off_an_answer_in_the_middle() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta\nVoltar ao cardiologista em março")
        .unwrap();
    let llm = Arc::new(LockedMidway {
        backend: Mutex::new(Some(Arc::clone(&b))),
    });
    b.use_llm(llm);
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h = Arc::clone(&heard);
    b.set_ask_notifier(move |e| h.lock().unwrap().push(e));

    assert!(b.ask_question("cardiologista").is_err());
    let heard = heard.lock().unwrap();
    assert!(
        !heard
            .iter()
            .any(|e| matches!(e, AskEvent::Texto { texto } if texto.contains("depois"))),
        "nothing reaches the window after the lock: {heard:?}"
    );
    assert!(b.ask_prepare().is_err(), "no server starts while locked");
}

#[test]
fn a_model_file_that_cannot_be_deleted_stays_chosen() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let models = tmp.path().join("modelos");
    std::fs::create_dir_all(models.join("llm/Qwen3-1.7B-Q8_0.gguf")).unwrap();
    std::fs::write(
        models.join("perguntas.json"),
        br#"{"model":"qwen3-1.7b-q8_0"}"#,
    )
    .unwrap();
    // A folder where the file should be: deleting it fails.
    assert!(b.ask_remove("qwen3-1.7b-q8_0").is_err());
    assert_eq!(
        b.ask_status().unwrap().chosen.as_deref(),
        Some("qwen3-1.7b-q8_0")
    );
    std::fs::remove_dir(models.join("llm/Qwen3-1.7B-Q8_0.gguf")).unwrap();
    b.ask_remove("qwen3-1.7b-q8_0").unwrap();
    assert!(b.ask_status().unwrap().chosen.is_none());
    let saved = std::fs::read_to_string(models.join("perguntas.json")).unwrap();
    assert!(!saved.contains("qwen3"));
}
