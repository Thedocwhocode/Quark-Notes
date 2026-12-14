//! Comments on a text note (phase 17, deliverable 4a): pinned to
//! words that keep their place while the text changes, on this device or
//! another; kept per author; merged when two people comment at once.

mod common;

use common::{fresh, note};
use qn_core::*;

/// The version of note `id`'s text now, as the editor would show it.
fn shown(ws: &mut Workspace, id: &str) -> String {
    ws.read_note(id).unwrap().version
}

/// Note `id`'s comments placed in its text as it is now.
fn read(ws: &mut Workspace, id: &str) -> CommentsView {
    let at = shown(ws, id);
    ws.comments_read(id, &at).unwrap()
}

/// Applies `ops` to note `id`'s comments, the editor showing its text now.
fn apply(ws: &mut Workspace, id: &str, ops: Vec<CommentOp>) -> Result<CommentsView> {
    let at = shown(ws, id);
    ws.comments_apply(id, ops, &at)
}

/// The words thread `t` is pinned to, read from note `id`'s text now.
fn words(ws: &mut Workspace, id: &str, t: &CommentThread) -> String {
    let body = ws.read_note(id).unwrap().body;
    let utf16: Vec<u16> = body.encode_utf16().collect();
    String::from_utf16(&utf16[t.from..t.to]).unwrap()
}

/// Opens thread `cid` on the first `what` of note `id`'s text.
fn comment(ws: &mut Workspace, id: &str, cid: &str, what: &str, text: &str) -> CommentsView {
    let body = ws.read_note(id).unwrap().body;
    let start = body.find(what).unwrap();
    let from = body[..start].encode_utf16().count();
    let to = from + what.encode_utf16().count();
    apply(
        ws,
        id,
        vec![CommentOp::Comment {
            seen: None,
            id: cid.into(),
            from,
            to,
            text: text.into(),
        }],
    )
    .unwrap()
}

#[test]
fn a_comment_stays_on_its_words_while_the_text_changes_on_another_device() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "Introdução\n\nA amostra foi de 40 idosos.");
    let v = comment(&mut ws, &id, "c1", "40 idosos", "De onde veio esse número?");
    assert_eq!(v.threads.len(), 1);
    assert_eq!(v.threads[0].quote, "40 idosos");
    assert!(v.threads[0].comments[0].mine);
    // The student, on another device, writes before and inside the words.
    let other = NoteDoc::load(78, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    let body = other.text();
    let at = body.encode_utf16().count() - "40 idosos.".encode_utf16().count();
    let up = other
        .apply_edits(&[
            TextEdit {
                from: 0,
                to: 0,
                insert: "Capítulo 1 — ".into(),
            },
            TextEdit {
                from: at + 13 + 2,
                to: at + 13 + 2,
                insert: " (n = 40)".into(),
            },
        ])
        .unwrap()
        .unwrap();
    let editor = shown(&mut ws, &id);
    ws.import_update(&id, &up).unwrap();
    let v = read(&mut ws, &id);
    let t = &v.threads[0];
    assert_eq!(t.place, CommentPlace::Here);
    assert_eq!(words(&mut ws, &id, t), "40 (n = 40) idosos");
    // An editor still showing the text from before the change gets the
    // place in that text, which is the one its offsets count in.
    let before = ws.comments_read(&id, &editor).unwrap().threads.remove(0);
    let old = "Introdução\n\nA amostra foi de ";
    assert_eq!(
        (before.from, before.to),
        (old.encode_utf16().count(), old.encode_utf16().count() + 9)
    );
}

#[test]
fn a_thread_on_words_the_editor_does_not_show_yet_waits_for_them() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "Começo.");
    let editor = shown(&mut ws, &id);
    // Another device writes a sentence and comments on it at once.
    let other = NoteDoc::load(78, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    other
        .apply_edits(&[TextEdit {
            from: 7,
            to: 7,
            insert: " Frase nova.".into(),
        }])
        .unwrap();
    let (a, _) = other.anchor(&other.version_token(), 8, 19).unwrap();
    other
        .canvas_apply(
            &[
                ("rc:o1:a".into(), format!("\"{}\"", a.encode())),
                ("rc:o1:q".into(), r#""Frase nova.""#.into()),
                ("rc:o1:t".into(), r#""Boa.""#.into()),
                ("rc:o1:w".into(), r#""outra""#.into()),
            ],
            &[],
        )
        .unwrap();
    ws.import_update(&id, &other.export_all().unwrap()).unwrap();
    let t = ws.comments_read(&id, &editor).unwrap().threads.remove(0);
    assert_eq!(t.place, CommentPlace::Later);
    let t = read(&mut ws, &id).threads.remove(0);
    assert_eq!(t.place, CommentPlace::Here);
    assert_eq!(words(&mut ws, &id, &t), "Frase nova.");
}

#[test]
fn deleted_words_keep_the_thread_with_a_copy_of_what_they_said() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "Um parágrafo. Frase a cortar. Fim.");
    comment(&mut ws, &id, "c1", "Frase a cortar.", "Corte isto.");
    // The sentence is cut out whole, as the editor sends a deletion.
    let from = "Um parágrafo. ".encode_utf16().count();
    let to = from + "Frase a cortar. ".encode_utf16().count();
    ws.edit_note(
        &id,
        &[TextEdit {
            from,
            to,
            insert: String::new(),
        }],
    )
    .unwrap();
    assert_eq!(ws.read_note(&id).unwrap().body, "Um parágrafo. Fim.");
    let t = &read(&mut ws, &id).threads[0];
    assert_eq!(t.place, CommentPlace::Gone);
    assert_eq!(t.from, t.to);
    assert_eq!(t.quote, "Frase a cortar.");
}

#[test]
fn two_people_commenting_at_once_keep_both_and_only_the_author_changes_a_comment() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "Objetivo geral. Objetivos específicos.");
    let other = NoteDoc::load(78, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    comment(&mut ws, &id, "c1", "Objetivo geral.", "Seja mais direto.");
    // The advisor's vault, elsewhere, opens a thread on other words and
    // gives a name; its author id is not ours.
    let anchor = {
        let (a, _) = other.anchor(&other.version_token(), 16, 38).unwrap();
        a.encode()
    };
    let theirs = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    let up = other
        .canvas_apply(
            &[
                theirs("rc:o1:a", &format!("\"{anchor}\"")),
                theirs("rc:o1:q", r#""Objetivos específicos.""#),
                theirs("rc:o1:t", r#""Liste três.""#),
                theirs("rc:o1:w", r#""orientadora""#),
                theirs("rc:o1:at", "5"),
                theirs("rn:orientadora", r#""Profa. Bia""#),
            ],
            &[],
        )
        .unwrap()
        .unwrap();
    ws.import_update(&id, &up).unwrap();
    let v = read(&mut ws, &id);
    // Both threads, in reading order.
    let ids: Vec<&str> = v.threads.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["c1", "o1"]);
    let theirs = &v.threads[1];
    assert_eq!(words(&mut ws, &id, theirs), "Objetivos específicos.");
    assert_eq!(theirs.comments[0].name, "Profa. Bia");
    assert!(!theirs.comments[0].mine);
    // We answer and settle their thread, but cannot rewrite or remove it.
    apply(
        &mut ws,
        &id,
        vec![
            CommentOp::Reply {
                id: "c2".into(),
                parent: "o1".into(),
                text: "Feito, listei três.".into(),
            },
            CommentOp::Resolve {
                id: "o1".into(),
                done: true,
            },
        ],
    )
    .unwrap();
    for op in [
        CommentOp::Edit {
            id: "o1".into(),
            text: "Outra coisa".into(),
        },
        CommentOp::Remove { id: "o1".into() },
    ] {
        assert!(apply(&mut ws, &id, vec![op]).is_err());
    }
    let v = read(&mut ws, &id);
    let t = &v.threads[1];
    assert!(t.done);
    assert_eq!(t.comments.len(), 2);
    assert_eq!(t.comments[1].text, "Feito, listei três.");
}

#[test]
fn a_refused_change_saves_none_of_its_batch() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "Texto curto.");
    let batch = vec![
        CommentOp::SetName { name: "Ana".into() },
        CommentOp::Comment {
            seen: None,
            id: "c1".into(),
            from: 0,
            to: 5,
            text: "ok".into(),
        },
        // Past the end of the text.
        CommentOp::Comment {
            seen: None,
            id: "c2".into(),
            from: 0,
            to: 500,
            text: "fora".into(),
        },
    ];
    assert!(apply(&mut ws, &id, batch).is_err());
    let v = read(&mut ws, &id);
    assert!(v.threads.is_empty());
    assert_eq!(v.my_name, "");
}

#[test]
fn only_text_notes_take_comments_and_they_survive_a_restart() {
    let (d, mut ws) = fresh();
    let id = note(&mut ws, "Resumo do capítulo.");
    comment(&mut ws, &id, "c1", "Resumo", "Resumo ou síntese?");
    let table = ws.create_note(None, NoteKind::Table).unwrap().id;
    let at = shown(&mut ws, &table);
    assert!(ws.comments_read(&table, &at).is_err());
    drop(ws);
    let mut ws = Workspace::unlock(d.path(), common::PW).unwrap();
    let v = read(&mut ws, &id);
    assert_eq!(v.threads[0].comments[0].text, "Resumo ou síntese?");
    // The comments are not text of the note: its body and title stay.
    assert_eq!(ws.read_note(&id).unwrap().body, "Resumo do capítulo.");
}

#[test]
fn a_change_on_the_newest_text_hands_the_editor_the_version_it_made() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "Resumo 😀 e conclusão");
    let at = shown(&mut ws, &id);
    // Two threads in one change, read in the same text; a stretch that
    // starts inside the emoji's two UTF-16 halves is refused.
    let pin = |cid: &str, from, to| CommentOp::Comment {
        seen: None,
        id: cid.into(),
        from,
        to,
        text: "Ver.".into(),
    };
    let split = ws.comments_apply(&id, vec![pin("c0", 8, 12)], &at);
    assert!(split.is_err(), "{split:?}");
    let v = ws
        .comments_apply(&id, vec![pin("c1", 0, 6), pin("c2", 12, 21)], &at)
        .unwrap();
    let quotes: Vec<&str> = v.threads.iter().map(|t| t.quote.as_str()).collect();
    assert_eq!(quotes, ["Resumo", "conclusão"]);
    // The editor showed the newest text, so the change hands back the
    // version it made: the same text, now the note's newest version.
    assert_ne!(v.version, at);
    assert_eq!(v.version, shown(&mut ws, &id));
    let (_, seen) = ws
        .edit_note_at(
            &id,
            &v.version,
            &[TextEdit {
                from: 0,
                to: 0,
                insert: "1. ".into(),
            }],
        )
        .unwrap();
    assert_eq!(seen, shown(&mut ws, &id));
    assert_eq!(ws.read_note(&id).unwrap().body, "1. Resumo 😀 e conclusão");
    // From an older version (another change came in meanwhile), it hands
    // back the version it was given.
    let reply = vec![CommentOp::Reply {
        id: "c3".into(),
        parent: "c1".into(),
        text: "Ok.".into(),
    }];
    let back = ws.comments_apply(&id, reply, &at).unwrap();
    assert_eq!(back.version, at);
    assert_eq!(back.threads[0].comments.len(), 2);
}
