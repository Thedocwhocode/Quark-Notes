//! The figures of the notes' PDFs in the search by meaning (phase 20,
//! deliverable 3d): only the pages that carry a figure are drawn, each is
//! read once by the image model, and a note is found by the figure of its
//! PDF, shown by the PDF's name and the page the figure is on.

mod common;

use common::{
    TestPage, found_only_when_searched, fresh, index_notes, note, pdf_of, search,
    search_without_pictures, trash_drops_the_note,
};
use qn_core::*;
use qn_semantic::{Embedder, HashEmbedder};

/// A PDF of a page of text and, on page 2, a figure of colour `rgb`.
fn article(rgb: [u8; 3]) -> Vec<u8> {
    pdf_of(&[TestPage::Text("Metodos"), TestPage::Picture(rgb)])
}

/// Attaches `bytes` to note `note_id` as `name`.
fn attach(ws: &mut Workspace, note_id: &str, name: &str, bytes: &[u8]) -> String {
    match ws.attach_pdf(note_id, name, bytes).unwrap() {
        PdfAdded::Kept { attachment, .. } => attachment.id,
        other => panic!("expected Kept, got {other:?}"),
    }
}

/// Runs the indexer's steps until no note or PDF figure is left, as the
/// app does.
fn index(ws: &mut Workspace, e: &HashEmbedder) {
    index_notes(ws, e);
    let model = e.image_model_id().unwrap();
    loop {
        let ids = ws.pdf_semantic_pending(model, 4).unwrap();
        if ids.is_empty() {
            return;
        }
        for id in ids {
            // Every PDF here opens, and every figure drawn gets its one
            // vector: a file that will not open, or a picture the model
            // refuses, fails the test instead of passing for a page with
            // no figure.
            let bytes = ws
                .attachment_for_index(&id)
                .unwrap()
                .expect("the PDF opens");
            let pictures = pdf_figure_pictures(&bytes).expect("read in process");
            let pages = pictures
                .into_iter()
                .map(|(page, png)| {
                    let mut vectors = e.embed_images(std::slice::from_ref(&*png)).unwrap();
                    assert_eq!(vectors.len(), 1, "one vector for page {page}");
                    (page, vectors.pop().expect("checked above"))
                })
                .collect();
            assert!(ws.figure_semantic_save(model, &id, pages).unwrap());
        }
    }
}

#[test]
fn only_the_pages_with_a_figure_are_drawn_as_pictures() {
    let pictures = pdf_figure_pictures(&article([240, 20, 20])).unwrap();
    assert_eq!(pictures.len(), 1);
    let (page, png) = &pictures[0];
    assert_eq!(*page, 2);
    // A PNG the image checker takes, of the figure's colour.
    let e = HashEmbedder::default().with_images();
    assert_eq!(
        e.embed_images(&[png.to_vec()]).unwrap(),
        e.embed_images(&[
            qn_imagem::encode(&qn_imagem::Image::filled(4, 4, [255, 0, 0]).unwrap()).unwrap()
        ])
        .unwrap()
    );
    // A PDF of text alone, or no PDF at all, has none.
    assert!(
        pdf_figure_pictures(&common::pdf(&["so texto"]))
            .unwrap()
            .is_empty()
    );
    assert!(pdf_figure_pictures(b"nada").unwrap().is_empty());
}

#[test]
fn a_note_is_found_by_the_figure_of_its_pdf_with_the_page() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let n = note(&mut ws, "Leitura\nArtigo para o clube de revista");
    let other = note(&mut ws, "Outro\nArtigo azul");
    attach(&mut ws, &n, "sobrevida [2020].pdf", &article([240, 20, 20]));
    attach(&mut ws, &other, "outro.pdf", &article([10, 10, 230]));
    let model = e.image_model_id().unwrap();
    assert_eq!(ws.pdf_semantic_progress(model).unwrap(), (0, 2));
    index(&mut ws, &e);
    assert_eq!(ws.pdf_semantic_progress(model).unwrap(), (2, 2));
    // Reading the figures leaves the text reading still owed.
    assert_eq!(ws.pdf_semantic_progress(e.model_id()).unwrap(), (0, 2));

    let hits = search(&mut ws, &e, "vermelho");
    let hit = &hits[0];
    assert_eq!(hit.note.id, n, "{hits:?}");
    assert!(hit.meaning && hit.figure);
    assert_eq!(hit.page, Some(2));
    assert_eq!(hit.image, None);
    assert_eq!(
        hit.snippet, "sobrevida (2020).pdf",
        "the list's marks stay out"
    );
    assert!(hits.iter().all(|h| h.note.id != other));

    // Without the image id the same vector finds no figure.
    let text_only = search_without_pictures(&mut ws, &e, "vermelho");
    assert!(text_only.iter().all(|h| !h.figure));
}

#[test]
fn a_figure_in_the_trash_or_erased_is_no_longer_found() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let kept = note(&mut ws, "Um\nx");
    let gone = note(&mut ws, "Dois\ny");
    let a = attach(&mut ws, &kept, "a.pdf", &article([240, 20, 20]));
    attach(&mut ws, &gone, "b.pdf", &article([230, 30, 25]));
    index(&mut ws, &e);
    trash_drops_the_note(&mut ws, &e, &kept, &gone);

    // Erased after its vectors were loaded into memory: gone from both.
    ws.remove_attachment(&a).unwrap();
    assert!(search(&mut ws, &e, "vermelho").iter().all(|h| !h.figure));
    let model = e.image_model_id().unwrap();
    assert!(
        !ws.figure_semantic_save(model, &a, vec![(2, vec![1.0])])
            .unwrap()
    );
}

#[test]
fn a_pdf_with_no_figure_is_done_and_a_new_reading_replaces_the_old() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let model = e.image_model_id().unwrap();
    let n = note(&mut ws, "Exame\nx");
    let a = attach(&mut ws, &n, "a.pdf", &article([240, 20, 20]));
    let b = attach(&mut ws, &n, "b.pdf", &common::pdf(&["sem figura"]));
    assert_eq!(
        ws.pdf_semantic_pending_among(model, &[a.as_str(), b.as_str(), "sumiu"])
            .unwrap(),
        2
    );
    assert!(ws.figure_semantic_save(model, &a, vec![]).unwrap());
    assert!(ws.figure_semantic_save(model, &b, vec![]).unwrap());
    assert!(ws.pdf_semantic_pending(model, 4).unwrap().is_empty());
    assert_eq!(
        ws.pdf_semantic_pending_among(model, &[a.as_str(), b.as_str()])
            .unwrap(),
        0
    );
    assert!(search(&mut ws, &e, "vermelho").iter().all(|h| !h.figure));
    // A reading saved later replaces the empty one, also in memory.
    let red = e
        .embed_images(&[pdf_figure_pictures(&article([240, 20, 20])).unwrap()[0]
            .1
            .to_vec()])
        .unwrap()
        .pop()
        .unwrap();
    assert!(ws.figure_semantic_save(model, &a, vec![(2, red)]).unwrap());
    let hits = search(&mut ws, &e, "vermelho");
    assert!(hits[0].figure);
    assert_eq!(hits[0].page, Some(2));
}

#[test]
fn the_notes_own_words_come_before_the_figure_of_its_pdf() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let n = note(&mut ws, "Cores\nO gráfico vermelho do artigo");
    attach(&mut ws, &n, "a.pdf", &article([240, 20, 20]));
    index(&mut ws, &e);
    let hits = search(&mut ws, &e, "vermelho");
    assert_eq!(hits.len(), 1, "one entry for the note");
    assert!(!hits[0].meaning && !hits[0].figure, "found by its words");
}

/// A guarded note's figure (phase 20, 8b2) is found only when the guarded
/// notes are searched: left out, or found by title, it is never looked at.
#[test]
fn a_guarded_notes_figure_is_found_only_when_the_guarded_notes_are() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let n = note(&mut ws, "Leitura\nArtigo para o clube de revista");
    attach(&mut ws, &n, "sobrevida.pdf", &article([240, 20, 20]));
    index(&mut ws, &e);
    found_only_when_searched(&mut ws, &e, &n, |h| h.figure);
}
