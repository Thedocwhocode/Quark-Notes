//! The passages "Pergunte às notas" answers from, with the hashing
//! stand-in for the embedding model.

mod common;

use common::{fresh, note};
use qn_core::*;
use qn_semantic::{Embedder, HashEmbedder};

fn index_all(ws: &mut Workspace, e: &dyn Embedder) {
    loop {
        let jobs = ws.semantic_jobs(e.model_id(), 32).unwrap();
        if jobs.is_empty() {
            return;
        }
        for job in jobs {
            let vecs = e.embed_passages(&job.chunks).unwrap();
            ws.semantic_save(e.model_id(), &job, vecs).unwrap();
        }
    }
}

fn ask(ws: &mut Workspace, e: &dyn Embedder, q: &str) -> Vec<Passage> {
    let v = e.embed_query(q).unwrap();
    let qv = QueryVector::of(e, &v);
    ws.ask_passages(q, Some(qv), qn_core::Guarded::Searched)
        .unwrap()
}

#[test]
fn words_and_meaning_both_bring_passages_without_the_title_line() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let cardio = note(&mut ws, "Consulta\nVoltar ao cardiologista em março");
    let cake = note(&mut ws, "Bolo\nReceita de bolo de cenoura com cobertura");
    index_all(&mut ws, &e);

    let p = ask(&mut ws, &e, "quando volto ao cardiologista?");
    assert_eq!(p[0].note_id, cardio);
    assert_eq!(p[0].title, "Consulta");
    assert_eq!(p[0].text, "Voltar ao cardiologista em março");
    assert!(
        p.iter()
            .all(|x| x.note_id != cake || x.text.contains("bolo"))
    );

    // Without the model, words still find it.
    let words = ws
        .ask_passages("cardiologista", None, qn_core::Guarded::Searched)
        .unwrap();
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].note_id, cardio);
}

#[test]
fn the_passage_with_the_question_words_is_the_one_taken_from_a_long_note() {
    let (_d, mut ws) = fresh();
    let filler: Vec<String> = (0..400).map(|i| format!("palavra{i}")).collect();
    let text = format!(
        "Diário\n{} A senha do wifi da casa da praia é girassol. {}",
        filler[..150].join(" "),
        filler[150..].join(" ")
    );
    let id = note(&mut ws, &text);
    let p = ws
        .ask_passages("senha do wifi da praia", None, qn_core::Guarded::Searched)
        .unwrap();
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].note_id, id);
    assert!(p[0].seq > 0, "not the first passage");
    assert!(p[0].text.contains("girassol"));
}

#[test]
fn trash_is_never_read_and_one_note_cannot_fill_every_slot() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let long: Vec<String> = (0..1000).map(|i| format!("cardiologia{}", i % 7)).collect();
    let big = note(&mut ws, &format!("Cardiologia\n{}", long.join(" ")));
    let small = note(&mut ws, "Plantão\nCardiologia de plantão na sexta");
    let gone = note(&mut ws, "Lixo\nCardiologia apagada");
    ws.trash_note(&gone).unwrap();
    index_all(&mut ws, &e);

    let p = ask(&mut ws, &e, "cardiologia");
    assert!(p.iter().all(|x| x.note_id != gone));
    assert!(p.iter().filter(|x| x.note_id == big).count() <= 3);
    assert!(p.iter().any(|x| x.note_id == small));
    assert!(p.len() <= 6);
    let words: usize = p.iter().map(|x| x.text.split_whitespace().count()).sum();
    assert!(words <= 2_000);
}

#[test]
fn a_question_finds_its_note_by_words_it_does_not_all_share() {
    // A question is a sentence: "quantos" and "massa" are in no note, yet
    // the recipe holds "ovos" and "bolo" and must come first by words
    // alone, ahead of the shopping list that holds only "ovos".
    let (_d, mut ws) = fresh();
    let cake = note(
        &mut ws,
        "Receita de bolo de cenoura\nBater 3 cenouras e 4 ovos.",
    );
    let list = note(&mut ws, "Lista do mercado\nArroz, feijão e ovos.");
    note(&mut ws, "Viagem\nVoo para Lisboa às 9h.");
    let p = ws
        .ask_passages(
            "Quantos ovos vão na massa do bolo?",
            None,
            qn_core::Guarded::Searched,
        )
        .unwrap();
    assert_eq!(p[0].note_id, cake, "{p:?}");
    assert!(p.iter().any(|x| x.note_id == list));
    assert_eq!(p.len(), 2, "the trip shares no word: {p:?}");
    // Words of one or two letters alone match nothing.
    assert!(
        ws.ask_passages("e o a de", None, qn_core::Guarded::Searched)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_passage_is_picked_by_the_question_words_accents_aside() {
    // "cafe" without the accent finds the note through the index, which
    // reads words without accents; the passage taken must be the one with
    // "café", not the first one.
    let (_d, mut ws) = fresh();
    let filler: Vec<String> = (0..400).map(|i| format!("palavra{i}")).collect();
    let text = format!(
        "Registro\n{} O café aberto fica na esquina. {}",
        filler[..150].join(" "),
        filler[150..].join(" ")
    );
    let id = note(&mut ws, &text);
    let p = ws
        .ask_passages("onde tomo cafe", None, qn_core::Guarded::Searched)
        .unwrap();
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!(p[0].note_id, id);
    assert!(p[0].text.contains("café aberto"), "{p:?}");
}

#[test]
fn a_title_with_the_word_ranks_above_a_body_that_repeats_it() {
    // The title weighs four times the body in the word ranking.
    let (_d, mut ws) = fresh();
    let body = note(
        &mut ws,
        "Plantão de sexta\nCardiologia cedo, cardiologia à tarde e cardiologia à noite, com outras anotações do plantão.",
    );
    let titled = note(
        &mut ws,
        "Cardiologia\nAnotações gerais do plantão de sexta, com outras coisas da semana e da equipe toda.",
    );
    let hits = ws.search("cardiologia").unwrap();
    let order: Vec<&str> = hits.iter().map(|h| h.note.id.as_str()).collect();
    assert_eq!(order, [titled.as_str(), body.as_str()]);
}

#[test]
fn nothing_relevant_gives_no_passages() {
    let (_d, mut ws) = fresh();
    note(&mut ws, "Bolo\nReceita de bolo");
    assert!(
        ws.ask_passages("embarque aeroporto", None, qn_core::Guarded::Searched)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn an_edited_note_is_not_quoted_from_its_old_passages() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let id = note(&mut ws, "Senha\nA senha do cofre antigo é girassol");
    index_all(&mut ws, &e);
    let n = ws.read_note(&id).unwrap().body.chars().count();
    ws.edit_note(
        &id,
        &[TextEdit {
            from: 0,
            to: n,
            insert: "Senha\nTrocada, agora está no papel".into(),
        }],
    )
    .unwrap();
    // Before the indexer runs again, the old passage must not come back.
    let p = ask(&mut ws, &e, "girassol cofre antigo");
    assert!(p.iter().all(|x| !x.text.contains("girassol")), "{p:?}");
    index_all(&mut ws, &e);
    let p = ask(&mut ws, &e, "papel");
    assert!(p.iter().any(|x| x.text.contains("papel")));
}

/// Guarded notes left out of a question (phase 20, 8b2) are left out
/// before the best passages are picked: however many of them speak of the
/// question, they never push an open note out.
#[test]
fn guarded_notes_left_out_never_take_an_open_notes_place() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    // More than the word ranking keeps, so the open note falls off it.
    for i in 0..22 {
        let id = note(
            &mut ws,
            &format!("Diário {i}\nPressão arterial alta, pressão arterial de novo."),
        );
        ws.set_note_sensitive(&id, true).unwrap();
    }
    let open = note(
        &mut ws,
        "Protocolo\nComo medir a pressão arterial no braço, sentado, depois de \
         cinco minutos de repouso, com o manguito do tamanho certo.",
    );
    index_all(&mut ws, &e);
    let q = "pressão arterial";
    let v = e.embed_query(q).unwrap();

    let all = ws
        .ask_passages(q, Some(QueryVector::of(&e, &v)), Guarded::Searched)
        .unwrap();
    assert!(
        all.iter().all(|p| p.note_id != open),
        "the open note ranks below"
    );
    for meaning in [Some(QueryVector::of(&e, &v)), None] {
        let left = ws.ask_passages(q, meaning, Guarded::Left).unwrap();
        assert!(!left.is_empty());
        assert!(left.iter().all(|p| p.note_id == open), "{left:?}");
    }
}
