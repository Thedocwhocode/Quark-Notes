//! Search inside the PDFs: a PDF is read once, cut into passages that say
//! their page, and found by its words and by its meaning, alone or with
//! the notes' own text.

use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, Stream, dictionary};
use qn_core::*;
use qn_semantic::{Embedder, HashEmbedder};

const FAST: KdfParams = KdfParams::insecure_fast();
const PW: &str = "pão de queijo às três da tarde";

fn fresh() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    (dir, ws)
}

fn note(ws: &mut Workspace, text: &str) -> String {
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

/// A PDF whose page n prints `pages[n - 1]`, one line each.
fn pdf(pages: &[&str]) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let mut kids = Vec::new();
    for text in pages {
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal(*text)]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        kids.push(page_id.into());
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
                .pdf_for_index(&id)
                .unwrap()
                .map(|b| pdf_passages(&b))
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

fn index_notes(ws: &mut Workspace, e: &HashEmbedder) {
    for job in ws.semantic_jobs(e.model_id(), 64).unwrap() {
        let v = e.embed_passages(&job.chunks).unwrap();
        ws.semantic_save(e.model_id(), &job, v).unwrap();
    }
}

const PAGE_1: &str = "Ensaio clinico randomizado em pacientes adultos";
const PAGE_2: &str = "O lactato serico caiu nas primeiras seis horas";
const PAGE_3: &str = "Referencias bibliograficas";

#[test]
fn the_passages_of_a_pdf_say_their_page() {
    let passages = pdf_passages(&pdf(&[PAGE_1, PAGE_2, PAGE_3]));
    let pages: Vec<u32> = passages.iter().map(|p| p.0).collect();
    assert_eq!(pages, [1, 2, 3]);
    assert!(passages[1].1.contains("lactato"));
    // A file that is not a PDF gives nothing, never an error.
    assert!(pdf_passages(b"isto nao e um pdf").is_empty());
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

    let hits = ws.search_pdfs("lactato", None, 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].note_id, n);
    assert_eq!(hits[0].attachment_id, a);
    assert_eq!(hits[0].page, 2);
    assert!(!hits[0].meaning);
    assert!(hits[0].snippet.contains("[lactato]"));
    assert!(ws.search_pdfs("  ", None, 10).unwrap().is_empty());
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
    let hits = ws.search_pdfs("fibrilação", None, 10).unwrap();
    assert_eq!((hits[0].page, hits[0].meaning), (2, false));

    // "cardiologia fibrilar" is no word of the PDF, so only its meaning
    // finds page 2.
    let q_text = "cardiologia fibrilar";
    assert!(ws.search_pdfs(q_text, None, 10).unwrap().is_empty());
    let q = e.embed_query(q_text).unwrap();
    let qv = QueryVector {
        model: e.model_id(),
        vector: &q,
        window: e.score_window(),
    };
    let hits = ws.search_pdfs(q_text, Some(qv), 10).unwrap();
    assert_eq!(hits[0].note_id, n);
    assert_eq!(hits[0].page, 2);
    assert!(hits[0].meaning);

    // A word only the PDF holds brings the note to the search bar, with
    // the PDF's passage and its page.
    let q = e.embed_query("cardiologistas").unwrap();
    let qv = QueryVector {
        model: e.model_id(),
        vector: &q,
        window: e.score_window(),
    };
    let found = ws.search_hybrid("cardiologistas", Some(qv)).unwrap();
    let hit = found.iter().find(|h| h.note.id == n).expect("the note");
    assert_eq!(hit.page, Some(2));
    assert!(!hit.meaning);
    assert!(hit.snippet.contains("[cardiologistas]"));
    assert_eq!(found[0].note.id, n);

    // The note's own words come first, with no page.
    let q = e.embed_query("casa").unwrap();
    let qv = QueryVector {
        model: e.model_id(),
        vector: &q,
        window: e.score_window(),
    };
    let found = ws.search_hybrid("casa", Some(qv)).unwrap();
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
    let qv = || QueryVector {
        model: e.model_id(),
        vector: &q,
        window: e.score_window(),
    };
    // The vectors are now in memory, so what follows checks the copy kept
    // there as well as the vault.
    assert_eq!(ws.search_pdfs("lactato", Some(qv()), 10).unwrap().len(), 1);

    ws.trash_note(&n).unwrap();
    assert!(
        ws.search_pdfs("lactato", Some(qv()), 10)
            .unwrap()
            .is_empty()
    );
    assert_eq!(ws.pdf_semantic_progress(e.model_id()).unwrap(), (0, 0));
    ws.restore_note(&n).unwrap();
    assert_eq!(ws.search_pdfs("lactato", Some(qv()), 10).unwrap().len(), 1);

    ws.remove_attachment(&a).unwrap();
    assert!(
        ws.search_pdfs("lactato", Some(qv()), 10)
            .unwrap()
            .is_empty()
    );
    assert!(ws.search_pdfs("lactato", None, 10).unwrap().is_empty());
}

#[test]
fn a_pdf_with_no_text_is_done_with_no_passages() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default();
    let n = note(&mut ws, "Digitalizado\nsó imagens");
    attach(&mut ws, &n, &pdf(&[""]));
    index_pdfs(&mut ws, &e);
    assert_eq!(ws.pdf_semantic_progress(e.model_id()).unwrap(), (1, 1));
    assert!(ws.search_pdfs("imagens", None, 10).unwrap().is_empty());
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
    assert_eq!(ws.pdf_for_index(&a).unwrap(), None);
}
