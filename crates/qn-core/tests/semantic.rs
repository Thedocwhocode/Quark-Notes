//! Semantic search through the workspace, with the hashing stand-in for
//! the model (the real model is tested in qn-semantic's "modelo" job).

use qn_core::*;
use qn_semantic::{Embedder, HashEmbedder};
use std::time::{Duration, Instant};

const FAST: KdfParams = KdfParams::insecure_fast();
const PW: &str = "pão de queijo às três da tarde";

fn fresh() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    (dir, ws)
}

fn write(ws: &mut Workspace, text: &str) -> String {
    let n = ws.create_note(None, NoteKind::Doc).unwrap();
    ws.edit_note(
        &n.id,
        &[TextEdit {
            from: 0,
            to: 0,
            insert: text.into(),
        }],
    )
    .unwrap();
    n.id
}

/// What the desktop's background indexer does, without the thread. Returns
/// the longest time the vault was held in one call.
fn index_all(ws: &mut Workspace, e: &dyn Embedder) -> Duration {
    let mut longest = Duration::ZERO;
    loop {
        let t = Instant::now();
        let jobs = ws.semantic_jobs(e.model_id(), 32).unwrap();
        longest = longest.max(t.elapsed());
        if jobs.is_empty() {
            return longest;
        }
        for job in jobs {
            let vecs = e.embed_passages(&job.chunks).unwrap();
            let t = Instant::now();
            ws.semantic_save(e.model_id(), &job, vecs).unwrap();
            longest = longest.max(t.elapsed());
        }
    }
}

fn search(ws: &mut Workspace, e: &dyn Embedder, q: &str) -> Vec<SearchHit> {
    let v = e.embed_query(q).unwrap();
    let qv = QueryVector {
        model: e.model_id(),
        vector: &v,
        window: e.score_window(),
    };
    ws.search_hybrid(q, Some(qv)).unwrap()
}

#[test]
fn meaning_finds_what_words_miss_and_both_rank_first() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let cardio = write(&mut ws, "Consulta\nVoltar ao cardiologista em março");
    let cake = write(&mut ws, "Bolo\nReceita de bolo de cenoura");
    let both = write(&mut ws, "Cardiologia\nResumo do capítulo de cardiologia");
    assert_eq!(ws.semantic_progress(e.model_id()).unwrap(), (0, 3));
    index_all(&mut ws, &e);
    assert_eq!(ws.semantic_progress(e.model_id()).unwrap(), (3, 3));

    // Words alone: "cardiologia" is not a prefix of "cardiologista".
    let plain: Vec<String> = ws
        .search("cardiologia")
        .unwrap()
        .into_iter()
        .map(|h| h.note.id)
        .collect();
    assert_eq!(plain, vec![both.clone()]);

    let hits = search(&mut ws, &e, "cardiologia");
    assert_eq!(hits[0].note.id, both);
    assert!(!hits[0].meaning);
    let found = hits
        .iter()
        .find(|h| h.note.id == cardio)
        .expect("found by meaning");
    assert!(found.meaning);
    assert!(found.snippet.contains("cardiologista") && !found.snippet.contains('['));
    let pos = |id: &str| hits.iter().position(|h| h.note.id == id);
    assert!(pos(&cake).is_none_or(|c| c > pos(&cardio).unwrap()));

    // Without a query vector it is the word search.
    assert_eq!(ws.search_hybrid("cardiologia", None).unwrap().len(), 1);
}

#[test]
fn edits_reindex_only_that_note_and_trash_is_hidden() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let a = write(&mut ws, "Viagem\nPassagens para Lisboa");
    let _b = write(&mut ws, "Mercado\nArroz e feijão");
    index_all(&mut ws, &e);
    assert!(ws.semantic_jobs(e.model_id(), 32).unwrap().is_empty());

    // A job read before an edit cannot overwrite the newer text.
    ws.edit_note(
        &a,
        &[TextEdit {
            from: 0,
            to: 6,
            insert: "Férias".into(),
        }],
    )
    .unwrap();
    let jobs = ws.semantic_jobs(e.model_id(), 32).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].note_id, a);
    ws.edit_note(
        &a,
        &[TextEdit {
            from: 0,
            to: 0,
            insert: "x".into(),
        }],
    )
    .unwrap();
    let stale = e.embed_passages(&jobs[0].chunks).unwrap();
    assert!(!ws.semantic_save(e.model_id(), &jobs[0], stale).unwrap());
    index_all(&mut ws, &e);

    assert!(search(&mut ws, &e, "lisboa").iter().any(|h| h.note.id == a));
    ws.trash_note(&a).unwrap();
    assert!(search(&mut ws, &e, "lisboa").iter().all(|h| h.note.id != a));
    assert_eq!(ws.semantic_progress(e.model_id()).unwrap(), (1, 1));
}

#[test]
fn reopening_an_old_vault_backfills_and_a_new_model_reindexes() {
    let dir = tempfile::tempdir().unwrap();
    let e = HashEmbedder::default();
    {
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        write(&mut ws, "Nota\nprimeira");
        index_all(&mut ws, &e);
    }
    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert!(ws.semantic_jobs(e.model_id(), 8).unwrap().is_empty());
    // A model change brings a new id, and everything is pending for it.
    assert_eq!(ws.semantic_jobs("outro-modelo", 8).unwrap().len(), 1);
}

#[test]
fn ten_thousand_notes_index_without_holding_the_vault() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let t = Instant::now();
    for i in 0..10_000 {
        write(
            &mut ws,
            &format!("Nota {i}\nAssunto {} com detalhes {}", i % 97, i * 7),
        );
    }
    eprintln!("created 10k notes in {:?}", t.elapsed());
    let t = Instant::now();
    let longest = index_all(&mut ws, &e);
    eprintln!("indexed in {:?}, longest hold {:?}", t.elapsed(), longest);
    assert_eq!(
        ws.semantic_progress(e.model_id()).unwrap(),
        (10_000, 10_000)
    );
    // The UI waits at most one call; keep each well under a frame budget
    // a person would notice (generous, for slow CI machines).
    assert!(
        longest < Duration::from_millis(500),
        "held the vault {longest:?}"
    );
    let t = Instant::now();
    let hits = search(&mut ws, &e, "assunto 42");
    let first = t.elapsed();
    assert!(!hits.is_empty());
    let t = Instant::now();
    search(&mut ws, &e, "detalhes");
    eprintln!("first search {first:?}, next {:?}", t.elapsed());
    assert!(t.elapsed() < Duration::from_millis(500));
}

#[test]
fn long_trashed_notes_never_push_a_live_note_out_of_the_meaning_list() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    // Two trashed notes of about 300 passages each that match the query
    // better than the live note: 600 passages, more than any cap on
    // passages taken before the trash is left out.
    // They are indexed first and trashed after, as happens in real use.
    let filler = "cardiologia ".repeat(27_000);
    let long: Vec<String> = (0..2)
        .map(|_| write(&mut ws, &format!("Cardiologia\n{filler}")))
        .collect();
    let live = write(&mut ws, "Consulta\nVoltar ao cardiologista em março");
    index_all(&mut ws, &e);
    for id in &long {
        ws.trash_note(id).unwrap();
    }

    let hits = search(&mut ws, &e, "cardiologia");
    assert_eq!(hits.len(), 1, "only the live note: {hits:?}");
    assert_eq!(hits[0].note.id, live);
    assert!(hits[0].meaning);
}
