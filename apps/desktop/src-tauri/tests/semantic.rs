//! Semantic search through the window's commands, with the hashing
//! stand-in for the model.

use std::sync::Arc;

use qn_core::KdfParams;
use qn_engine_client::EngineClient;
use qn_semantic::HashEmbedder;
use quark_notes_desktop::backend::{Backend, engine_path};

const PW: &str = "pão de queijo às três da tarde";

#[test]
fn indexing_runs_in_batches_and_the_search_bar_uses_meaning() {
    let tmp = tempfile::tempdir().unwrap();
    let b = Arc::new(Backend::new(
        tmp.path(),
        EngineClient::new(engine_path()),
        KdfParams::insecure_fast(),
    ));
    b.create(PW).unwrap();

    let st = b.semantic_status().unwrap();
    assert!(!st.installed && !st.enabled && !st.ready);
    assert_eq!(b.index_step().unwrap(), 0, "off until a model is chosen");

    let cardio = b.create_note(None, "doc").unwrap();
    b.set_note_text(&cardio.id, "Consulta\nVoltar ao cardiologista em março")
        .unwrap();
    let cake = b.create_note(None, "doc").unwrap();
    b.set_note_text(&cake.id, "Bolo\nReceita de bolo de cenoura")
        .unwrap();
    assert!(b.search("cardiologia").unwrap().is_empty());

    b.use_embedder(Arc::new(HashEmbedder::default()));
    let st = b.semantic_status().unwrap();
    assert!(st.ready);
    assert_eq!((st.indexed, st.total), (0, 2));
    while b.index_step().unwrap() > 0 {}
    let st = b.semantic_status().unwrap();
    assert_eq!((st.indexed, st.total), (2, 2));

    let hits = b.search("cardiologia").unwrap();
    assert_eq!(hits[0].note.id, cardio.id);
    assert!(hits[0].meaning);

    // Locked: the indexer waits, the search says the vault is locked.
    b.lock();
    assert_eq!(b.index_step().unwrap(), 0);
    assert!(b.search("x").is_err());

    // Removing the model turns it off; the plain search still works.
    b.unlock(PW).unwrap();
    b.semantic_remove().unwrap();
    assert!(!b.semantic_status().unwrap().enabled);
    assert!(b.search("cardiologia").unwrap().is_empty());
}
