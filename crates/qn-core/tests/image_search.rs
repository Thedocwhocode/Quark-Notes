//! The notes' images in the search by meaning (phase 20, deliverable 3c):
//! a picture is read once for each model, shares the ranking with the
//! passages, and is shown by its name and thumbnail when it is what matched.

mod common;

use common::{
    found_only_when_searched, fresh, index_notes, note, search, search_without_pictures,
    trash_drops_the_note,
};
use qn_core::*;
use qn_semantic::{Embedder, HashEmbedder};

/// A 4×4 PNG of one colour, as the window sends it.
fn png(rgb: [u8; 3]) -> Vec<u8> {
    qn_imagem::encode(&qn_imagem::Image::filled(4, 4, rgb).unwrap()).unwrap()
}

/// Attaches a picture of colour `rgb` to note `note_id` under `name`.
fn attach(ws: &mut Workspace, note_id: &str, name: &str, rgb: [u8; 3]) -> String {
    match ws.attach_image(note_id, name, &png(rgb)).unwrap() {
        PdfAdded::Kept { attachment, .. } => attachment.id,
        other => panic!("expected Kept, got {other:?}"),
    }
}

/// Runs the indexer's steps until no note or image is left, as the app does.
fn index(ws: &mut Workspace, e: &HashEmbedder) {
    index_notes(ws, e);
    let model = e.image_model_id().unwrap();
    loop {
        let ids = ws.image_semantic_pending(model, 4).unwrap();
        if ids.is_empty() {
            return;
        }
        for id in ids {
            let vector = ws
                .attachment_for_index(&id)
                .unwrap()
                .and_then(|b| e.embed_images(std::slice::from_ref(&*b)).ok())
                .and_then(|mut v| v.pop());
            assert!(ws.image_semantic_save(model, &id, vector).unwrap());
        }
    }
}

#[test]
fn a_note_is_found_by_its_picture_with_the_pictures_name_and_id() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let n = note(&mut ws, "Viagem\nAnotações do passeio");
    let other = note(&mut ws, "Bolo\nReceita da avó");
    let red = attach(&mut ws, &n, "foto [1].png", [240, 20, 20]);
    attach(&mut ws, &other, "céu.png", [10, 10, 230]);
    let model = e.image_model_id().unwrap();
    assert_eq!(ws.image_semantic_progress(model).unwrap(), (0, 2));
    index(&mut ws, &e);
    assert_eq!(ws.image_semantic_progress(model).unwrap(), (2, 2));

    let hits = search(&mut ws, &e, "vermelho");
    let hit = &hits[0];
    assert_eq!(hit.note.id, n, "{hits:?}");
    assert!(hit.meaning);
    assert_eq!(hit.image.as_deref(), Some(red.as_str()));
    assert_eq!(hit.snippet, "foto (1).png", "the list's marks stay out");
    assert!(hits.iter().all(|h| h.note.id != other));

    // Without the image id the same vector finds no picture.
    let text_only = search_without_pictures(&mut ws, &e, "vermelho");
    assert!(text_only.iter().all(|h| h.image.is_none()));
}

#[test]
fn the_notes_own_words_come_before_its_picture() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let n = note(&mut ws, "Cores\nO carro vermelho na garagem");
    attach(&mut ws, &n, "carro.png", [240, 20, 20]);
    index(&mut ws, &e);
    let hits = search(&mut ws, &e, "vermelho");
    assert_eq!(hits[0].note.id, n);
    assert!(!hits[0].meaning, "found by its words");
    assert_eq!(hits[0].image, None);
    assert_eq!(hits.len(), 1, "one entry for the note, not one per source");
}

#[test]
fn a_picture_in_the_trash_or_erased_is_no_longer_found() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let kept = note(&mut ws, "Album\nfotos");
    let gone = note(&mut ws, "Outro\nfotos");
    let a = attach(&mut ws, &kept, "a.png", [240, 20, 20]);
    // Another red: the very same picture would be kept once for the vault.
    attach(&mut ws, &gone, "b.png", [230, 30, 25]);
    index(&mut ws, &e);
    trash_drops_the_note(&mut ws, &e, &kept, &gone);
    let model = e.image_model_id().unwrap();
    assert_eq!(ws.image_semantic_progress(model).unwrap(), (1, 1));

    // Erased after its vector was loaded into memory: gone from both.
    ws.remove_attachment(&a).unwrap();
    assert!(
        search(&mut ws, &e, "vermelho")
            .iter()
            .all(|h| h.image.is_none())
    );
    assert!(!ws.image_semantic_save(model, &a, Some(vec![1.0])).unwrap());
    assert_eq!(ws.attachment_for_index(&a).unwrap(), None);
}

#[test]
fn a_picture_the_model_refused_is_done_with_no_vector() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let n = note(&mut ws, "Exame\nx");
    let a = attach(&mut ws, &n, "a.png", [240, 20, 20]);
    let model = e.image_model_id().unwrap();
    assert_eq!(
        ws.image_semantic_pending(model, 4).unwrap(),
        vec![a.clone()]
    );
    assert!(ws.image_semantic_save(model, &a, None).unwrap());
    assert!(ws.image_semantic_pending(model, 4).unwrap().is_empty());
    assert_eq!(ws.image_semantic_progress(model).unwrap(), (1, 1));
    assert!(
        search(&mut ws, &e, "vermelho")
            .iter()
            .all(|h| h.image.is_none())
    );
    // A new vector saved later replaces the empty mark, also in memory.
    let v = e.embed_images(&[png([240, 20, 20])]).unwrap().pop();
    assert!(ws.image_semantic_save(model, &a, v).unwrap());
    assert_eq!(
        search(&mut ws, &e, "vermelho")[0].image.as_deref(),
        Some(a.as_str())
    );
}

#[test]
fn only_the_set_aside_images_that_still_wait_are_counted() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let model = e.image_model_id().unwrap();
    let a = note(&mut ws, "Viagem\nfotos");
    let b = note(&mut ws, "Aula\nslides");
    let red = attach(&mut ws, &a, "a.png", [240, 20, 20]);
    let blue = attach(&mut ws, &b, "b.png", [10, 10, 230]);
    let count = |ws: &Workspace| {
        ws.image_semantic_pending_among(model, &[red.as_str(), blue.as_str(), "sumiu"])
            .unwrap()
    };
    assert_eq!(count(&ws), 2, "an unknown id never counts");

    // One read for this model no longer waits; another model still owes it.
    assert!(ws.image_semantic_save(model, &red, None).unwrap());
    assert_eq!(count(&ws), 1);
    assert_eq!(
        ws.image_semantic_pending_among("outro", &[red.as_str()])
            .unwrap(),
        1
    );

    // Nor does one whose note went to the trash.
    ws.trash_note(&b).unwrap();
    assert_eq!(count(&ws), 0);
}

/// A guarded note's picture (phase 20, 8b2) is found only when the guarded
/// notes are searched: left out, or found by title, it is never looked at.
#[test]
fn a_guarded_notes_picture_is_found_only_when_the_guarded_notes_are() {
    let (_d, mut ws) = fresh();
    let e = HashEmbedder::default().with_images();
    let n = note(&mut ws, "Viagem\nAnotações do passeio");
    attach(&mut ws, &n, "foto.png", [240, 20, 20]);
    index(&mut ws, &e);
    found_only_when_searched(&mut ws, &e, &n, |h| h.image.is_some());
}
