//! Semantic search through the window's commands, with the hashing
//! stand-in for the model.

mod common;

use std::sync::Arc;

use common::{PW, new_backend, pdf_of};
use qn_semantic::HashEmbedder;
use quark_notes_desktop::backend::Backend;

/// A backend with a vault made and open in `dir` itself.
fn backend(dir: &std::path::Path) -> Arc<Backend> {
    let b = new_backend(dir);
    b.create(PW).unwrap();
    b
}

/// A vault open in a new folder with one note about a cardiology visit:
/// (the folder, which must outlive the backend, the backend, the note's id).
fn vault_with_a_note() -> (tempfile::TempDir, Arc<Backend>, String) {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Consulta\nVoltar ao cardiologista")
        .unwrap();
    (tmp, b, n.id)
}

#[test]
fn indexing_runs_in_batches_and_the_search_bar_uses_meaning() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());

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
    use lopdf::Object;
    use lopdf::content::Operation;
    pdf_of(pages, |line| {
        vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
            Operation::new("Tj", vec![Object::string_literal(*line)]),
            Operation::new("ET", vec![]),
        ]
    })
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

#[test]
fn notes_alike_are_suggested_once_the_model_reads_them_and_can_be_set_aside() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let heart = b.create_note(None, "doc").unwrap();
    b.set_note_text(
        &heart.id,
        "Insuficiência cardíaca\nTratamento da insuficiência cardíaca com diuréticos",
    )
    .unwrap();
    let pills = b.create_note(None, "doc").unwrap();
    b.set_note_text(
        &pills.id,
        "Diuréticos\nDiuréticos no tratamento da insuficiência cardíaca",
    )
    .unwrap();

    // Off: nothing to suggest, and the window says so.
    assert_eq!(b.related_notes(&heart.id).unwrap(), None);

    b.use_embedder(Arc::new(HashEmbedder::default()));
    let before = b.related_notes(&heart.id).unwrap().unwrap();
    assert!(!before.indexed, "the model has not read the note yet");
    while b.index_step().unwrap() > 0 {}
    let found = b.related_notes(&heart.id).unwrap().unwrap();
    assert!(found.indexed);
    assert_eq!(found.notes.len(), 1);
    assert_eq!(found.notes[0].note.id, pills.id);

    // Set aside here, it is no longer suggested here.
    b.dismiss_related(&heart.id, &pills.id).unwrap();
    assert!(
        b.related_notes(&heart.id)
            .unwrap()
            .unwrap()
            .notes
            .is_empty()
    );
}

#[test]
fn the_dialog_lists_both_models_and_one_not_on_disk_cannot_be_chosen() {
    use quark_notes_desktop::semantic::SemanticModel;
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let st = b.semantic_status().unwrap();
    let listed: Vec<SemanticModel> = st.models.iter().map(|m| m.model).collect();
    assert_eq!(listed, [SemanticModel::Gemma, SemanticModel::E5]);
    assert!(
        st.models
            .iter()
            .all(|m| !m.installed && m.download_bytes > 0)
    );
    // e5 runs inside the app, so it runs on every computer.
    assert!(
        st.models
            .iter()
            .any(|m| m.model == SemanticModel::E5 && m.runs_here)
    );
    let err = b.semantic_choose(SemanticModel::E5).unwrap_err();
    assert_eq!(err.code, "semantic_model_not_installed");

    // The choice is written with the switch, so it survives a restart.
    b.semantic_enable(true).unwrap();
    let saved = std::fs::read_to_string(tmp.path().join(".modelos/busca-semantica.json")).unwrap();
    assert!(saved.contains("\"model\""), "{saved}");
}

/// The parts of `Embedder` that every stand-in below hands straight to its
/// hashing `inner` model (name, size and passage vectors), written once so
/// each stand-in only spells out what it changes.
macro_rules! pass_to_inner {
    () => {
        fn model_id(&self) -> &str {
            self.inner.model_id()
        }
        fn dim(&self) -> usize {
            self.inner.dim()
        }
        fn embed_passages(&self, texts: &[String]) -> qn_semantic::Result<Vec<Vec<f32>>> {
            self.inner.embed_passages(texts)
        }
    };
}

/// The hashing stand-in, counting how many times it was let go.
struct Counting {
    inner: HashEmbedder,
    released: std::sync::atomic::AtomicUsize,
}

impl qn_semantic::Embedder for Counting {
    pass_to_inner!();
    fn embed_query(&self, query: &str) -> qn_semantic::Result<Vec<f32>> {
        self.inner.embed_query(query)
    }
    fn release(&self) {
        self.released
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn locking_the_vault_lets_the_model_go_and_it_works_again_after_unlocking() {
    use std::sync::atomic::Ordering;
    let (_tmp, b, n) = vault_with_a_note();
    let e = Arc::new(Counting {
        inner: HashEmbedder::default(),
        released: Default::default(),
    });
    b.use_embedder(e.clone());
    b.lock();
    assert_eq!(
        e.released.load(Ordering::SeqCst),
        1,
        "its server stops with the lock"
    );
    b.unlock(PW).unwrap();
    while b.index_step().unwrap() > 0 {}
    assert_eq!(b.search("cardiologia").unwrap()[0].note.id, n);
    // Switching off lets it go too.
    b.semantic_enable(false).unwrap();
    assert_eq!(e.released.load(Ordering::SeqCst), 2);
}

/// An embedder that fails on every text, and can turn search off (as the
/// window would) while it works.
struct Failing {
    backend: std::sync::OnceLock<Arc<Backend>>,
}

impl qn_semantic::Embedder for Failing {
    fn model_id(&self) -> &str {
        "falha"
    }
    fn dim(&self) -> usize {
        2
    }
    fn embed_passages(&self, _: &[String]) -> qn_semantic::Result<Vec<Vec<f32>>> {
        if let Some(b) = self.backend.get() {
            b.semantic_enable(false).unwrap();
        }
        Err(qn_semantic::SemanticError::Model("parado".into()))
    }
    fn embed_query(&self, _: &str) -> qn_semantic::Result<Vec<f32>> {
        Err(qn_semantic::SemanticError::Model("parado".into()))
    }
}

/// Finding 2 of PR 147: a model cut off on purpose (search turned off, the
/// vault locked, another model chosen) is no failure; a real failure shows
/// until the model works again.
#[test]
fn a_model_cut_off_on_purpose_is_no_failure_and_a_real_one_clears_when_it_works() {
    let (_tmp, b, _) = vault_with_a_note();

    b.use_embedder(Arc::new(Failing {
        backend: Default::default(),
    }));
    b.index_round();
    let st = b.semantic_status().unwrap();
    assert_eq!(st.error.map(|e| e.code), Some("semantic_model_failed"));

    // The model works again: the failure goes with its first good step.
    b.use_embedder(Arc::new(HashEmbedder::default()));
    b.index_round();
    assert_eq!(b.semantic_status().unwrap().error, None);

    // Turned off while it worked: the step just stops, with no error.
    let cut = Arc::new(Failing {
        backend: Default::default(),
    });
    let _ = cut.backend.set(Arc::clone(&b));
    b.use_embedder(cut);
    let other = b.create_note(None, "doc").unwrap();
    b.set_note_text(&other.id, "Bolo\nReceita de bolo").unwrap();
    assert_eq!(b.index_step().unwrap(), 0);
    assert_eq!(b.semantic_status().unwrap().error, None);
}

/// Finding 1 of PR 147: an EmbeddingGemma 2 server may start only for the
/// live loading of the model, with search on and the vault open. Turning
/// search off or locking closes it until undone; removing the model or
/// choosing another closes it for good.
#[test]
fn a_retired_or_switched_off_model_server_can_never_start_again() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let gate = b.gemma_gate(b.load_generation());
    assert!(!gate(), "off until search is on");
    b.use_embedder(Arc::new(HashEmbedder::default()));
    assert!(gate());
    b.semantic_enable(false).unwrap();
    assert!(!gate());
    b.semantic_enable(true).unwrap();
    assert!(gate(), "on again, the same loading may start");
    b.lock();
    assert!(!gate());
    b.unlock(PW).unwrap();
    assert!(gate());

    b.semantic_remove().unwrap();
    b.semantic_enable(true).unwrap();
    assert!(!gate(), "the loading removed never starts again");
    assert!((b.gemma_gate(b.load_generation()))());
}

/// A model that is not ready until warmed up, like EmbeddingGemma 2's
/// server right after the vault opens: it counts the queries it embeds
/// and the warm-ups asked of it, and a warm-up makes it ready only once
/// the test allows (so the test sees the searches made during the load).
struct Cold {
    inner: HashEmbedder,
    ready: std::sync::atomic::AtomicBool,
    may_warm: std::sync::atomic::AtomicBool,
    warm_ups: std::sync::atomic::AtomicUsize,
    queries: std::sync::atomic::AtomicUsize,
}

impl qn_semantic::Embedder for Cold {
    pass_to_inner!();
    fn embed_query(&self, query: &str) -> qn_semantic::Result<Vec<f32>> {
        self.queries
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.inner.embed_query(query)
    }
    fn is_ready(&self) -> bool {
        self.ready.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn warm_up(&self) -> qn_semantic::Result<()> {
        use std::sync::atomic::Ordering::SeqCst;
        self.warm_ups.fetch_add(1, SeqCst);
        if self.may_warm.load(SeqCst) {
            self.ready.store(true, SeqCst);
        }
        Ok(())
    }
}

/// Finding of PR 147: while the model warms up, both searches answer by
/// words at once and ask for no query vector; once it is ready, the
/// search by meaning comes back.
#[test]
fn the_searches_go_by_words_while_the_model_warms_up() {
    use std::sync::atomic::Ordering::SeqCst;
    let (_tmp, b, id) = vault_with_a_note();
    b.use_embedder(Arc::new(HashEmbedder::default()));
    while b.index_step().unwrap() > 0 {}
    let cold = Arc::new(Cold {
        inner: HashEmbedder::default(),
        ready: false.into(),
        may_warm: false.into(),
        warm_ups: 0.into(),
        queries: 0.into(),
    });
    b.use_embedder(cold.clone());
    // Waits, up to a deadline, until the warm-ups asked reach `n`.
    let warm_ups_reach = |n: usize| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while cold.warm_ups.load(SeqCst) < n {
            assert!(std::time::Instant::now() < deadline, "no warm-up was asked");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };

    let hits = b.search("cardiologista").unwrap();
    assert_eq!(hits[0].note.id, id);
    assert!(!hits[0].meaning, "by words while the model loads");
    b.search_pdfs("cardiologista").unwrap();
    warm_ups_reach(2);
    assert_eq!(
        cold.queries.load(SeqCst),
        0,
        "no search waited on the model"
    );

    cold.may_warm.store(true, SeqCst);
    b.search("cardiologista").unwrap();
    warm_ups_reach(3);
    assert!(cold.ready.load(SeqCst));
    let hits = b.search("cardiologia").unwrap();
    assert_eq!(hits[0].note.id, id);
    assert!(hits[0].meaning, "by meaning once it is ready");
}

/// Finding of PR 147: a load of a model no longer chosen that ends after
/// the new model's load began leaves the new load marked as under way.
#[test]
fn a_stale_load_leaves_the_current_load_marked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (old, _) = b.begin_load().unwrap();
    b.semantic_remove().unwrap();
    let (current, _) = b.begin_load().unwrap();
    assert!(b.begin_load().is_none(), "one load at a time");

    b.finish_load(old, Ok(Arc::new(HashEmbedder::default())));
    let st = b.semantic_status().unwrap();
    assert!(st.loading, "the current load is still under way");
    assert!(b.begin_load().is_none(), "so no second load starts");

    b.finish_load(current, Err(quark_notes_desktop::msg::Msg::new("x")));
    assert!(!b.semantic_status().unwrap().loading);
}

/// Finding of PR 147: turning search off while a model downloads holds
/// when the download ends; with no flip, the download turns it on.
#[test]
fn a_download_does_not_undo_a_switch_flipped_meanwhile() {
    use quark_notes_desktop::semantic::SemanticModel;
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());

    let turns = b.begin_download(SemanticModel::E5).unwrap();
    assert!(b.begin_download(SemanticModel::E5).is_none());
    b.semantic_enable(false).unwrap();
    assert_eq!(
        b.finish_download(SemanticModel::E5, turns, Ok(())),
        Some(false)
    );
    let st = b.semantic_status().unwrap();
    assert!(!st.enabled && st.downloading.is_none());
    assert_eq!(
        st.model,
        SemanticModel::E5,
        "the model downloaded is chosen"
    );

    let turns = b.begin_download(SemanticModel::E5).unwrap();
    assert_eq!(
        b.finish_download(SemanticModel::E5, turns, Ok(())),
        Some(true)
    );
    assert!(b.semantic_status().unwrap().enabled);
}

/// Finding of PR 147: "Apagar o modelo" deletes the model the dialog
/// shows (the chosen one), not the other one on disk too.
#[test]
fn deleting_the_model_keeps_the_other_one_on_disk() {
    use quark_notes_desktop::semantic::SemanticModel;
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(&tmp.path().join("cofre"));
    let root = tmp.path().join("modelos");
    b.set_models_dir(&root);
    let dir = |m: SemanticModel| root.join(m.spec().repo.replace('/', "--"));
    for m in SemanticModel::ALL {
        std::fs::create_dir_all(dir(m)).unwrap();
    }
    let chosen = b.semantic_status().unwrap().model;
    b.semantic_remove().unwrap();
    for m in SemanticModel::ALL {
        assert_eq!(dir(m).exists(), m != chosen, "{m:?}");
    }
}

#[test]
fn the_images_are_read_after_the_notes_and_before_the_pdfs_and_found_by_meaning() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Figuras\nanexos da aula").unwrap();
    let pdf = pages_pdf(&["Resumo do ensaio"]);
    b.attach_pdf(&n.id, "artigo.pdf", &pdf).unwrap();
    b.attach_image(
        &n.id,
        "grafico.png",
        &qn_imagem::encode(&qn_imagem::Image::filled(2, 2, [240, 20, 20]).unwrap()).unwrap(),
    )
    .unwrap();
    let red = b
        .attachments(&n.id)
        .unwrap()
        .into_iter()
        .find(|a| a.mime == "image/png")
        .unwrap();

    // A model that does not read images leaves them out.
    b.use_embedder(Arc::new(HashEmbedder::default()));
    let st = b.semantic_status().unwrap();
    assert!(!st.images.ready);
    assert_eq!((st.images.indexed, st.images.total), (0, 0));
    while b.index_step().unwrap() > 0 {}
    assert!(b.search("vermelho").unwrap().is_empty());

    // One that reads them: the note was done, so the image comes next,
    // then the PDF's figures (its text was read already), then nothing.
    b.use_embedder(Arc::new(HashEmbedder::default().with_images()));
    let st = b.semantic_status().unwrap();
    assert!(st.images.ready);
    assert_eq!((st.images.indexed, st.images.total), (0, 1));
    assert_eq!((st.images.pdf_indexed, st.images.pdf_total), (0, 1));
    assert_eq!(b.index_step().unwrap(), 1);
    let st = b.semantic_status().unwrap();
    assert_eq!((st.images.indexed, st.images.total), (1, 1));
    assert_eq!(
        st.images.pdf_indexed, 0,
        "the figures come after the images"
    );
    assert_eq!(b.index_step().unwrap(), 1);
    assert_eq!(b.semantic_status().unwrap().images.pdf_indexed, 1);
    assert_eq!(b.index_step().unwrap(), 0);

    let hits = b.search("vermelho").unwrap();
    assert_eq!(hits[0].note.id, n.id);
    assert_eq!(hits[0].image.as_deref(), Some(red.id.as_str()));
    assert_eq!(hits[0].snippet, "grafico.png");
    assert!(hits[0].meaning);
}

#[test]
fn the_image_reader_cannot_be_turned_on_before_it_is_downloaded() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let st = b.semantic_status().unwrap();
    assert!(!st.images.installed && !st.images.enabled);
    assert!(st.images.download_bytes > 500_000_000);
    let e = b.semantic_images_enable(true).unwrap_err();
    assert_eq!(e.code, "semantic_images_not_installed");
    assert!(!b.semantic_status().unwrap().images.enabled);
    // Off, with nothing on disk, is quiet; so is deleting what is not there.
    b.semantic_images_enable(false).unwrap();
    b.semantic_images_remove().unwrap();
}

/// A PDF of a page of text and a page with a red chart over all of it:
/// forty stripes, as a bar chart draws its bars.
fn pdf_with_a_chart() -> Vec<u8> {
    use lopdf::Object;
    use lopdf::content::Operation;
    pdf_of(&[false, true], |&chart| {
        if !chart {
            return vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal("Metodos")]),
                Operation::new("ET", vec![]),
            ];
        }
        let red = Operation::new("rg", vec![1.into(), 0.into(), 0.into()]);
        let bars = (0..40).flat_map(|i| {
            let stripe: Vec<Object> = vec![0.into(), (i * 22).into(), 595.into(), 22.into()];
            [Operation::new("re", stripe), Operation::new("f", vec![])]
        });
        std::iter::once(red).chain(bars).collect()
    })
}

#[test]
fn the_figures_of_a_pdf_are_read_last_and_found_with_their_page() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(
        &n.id,
        "Clube de revista
leitura da semana",
    )
    .unwrap();
    b.attach_pdf(&n.id, "sobrevida.pdf", &pdf_with_a_chart())
        .unwrap();
    b.use_embedder(Arc::new(HashEmbedder::default().with_images()));
    assert_eq!(b.index_step().unwrap(), 1, "the note");
    assert_eq!(b.index_step().unwrap(), 1, "the PDF's text");
    assert_eq!(b.semantic_status().unwrap().images.pdf_indexed, 0);
    assert_eq!(b.index_step().unwrap(), 1, "the PDF's figures");
    assert_eq!(b.index_step().unwrap(), 0);
    let st = b.semantic_status().unwrap();
    assert_eq!(
        (
            st.images.pdf_indexed,
            st.images.pdf_total,
            st.images.pdf_set_aside
        ),
        (1, 1, 0)
    );

    let hits = b.search("vermelho").unwrap();
    assert_eq!(hits[0].note.id, n.id);
    assert!(hits[0].figure && hits[0].meaning);
    assert_eq!(hits[0].page, Some(2));
    assert_eq!(hits[0].snippet, "sobrevida.pdf");
}

/// Refuses every picture; reads text like the hashing stand-in, or
/// nothing at all when `.1` is false (a model that is down).
struct BlindToPictures(HashEmbedder, bool);

impl qn_semantic::Embedder for BlindToPictures {
    fn model_id(&self) -> &str {
        self.0.model_id()
    }
    fn dim(&self) -> usize {
        self.0.dim()
    }
    fn embed_passages(&self, texts: &[String]) -> qn_semantic::Result<Vec<Vec<f32>>> {
        self.0.embed_passages(texts)
    }
    fn embed_query(&self, query: &str) -> qn_semantic::Result<Vec<f32>> {
        if !self.1 {
            return Err(qn_semantic::SemanticError::Model("fora do ar".into()));
        }
        self.0.embed_query(query)
    }
    fn image_model_id(&self) -> Option<&str> {
        Some("cego")
    }
    fn embed_images(&self, _: &[Vec<u8>]) -> qn_semantic::Result<Vec<Vec<f32>>> {
        Err(qn_semantic::SemanticError::Model("recusou a imagem".into()))
    }
}

#[test]
fn a_picture_the_model_fails_on_is_set_aside_and_the_pdfs_go_on() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let n = b.create_note(None, "doc").unwrap();
    b.set_note_text(&n.id, "Artigo\nnotas").unwrap();
    b.attach_image(
        &n.id,
        "foto.png",
        &qn_imagem::encode(&qn_imagem::Image::filled(2, 2, [10, 200, 10]).unwrap()).unwrap(),
    )
    .unwrap();
    let pdf = pages_pdf(&["O lactato serico caiu"]);
    b.attach_pdf(&n.id, "artigo.pdf", &pdf).unwrap();

    // A model that is down: the picture is not set aside, it waits for
    // the model like the rest (the note and the PDF were read by words).
    b.use_embedder(Arc::new(BlindToPictures(HashEmbedder::default(), false)));
    assert_eq!(b.index_step().unwrap(), 1, "the note");
    assert!(b.index_step().is_err());
    assert!(b.index_step().is_err(), "the same picture again");
    assert_eq!(b.semantic_status().unwrap().images.set_aside, 0);

    b.use_embedder(Arc::new(BlindToPictures(HashEmbedder::default(), true)));
    let e = b.index_step().unwrap_err();
    assert_eq!(e.code, "semantic_model_failed");
    // The picture waits for the next start; the PDF is read meanwhile.
    while b.index_step().unwrap() > 0 {}
    let st = b.semantic_status().unwrap();
    assert_eq!(
        (
            st.pdf_indexed,
            st.images.indexed,
            st.images.total,
            st.images.set_aside
        ),
        (1, 0, 1, 1)
    );

    // A PDF with a figure: the model fails on it too, so the PDF's
    // figures wait for the next start while its text is read.
    b.attach_pdf(&n.id, "grafico.pdf", &pdf_with_a_chart())
        .unwrap();
    let mut failed = 0;
    for _ in 0..10 {
        match b.index_step() {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => {
                assert_eq!(e.code, "semantic_model_failed");
                failed += 1;
            }
        }
    }
    let st = b.semantic_status().unwrap();
    assert_eq!(failed, 1, "one failure for the figure, then nothing waits");
    assert_eq!(
        (
            st.pdf_indexed,
            st.images.pdf_indexed,
            st.images.pdf_set_aside
        ),
        (2, 1, 1)
    );

    // Its note goes to the trash and another picture arrives: that one is
    // being read, not set aside, so the dialog shows its stage.
    let other = b.create_note(None, "doc").unwrap();
    b.attach_image(
        &other.id,
        "nova.png",
        &qn_imagem::encode(&qn_imagem::Image::filled(2, 2, [10, 10, 200]).unwrap()).unwrap(),
    )
    .unwrap();
    b.trash_note(&n.id).unwrap();
    let st = b.semantic_status().unwrap();
    assert_eq!(
        (st.images.indexed, st.images.total, st.images.set_aside),
        (0, 1, 0)
    );
}
