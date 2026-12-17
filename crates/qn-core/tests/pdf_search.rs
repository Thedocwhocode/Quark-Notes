//! Search inside the PDFs: a PDF is read once, cut into passages that say
//! their page, and found by its words and by its meaning, alone or with
//! the notes' own text.

mod common;

use common::{fresh, index_notes, note, pdf};
use qn_core::*;
use qn_semantic::{Embedder, HashEmbedder};

fn attach(ws: &mut Workspace, note_id: &str, bytes: &[u8]) -> String {
    match ws.attach_pdf(note_id, "artigo.pdf", bytes).unwrap() {
        PdfAdded::Kept { attachment, .. } => attachment.id,
        other => panic!("expected Kept, got {other:?}"),
    }
}

/// Runs the indexer's three steps until no PDF is left, as the app does.
fn index_pdfs(ws: &mut Workspace, e: &HashEmbedder) {
    loop {
        let ids = ws.pdf_semantic_pending(e.model_id(), 4).unwrap();
        if ids.is_empty() {
            return;
        }
        for id in ids {
            let passages = ws
                .attachment_for_index(&id)
                .unwrap()
                .map(|b| pdf_passages(&b).expect("read in process"))
                .unwrap_or_default();
            let texts: Vec<String> = passages.iter().map(|p| p.1.clone()).collect();
            let v = e.embed_passages(&texts).unwrap();
            assert!(
                ws.pdf_semantic_save(e.model_id(), &id, &passages, v)
                    .unwrap()
            );
        }
    }
}

const PAGE_1: &str = "Ensaio clinico randomizado em pacientes adultos";
const PAGE_2: &str = "O lactato serico caiu nas primeiras seis horas";
const PAGE_3: &str = "Referencias bibliograficas";

#[test]
fn the_passages_of_a_pdf_say_their_page() {
    let passages = pdf_passages(&pdf(&[PAGE_1, PAGE_2, PAGE_3])).expect("read");
    let pages: Vec<u32> = passages.iter().map(|p| p.0).collect();
    assert_eq!(pages, [1, 2, 3]);
    assert!(passages[1].1.contains("lactato"));
    // A file that is not a PDF gives nothing, never an error.
    assert_eq!(pdf_passages(b"isto nao e um pdf"), Some(vec![]));
}

#[test]
fn a_pdf_is_read_once_and_found_by_its_words_on_its_page() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let n = note(&mut ws, "Artigo de sepse\nminhas anotações");
    // A long second page, so its words fall in its second passage.
    let p2 = format!("{} {}", vec!["metodo"; 130].join(" "), PAGE_2);
    let a = attach(&mut ws, &n, &pdf(&[PAGE_1, &p2]));
    assert_eq!(ws.pdf_semantic_progress(e.model_id()).unwrap(), (0, 1));

    index_pdfs(&mut ws, &e);
    assert_eq!(ws.pdf_semantic_progress(e.model_id()).unwrap(), (1, 1));
    assert!(ws.pdf_semantic_pending(e.model_id(), 4).unwrap().is_empty());

    let hits = ws
        .search_pdfs("lactato", None, 10, qn_core::Guarded::Searched)
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].note_id, n);
    assert_eq!(hits[0].attachment_id, a);
    assert_eq!(hits[0].page, 2);
    assert!(!hits[0].meaning);
    assert!(hits[0].snippet.contains("[lactato]"));
    assert!(
        ws.search_pdfs("  ", None, 10, qn_core::Guarded::Searched)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_pdf_is_found_by_meaning_and_the_search_bar_shows_its_page() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let n = note(&mut ws, "Artigo de cardiologia\nlido em casa");
    note(&mut ws, "Compras\npão e leite");
    attach(
        &mut ws,
        &n,
        &pdf(&[
            "Resumo do estudo",
            "Os cardiologistas avaliaram a fibrilacao atrial",
        ]),
    );
    index_notes(&mut ws, &e);
    index_pdfs(&mut ws, &e);

    // The word index folds accents, so "fibrilação" finds the PDF's
    // "fibrilacao" by its words alone.
    let hits = ws
        .search_pdfs("fibrilação", None, 10, qn_core::Guarded::Searched)
        .unwrap();
    assert_eq!((hits[0].page, hits[0].meaning), (2, false));

    // "cardiologia fibrilar" is no word of the PDF, so only its meaning
    // finds page 2.
    let q_text = "cardiologia fibrilar";
    assert!(
        ws.search_pdfs(q_text, None, 10, qn_core::Guarded::Searched)
            .unwrap()
            .is_empty()
    );
    let q = e.embed_query(q_text).unwrap();
    let qv = QueryVector::of(&e, &q);
    let hits = ws
        .search_pdfs(q_text, Some(qv), 10, qn_core::Guarded::Searched)
        .unwrap();
    assert_eq!(hits[0].note_id, n);
    assert_eq!(hits[0].page, 2);
    assert!(hits[0].meaning);

    // A word only the PDF holds brings the note to the search bar, with
    // the PDF's passage and its page.
    let q = e.embed_query("cardiologistas").unwrap();
    let qv = QueryVector::of(&e, &q);
    let found = ws
        .search_hybrid("cardiologistas", Some(qv), qn_core::Guarded::Searched)
        .unwrap();
    let hit = found.iter().find(|h| h.note.id == n).expect("the note");
    assert_eq!(hit.page, Some(2));
    assert!(!hit.meaning);
    assert!(hit.snippet.contains("[cardiologistas]"));
    assert_eq!(found[0].note.id, n);

    // The note's own words come first, with no page.
    let q = e.embed_query("casa").unwrap();
    let qv = QueryVector::of(&e, &q);
    let found = ws
        .search_hybrid("casa", Some(qv), qn_core::Guarded::Searched)
        .unwrap();
    let hit = found.iter().find(|h| h.note.id == n).expect("the note");
    assert_eq!(hit.page, None);
}

#[test]
fn a_pdf_in_the_trash_or_removed_is_not_found_and_comes_back_with_its_note() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let n = note(&mut ws, "Artigo\nsepse");
    let a = attach(&mut ws, &n, &pdf(&[PAGE_2]));
    index_pdfs(&mut ws, &e);
    let q = e.embed_query("lactato").unwrap();
    let qv = || QueryVector::of(&e, &q);
    // The vectors are now in memory, so what follows checks the copy kept
    // there as well as the vault.
    assert_eq!(
        ws.search_pdfs("lactato", Some(qv()), 10, qn_core::Guarded::Searched)
            .unwrap()
            .len(),
        1
    );

    ws.trash_note(&n).unwrap();
    assert!(
        ws.search_pdfs("lactato", Some(qv()), 10, qn_core::Guarded::Searched)
            .unwrap()
            .is_empty()
    );
    assert_eq!(ws.pdf_semantic_progress(e.model_id()).unwrap(), (0, 0));
    ws.restore_note(&n).unwrap();
    assert_eq!(
        ws.search_pdfs("lactato", Some(qv()), 10, qn_core::Guarded::Searched)
            .unwrap()
            .len(),
        1
    );

    ws.remove_attachment(&a).unwrap();
    assert!(
        ws.search_pdfs("lactato", Some(qv()), 10, qn_core::Guarded::Searched)
            .unwrap()
            .is_empty()
    );
    assert!(
        ws.search_pdfs("lactato", None, 10, qn_core::Guarded::Searched)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_pdf_with_no_text_is_done_with_no_passages() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let n = note(&mut ws, "Digitalizado\nsó imagens");
    attach(&mut ws, &n, &pdf(&[""]));
    index_pdfs(&mut ws, &e);
    assert_eq!(ws.pdf_semantic_progress(e.model_id()).unwrap(), (1, 1));
    assert!(
        ws.search_pdfs("imagens", None, 10, qn_core::Guarded::Searched)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn saving_needs_one_vector_per_passage_and_an_erased_file_is_not_saved() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let n = note(&mut ws, "Artigo\nx");
    let a = attach(&mut ws, &n, &pdf(&[PAGE_2]));
    let passages = vec![(1, "um".to_string())];
    assert!(
        ws.pdf_semantic_save(e.model_id(), &a, &passages, vec![])
            .is_err()
    );
    ws.remove_attachment(&a).unwrap();
    let v = e.embed_passages(&["um".to_string()]).unwrap();
    assert!(
        !ws.pdf_semantic_save(e.model_id(), &a, &passages, v)
            .unwrap()
    );
    assert_eq!(ws.attachment_for_index(&a).unwrap(), None);
}

/// A guarded note (phase 20, 8b2) left out of a search is left out before
/// any limit, by its PDFs' words and meaning alike; found by its title, it
/// comes with nothing of what is in it.
#[test]
fn a_guarded_note_is_found_by_its_title_alone_and_never_by_its_pdf() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let n = note(&mut ws, "Prontuário de Silva\nlactato e pressão");
    attach(&mut ws, &n, &pdf(&[PAGE_1, PAGE_2]));
    index_notes(&mut ws, &e);
    index_pdfs(&mut ws, &e);
    ws.set_note_sensitive(&n, true).unwrap();
    let q = e.embed_query("lactato serico").unwrap();
    let qv = || QueryVector::of(&e, &q);

    // Searched: the PDF is found by its words, and by its meaning alone
    // (a query whose words no PDF holds, with the same vector).
    let words =
        |ws: &mut Workspace, scope| ws.search_pdfs("lactato serico", None, 10, scope).unwrap();
    let meaning =
        |ws: &mut Workspace, scope| ws.search_pdfs("zzzz", Some(qv()), 10, scope).unwrap();
    assert_eq!(words(&mut ws, Guarded::Searched)[0].note_id, n);
    let by_meaning = meaning(&mut ws, Guarded::Searched);
    assert!(by_meaning[0].note_id == n && by_meaning[0].meaning);
    // Left, or by its title: the PDF is never searched.
    for scope in [Guarded::Left, Guarded::ByTitle] {
        assert!(words(&mut ws, scope).is_empty(), "{scope:?}");
        assert!(meaning(&mut ws, scope).is_empty(), "{scope:?}");
    }

    // The search bar, by title: the content's words and meaning find
    // nothing, and the title finds the note with nothing of its content.
    let by_title = |ws: &mut Workspace, query: &str| {
        let v = e.embed_query(query).unwrap();
        ws.search_hybrid(query, Some(QueryVector::of(&e, &v)), Guarded::ByTitle)
            .unwrap()
    };
    assert!(by_title(&mut ws, "lactato serico").is_empty());
    let found = by_title(&mut ws, "prontuário silva");
    assert_eq!(found.len(), 1, "{found:?}");
    let hit = &found[0];
    assert_eq!(hit.note.id, n);
    assert!(hit.snippet.is_empty() && !hit.meaning && !hit.figure);
    assert!(hit.page.is_none() && hit.image.is_none());
    // Searched, the same words find the PDF's page.
    let v = e.embed_query("lactato serico").unwrap();
    let searched = ws
        .search_hybrid(
            "lactato serico",
            Some(QueryVector::of(&e, &v)),
            Guarded::Searched,
        )
        .unwrap();
    assert_eq!(searched[0].note.id, n);
    assert!(searched[0].page.is_some() || !searched[0].snippet.is_empty());
}

/// With search by meaning on, a guarded note found by its title comes
/// after every ordinary note, also those found by meaning alone (phase
/// 20, 8b2): its rank among the words is not fused with theirs.
#[test]
fn a_guarded_title_hit_comes_after_the_notes_found_by_meaning() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let g = note(&mut ws, "Sepse grave\nnada mais");
    let a = note(&mut ws, "Choque séptico\nsepse e lactato");
    let b = note(&mut ws, "Choque hemorrágico\nquadro grave e lactato");
    index_notes(&mut ws, &e);
    ws.set_note_sensitive(&g, true).unwrap();
    let v = e.embed_query("sepse grave").unwrap();
    let found = ws
        .search_hybrid(
            "sepse grave",
            Some(QueryVector::of(&e, &v)),
            Guarded::ByTitle,
        )
        .unwrap();
    let ids: Vec<&str> = found.iter().map(|h| h.note.id.as_str()).collect();
    // Both ordinary notes are found by meaning alone, and the guarded one
    // by its title, last.
    assert!(
        ids.contains(&a.as_str()) && ids.contains(&b.as_str()),
        "{ids:?}"
    );
    assert_eq!(ids.last(), Some(&g.as_str()), "{ids:?}");
    assert!(
        found.iter().all(|h| h.note.id == g || h.meaning),
        "{found:?}"
    );
}
