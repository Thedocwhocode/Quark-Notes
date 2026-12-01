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
