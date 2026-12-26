mod common;

use common::{FAST, PW, fresh};
use qn_core::*;

const PW2: &str = "cavalo correto bateria grampo";

fn edit(from: usize, to: usize, insert: &str) -> TextEdit {
    TextEdit {
        from,
        to,
        insert: insert.into(),
    }
}

#[test]
fn create_lock_unlock_and_wrong_password() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!Workspace::exists(dir.path()));
    assert!(matches!(
        Workspace::unlock(dir.path(), PW),
        Err(CoreError::NoVault)
    ));
    assert!(matches!(
        Workspace::create(dir.path(), "curta", FAST),
        Err(CoreError::WeakPassword(WeakPassword::TooShort))
    ));
    let (ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let id = ws.public_identity();
    drop(ws);
    assert!(matches!(
        Workspace::create(dir.path(), PW, FAST),
        Err(CoreError::VaultExists)
    ));
    assert!(matches!(
        Workspace::unlock(dir.path(), "errada!!"),
        Err(CoreError::WrongPassword)
    ));
    assert_eq!(
        Workspace::unlock(dir.path(), PW).unwrap().public_identity(),
        id
    );
}

#[test]
fn notes_survive_restart_and_edits_count_utf16() {
    let dir = tempfile::tempdir().unwrap();
    let note_id;
    {
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        let n = ws.create_note(None, NoteKind::Doc).unwrap();
        note_id = n.id;
        ws.edit_note(&note_id, &[edit(0, 0, "# Viagem 🚀\nlevar mapa")])
            .unwrap();
        // The emoji is two UTF-16 units: "# Viagem " (9) + 2 = 11.
        let s = ws.edit_note(&note_id, &[edit(11, 11, "!")]).unwrap();
        assert_eq!(s.title, "Viagem 🚀!");
        assert_eq!(s.excerpt, "levar mapa");
        assert!(ws.edit_note(&note_id, &[edit(5, 999, "")]).is_err());
    }
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert_eq!(
        ws.read_note(&note_id).unwrap().body,
        "# Viagem 🚀!\nlevar mapa"
    );
}

#[test]
fn sequential_edits_apply_like_codemirror() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Doc).unwrap().id;
    ws.set_note_text(&id, "abcdef").unwrap();
    ws.edit_note(&id, &[edit(0, 1, "X"), edit(5, 6, "Y")])
        .unwrap();
    assert_eq!(ws.read_note(&id).unwrap().body, "XbcdeY");
}

#[test]
fn many_edits_compact_and_reload_identically() {
    let dir = tempfile::tempdir().unwrap();
    let id;
    let expected: String;
    {
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        id = ws.create_note(None, NoteKind::Doc).unwrap().id;
        let mut text = String::new();
        for i in 0..450 {
            let s = format!("{} ", i % 10);
            ws.edit_note(&id, &[edit(text.len(), text.len(), &s)])
                .unwrap();
            text.push_str(&s);
        }
        expected = text;
        assert!(ws.store().updates(&id).unwrap().len() < 200);
        assert!(ws.store().snapshot(&id).unwrap().is_some());
    }
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert_eq!(ws.read_note(&id).unwrap().body, expected);
}

#[test]
fn folders_trash_and_purge() {
    let (_d, mut ws) = fresh();
    let work = ws.create_folder("Trabalho", None).unwrap();
    let proj = ws.create_folder("Projeto", Some(&work.id)).unwrap();
    assert!(ws.move_folder(&work.id, Some(&proj.id)).is_err());
    assert!(ws.create_folder("   ", None).is_err());
    ws.rename_folder(&proj.id, "Quark").unwrap();

    let n = ws.create_note(Some(&proj.id), NoteKind::Doc).unwrap();
    assert_eq!(ws.notes(Some(&proj.id)).unwrap().len(), 1);
    assert!(ws.purge_note(&n.id).is_err());
    ws.trash_note(&n.id).unwrap();
    assert!(ws.notes(None).unwrap().is_empty());
    ws.restore_note(&n.id).unwrap();
    ws.set_pinned(&n.id, true).unwrap();
    assert!(ws.notes(None).unwrap()[0].pinned);
    ws.trash_note(&n.id).unwrap();
    ws.purge_note(&n.id).unwrap();
    assert!(ws.trashed().unwrap().is_empty());
    ws.delete_folder(&work.id).unwrap();
    assert_eq!(ws.folders().unwrap().len(), 1);
}

#[test]
fn search_reflects_edits() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Doc).unwrap().id;
    ws.set_note_text(&id, "Ata\nDecidimos usar criptografia de ponta a ponta")
        .unwrap();
    let hits = ws.search("cripto").unwrap();
    assert_eq!(hits[0].note.id, id);
    assert!(hits[0].snippet.contains('['));
    ws.set_note_text(&id, "Ata\nnada aqui").unwrap();
    assert!(ws.search("cripto").unwrap().is_empty());
}

#[test]
fn canvas_notes_store_elements() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Canvas).unwrap().id;
    ws.canvas_put(&id, "a", r#"{"type":"text","text":"Ideias"}"#)
        .unwrap();
    ws.canvas_put(&id, "b", r#"{"type":"rectangle"}"#).unwrap();
    assert!(ws.canvas_put(&id, "c", "not json").is_err());
    let s = ws.canvas_remove(&id, "b").unwrap();
    assert_eq!(s.title, "Ideias");
    assert_eq!(ws.canvas_elements(&id).unwrap().len(), 1);
    assert_eq!(ws.search("ideias").unwrap().len(), 1);
}

#[test]
fn a_board_is_named_by_its_topmost_text_whatever_is_added_later() {
    // Inserting a diagram once renamed the board after a box label whose
    // random id happened to sort first. The name now follows reading
    // order: the text nearest the top, then the left.
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Canvas).unwrap().id;
    ws.canvas_put(
        &id,
        "zz-title",
        r#"{"type":"text","x":40,"y":10,"text":"Como os dados andam\nversão 2"}"#,
    )
    .unwrap();
    let s = ws
        .canvas_apply(
            &id,
            &[
                (
                    "aa-label".to_owned(),
                    r#"{"type":"text","x":0,"y":400,"text":"Publicar"}"#.to_owned(),
                ),
                (
                    "ab-gone".to_owned(),
                    r#"{"type":"text","x":0,"y":0,"text":"Apagado","isDeleted":true}"#.to_owned(),
                ),
                (
                    "ac-blank".to_owned(),
                    r#"{"type":"text","x":0,"y":-50,"text":"   "}"#.to_owned(),
                ),
            ],
            &[],
        )
        .unwrap();
    assert_eq!(s.title, "Como os dados andam");
    assert!(
        ws.search("apagado").unwrap().is_empty(),
        "a deleted text is not searched"
    );
    assert_eq!(ws.search("publicar").unwrap().len(), 1);

    // Same height: the one further left reads first.
    let s = ws
        .canvas_put(
            &id,
            "zy-left",
            r#"{"type":"text","x":0,"y":10,"text":"Mapa"}"#,
        )
        .unwrap();
    assert_eq!(s.title, "Mapa");
}

#[test]
fn boards_saved_under_the_old_title_rule_are_renamed_once_on_open() {
    // A board saved before v0.7.5 kept the title (and search text) the old
    // rule gave it, here a deleted text. Opening the vault makes both
    // again, once, without moving the board up the list.
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let id = ws.create_note(None, NoteKind::Canvas).unwrap().id;
    ws.canvas_apply(
        &id,
        &[
            (
                "zz-title".to_owned(),
                r#"{"type":"text","x":0,"y":10,"text":"Como os dados andam"}"#.to_owned(),
            ),
            (
                "aa-gone".to_owned(),
                r#"{"type":"text","x":0,"y":0,"text":"Apagado","isDeleted":true}"#.to_owned(),
            ),
        ],
        &[],
    )
    .unwrap();
    let st = ws.store();
    let mut row = st.note(&id).unwrap();
    row.title = "Apagado".into();
    row.updated_at = 1_000;
    st.put_note(&row).unwrap();
    st.index_text(&id, "Apagado", "Apagado\nComo os dados andam")
        .unwrap();
    st.delete_meta("board_index_v4").unwrap();
    drop(ws);

    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    let s = ws
        .notes(None)
        .unwrap()
        .into_iter()
        .find(|n| n.id == id)
        .unwrap();
    assert_eq!(s.title, "Como os dados andam");
    assert_eq!(s.updated_at, 1_000, "the board keeps its place in the list");
    assert!(ws.search("apagado").unwrap().is_empty());
    assert_eq!(ws.search("dados").unwrap().len(), 1);

    // Once only: a later open leaves titles alone.
    let st = ws.store();
    let mut row = st.note(&id).unwrap();
    row.title = "Outro".into();
    st.put_note(&row).unwrap();
    drop(ws);
    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert_eq!(ws.store().note(&id).unwrap().title, "Outro");
}

#[test]
fn a_board_an_older_device_indexed_gets_its_card_links_on_open() {
    // A device before v0.10.2 kept a board's cards but indexed only its
    // texts: once it updates, the cards reach the references and the graph
    // without the board being edited, and the board keeps its place.
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let target = ws.create_note(None, NoteKind::Doc).unwrap().id;
    let board = ws.create_note(None, NoteKind::Canvas).unwrap().id;
    let card = format!(
        r#"{{"type":"rectangle","x":0,"y":0,"width":240,"height":160,"customData":{{"qnNote":"{target}"}}}}"#
    );
    ws.canvas_apply(&board, &[("c".to_owned(), card)], &[])
        .unwrap();
    let st = ws.store();
    assert_eq!(st.links_to(&target).unwrap(), vec![board.clone()]);
    // What the older device left: no links, an index with no card in it.
    st.set_links(&board, "text", &[]).unwrap();
    st.index_text(&board, "", "").unwrap();
    let mut row = st.note(&board).unwrap();
    row.updated_at = 1_000;
    st.put_note(&row).unwrap();
    st.delete_meta("board_index_v4").unwrap();
    drop(ws);

    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert_eq!(ws.store().links_to(&target).unwrap(), vec![board.clone()]);
    assert_eq!(ws.store().note(&board).unwrap().updated_at, 1_000);
    assert_eq!(
        ws.store().meta("board_index_v4").unwrap().as_deref(),
        Some(&b"1"[..])
    );
}

#[test]
fn a_board_indexed_before_arrows_linked_gets_its_arrow_links_on_open() {
    // A device before v0.10.3 kept a board's arrows between cards but no
    // link between their notes: once it updates, the arrow links the two
    // notes in the references and the graph, without the board being edited.
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let a = ws.create_note(None, NoteKind::Doc).unwrap().id;
    let b = ws.create_note(None, NoteKind::Doc).unwrap().id;
    let board = ws.create_note(None, NoteKind::Canvas).unwrap().id;
    let card = |note: &str, x: f64| {
        format!(
            r#"{{"type":"rectangle","x":{x},"y":0,"width":240,"height":160,"customData":{{"qnNote":"{note}"}}}}"#
        )
    };
    let arrow = r#"{"type":"arrow","x":246,"y":80,"points":[[0,0],[100,0]],
        "startBinding":{"elementId":"ca","focus":0,"gap":6},
        "endBinding":{"elementId":"cb","focus":0,"gap":6},
        "startArrowhead":null,"endArrowhead":"arrow"}"#;
    let puts = vec![
        ("ca".to_owned(), card(&a, 0.0)),
        ("cb".to_owned(), card(&b, 352.0)),
        ("ar".to_owned(), arrow.to_owned()),
    ];
    ws.canvas_apply(&board, &puts, &[]).unwrap();
    let st = ws.store();
    assert!(st.links_to(&b).unwrap().contains(&a));
    // What the older device left: the cards' links, and none for the arrow.
    st.set_board_links(&board, &[]).unwrap();
    st.delete_meta("board_index_v4").unwrap();
    drop(ws);

    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert!(ws.store().links_to(&b).unwrap().contains(&a));
    assert!(!ws.store().links_to(&a).unwrap().contains(&b));
}

#[test]
fn a_board_that_cannot_be_read_on_open_is_renamed_on_a_later_open() {
    // If a board cannot be loaded when the vault opens, it keeps its turn:
    // the others are fixed now and it is tried again next time.
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let text = |t: &str| format!(r#"{{"type":"text","x":0,"y":0,"text":"{t}"}}"#);
    let broken = ws.create_note(None, NoteKind::Canvas).unwrap().id;
    ws.canvas_apply(&broken, &[("t".to_owned(), text("Quadro estragado"))], &[])
        .unwrap();
    let fine = ws.create_note(None, NoteKind::Canvas).unwrap().id;
    ws.canvas_apply(&fine, &[("t".to_owned(), text("Quadro bom"))], &[])
        .unwrap();
    let st = ws.store();
    let updates: Vec<Vec<u8>> = st
        .updates(&broken)
        .unwrap()
        .into_iter()
        .map(|u| u.data)
        .collect();
    let good = NoteDoc::load(1, None, &updates)
        .unwrap()
        .snapshot()
        .unwrap();
    for id in [&broken, &fine] {
        let mut row = st.note(id).unwrap();
        row.title = "Velho".into();
        st.put_note(&row).unwrap();
    }
    // Damage the stored board: loading it fails until it is repaired.
    st.compact(&broken, b"not a snapshot", -1).unwrap();
    st.delete_meta("board_index_v4").unwrap();
    drop(ws);

    let title = |ws: &Workspace, id: &str| {
        ws.notes(None)
            .unwrap()
            .into_iter()
            .find(|n| n.id == id)
            .unwrap()
            .title
    };
    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert_eq!(title(&ws, &fine), "Quadro bom");
    assert_eq!(title(&ws, &broken), "Velho");
    assert_eq!(
        ws.store().meta("board_index_v4").unwrap().as_deref(),
        Some(broken.as_bytes()),
        "only the board that failed is left to do"
    );
    ws.store().compact(&broken, &good, -1).unwrap();
    drop(ws);

    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert_eq!(title(&ws, &broken), "Quadro estragado");
    assert_eq!(
        ws.store().meta("board_index_v4").unwrap().as_deref(),
        Some(&b"1"[..])
    );
}

#[test]
fn canvas_batches_are_one_change_and_reject_bad_json() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Canvas).unwrap().id;
    let puts = vec![
        (
            "a".to_owned(),
            r#"{"type":"text","text":"Mapa"}"#.to_owned(),
        ),
        ("b".to_owned(), r#"{"type":"ellipse"}"#.to_owned()),
    ];
    let s = ws.canvas_apply(&id, &puts, &[]).unwrap();
    assert_eq!(s.title, "Mapa");
    ws.canvas_apply(&id, &[], &["b".to_owned()]).unwrap();
    assert_eq!(ws.canvas_elements(&id).unwrap().len(), 1);
    let bad = vec![("c".to_owned(), "{nope".to_owned())];
    assert!(ws.canvas_apply(&id, &bad, &["a".to_owned()]).is_err());
    assert_eq!(
        ws.canvas_elements(&id).unwrap().len(),
        1,
        "a failed batch changes nothing"
    );
}

#[test]
fn recovery_resets_the_password() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, phrase) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let id = ws.create_note(None, NoteKind::Doc).unwrap().id;
    ws.set_note_text(&id, "guardado").unwrap();
    let words = phrase.expose().to_owned();
    drop(ws);
    assert!(matches!(
        Workspace::recover(dir.path(), "palavras erradas", PW2, FAST),
        Err(CoreError::WrongRecoveryPhrase)
    ));
    let mut ws = Workspace::recover(dir.path(), &words, PW2, FAST).unwrap();
    assert_eq!(ws.read_note(&id).unwrap().body, "guardado");
    drop(ws);
    assert!(Workspace::unlock(dir.path(), PW).is_err());
    assert!(Workspace::unlock(dir.path(), PW2).is_ok());
}

#[test]
fn a_new_recovery_phrase_keeps_the_password_and_retires_the_old_phrase() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, old) = Workspace::create(dir.path(), PW, FAST).unwrap();
    assert!(matches!(
        ws.rotate_recovery("não é esta a senha"),
        Err(CoreError::WrongPassword)
    ));
    let new = ws.rotate_recovery(PW).unwrap();
    drop(ws);
    // The password still opens the vault.
    drop(Workspace::unlock(dir.path(), PW).unwrap());
    // The old phrase no longer does; the new one does.
    assert!(matches!(
        Workspace::recover(dir.path(), old.expose(), PW2, FAST),
        Err(CoreError::WrongRecoveryPhrase)
    ));
    drop(Workspace::recover(dir.path(), new.expose(), PW2, FAST).unwrap());
    assert!(Workspace::unlock(dir.path(), PW2).is_ok());
}

/// Closing the app before typing the words back does not skip it: every
/// unlock asks again, until words that open the vault are typed.
#[test]
fn a_vault_asks_for_its_words_until_they_are_typed_back() {
    let dir = tempfile::tempdir().unwrap();
    let (ws, words) = Workspace::create(dir.path(), PW, FAST).unwrap();
    assert!(ws.words_unchecked().unwrap());
    drop(ws);
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert!(ws.words_unchecked().unwrap());
    // A typo, and the words of another vault.
    let other = tempfile::tempdir().unwrap();
    let (_, others) = Workspace::create(other.path(), PW, FAST).unwrap();
    for wrong in ["abandon abandon", others.expose()] {
        assert!(matches!(
            ws.check_words(wrong),
            Err(CoreError::WrongRecoveryPhrase)
        ));
        assert!(ws.words_unchecked().unwrap());
    }
    ws.check_words(&format!(" {} ", words.expose().to_uppercase()))
        .unwrap();
    assert!(!ws.words_unchecked().unwrap());
    drop(ws);
    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert!(!ws.words_unchecked().unwrap());
}

/// The app killed while the vault was being made, before its database was
/// there: the words were never even shown.
#[test]
fn a_vault_cut_while_being_made_asks_for_its_words() {
    let dir = tempfile::tempdir().unwrap();
    drop(Workspace::create(dir.path(), PW, FAST).unwrap());
    for file in ["notes.db", "notes.db-wal", "notes.db-shm"] {
        let _ = std::fs::remove_file(dir.path().join(file));
    }
    assert!(!dir.path().join("notes.db").exists());
    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert!(ws.words_unchecked().unwrap());
}

#[test]
fn words_never_checked_can_be_replaced_and_the_new_ones_are_asked_too() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, old) = Workspace::create(dir.path(), PW, FAST).unwrap();
    assert!(matches!(
        ws.replace_unchecked_words("não é esta a senha"),
        Err(CoreError::WrongPassword)
    ));
    let new = ws.replace_unchecked_words(PW).unwrap();
    drop(ws);
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert!(ws.words_unchecked().unwrap());
    assert!(matches!(
        ws.check_words(old.expose()),
        Err(CoreError::WrongRecoveryPhrase)
    ));
    ws.check_words(new.expose()).unwrap();
    // Checked words are not replaced this way.
    assert!(matches!(
        ws.replace_unchecked_words(PW),
        Err(CoreError::Invalid(_))
    ));
}

/// The other devices would keep the old words, and so would the server.
#[test]
fn words_never_checked_are_not_replaced_on_a_vault_that_syncs() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, words) = Workspace::create(dir.path(), PW, FAST).unwrap();
    ws.enable_sync("ws://127.0.0.1:9").unwrap();
    assert!(matches!(
        ws.replace_unchecked_words(PW),
        Err(CoreError::Invalid(_))
    ));
    // Turning sync off does not take the old words from anyone.
    ws.disable_sync().unwrap();
    assert!(matches!(
        ws.replace_unchecked_words(PW),
        Err(CoreError::Invalid(_))
    ));
    ws.check_words(words.expose()).unwrap();
}

/// A handle that loaded the header before the words were changed and checked
/// through another one does not take them for unchecked, nor change them.
#[test]
fn a_handle_opened_earlier_does_not_replace_checked_words() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let mut b = Workspace::unlock(dir.path(), PW).unwrap();
    let words = b.replace_unchecked_words(PW).unwrap();
    b.check_words(words.expose()).unwrap();
    assert!(!a.words_unchecked().unwrap());
    assert!(matches!(
        a.replace_unchecked_words(PW),
        Err(CoreError::Invalid(_))
    ));
    drop((a, b));
    Workspace::recover(dir.path(), words.expose(), PW2, FAST).unwrap();
}

/// The right words on a header the vault turns away prove nothing about the
/// one it goes on using.
#[test]
fn words_typed_on_a_refused_header_are_still_asked() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("vault.json");
    let (mut ws, old_words) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let old = std::fs::read(&file).unwrap();
    ws.replace_unchecked_words(PW).unwrap();
    drop(ws);
    let new = std::fs::read(&file).unwrap();
    std::fs::write(&file, old).unwrap();
    assert!(matches!(
        Workspace::recover(dir.path(), old_words.expose(), PW2, FAST),
        Err(CoreError::StaleVault)
    ));
    std::fs::write(&file, new).unwrap();
    let ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert!(ws.words_unchecked().unwrap());
}

/// Recovering and linking start with the words typed: the paper is proved.
#[test]
fn a_vault_opened_with_its_words_does_not_ask_for_them() {
    let dir = tempfile::tempdir().unwrap();
    let (ws, words) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let header = ws.header().clone();
    drop(ws);
    let ws = Workspace::recover(dir.path(), words.expose(), PW2, FAST).unwrap();
    assert!(!ws.words_unchecked().unwrap());
    let second = tempfile::tempdir().unwrap();
    let vault = second.path().join("vault");
    drop(Workspace::link(&vault, header, words.expose(), PW2, FAST).unwrap());
    let ws = Workspace::unlock(&vault, PW2).unwrap();
    assert!(!ws.words_unchecked().unwrap());
}

#[test]
fn restoring_an_old_header_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
    let old = std::fs::read(dir.path().join("vault.json")).unwrap();
    ws.change_password(PW, PW2, FAST).unwrap();
    drop(ws);
    std::fs::write(dir.path().join("vault.json"), old).unwrap();
    assert!(matches!(
        Workspace::unlock(dir.path(), PW),
        Err(CoreError::StaleVault)
    ));
}

#[test]
fn two_devices_editing_offline_converge() {
    // Device A and B start from the same note, edit concurrently, then swap.
    let a = NoteDoc::new(1).unwrap();
    a.set_text("Lista: pão").unwrap();
    let base = a.snapshot().unwrap();
    let b = NoteDoc::load(2, Some(&base), &[]).unwrap();

    let ua = a.apply_edits(&[edit(10, 10, ", leite")]).unwrap().unwrap();
    let ub = b.apply_edits(&[edit(0, 5, "Compras")]).unwrap().unwrap();
    a.import(&ub).unwrap();
    b.import(&ua).unwrap();
    assert_eq!(a.text(), b.text());
    assert_eq!(a.text(), "Compras: pão, leite");
    // Re-delivering the same update changes nothing (idempotent).
    a.import(&ub).unwrap();
    assert_eq!(a.text(), "Compras: pão, leite");
}

#[test]
fn edits_made_on_text_the_editor_saw_land_where_the_user_meant() {
    // The editor shows "linha 1\nlinha 2"; meanwhile another device puts a
    // title at the top. Offsets the user typed against the old text must
    // not be applied to the new one as they are.
    let a = NoteDoc::new(1).unwrap();
    a.set_text("linha 1\nlinha 2").unwrap();
    let seen = a.version_token();
    let b = NoteDoc::load(2, Some(&a.snapshot().unwrap()), &[]).unwrap();
    a.import(&b.apply_edits(&[edit(0, 0, "# Título\n")]).unwrap().unwrap())
        .unwrap();

    // Backspace over the "2" (offset 14..15 in what the user sees).
    let (up, seen) = a.apply_edits_at(&seen, &[edit(14, 15, "")]).unwrap();
    assert!(up.is_some());
    assert_eq!(a.text(), "# Título\nlinha 1\nlinha ");
    // The next keystroke builds on what the editor shows, still without
    // the title it has not been given yet.
    let (_, seen) = a.apply_edits_at(&seen, &[edit(14, 14, "dois")]).unwrap();
    assert_eq!(a.text(), "# Título\nlinha 1\nlinha dois");
    // Once it reloads, its base is current and edits apply directly.
    let now = a.version_token();
    assert_ne!(seen, now);
    a.apply_edits_at(&now, &[edit(0, 1, "##")]).unwrap();
    assert_eq!(a.text(), "## Título\nlinha 1\nlinha dois");
    // A shortened text no longer makes old offsets fail.
    let (_, _) = a.apply_edits_at(&seen, &[edit(18, 18, "!")]).unwrap();
    assert!(a.text().ends_with("linha dois!"));
    assert!(a.apply_edits_at("lixo", &[edit(0, 0, "x")]).is_err());
}

#[test]
fn imported_updates_are_persisted() {
    let (_d, mut ws) = fresh();
    let id = ws.create_note(None, NoteKind::Doc).unwrap().id;
    let remote = NoteDoc::new(99).unwrap();
    let up = remote.set_text("vindo de outro aparelho").unwrap().unwrap();
    let s = ws.import_update(&id, &up).unwrap();
    assert_eq!(s.title, "vindo de outro aparelho");
    assert!(ws.note_key(&id).is_ok());
}

#[test]
fn new_passwords_must_be_strong_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    for weak in ["123456789012", "password1234", "curta"] {
        assert!(matches!(
            Workspace::create(dir.path(), weak, FAST),
            Err(CoreError::WeakPassword(_))
        ));
    }
    assert!(
        !Workspace::exists(dir.path()),
        "a refused password leaves no vault"
    );
    let (mut ws, phrase) = Workspace::create(dir.path(), PW, FAST).unwrap();
    assert!(matches!(
        ws.change_password(PW, "qwertyuiop12", FAST),
        Err(CoreError::WeakPassword(WeakPassword::Guessable))
    ));
    let words = phrase.expose().to_owned();
    drop(ws);
    assert!(matches!(
        Workspace::recover(dir.path(), &words, "aaaaaaaaaaaa", FAST),
        Err(CoreError::WeakPassword(_))
    ));
    assert!(Workspace::unlock(dir.path(), PW).is_ok(), "nothing changed");
}

#[test]
fn changing_the_password_asks_for_the_current_one() {
    let (dir, mut ws) = fresh();
    assert!(matches!(
        ws.change_password("não é esta a senha", PW2, FAST),
        Err(CoreError::WrongPassword)
    ));
    ws.change_password(PW, PW2, FAST).unwrap();
    drop(ws);
    assert!(Workspace::unlock(dir.path(), PW).is_err());
    assert!(Workspace::unlock(dir.path(), PW2).is_ok());
}

#[test]
fn wrong_passwords_make_the_next_try_wait() {
    let (dir, ws) = fresh();
    drop(ws);
    for _ in 0..FREE_ATTEMPTS {
        assert!(matches!(
            Workspace::unlock(dir.path(), "errada errada errada"),
            Err(CoreError::WrongPassword)
        ));
    }
    // Even the right password waits now: the check comes before the key.
    match Workspace::unlock(dir.path(), PW) {
        Err(CoreError::TooManyAttempts { seconds }) => assert!(seconds <= 30 && seconds > 0),
        other => panic!("expected a wait, got {other:?}"),
    }
}

#[test]
fn wrong_recovery_phrases_make_the_next_try_wait() {
    let (dir, ws) = fresh();
    drop(ws);
    // A real phrase from another vault: it parses, so each try is a guess.
    let other = tempfile::tempdir().unwrap();
    let (_, phrase) = Workspace::create(other.path(), PW, FAST).unwrap();
    for _ in 0..FREE_ATTEMPTS {
        assert!(matches!(
            Workspace::recover(dir.path(), phrase.expose(), PW2, FAST),
            Err(CoreError::WrongRecoveryPhrase)
        ));
    }
    assert!(matches!(
        Workspace::unlock(dir.path(), PW),
        Err(CoreError::TooManyAttempts { .. })
    ));
}

#[test]
fn a_handle_opened_earlier_does_not_undo_a_password_change() {
    const PW3: &str = "girassol amarelo no quintal da avó";
    let (dir, mut a) = fresh();
    let mut b = Workspace::unlock(dir.path(), PW).unwrap();
    a.change_password(PW, PW2, FAST).unwrap();
    // `b` loaded the header before the change. The old password must not
    // work there; the new one does, because `b` asks the header on disk.
    assert!(matches!(
        b.change_password(PW, PW3, FAST),
        Err(CoreError::WrongPassword)
    ));
    b.change_password(PW2, PW3, FAST).unwrap();
    drop((a, b));
    assert!(Workspace::unlock(dir.path(), PW2).is_err());
    assert!(Workspace::unlock(dir.path(), PW3).is_ok());
}

#[test]
fn a_right_password_clears_the_count() {
    let (dir, ws) = fresh();
    drop(ws);
    for _ in 0..FREE_ATTEMPTS - 1 {
        assert!(Workspace::unlock(dir.path(), "errada errada errada").is_err());
    }
    drop(Workspace::unlock(dir.path(), PW).unwrap());
    for _ in 0..FREE_ATTEMPTS - 1 {
        assert!(matches!(
            Workspace::unlock(dir.path(), "errada errada errada"),
            Err(CoreError::WrongPassword)
        ));
    }
    assert!(Workspace::unlock(dir.path(), PW).is_ok());
}

/// Finding 13 of the threat model: a new device has no generation of its
/// own to compare with, so a dishonest server can hand it a header from
/// before a password change. Linking still keeps nothing from that header
/// that matters: the phrase that opens it is the account's phrase, and the
/// password, its salt and its Argon2id settings are sealed again here.
#[test]
fn linking_from_an_old_header_keeps_none_of_its_password() {
    let a_dir = tempfile::tempdir().unwrap();
    let (mut a, phrase) = Workspace::create(a_dir.path(), PW, FAST).unwrap();
    let stale = a.header().clone();
    a.change_password(PW, PW2, FAST).unwrap();
    assert!(a.header().generation > stale.generation);

    let b_dir = tempfile::tempdir().unwrap();
    const PW3: &str = "lua cheia sobre o rio negro";
    let b = Workspace::link(b_dir.path(), stale.clone(), phrase.expose(), PW3, FAST).unwrap();
    assert_eq!(b.public_identity(), a.public_identity());
    let linked = b.header().clone();
    assert_eq!(linked.vault_id, stale.vault_id);
    assert_eq!(linked.generation, stale.generation + 1);
    assert_ne!(linked.salt, stale.salt);
    assert_ne!(linked.password_wrap, stale.password_wrap);
    drop(b);

    // The password the old header carried does not open the new device.
    assert!(matches!(
        Workspace::unlock(b_dir.path(), PW),
        Err(CoreError::WrongPassword)
    ));
    assert!(Workspace::unlock(b_dir.path(), PW3).is_ok());
}

/// Leaving a new note without a word in it takes it away, whatever its kind.
/// Anything ever put in it keeps it.
#[test]
fn only_a_note_nothing_was_put_in_is_discarded() {
    let (_dir, mut ws) = fresh();
    for kind in [NoteKind::Doc, NoteKind::Canvas, NoteKind::Mindmap] {
        let n = ws.create_note(None, kind).unwrap();
        // Opening it to look is not a change.
        ws.read_note(&n.id).unwrap();
        assert!(ws.discard_untouched(&n.id, None).unwrap(), "{kind:?}");
        assert!(ws.note_info(&n.id).is_err(), "{kind:?}");
    }
    assert!(ws.trashed().unwrap().is_empty());

    let blank = |ws: &mut Workspace| ws.create_note(None, NoteKind::Doc).unwrap().id;
    let written = common::note(&mut ws, "uma ideia");
    let emptied = common::note(&mut ws, "a");
    ws.edit_note(&emptied, &[edit(0, 1, "")]).unwrap();
    let pinned = blank(&mut ws);
    ws.set_pinned(&pinned, true).unwrap();
    let marked = blank(&mut ws);
    ws.set_note_sensitive(&marked, true).unwrap();
    let with_file = blank(&mut ws);
    ws.attach_pdf(&with_file, "artigo.pdf", &common::pdf(&["texto"]))
        .unwrap();
    let on_board = ws.create_note(None, NoteKind::Canvas).unwrap().id;
    ws.canvas_put(&on_board, "e1", r#"{"type":"text"}"#)
        .unwrap();
    let with_task = blank(&mut ws);
    let place = NewTaskPlace {
        note: Some(with_task.clone()),
        ..Default::default()
    };
    let today = planner::Date::from_ymd(2026, 12, 26).unwrap();
    ws.add_task("ler", today, planner::Lang::Pt, place).unwrap();
    for id in [
        written, emptied, pinned, marked, with_file, on_board, with_task,
    ] {
        assert!(!ws.discard_untouched(&id, None).unwrap());
        assert!(!ws.note_info(&id).unwrap().trashed);
    }
}

/// A blank note put in another folder was meant to stay, and one in a
/// sensitive folder never goes without the access log's line.
#[test]
fn a_blank_note_moved_or_in_a_sensitive_folder_is_not_discarded() {
    let (_dir, mut ws) = fresh();
    let ideas = ws.create_folder("Ideias", None).unwrap().id;
    let n = ws.create_note(None, NoteKind::Doc).unwrap().id;
    ws.rename_note_folder(&n, Some(&ideas)).unwrap();
    assert!(!ws.discard_untouched(&n, None).unwrap());
    // Made there and left there, it goes as anywhere else.
    assert!(ws.discard_untouched(&n, Some(&ideas)).unwrap());

    let kept = ws.create_note(Some(&ideas), NoteKind::Doc).unwrap().id;
    ws.set_folder_sensitive(&ideas, true).unwrap();
    assert!(!ws.discard_untouched(&kept, Some(&ideas)).unwrap());
    assert!(!ws.note_info(&kept).unwrap().trashed);
}

/// With sync, another device may have written in the note already: it goes
/// to the trash, where that text can still arrive.
#[test]
fn with_sync_a_discarded_note_goes_to_the_trash() {
    let (_dir, mut ws) = fresh();
    ws.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
    let n = ws.create_note(None, NoteKind::Doc).unwrap();
    assert!(ws.discard_untouched(&n.id, None).unwrap());
    assert!(ws.note_info(&n.id).unwrap().trashed);
}
