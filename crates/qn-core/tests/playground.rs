//! The playground: a note beside the blob the sync server would store for
//! it, built by the real sealing path and checked, with nothing sent.

use qn_core::*;

const FAST: KdfParams = KdfParams::insecure_fast();
const PW: &str = "pão de queijo às três da tarde";
const KEY: &str = "sk-ant-api03-chave-de-teste-ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const TEXT: &str = "# Sepse\n\nLactato acima de quatro pede reavaliação da perfusão.";

/// A new vault holding one note with [`TEXT`].
fn vault_with_note(dir: &std::path::Path) -> (Workspace, String) {
    let (mut ws, _) = Workspace::create(dir, PW, FAST).unwrap();
    let note = ws.create_note(None, NoteKind::Doc).unwrap();
    ws.set_note_text(&note.id, TEXT).unwrap();
    (ws, note.id)
}

#[test]
fn the_envelope_hides_the_note_and_opens_only_with_its_key() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, id) = vault_with_note(dir.path());
    let p = ws.playground(&id).unwrap();
    assert_eq!(p.body, TEXT);
    assert_eq!(p.title, "Sepse");
    assert_eq!(p.held, None);
    assert!(!p.sync_on, "sync is off in a new vault: nothing leaves");
    assert!(!p.cloud_on);
    let s = p.sealed.unwrap();
    let c = p.checks.unwrap();
    assert!(c.opens_with_key, "the note's key opens it back");
    assert!(
        c.other_key_refused,
        "another key of the same version cannot"
    );
    assert!(c.words_looked_for >= 6, "{}", c.words_looked_for);
    assert!(c.words_found.is_empty(), "{:?}", c.words_found);
    // The parts add up to the blob, and the signature only adds bytes.
    assert_eq!(s.key_version, 1);
    assert_eq!(s.nonce.len(), 48);
    assert_eq!(s.tag.len(), 32);
    assert_eq!(s.update_id.len(), 32);
    assert_eq!(4 + 16 + 24 + s.cipher_len + 16, s.blob_len);
    assert!(s.signed_len > s.plain_len);
    assert!(s.cipher_len >= s.signed_len, "padding never shrinks it");
    assert!(s.frame_len > s.blob_len, "the wire adds the document id");
    assert!(s.cipher_head.len() <= CIPHER_HEAD * 2);
    // The server's names for the note say nothing about it.
    assert_eq!(p.doc.len(), 32);
    assert!(!p.doc.contains(&id.replace('-', "")));
}

#[test]
fn the_same_note_seals_differently_every_time() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, id) = vault_with_note(dir.path());
    let a = ws.playground(&id).unwrap().sealed.unwrap();
    let b = ws.playground(&id).unwrap().sealed.unwrap();
    assert_ne!(a.nonce, b.nonce);
    assert_ne!(a.update_id, b.update_id);
    assert_ne!(a.cipher_head, b.cipher_head);
    assert_eq!(a.blob_len, b.blob_len, "same note, same padded size");
}

#[test]
fn the_playground_tells_when_the_cloud_is_on() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, id) = vault_with_note(dir.path());
    ws.set_cloud_key(KEY).unwrap();
    assert!(!ws.playground(&id).unwrap().cloud_on, "kept, not chosen");
    ws.set_cloud_on(true).unwrap();
    assert!(ws.playground(&id).unwrap().cloud_on);
}

#[test]
fn an_unknown_note_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = vault_with_note(dir.path());
    assert!(ws.playground("nao-existe").is_err());
}
