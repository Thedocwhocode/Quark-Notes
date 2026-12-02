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

fn backend(dir: &std::path::Path) -> Arc<Backend> {
    let b = Arc::new(Backend::new(
        dir,
        EngineClient::new(engine_path()),
        KdfParams::insecure_fast(),
    ));
    b.create(PW).unwrap();
    b
}

#[test]
fn a_load_that_finishes_after_removal_does_not_bring_the_model_back() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.semantic_enable(true).unwrap();

    // A load starts, the model is removed, then the load finishes.
    let started = b.load_generation();
    b.semantic_remove().unwrap();
    b.finish_load(started, Ok(Arc::new(HashEmbedder::default())));
    // Turning it back on without the files must not find a model in memory.
    b.semantic_enable(true).unwrap();
    let st = b.semantic_status().unwrap();
    assert!(!st.ready && !st.loading);
    assert_eq!(b.index_step().unwrap(), 0);

    // A load that belongs to the current state is published as usual.
    b.finish_load(b.load_generation(), Ok(Arc::new(HashEmbedder::default())));
    assert!(b.semantic_status().unwrap().ready);
}

#[test]
fn a_preference_that_cannot_be_saved_is_reported_but_still_applies() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(&tmp.path().join("cofre"));
    // A file where the models folder should be: nothing can be written.
    let blocked = tmp.path().join("modelos");
    std::fs::write(&blocked, b"not a folder").unwrap();
    b.set_models_dir(&blocked);
    b.use_embedder(Arc::new(HashEmbedder::default()));

    let err = b.semantic_enable(false).unwrap_err();
    assert_eq!(err.code, "semantic_settings_save_failed", "{err}");
    assert!(
        !b.semantic_status().unwrap().enabled,
        "off for this session"
    );
}

/// A PDF of several pages, each printing one line.
fn pages_pdf(pages: &[&str]) -> Vec<u8> {
    use lopdf::content::{Content, Operation};
    use lopdf::{Document, Object, Stream, dictionary};
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let mut kids = Vec::new();
    for line in pages {
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal(*line)]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        kids.push(Object::from(doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        })));
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => count,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn the_pdfs_are_indexed_after_the_notes_and_found_with_their_page() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Artigo\nminhas notas").unwrap();
    let pdf = pages_pdf(&["Resumo do ensaio", "O lactato serico caiu em seis horas"]);
    b.attach_pdf(&n.id, "artigo.pdf", &pdf).unwrap();

    // Off until a model is chosen: nothing is read, nothing is found.
    assert_eq!(b.index_step().unwrap(), 0);
    assert!(b.search_pdfs("lactato").unwrap().is_empty());

    b.use_embedder(Arc::new(HashEmbedder::default()));
    let st = b.semantic_status().unwrap();
    assert_eq!(
        (st.indexed, st.total, st.pdf_indexed, st.pdf_total),
        (0, 1, 0, 1)
    );
    // The first step does the note; the PDF waits for the next one.
    assert_eq!(b.index_step().unwrap(), 1);
    let st = b.semantic_status().unwrap();
    assert_eq!((st.indexed, st.pdf_indexed), (1, 0));
    assert_eq!(b.index_step().unwrap(), 1);
    assert_eq!(b.index_step().unwrap(), 0);
    let st = b.semantic_status().unwrap();
    assert_eq!((st.pdf_indexed, st.pdf_total), (1, 1));

    let hits = b.search_pdfs("lactato").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].note_id.as_str(), hits[0].page), (n.id.as_str(), 2));
    // The search bar finds the note by its PDF, and says the page.
    let found = b.search("lactato").unwrap();
    assert_eq!(found[0].note.id, n.id);
    assert_eq!(found[0].page, Some(2));

    b.lock();
    assert!(b.search_pdfs("lactato").is_err());
}
