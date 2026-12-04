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
    // A folder that is not empty where the file is set aside: clearing
    // the way fails, so nothing moves and nothing is unchosen.
    let aside = models.join("llm/Qwen3-1.7B-Q8_0.gguf.apagando");
    std::fs::create_dir_all(aside.join("dentro")).unwrap();
    assert!(b.ask_remove("qwen3-1.7b-q8_0").is_err());
    assert_eq!(
        b.ask_status().unwrap().chosen.as_deref(),
        Some("qwen3-1.7b-q8_0")
    );
    assert!(models.join("llm/Qwen3-1.7B-Q8_0.gguf").exists());
    std::fs::remove_dir_all(&aside).unwrap();
    std::fs::remove_dir(models.join("llm/Qwen3-1.7B-Q8_0.gguf")).unwrap();
    b.ask_remove("qwen3-1.7b-q8_0").unwrap();
    assert!(b.ask_status().unwrap().chosen.is_none());
    let saved = std::fs::read_to_string(models.join("perguntas.json")).unwrap();
    assert!(!saved.contains("qwen3"));
}

#[test]
fn a_choice_that_cannot_be_saved_keeps_the_model_and_the_choice() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let models = tmp.path().join("modelos");
    let file = models.join("llm/Qwen3-1.7B-Q8_0.gguf");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"modelo").unwrap();
    std::fs::write(
        models.join("perguntas.json"),
        br#"{"model":"qwen3-1.7b-q8_0"}"#,
    )
    .unwrap();
    // A folder where the settings are written first: saving fails after
    // the model was already set aside.
    std::fs::create_dir_all(models.join("perguntas.json.tmp/dentro")).unwrap();
    assert!(b.ask_remove("qwen3-1.7b-q8_0").is_err());
    assert_eq!(
        std::fs::read(&file).unwrap(),
        b"modelo",
        "the file came back"
    );
    assert!(!models.join("llm/Qwen3-1.7B-Q8_0.gguf.apagando").exists());
    assert_eq!(
        b.ask_status().unwrap().chosen.as_deref(),
        Some("qwen3-1.7b-q8_0")
    );
    let saved = std::fs::read_to_string(models.join("perguntas.json")).unwrap();
    assert!(saved.contains("qwen3-1.7b-q8_0"));

    std::fs::remove_dir_all(models.join("perguntas.json.tmp")).unwrap();
    b.ask_remove("qwen3-1.7b-q8_0").unwrap();
    assert!(!file.exists());
    assert!(!models.join("llm/Qwen3-1.7B-Q8_0.gguf.apagando").exists());
    assert!(b.ask_status().unwrap().chosen.is_none());
}

#[test]
fn a_removal_cut_short_puts_the_model_back() {
    // The app closed after setting the model aside and before saving the
    // empty choice: the saved choice still names the model.
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("modelos");
    let file = models.join("llm/Qwen3-1.7B-Q8_0.gguf");
    let aside = models.join("llm/Qwen3-1.7B-Q8_0.gguf.apagando");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&aside, b"modelo").unwrap();
    std::fs::write(
        models.join("perguntas.json"),
        br#"{"model":"qwen3-1.7b-q8_0"}"#,
    )
    .unwrap();
    // On the next run the first read of the choice puts it back.
    let b = backend(tmp.path());
    assert_eq!(
        b.ask_status().unwrap().chosen.as_deref(),
        Some("qwen3-1.7b-q8_0")
    );
    assert_eq!(std::fs::read(&file).unwrap(), b"modelo");
    assert!(!aside.exists());
    // And removing it again deletes it for good.
    b.ask_remove("qwen3-1.7b-q8_0").unwrap();
    assert!(!file.exists() && !aside.exists());
    assert!(b.ask_status().unwrap().chosen.is_none());

    // A model downloaded again while a stale copy sat aside: the stale
    // copy goes, the new file stays.
    std::fs::write(&file, b"novo").unwrap();
    std::fs::write(&aside, b"velho").unwrap();
    let b = backend(&tmp.path().join("outra"));
    b.set_models_dir(models);
    let _ = b.ask_status().unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"novo");
    assert!(!aside.exists());
}

#[test]
fn a_set_aside_model_that_cannot_be_dealt_with_is_reported_and_retried() {
    // A model downloaded again while a stale copy sat aside, but the stale
    // copy cannot be deleted yet (here: a non-empty directory in its place).
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("modelos");
    let file = models.join("llm/Qwen3-1.7B-Q8_0.gguf");
    let aside = models.join("llm/Qwen3-1.7B-Q8_0.gguf.apagando");
    std::fs::create_dir_all(aside.join("preso")).unwrap();
    std::fs::write(&file, b"novo").unwrap();
    let b = backend(tmp.path());
    // The window is told, and the choice is still read.
    let st = b.ask_status().unwrap();
    assert!(
        st.error
            .as_ref()
            .is_some_and(|e| e.code == "model_set_aside_stuck")
    );
    assert!(aside.exists());
    // Once the fault clears, the next read tries again and heals it.
    std::fs::remove_dir_all(&aside).unwrap();
    std::fs::write(&aside, b"velho").unwrap();
    let st = b.ask_status().unwrap();
    assert!(st.error.is_none());
    assert!(!aside.exists());
    assert_eq!(std::fs::read(&file).unwrap(), b"novo");
}

#[test]
fn a_folder_that_cannot_be_looked_into_is_not_taken_for_an_empty_one() {
    // The first read cannot look inside the models folder (here: a plain
    // file stands where the folder should be, so looking fails with
    // something other than "not found").
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("modelos");
    let llm = models.join("llm");
    std::fs::create_dir_all(&models).unwrap();
    std::fs::write(&llm, b"").unwrap();
    std::fs::write(
        models.join("perguntas.json"),
        br#"{"model":"qwen3-1.7b-q8_0"}"#,
    )
    .unwrap();
    let b = backend(tmp.path());
    let st = b.ask_status().unwrap();
    assert!(
        st.error
            .as_ref()
            .is_some_and(|e| e.code == "model_set_aside_stuck")
    );
    // Once the folder can be read, the next read finds the model set aside
    // and puts it back.
    std::fs::remove_file(&llm).unwrap();
    std::fs::create_dir_all(&llm).unwrap();
    std::fs::write(llm.join("Qwen3-1.7B-Q8_0.gguf.apagando"), b"modelo").unwrap();
    let st = b.ask_status().unwrap();
    assert!(st.error.is_none());
    assert_eq!(st.chosen.as_deref(), Some("qwen3-1.7b-q8_0"));
    assert_eq!(
        std::fs::read(llm.join("Qwen3-1.7B-Q8_0.gguf")).unwrap(),
        b"modelo"
    );
}

#[test]
fn choices_made_at_once_end_on_the_same_model_on_disk_and_in_memory() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let llm = tmp.path().join("modelos/llm");
    std::fs::create_dir_all(&llm).unwrap();
    // Sparse files of the right size count as downloaded.
    for (name, len) in [
        ("Qwen3-1.7B-Q8_0.gguf", 1_834_426_016u64),
        ("Qwen3-4B-Q4_K_M.gguf", 2_497_280_256),
    ] {
        std::fs::File::create(llm.join(name))
            .unwrap()
            .set_len(len)
            .unwrap();
    }
    let ids = ["qwen3-1.7b-q8_0", "qwen3-4b-q4_k_m"];
    let threads: Vec<_> = (0..8)
        .map(|i| {
            let b = Arc::clone(&b);
            std::thread::spawn(move || {
                for _ in 0..25 {
                    b.ask_choose(ids[i % 2]).unwrap();
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    let chosen = b.ask_status().unwrap().chosen.unwrap();
    let saved = std::fs::read_to_string(tmp.path().join("modelos/perguntas.json")).unwrap();
    assert!(saved.contains(&chosen), "{saved} vs {chosen}");
}

#[test]
fn a_model_file_that_does_not_match_its_checksum_is_refused_at_every_start() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta\nVoltar ao cardiologista em março")
        .unwrap();
    let llm = tmp.path().join("modelos/llm");
    std::fs::create_dir_all(&llm).unwrap();
    // The right size, so it counts as downloaded; zeros, so it is not the
    // file the checksum names.
    std::fs::File::create(llm.join("Qwen3-1.7B-Q8_0.gguf"))
        .unwrap()
        .set_len(1_834_426_016)
        .unwrap();
    b.ask_choose("qwen3-1.7b-q8_0").unwrap();
    for _ in 0..2 {
        let e = b.ask_question("cardiologista").unwrap_err();
        assert_eq!(e.code, "model_checksum", "{e}");
    }
}

#[test]
fn a_conversation_carries_on_after_the_vault_is_locked_and_opened_again() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let cardio = b.create_note(None, "doc").unwrap();
    b.set_note_text(
        &cardio.id,
        "Consulta cardiologista\nVoltar em março. Levar o exame de sangue.",
    )
    .unwrap();
    b.use_embedder(Arc::new(HashEmbedder::default()));
    while b.index_step().unwrap() > 0 {}
    let llm = ScriptedLlm::new("Em março [1].");
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));

    let first = b.ask_in("quando volto ao cardiologista?", None).unwrap();
    assert!(!first.conversation.is_empty());
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert!(
        !user.contains("<conversa>"),
        "nothing before the first turn"
    );

    b.lock();
    b.unlock(PW).unwrap();
    assert_eq!(b.ask_conversations().unwrap().len(), 1);

    // "o exame" alone names no note: the earlier question finds it.
    let second = b.ask_in("e o exame?", Some(&first.conversation)).unwrap();
    assert_eq!(second.conversation, first.conversation);
    assert_eq!(second.answer.cited_notes(), vec![cardio.id.as_str()]);
    let (system, user) = seen.lock().unwrap().clone().unwrap();
    assert!(system.contains("conversa anterior"));
    assert!(user.contains("Usuário: quando volto ao cardiologista?"));
    assert!(
        user.contains("Assistente: Em março."),
        "old [n] marks are dropped"
    );

    let messages = b.ask_conversation(&first.conversation).unwrap();
    let texts: Vec<_> = messages.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "quando volto ao cardiologista?",
            "Em março [1].",
            "e o exame?",
            "Em março [1]."
        ]
    );
    assert_eq!(messages[1].sources[0].note_id, cardio.id);
    // The conversation is not a note.
    let notes: Vec<_> = b.notes(None).unwrap().into_iter().map(|n| n.id).collect();
    assert_eq!(notes, vec![cardio.id]);

    b.ask_delete_conversation(&first.conversation).unwrap();
    assert!(b.ask_conversations().unwrap().is_empty());
    // A question in a conversation that is gone starts a new one.
    let third = b
        .ask_in("quando volto ao cardiologista?", Some(&first.conversation))
        .unwrap();
    assert_ne!(third.conversation, first.conversation);
}

#[test]
fn asking_to_remember_keeps_it_without_the_model_and_later_answers_read_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let note = b.create_note(None, "doc").unwrap();
    b.set_note_text(&note.id, "Café\nCoado, sem açúcar")
        .unwrap();
    b.use_embedder(Arc::new(HashEmbedder::default()));
    while b.index_step().unwrap() > 0 {}
    let llm = ScriptedLlm::new("Coado [1].");
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));
    let heard = Arc::new(Mutex::new(String::new()));
    let h = Arc::clone(&heard);
    b.set_ask_notifier(move |e| match e {
        AskEvent::Texto { texto } => h.lock().unwrap().push_str(&texto),
        // Marked as a kept memory from the first event, so the window
        // never shows the bare fact as if it were an answer.
        AskEvent::Lembrado { fato } => {
            let mut heard = h.lock().unwrap();
            heard.push_str("lembrado: ");
            heard.push_str(&fato);
        }
        _ => {}
    });

    let r = b
        .ask_in("Lembre que me chamo Luiz e prefiro respostas curtas.", None)
        .unwrap();
    assert!(seen.lock().unwrap().is_none(), "the model is not asked");
    let fact = r.remembered.clone().unwrap();
    assert_eq!(fact.text, "Me chamo Luiz e prefiro respostas curtas");
    assert_eq!(
        *heard.lock().unwrap(),
        "lembrado: Me chamo Luiz e prefiro respostas curtas",
        "the fact alone: the window adds \"Vou lembrar disso:\" in its language"
    );
    assert_eq!(b.memory_list().unwrap(), vec![fact.clone()]);

    b.ask_in("como gosto do café?", Some(&r.conversation))
        .unwrap();
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert!(user.contains("<lembrancas>\n- Me chamo Luiz e prefiro respostas curtas\n"));
    // A "remember" turn is not history the model needs to read.
    assert!(!user.contains("<conversa>"));

    // Edited and forgotten for good.
    let edited = b.memory_edit(&fact.id, "Me chamo Luiz").unwrap();
    assert_eq!(b.memory_list().unwrap(), vec![edited.clone()]);
    b.memory_delete(&edited.id).unwrap();
    assert!(b.memory_list().unwrap().is_empty());
    b.ask_in("como gosto do café?", None).unwrap();
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert!(!user.contains("Luiz"));
}

/// A model that "translates" by writing each message in capitals, so the
/// marks it must keep (digits, brackets) come back as they went.
struct Capitals;

impl qn_ask::Llm for Capitals {
    fn complete(
        &self,
        _system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        if !keep_going() || sink(&user.to_uppercase()).is_break() {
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

#[test]
fn a_translated_note_is_a_new_note_beside_the_original_that_names_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let folder = b.create_folder("Estudos", None).unwrap();
    let n = b.create_note(Some(&folder.id), "doc").unwrap();
    let original = "# Cardiologia\n\n- Rever $\\beta$-bloqueadores\n\n```\nbisoprolol 5 mg\n```";
    b.set_note_text(&n.id, original).unwrap();
    b.use_llm(Arc::new(Capitals));
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h = Arc::clone(&heard);
    b.set_ask_notifier(move |e| h.lock().unwrap().push(e));

    let out = b.note_translate(&n.id, "en").unwrap();
    assert_eq!(out.kept, 0);
    assert_ne!(out.note_id, n.id);
    let made = b.read_note(&out.note_id).unwrap();
    assert_eq!(
        made.body,
        "# CARDIOLOGIA\n\n- REVER $\\beta$-BLOQUEADORES\n\n```\nbisoprolol 5 mg\n```\n\n---\n\n\
         *Translation of the note “Cardiologia”.*\n"
    );
    assert_eq!(made.note.folder_id.as_deref(), Some(folder.id.as_str()));
    assert_eq!(made.note.title, "CARDIOLOGIA");
    // The original is left as it was.
    assert_eq!(b.read_note(&n.id).unwrap().body, original);
    // The title and the item go in one call: the blank lines and the code
    // between them do not cut the group.
    let heard = heard.lock().unwrap();
    assert!(
        matches!(
            heard.first(),
            Some(AskEvent::Traduzindo { feito: 0, total: 1 })
        ),
        "{heard:?}"
    );
    assert!(
        matches!(
            heard.last(),
            Some(AskEvent::Traduzindo { feito: 1, total: 1 })
        ),
        "{heard:?}"
    );
}

#[test]
fn a_translation_that_cannot_run_says_why_and_makes_no_note() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_llm(Arc::new(Capitals));
    let canvas = b.create_note(None, "canvas").unwrap();
    let code = b.create_note(None, "doc").unwrap();
    b.set_note_text(&code.id, "```\nsó código\n```").unwrap();
    let text = b.create_note(None, "doc").unwrap();
    b.set_note_text(&text.id, "Olá").unwrap();
    let before = b.notes(None).unwrap().len();

    assert_eq!(
        b.note_translate(&text.id, "fr").unwrap_err().code,
        "invalid_input"
    );
    assert_eq!(
        b.note_translate(&canvas.id, "en").unwrap_err().code,
        "translate_only_text"
    );
    assert_eq!(
        b.note_translate(&code.id, "en").unwrap_err().code,
        "translate_nothing"
    );

    // A model that never keeps the lines: nothing was translated, so no
    // note full of the original text pretends to be a translation.
    b.use_llm(Arc::new(ScriptedLlm::new("uma\nduas\ntrês")));
    assert_eq!(
        b.note_translate(&text.id, "en").unwrap_err().code,
        "translate_failed"
    );

    assert_eq!(b.notes(None).unwrap().len(), before);
    b.lock();
    assert_eq!(
        b.note_translate(&text.id, "en").unwrap_err().code,
        "vault_locked"
    );
}

/// A model that holds its reply until told to go, to catch the moment a
/// translation is running.
struct Waits {
    started: std::sync::mpsc::Sender<()>,
    go: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl qn_ask::Llm for Waits {
    fn complete(
        &self,
        _system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        let _ = self.started.send(());
        self.go
            .lock()
            .unwrap()
            .recv_timeout(WAIT)
            .expect("the test never said go to the model");
        if !keep_going() || sink(&user.to_uppercase()).is_break() {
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

/// How long a step of a test waits for the other side before it fails
/// and says which signal never came, rather than hanging the whole run.
const WAIT: std::time::Duration = std::time::Duration::from_secs(30);

fn started(on_start: &std::sync::mpsc::Receiver<()>) {
    on_start
        .recv_timeout(WAIT)
        .expect("the model was never asked: the job did not start");
}

fn waiting_model(b: &Backend) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
    let (started, on_start) = std::sync::mpsc::channel();
    let (go, on_go) = std::sync::mpsc::channel();
    b.use_llm(Arc::new(Waits {
        started,
        go: Mutex::new(on_go),
    }));
    (on_start, go)
}

#[test]
fn one_job_for_the_model_at_a_time_and_stopping_a_translation_leaves_no_note() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta\nVoltar ao cardiologista em março")
        .unwrap();
    let before = b.notes(None).unwrap().len();
    let (on_start, go) = waiting_model(&b);

    let b2 = Arc::clone(&b);
    let id = n.id.clone();
    let job = std::thread::spawn(move || b2.note_translate(&id, "es"));
    started(&on_start);
    assert_eq!(
        b.ask_question("cardiologista").unwrap_err().code,
        "model_busy_translating"
    );
    assert_eq!(
        b.note_translate(&n.id, "en").unwrap_err().code,
        "model_busy_translating"
    );
    b.ask_cancel();
    go.send(()).unwrap();
    assert_eq!(job.join().unwrap().unwrap_err().code, "question_cancelled");
    assert_eq!(b.notes(None).unwrap().len(), before);

    // Free again once it ended.
    go.send(()).unwrap();
    assert!(b.note_translate(&n.id, "en").is_ok());
}

#[test]
fn a_question_running_keeps_a_translation_out() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta\nVoltar ao cardiologista em março")
        .unwrap();
    b.use_embedder(Arc::new(HashEmbedder::default()));
    while b.index_step().unwrap() > 0 {}
    let (on_start, go) = waiting_model(&b);

    let b2 = Arc::clone(&b);
    let job = std::thread::spawn(move || b2.ask_question("cardiologista"));
    started(&on_start);
    assert_eq!(
        b.note_translate(&n.id, "en").unwrap_err().code,
        "model_busy_answering"
    );
    go.send(()).unwrap();
    assert!(job.join().unwrap().is_ok());
}

#[test]
fn locking_in_the_middle_of_a_translation_makes_no_note_and_shows_nothing_after() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    // Long enough for two calls, so there is an "after" to cut off.
    let long = "Uma frase com palavras bastantes para contar. ".repeat(40);
    b.set_note_text(&n.id, long.trim_end()).unwrap();
    let before = b.notes(None).unwrap().len();
    let (on_start, go) = waiting_model(&b);
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h = Arc::clone(&heard);
    b.set_ask_notifier(move |e| h.lock().unwrap().push(e));

    let b2 = Arc::clone(&b);
    let id = n.id;
    let job = std::thread::spawn(move || b2.note_translate(&id, "en"));
    started(&on_start);
    b.lock();
    let seen = heard.lock().unwrap().len();
    go.send(()).unwrap();
    let _ = go.send(());
    let _ = go.send(());
    assert_eq!(job.join().unwrap().unwrap_err().code, "vault_was_locked");
    assert_eq!(
        heard.lock().unwrap().len(),
        seen,
        "nothing reaches the window after the lock"
    );

    b.unlock(PW).unwrap();
    assert_eq!(b.notes(None).unwrap().len(), before);
}

#[test]
fn a_note_with_nothing_to_translate_is_turned_down_before_a_model_is_needed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    // No model chosen and none standing in.
    let code = b.create_note(None, "doc").unwrap();
    b.set_note_text(&code.id, "```\nsó código\n```\n\n$$$\nx^2\n$$$")
        .unwrap();
    assert_eq!(
        b.note_translate(&code.id, "en").unwrap_err().code,
        "translate_nothing"
    );
}

#[test]
fn a_code_block_left_open_is_closed_before_the_line_naming_the_original() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_llm(Arc::new(Capitals));
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Exemplo\n````rust\nfn sem_fim() {}")
        .unwrap();
    let out = b.note_translate(&n.id, "en").unwrap();
    assert_eq!(
        b.read_note(&out.note_id).unwrap().body,
        "EXEMPLO\n````rust\nfn sem_fim() {}\n````\n\n---\n\n\
         *Translation of the note “Exemplo”.*\n"
    );
}

/// Translates in capitals, and presses stop while writing its last
/// reply: the reply arrives whole, the stop comes just before the save.
struct StopsAtTheEnd {
    b: std::sync::Weak<Backend>,
}

impl qn_ask::Llm for StopsAtTheEnd {
    fn complete(
        &self,
        _system: &str,
        user: &str,
        sink: &mut dyn FnMut(&str) -> std::ops::ControlFlow<()>,
        keep_going: &dyn Fn() -> bool,
    ) -> qn_ask::Result<()> {
        if !keep_going() {
            return Err(qn_ask::AskError::Cancelled);
        }
        let _ = sink(&user.to_uppercase());
        self.b.upgrade().unwrap().ask_cancel();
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
fn a_stop_that_comes_after_the_last_reply_but_before_the_save_makes_no_note() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_llm(Arc::new(StopsAtTheEnd {
        b: Arc::downgrade(&b),
    }));
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta em março").unwrap();
    let before = b.notes(None).unwrap().len();
    assert_eq!(
        b.note_translate(&n.id, "en").unwrap_err().code,
        "question_cancelled"
    );
    assert_eq!(b.notes(None).unwrap().len(), before);
    // And the model is free again.
    b.use_llm(Arc::new(Capitals));
    assert!(b.note_translate(&n.id, "en").is_ok());
}

#[test]
fn a_stop_pressed_before_the_translation_got_the_model_still_stops_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_llm(Arc::new(Capitals));
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta em março").unwrap();
    let before = b.notes(None).unwrap().len();
    b.ask_cancel_job(3);
    assert_eq!(
        b.note_translate_as(&n.id, "en", Some(3)).unwrap_err().code,
        "question_cancelled"
    );
    assert_eq!(b.notes(None).unwrap().len(), before);
    assert!(b.note_translate_as(&n.id, "en", Some(4)).is_ok());
}

#[test]
fn a_stop_for_one_translation_reaches_no_other_job() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta\nVoltar ao cardiologista em março")
        .unwrap();
    b.use_embedder(Arc::new(HashEmbedder::default()));
    while b.index_step().unwrap() > 0 {}
    let (on_start, go) = waiting_model(&b);

    // A stop meant for another translation leaves this one running.
    let b2 = Arc::clone(&b);
    let id = n.id.clone();
    let job = std::thread::spawn(move || b2.note_translate_as(&id, "en", Some(7)));
    started(&on_start);
    b.ask_cancel_job(8);
    go.send(()).unwrap();
    assert!(job.join().unwrap().is_ok());

    // The stop for that translation, arriving after it ended, finds a
    // question holding the model and leaves it be.
    let b2 = Arc::clone(&b);
    let job = std::thread::spawn(move || b2.ask_question("cardiologista"));
    started(&on_start);
    b.ask_cancel_job(7);
    go.send(()).unwrap();
    assert!(job.join().unwrap().is_ok());

    // A translation's own stop still stops it, and leaves no note.
    let before = b.notes(None).unwrap().len();
    let b2 = Arc::clone(&b);
    let id = n.id;
    let job = std::thread::spawn(move || b2.note_translate_as(&id, "es", Some(9)));
    started(&on_start);
    b.ask_cancel_job(9);
    go.send(()).unwrap();
    assert_eq!(job.join().unwrap().unwrap_err().code, "question_cancelled");
    assert_eq!(b.notes(None).unwrap().len(), before);
}
