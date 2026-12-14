//! Comments on a text note (phase 17, deliverable 4a): pinned to
//! words that keep their place while the text changes, on this device or
//! another; kept per author; merged when two people comment at once. And
//! suggested changes (deliverable 4b): accepted, the text takes their
//! words in the same change; accepted twice at once, the words read once.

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

/// Where the first `what` of note `id`'s text stands, in UTF-16 offsets.
fn stretch(ws: &mut Workspace, id: &str, what: &str) -> (usize, usize) {
    let body = ws.read_note(id).unwrap().body;
    let start = body.find(what).unwrap();
    let from = body[..start].encode_utf16().count();
    (from, from + what.encode_utf16().count())
}

/// Opens thread `cid` on the first `what` of note `id`'s text.
fn comment(ws: &mut Workspace, id: &str, cid: &str, what: &str, text: &str) -> CommentsView {
    let (from, to) = stretch(ws, id, what);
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

/// Suggests `text` in place of the first `what` of note `id`'s text.
fn suggest(
    ws: &mut Workspace,
    id: &str,
    sid: &str,
    what: &str,
    text: &str,
) -> Result<CommentsView> {
    let (from, to) = stretch(ws, id, what);
    apply(
        ws,
        id,
        vec![CommentOp::Suggest {
            seen: None,
            id: sid.into(),
            from,
            to,
            text: text.into(),
        }],
    )
}

/// The decision `op` on suggestion `sid` (accept, reject, dismiss).
fn decide(
    ws: &mut Workspace,
    id: &str,
    op: fn(String) -> CommentOp,
    sid: &str,
) -> Result<CommentsView> {
    apply(ws, id, vec![op(sid.into())])
}

/// Accept, reject and dismiss as functions of the suggestion's id.
fn accept(id: String) -> CommentOp {
    CommentOp::Accept { id }
}
fn reject(id: String) -> CommentOp {
    CommentOp::Reject { id }
}
fn dismiss(id: String) -> CommentOp {
    CommentOp::Dismiss { id }
}

#[test]
fn an_accepted_suggestion_swaps_its_words_and_hands_back_the_shown_version() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "Resumo 😀 e a amostra foi de 40 idosos.");
    let v = suggest(&mut ws, &id, "s1", "40 idosos", "42 idosos com 😀").unwrap();
    let s = &v.suggestions[0];
    assert_eq!(
        (s.quote.as_str(), s.text.as_str(), s.state, s.mine, s.place),
        (
            "40 idosos",
            "42 idosos com 😀",
            SuggestionState::Open,
            true,
            CommentPlace::Here
        )
    );
    assert!(!v.text_changed);
    // Proposing the same words, or none on no words, changes nothing.
    assert!(suggest(&mut ws, &id, "s2", "Resumo", "Resumo").is_err());
    let at = shown(&mut ws, &id);
    let v = ws
        .comments_apply(&id, vec![accept("s1".into())], &at)
        .unwrap();
    // The text changed: the view is placed in the text the editor still
    // shows, and the editor reads the note again.
    assert!(v.text_changed);
    assert_eq!(v.version, at);
    assert_eq!(
        ws.read_note(&id).unwrap().body,
        "Resumo 😀 e a amostra foi de 42 idosos com 😀."
    );
    let s = &read(&mut ws, &id).suggestions[0];
    assert_eq!(s.state, SuggestionState::Accepted);
    assert_eq!(s.decided_by, s.by);
    assert!(s.decided_mine);
    // A decided suggestion is not decided again, but may be cleared.
    for op in [accept, reject] {
        assert!(decide(&mut ws, &id, op, "s1").is_err());
    }
    decide(&mut ws, &id, dismiss, "s1").unwrap();
    assert!(read(&mut ws, &id).suggestions.is_empty());
    assert!(
        suggest(&mut ws, &id, "s1", "Resumo", "Síntese").is_err(),
        "id taken"
    );
}

#[test]
fn a_suggestion_to_delete_words_takes_them_out_and_one_accept_per_change() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "Objetivo muito geral.");
    suggest(&mut ws, &id, "s1", "muito ", "").unwrap();
    suggest(&mut ws, &id, "s2", "geral", "amplo").unwrap();
    let both = vec![accept("s1".into()), accept("s2".into())];
    assert!(apply(&mut ws, &id, both).is_err());
    decide(&mut ws, &id, accept, "s1").unwrap();
    assert_eq!(ws.read_note(&id).unwrap().body, "Objetivo geral.");
    // The other suggestion followed its words.
    let v = read(&mut ws, &id);
    let s2 = v.suggestions.iter().find(|s| s.id == "s2").unwrap();
    assert_eq!((s2.from, s2.to), (9, 14));
    decide(&mut ws, &id, reject, "s2").unwrap();
    assert_eq!(ws.read_note(&id).unwrap().body, "Objetivo geral.");
}

#[test]
fn accepting_is_refused_once_the_words_changed_and_only_the_author_takes_one_back() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "Os dados foram coletados em 2024.");
    suggest(&mut ws, &id, "s1", "2024", "2025").unwrap();
    // Someone else's open suggestion, written on another device.
    let other = NoteDoc::load(78, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    let (a, _) = other.anchor(&other.version_token(), 0, 8).unwrap();
    let theirs = |k: &str, v: String| (k.to_owned(), v);
    let up = other
        .canvas_apply(
            &[
                theirs("rs:o1:a", format!("\"{}\"", a.encode())),
                theirs("rs:o1:q", r#""Os dados""#.into()),
                theirs("rs:o1:i", r#""As amostras""#.into()),
                theirs("rs:o1:w", r#""orientadora""#.into()),
            ],
            &[],
        )
        .unwrap()
        .unwrap();
    ws.import_update(&id, &up).unwrap();
    assert!(decide(&mut ws, &id, dismiss, "o1").is_err());
    // The student rewrites the year before deciding.
    let (from, to) = stretch(&mut ws, &id, "2024");
    let at = shown(&mut ws, &id);
    ws.edit_note_at(
        &id,
        &at,
        &[TextEdit {
            from: from + 3,
            to,
            insert: "3".into(),
        }],
    )
    .unwrap();
    assert!(decide(&mut ws, &id, accept, "s1").is_err());
    assert_eq!(
        ws.read_note(&id).unwrap().body,
        "Os dados foram coletados em 2023."
    );
    // Turned down instead; ours, still open, could have been taken back.
    decide(&mut ws, &id, reject, "s1").unwrap();
    decide(&mut ws, &id, accept, "o1").unwrap();
    assert_eq!(
        ws.read_note(&id).unwrap().body,
        "As amostras foram coletados em 2023."
    );
    let v = read(&mut ws, &id);
    let states: Vec<_> = v
        .suggestions
        .iter()
        .map(|s| (s.id.as_str(), s.state))
        .collect();
    assert_eq!(
        states,
        [
            ("o1", SuggestionState::Accepted),
            ("s1", SuggestionState::Rejected)
        ]
    );
    assert!(v.suggestions.iter().all(|s| s.decided_mine));
    assert!(!v.suggestions[0].mine && v.suggestions[1].mine);
}

#[test]
fn two_devices_accepting_at_once_leave_the_words_written_once() {
    let (_d, mut ws) = fresh();
    let id = note(&mut ws, "A média foi alta.");
    suggest(&mut ws, &id, "s1", "alta", "de 7,2 ± 1,1 😀").unwrap();
    // The same note on another device, which accepts it at the same time.
    let other = NoteDoc::load(78, Some(&ws.note_snapshot(&id).unwrap()), &[]).unwrap();
    let anchor = other.anchor(&other.version_token(), 12, 16).unwrap().0;
    let up = other
        .replace_stretch(
            &anchor,
            "alta",
            "de 7,2 ± 1,1 😀",
            "rs:s1:in:",
            (&[("rs:s1:d".into(), r#""outra""#.into())], &[]),
        )
        .unwrap()
        .unwrap();
    decide(&mut ws, &id, accept, "s1").unwrap();
    ws.import_update(&id, &up).unwrap();
    // Opening the note takes the second copy back, once.
    let once = "A média foi de 7,2 ± 1,1 😀.";
    assert_eq!(ws.read_note(&id).unwrap().body, once);
    assert_eq!(ws.read_note(&id).unwrap().body, once);
    let s = &read(&mut ws, &id).suggestions[0];
    assert_eq!(s.state, SuggestionState::Accepted);
    // The other device, given everything, reads the same text.
    other.import(&ws.note_snapshot(&id).unwrap()).unwrap();
    assert_eq!(other.text(), once);
}
