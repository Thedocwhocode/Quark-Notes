//! Semantic search through the workspace, with the hashing stand-in for
//! the model (the real model is tested in qn-semantic's "modelo" job).

mod common;

use common::{FAST, PW, fresh, note};
use qn_core::*;
use qn_semantic::{Embedder, HashEmbedder};
use std::time::{Duration, Instant};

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
    let qv = QueryVector::of(e, &v);
    ws.search_hybrid(q, Some(qv), qn_core::Guarded::Searched)
        .unwrap()
}

#[test]
fn meaning_finds_what_words_miss_and_both_rank_first() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let cardio = note(&mut ws, "Consulta\nVoltar ao cardiologista em março");
    let cake = note(&mut ws, "Bolo\nReceita de bolo de cenoura");
    let both = note(&mut ws, "Cardiologia\nResumo do capítulo de cardiologia");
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
    assert_eq!(
        ws.search_hybrid("cardiologia", None, qn_core::Guarded::Searched)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn edits_reindex_only_that_note_and_trash_is_hidden() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let a = note(&mut ws, "Viagem\nPassagens para Lisboa");
    let _b = note(&mut ws, "Mercado\nArroz e feijão");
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
        note(&mut ws, "Nota\nprimeira");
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
    let ids: Vec<String> = (0..10_000)
        .map(|i| {
            note(
                &mut ws,
                &format!("Nota {i}\nAssunto {} com detalhes {}", i % 97, i * 7),
            )
        })
        .collect();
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
    // The link suggestions compare one note with the whole vault while
    // holding it (phase 18, deliverable 5).
    let t = Instant::now();
    let found = ws
        .related_notes(&ids[42], e.model_id(), e.related_floor())
        .unwrap();
    eprintln!("link suggestions in {:?}", t.elapsed());
    assert!(found.indexed);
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
        .map(|_| note(&mut ws, &format!("Cardiologia\n{filler}")))
        .collect();
    let live = note(&mut ws, "Consulta\nVoltar ao cardiologista em março");
    index_all(&mut ws, &e);
    for id in &long {
        ws.trash_note(id).unwrap();
    }

    let hits = search(&mut ws, &e, "cardiologia");
    assert_eq!(hits.len(), 1, "only the live note: {hits:?}");
    assert_eq!(hits[0].note.id, live);
    assert!(hits[0].meaning);
}

/// The ids of the notes suggested as links for `id`.
fn related(ws: &mut Workspace, e: &dyn Embedder, id: &str) -> Vec<String> {
    let found = ws
        .related_notes(id, e.model_id(), e.related_floor())
        .unwrap();
    assert!(found.indexed);
    found.notes.into_iter().map(|r| r.note.id).collect()
}

#[test]
fn notes_that_read_alike_are_suggested_until_linked_or_set_aside() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let text = "Insuficiência cardíaca\nTratamento da insuficiência cardíaca com diuréticos e betabloqueadores";
    let linked = note(&mut ws, text);
    let source = note(&mut ws, &format!("{text}\n[[qn:{linked}]]"));
    let alike = note(
        &mut ws,
        "Cardiologia\nInsuficiência cardíaca: diuréticos e betabloqueadores no tratamento",
    );
    let cake = note(
        &mut ws,
        "Bolo\nReceita de bolo de cenoura com cobertura de chocolate",
    );
    let back = note(&mut ws, &format!("{text}\nVer [[qn:{source}]]"));
    let trashed = note(&mut ws, text);

    // Not indexed yet: the list cannot be worked out, rather than empty.
    let before = ws
        .related_notes(&source, e.model_id(), e.related_floor())
        .unwrap();
    assert!(!before.indexed && before.notes.is_empty());

    index_all(&mut ws, &e);
    // Trashed once read: its passages stay, but it is not suggested.
    ws.trash_note(&trashed).unwrap();
    // The note that reads alike, but not itself, the unrelated recipe,
    // the notes already linked either way, nor the one in the trash.
    let found = ws
        .related_notes(&source, e.model_id(), e.related_floor())
        .unwrap();
    assert_eq!(
        found
            .notes
            .iter()
            .map(|r| r.note.id.clone())
            .collect::<Vec<_>>(),
        vec![alike.clone()]
    );
    assert!(
        found.notes[0].excerpt.contains("diuréticos"),
        "{:?}",
        found.notes[0].excerpt
    );
    assert!(!related(&mut ws, &e, &source).contains(&cake));
    assert!(!related(&mut ws, &e, &source).contains(&back));

    // Set aside, it is not suggested again for this note, only for this one.
    ws.dismiss_related(&source, &alike).unwrap();
    assert!(related(&mut ws, &e, &source).is_empty());
    assert!(related(&mut ws, &e, &linked).contains(&alike));
    // Setting it aside twice changes nothing; a bad id is refused.
    ws.dismiss_related(&source, &alike).unwrap();
    assert!(ws.dismiss_related(&source, "nada").is_err());
    assert!(ws.dismiss_related(&source, &source).is_err());
}

/// Writes `text` at the start of note `id`.
fn prepend(ws: &mut Workspace, id: &str, text: &str) {
    ws.edit_note(
        id,
        &[TextEdit {
            from: 0,
            to: 0,
            insert: text.into(),
        }],
    )
    .unwrap();
}

#[test]
fn passages_of_an_older_text_are_never_read_as_current() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let text = "Insuficiência cardíaca\nTratamento da insuficiência cardíaca com diuréticos e betabloqueadores";
    let source = note(&mut ws, text);
    let alike = note(&mut ws, text);
    // A note never written, and one written blank: no passage to read.
    let unwritten = ws.create_note(None, NoteKind::Doc).unwrap().id;
    let blank = note(&mut ws, " \n ");
    index_all(&mut ws, &e);
    assert_eq!(related(&mut ws, &e, &source), vec![alike.clone()]);

    // Once read, they have nothing to compare: their list is empty, not
    // waiting.
    for id in [&unwritten, &blank] {
        let found = ws
            .related_notes(id, e.model_id(), e.related_floor())
            .unwrap();
        assert!(found.indexed && found.notes.is_empty(), "{id}");
    }

    // A note edited since it was read is not suggested from its old
    // passages, until it is read again.
    prepend(&mut ws, &alike, "Revisado. ");
    assert!(related(&mut ws, &e, &source).is_empty());
    index_all(&mut ws, &e);
    assert_eq!(related(&mut ws, &e, &source), vec![alike.clone()]);

    // The note itself edited since it was read: its list waits.
    prepend(&mut ws, &source, "Revisado. ");
    let found = ws
        .related_notes(&source, e.model_id(), e.related_floor())
        .unwrap();
    assert!(!found.indexed && found.notes.is_empty());
    // Read by another model: waits too.
    let found = ws
        .related_notes(&alike, "outro-modelo", e.related_floor())
        .unwrap();
    assert!(!found.indexed);
}

#[test]
fn only_a_text_note_gets_suggestions() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let board = ws.create_note(None, NoteKind::Canvas).unwrap();
    assert!(
        ws.related_notes(&board.id, e.model_id(), e.related_floor())
            .is_err()
    );
}

/// A note's passages from before an edit never find it by meaning while
/// it waits to be read again (phase 20, 8b2b3): a matrix whose guarded
/// article's cells left its text would otherwise still be found, and
/// shown, by them.
#[test]
fn meaning_search_skips_passages_of_an_older_text() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let a = note(&mut ws, "Viagem\nPassagens para Lisboa");
    index_all(&mut ws, &e);
    assert!(search(&mut ws, &e, "lisboa").iter().any(|h| h.note.id == a));
    ws.set_note_text(&a, "Viagem\nRoteiro de Roma").unwrap();
    assert!(
        search(&mut ws, &e, "lisboa").iter().all(|h| h.note.id != a),
        "the old passage found the note"
    );
    index_all(&mut ws, &e);
    assert!(search(&mut ws, &e, "roma").iter().any(|h| h.note.id == a));
}
