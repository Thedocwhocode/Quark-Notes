//! The commands the window calls, end to end against a real vault on disk
//! and the real engine sidecar.

mod common;

use common::new_backend as backend;
use qn_core::{GraphFilter, NoteKind, TextEdit};
use quark_notes_desktop::backend::CanvasElement;

/// A fresh vault, unlocked, with one empty note of `kind` ("doc" or
/// "canvas"); the folder lives as long as the first value.
fn vault_with_note(
    kind: &str,
) -> (
    tempfile::TempDir,
    std::sync::Arc<quark_notes_desktop::backend::Backend>,
    qn_core::NoteSummary,
) {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.create("pão de queijo às três da tarde").unwrap();
    let n = b.create_note(None, kind).unwrap();
    (tmp, b, n)
}

#[test]
fn vault_lifecycle_and_user_facing_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    assert_eq!(b.status(), "none");
    assert_eq!(b.folders().unwrap_err().code, "vault_locked");
    assert_eq!(b.create("curta").unwrap_err().code, "password_too_short");

    let words = b.create("pão de queijo às três da tarde").unwrap();
    assert_eq!(words.len(), 24);
    assert_eq!(b.status(), "words_unchecked");

    // The app closed before the words were typed back: it asks again.
    b.lock();
    assert_eq!(b.status(), "locked");
    b.unlock("pão de queijo às três da tarde").unwrap();
    assert_eq!(b.status(), "words_unchecked");
    assert_eq!(
        b.replace_unchecked_words("errada demais").unwrap_err().code,
        "wrong_password"
    );
    let old = words.join(" ");
    let words = b
        .replace_unchecked_words("pão de queijo às três da tarde")
        .unwrap();
    assert_eq!(
        b.check_words(&old).unwrap_err().code,
        "wrong_recovery_phrase"
    );
    b.check_words(&words.join(" ")).unwrap();
    assert_eq!(b.status(), "unlocked");

    b.lock();
    assert_eq!(b.status(), "locked");
    assert_eq!(
        b.unlock("errada demais").unwrap_err().code,
        "wrong_password"
    );
    b.unlock("pão de queijo às três da tarde").unwrap();

    b.lock();
    // Swap the first word with a different one (a phrase can repeat a
    // word, and swapping equal words would give the right phrase back).
    let mut wrong = words.to_vec();
    let other = (1..wrong.len()).find(|&i| wrong[i] != wrong[0]).unwrap();
    wrong.swap(0, other);
    assert_eq!(
        b.recover(&wrong.join(" "), "cavalo correto bateria grampo")
            .unwrap_err()
            .code,
        "wrong_recovery_phrase"
    );
    b.recover(&words.join(" "), "cavalo correto bateria grampo")
        .unwrap();
    b.lock();
    b.unlock("cavalo correto bateria grampo").unwrap();
}

#[test]
fn notes_folders_search_and_render() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.create("pão de queijo às três da tarde").unwrap();

    let f = b.create_folder("Estudos", None).unwrap();
    let n = b.create_note(Some(&f.id), "doc").unwrap();
    assert!(b.create_note(None, "planilha").is_err());

    let s = b
        .edit_note(
            &n.id,
            &[TextEdit {
                from: 0,
                to: 0,
                insert: "# Coração 😀\n\n.box {Dica}\n    olá".into(),
            }],
        )
        .unwrap();
    assert_eq!(s.title, "Coração 😀");
    assert_eq!(b.notes(Some(&f.id)).unwrap().len(), 1);
    assert_eq!(b.search("coracao").unwrap().len(), 1);

    let body = b.read_note(&n.id).unwrap().body;
    let r = b.render(body, None).unwrap();
    assert!(r.html.contains("qd-box"));
    assert_eq!(r.outline[0].text, "Coração 😀");
    // Offsets come back in UTF-16 units: the heading line ends right after the emoji.
    assert_eq!(r.outline[0].end, "# Coração 😀".encode_utf16().count());

    let bad = b.render(".box".into(), None).unwrap();
    for d in &bad.diagnostics {
        assert!(d.end <= 4);
    }

    assert_eq!(b.functions().unwrap().len(), 88);

    b.trash_note(&n.id).unwrap();
    assert!(b.notes(None).unwrap().is_empty());
    assert_eq!(b.trashed().unwrap().len(), 1);
    b.purge_note(&n.id).unwrap();
    assert!(b.trashed().unwrap().is_empty());
}

#[test]
fn a_link_made_for_a_new_title_resolves_to_that_note() {
    let (_tmp, b, n) = vault_with_note("doc");
    let made = b.create_linked_note(&n.id, "Conceito novo").unwrap();
    assert_eq!(made.title, "Conceito novo");
    let link = format!("[[qn:{}]]", made.id);
    b.edit_note(
        &n.id,
        &[TextEdit {
            from: 0,
            to: 0,
            insert: format!("# De\n{link}"),
        }],
    )
    .unwrap();
    // The note asked about comes back with its title; an id this vault
    // does not hold is left out (a note you don't have).
    let other = "00000000-0000-4000-8000-000000000001".to_owned();
    let found = b.link_titles(&[made.id.clone(), other]).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].id.as_str(), found[0].title.as_str()),
        (made.id.as_str(), "Conceito novo")
    );
    assert!(b.create_linked_note(&n.id, "   ").is_err());
}

/// The references panel through the app's own calls: a mention turned into
/// a link moves from "mentions" to "linked", and a mention no longer there
/// is refused with a message the window can show.
#[test]
fn a_mention_turned_into_a_link_is_listed_as_a_backlink() {
    let (_tmp, b, target) = vault_with_note("doc");
    b.edit_note(
        &target.id,
        &[TextEdit {
            from: 0,
            to: 0,
            insert: "# Ciclo de Krebs\n".into(),
        }],
    )
    .unwrap();
    let from = b.create_note(None, "doc").unwrap();
    b.edit_note(
        &from.id,
        &[TextEdit {
            from: 0,
            to: 0,
            insert: "# Aula\nO ciclo de Krebs produz ATP.".into(),
        }],
    )
    .unwrap();
    let mentions = b.unlinked_mentions(&target.id).unwrap();
    assert_eq!(mentions.total, 1);
    assert_eq!(mentions.notes[0].snippets[0].mark, "ciclo de Krebs");
    let at = mentions.notes[0].snippets[0].at;
    b.link_mention(&from.id, &target.id, at).unwrap();
    assert_eq!(b.unlinked_mentions(&target.id).unwrap().total, 0);
    let linked = b.linked_references(&target.id).unwrap();
    assert_eq!(linked.notes[0].note.id, from.id);
    assert_eq!(linked.notes[0].snippets[0].before, "O ");
    assert!(b.link_mention(&from.id, &target.id, at).is_err());
}

/// The note graph through the app's own calls: a link typed in a note is a
/// line of the vault graph and of the graph of either note, and the vault is
/// let go before the layout, so a filter on a kind leaves the other notes out.
#[test]
fn a_typed_link_is_a_line_of_the_graphs() {
    let (_tmp, b, target) = vault_with_note("doc");
    let from = b.create_note(None, "doc").unwrap();
    b.edit_note(
        &from.id,
        &[TextEdit {
            from: 0,
            to: 0,
            insert: format!("# Aula\nVer [[qn:{}]].", target.id),
        }],
    )
    .unwrap();
    b.create_note(None, "table").unwrap();
    let all = b.vault_graph(&GraphFilter::default()).unwrap();
    assert_eq!(all.nodes.len(), 3);
    assert_eq!(all.edges.len(), 1);
    let texts = b
        .vault_graph(&GraphFilter {
            kinds: vec![NoteKind::Doc],
            ..GraphFilter::default()
        })
        .unwrap();
    assert_eq!(texts.nodes.len(), 2);
    let near = b.note_graph(&target.id, 1).unwrap();
    assert_eq!(near.nodes[near.center.unwrap() as usize].id, target.id);
    assert_eq!(
        near.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
        [target.id.as_str(), from.id.as_str()]
    );
    assert!(b.note_graph(&target.id, 3).is_err());
}

#[test]
fn canvas_elements_round_trip() {
    let (_tmp, b, n) = vault_with_note("canvas");
    b.canvas_put(&n.id, "e1", r#"{"type":"rect","x":1}"#)
        .unwrap();
    assert!(b.canvas_put(&n.id, "e2", "não é json").is_err());
    let els = b.canvas_elements(&n.id).unwrap();
    assert_eq!(els.len(), 1);
    assert_eq!(els[0].id, "e1");
    b.canvas_apply(&n.id, vec![], vec!["e1".into()]).unwrap();
    assert!(b.canvas_elements(&n.id).unwrap().is_empty());
}

#[test]
fn the_window_writes_raw_elements_only_on_a_drawing() {
    // A screening or a matrix changes only through its typed operations:
    // a raw element from the window is refused and nothing is written.
    for kind in ["screening", "matrix", "table", "manuscript"] {
        let (_tmp, b, n) = vault_with_note(kind);
        let before = b.canvas_elements(&n.id).unwrap();
        let put = CanvasElement {
            id: "s:x:found".into(),
            json: "900".into(),
        };
        assert!(b.canvas_apply(&n.id, vec![put], vec![]).is_err(), "{kind}");
        assert!(
            b.canvas_put(&n.id, "title", r#""outro""#).is_err(),
            "{kind}"
        );
        assert_eq!(b.canvas_elements(&n.id).unwrap(), before, "{kind}");
    }
}

#[test]
fn a_table_note_takes_the_editors_changes() {
    let (_tmp, b, n) = vault_with_note("table");
    assert_eq!(n.kind, "table");
    let ops: Vec<qn_core::TableOp> = serde_json::from_str(
        r#"[{"op":"addColumn","id":"a","name":"Tema","type":"text"},
            {"op":"addRow","id":"r"},
            {"op":"setCell","row":"r","col":"a","value":"Epistemologia"}]"#,
    )
    .unwrap();
    let s = b.table_apply(&n.id, ops).unwrap();
    assert_eq!(s.title, "Tema");
    let t = b.table_read(&n.id).unwrap();
    assert_eq!(t.rows[0].cells["a"], "Epistemologia");
    // A note that is not a table takes no table change.
    let (_tmp2, b2, doc) = vault_with_note("doc");
    assert!(b2.table_read(&doc.id).is_err());
    assert!(b.create_note(None, "planilha").is_err());
}

#[test]
fn a_mind_map_takes_the_editors_changes_and_becomes_an_outline() {
    let (_tmp, b, n) = vault_with_note("mindmap");
    assert_eq!(n.kind, "mindmap");
    let ops: Vec<qn_core::MindmapOp> = serde_json::from_str(
        r#"[{"op":"setText","id":"root","text":"Pesquisa"},
            {"op":"addNode","id":"a","parent":"root","text":"Hipóteses"}]"#,
    )
    .unwrap();
    assert_eq!(b.mindmap_apply(&n.id, ops).unwrap().title, "Pesquisa");
    assert_eq!(b.mindmap_read(&n.id).unwrap().nodes[1].text, "Hipóteses");
    let text = b.mindmap_outline(&n.id).unwrap();
    assert_eq!(text, "# Pesquisa\n\n- Hipóteses\n");
    let outline = b.mindmap_to_note(&n.id).unwrap();
    assert_eq!(b.read_note(&outline.id).unwrap().body, text);
    // A text note takes no map change.
    assert!(b.mindmap_read(&outline.id).is_err());
}

#[test]
fn a_dashboard_takes_the_editors_changes() {
    let (_tmp, b, n) = vault_with_note("dashboard");
    assert_eq!(n.kind, "dashboard");
    let ops: Vec<qn_core::DashboardOp> = serde_json::from_str(
        r#"[{"op":"setTitle","title":"Painel"},
            {"op":"addBlock","id":"a","kind":"counter","source":{"count":"openTasks"}}]"#,
    )
    .unwrap();
    assert_eq!(b.dashboard_apply(&n.id, ops).unwrap().title, "Painel");
    let v = b.dashboard_read(&n.id).unwrap();
    assert_eq!((v.blocks[0].w, v.blocks[0].h), (3, 1));
    // A text note takes no dashboard change.
    let (_tmp2, b2, doc) = vault_with_note("doc");
    assert!(b2.dashboard_read(&doc.id).is_err());
}

#[test]
fn a_code_note_keeps_its_language_and_code() {
    let (_tmp, b, n) = vault_with_note("code");
    assert_eq!(n.kind, "code");
    let ops: Vec<qn_core::CodeOp> =
        serde_json::from_str(r#"[{"op":"setLang","lang":"Julia"}]"#).unwrap();
    b.code_apply(&n.id, ops).unwrap();
    let base = b.code_read(&n.id).unwrap().version;
    let typed = TextEdit {
        from: 0,
        to: 0,
        insert: "println(1)".into(),
    };
    let edited = b.edit_note_at(&n.id, &base, &[typed]).unwrap();
    assert_eq!(edited.note.title, "println(1)");
    let v = b.code_read(&n.id).unwrap();
    assert_eq!((v.lang.as_str(), v.body.as_str()), ("Julia", "println(1)"));
}

#[test]
fn an_edit_made_on_an_older_text_lands_where_the_user_typed_it() {
    let (_tmp, b, n) = vault_with_note("doc");
    b.set_note_text(&n.id, "abc def").unwrap();
    let seen = b.read_note(&n.id).unwrap().version;

    // Something else (another device, via sync) changed the note first.
    let ins = |at: usize, s: &str| TextEdit {
        from: at,
        to: at,
        insert: s.into(),
    };
    let first = b.edit_note_at(&n.id, &seen, &[ins(0, "X")]).unwrap();
    assert_eq!(b.read_note(&n.id).unwrap().body, "Xabc def");

    // The editor still shows "abc def" and types before "def" (offset 4).
    let late = b.edit_note_at(&n.id, &seen, &[ins(4, "Y")]).unwrap();
    assert_eq!(b.read_note(&n.id).unwrap().body, "Xabc Ydef");
    assert_ne!(late.version, first.version);

    // The version it got back describes the text it now holds.
    b.edit_note_at(&n.id, &late.version, &[ins(5, "Z")])
        .unwrap();
    assert_eq!(b.read_note(&n.id).unwrap().body, "Xabc YZdef");

    let err = b.edit_note_at(&n.id, "não-é-versão", &[ins(0, "!")]);
    assert!(err.is_err());
    assert_eq!(b.read_note(&n.id).unwrap().body, "Xabc YZdef");
}

#[test]
fn secrets_from_the_window_arrive_as_plain_strings() {
    let s: quark_notes_desktop::backend::Secret =
        serde_json::from_str("\"pão de queijo às três da tarde\"").unwrap();
    assert_eq!(s.expose(), "pão de queijo às três da tarde");
}

#[test]
fn password_change_asks_for_the_current_one_and_wrong_tries_wait() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.create("pão de queijo às três da tarde").unwrap();
    assert_eq!(
        b.change_password("não é esta", "cavalo correto bateria grampo")
            .unwrap_err()
            .code,
        "wrong_password"
    );
    assert_eq!(
        b.change_password("pão de queijo às três da tarde", "qwertyuiop12")
            .unwrap_err()
            .code,
        "password_guessable"
    );
    b.change_password(
        "pão de queijo às três da tarde",
        "cavalo correto bateria grampo",
    )
    .unwrap();
    b.lock();
    for _ in 0..qn_core::FREE_ATTEMPTS {
        assert_eq!(
            b.unlock("errada demais").unwrap_err().code,
            "wrong_password"
        );
    }
    let wait = b.unlock("cavalo correto bateria grampo").unwrap_err();
    assert!(wait.code.starts_with("too_many_attempts_"), "{wait}");
    assert!(wait.number_param("count").is_some_and(|n| n > 0), "{wait}");
}

#[test]
fn the_meter_and_the_rule_agree() {
    let weak = quark_notes_desktop::backend::password_check("senhasenha12");
    assert!(!weak.ok);
    assert!(weak.problem.is_some());
    let strong = quark_notes_desktop::backend::password_check("cavalo correto bateria grampo");
    assert!(strong.ok && strong.problem.is_none() && strong.hint.is_none() && strong.score >= 3);
}

#[test]
fn the_interface_language_is_kept_on_disk_and_survives_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("vault");
    let b = backend(&dir);
    // First launch: nothing saved, the window follows the system.
    assert_eq!(b.locale(), None);
    b.set_locale("zh-CN", 1, 1).unwrap();
    assert_eq!(b.locale().as_deref(), Some("zh-CN"));
    // A vault can still be created in the same folder.
    b.create("pão de queijo às três da tarde").unwrap();
    drop(b);

    let b = backend(&dir);
    assert_eq!(b.locale().as_deref(), Some("zh-CN"));
    // Only the four languages the window has; the old choice stays.
    assert_eq!(b.set_locale("fr", 1, 2).unwrap_err().code, "invalid_input");
    assert_eq!(b.locale().as_deref(), Some("zh-CN"));
    // No side file is left behind once a write is done.
    b.set_locale("es", 1, 3).unwrap();
    assert!(!dir.join("idioma.json.novo").exists());
    // A damaged file reads as "nothing saved", never as an error.
    std::fs::write(dir.join("idioma.json"), b"{nope").unwrap();
    assert_eq!(b.locale(), None);
}

#[test]
fn an_older_language_choice_that_arrives_late_never_lands_over_a_newer_one() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("vault");
    let b = backend(&dir);
    let page = b.locale_epoch();
    b.set_locale("en", page, 20).unwrap();
    // The write of an earlier choice reaches the disk only now.
    b.set_locale("es", page, 10).unwrap();
    assert_eq!(b.locale().as_deref(), Some("en"));
    // A repeated number is not newer either.
    b.set_locale("zh-CN", page, 20).unwrap();
    assert_eq!(b.locale().as_deref(), Some("en"));
    b.set_locale("pt-BR", page, 21).unwrap();
    assert_eq!(b.locale().as_deref(), Some("pt-BR"));
}

#[test]
fn a_reloaded_page_outranks_the_one_before_it_whatever_its_count() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("vault");
    let b = backend(&dir);
    let first = b.locale_epoch();
    b.set_locale("en", first, 500).unwrap();
    // The page is reloaded (the clock may even have been set back): its
    // count starts over at 1, and its choices still win.
    let second = b.locale_epoch();
    assert!(second > first);
    b.set_locale("es", second, 1).unwrap();
    assert_eq!(b.locale().as_deref(), Some("es"));
    // A late write from the old page changes nothing.
    b.set_locale("zh-CN", first, 501).unwrap();
    assert_eq!(b.locale().as_deref(), Some("es"));
}

#[test]
fn a_language_write_that_fails_halfway_leaves_no_side_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("vault");
    let b = backend(&dir);
    // A folder where the file should be: the side file is written, then
    // the rename over it fails.
    std::fs::create_dir_all(dir.join("idioma.json").join("ocupado")).unwrap();
    let page = b.locale_epoch();
    let err = b.set_locale("es", page, 1).unwrap_err();
    assert_eq!(err.code, "locale_save_failed");
    assert!(!dir.join("idioma.json.novo").exists());
    // The failed write does not count as written: the same choice goes
    // through once the way is clear.
    std::fs::remove_dir_all(dir.join("idioma.json")).unwrap();
    b.set_locale("es", page, 1).unwrap();
    assert_eq!(b.locale().as_deref(), Some("es"));
}

#[test]
fn many_language_writes_at_once_leave_the_newest_choice_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("vault");
    let b = backend(&dir);
    const LOCALES: [&str; 4] = ["pt-BR", "en", "es", "zh-CN"];
    // Choices 1..=40 written from 40 threads that start in any order.
    let threads: Vec<_> = (1..=40u64)
        .rev()
        .map(|seq| {
            let b = std::sync::Arc::clone(&b);
            std::thread::spawn(move || b.set_locale(LOCALES[(seq % 4) as usize], 1, seq).unwrap())
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    assert_eq!(b.locale().as_deref(), Some(LOCALES[(40 % 4) as usize]));
}

#[test]
fn the_tasks_tab_round_trip_and_the_shapes_the_window_reads() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    assert_eq!(b.tasks_list("2026-12-07").unwrap_err().code, "vault_locked");
    b.create("pão de queijo às três da tarde").unwrap();
    // A day the window should never send is refused by name.
    assert_eq!(b.tasks_list("ontem").unwrap_err().code, "invalid_input");

    // The preview reads the line without keeping anything, warnings included.
    let preview = b
        .tasks_parse("Ler 31/02 amanhã #Tese", "2026-12-07", "pt-BR")
        .unwrap();
    let json = serde_json::to_value(&preview).unwrap();
    assert_eq!(json["project"], "Tese");
    assert_eq!(json["due"], "2026-12-08");
    assert_eq!(json["issues"][0]["kind"], "bad_date");
    assert!(b.tasks_list("2026-12-07").unwrap().tasks.is_empty());

    let t = b
        .tasks_add(
            "Backup toda segunda",
            "2026-12-07",
            "pt-BR",
            qn_core::NewTaskPlace::default(),
        )
        .unwrap();
    let done = b.tasks_complete(&t.id, "2026-12-07").unwrap();
    let json = serde_json::to_value(done).unwrap();
    assert_eq!(json["kind"], "rescheduled");
    assert_eq!(json["due"], "2026-12-14");

    b.tasks_trash(&t.id, "2026-12-07").unwrap();
    b.tasks_restore(&t.id).unwrap();
    b.tasks_set_view("Tese", true).unwrap();
    b.tasks_set_columns("Tese", &["Lendo".into()]).unwrap();
    // The Today tab's planned hours come from and go back as "HH:MM".
    let day: qn_core::DayHours =
        serde_json::from_value(serde_json::json!({ "start": "08:00", "end": "16:30" })).unwrap();
    b.tasks_set_day(day).unwrap();
    let list = b.tasks_list("2026-12-07").unwrap();
    let json = serde_json::to_value(&list).unwrap();
    assert_eq!(
        json["day"],
        serde_json::json!({ "start": "08:00", "end": "16:30" })
    );
    assert_eq!(json["tasks"][0]["title"], "Backup");
    assert_eq!(json["projects"][0]["path"], "Tese");
    assert_eq!(json["projects"][0]["board"], true);
    // Notes stay free of the list.
    assert!(b.notes(None).unwrap().is_empty());
}

#[test]
fn a_notes_boxes_become_tasks_in_the_shape_the_window_reads() {
    let (_tmp, b, n) = vault_with_note("doc");
    let made = b
        .tasks_from_note(
            &n.id,
            "- [ ] Ler amanhã\n- [x] Feito",
            "2026-12-07",
            "pt-BR",
        )
        .unwrap();
    let json = serde_json::to_value(&made).unwrap();
    assert_eq!(json["added"][0]["title"], "Ler");
    assert_eq!(json["added"][0]["link"], n.id);
    assert_eq!(json["skipped"], 0);
    assert_eq!(json["over"], 0);
    // A second press skips the box; a note that is not there is refused.
    let again = b
        .tasks_from_note(&n.id, "- [ ] Ler amanhã", "2026-12-07", "pt-BR")
        .unwrap();
    assert_eq!(again.skipped, 1);
    assert!(
        b.tasks_from_note(
            "00000000-0000-4000-8000-000000000000",
            "- [ ] Ler",
            "2026-12-07",
            "pt-BR"
        )
        .is_err()
    );
}

#[test]
fn the_pomodoro_shapes_the_window_reads() {
    use qn_core::planner::pomodoro::{Phase, Settings};
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    assert_eq!(b.pomodoro(0).unwrap_err().code, "vault_locked");
    b.create("pão de queijo às três da tarde").unwrap();
    let t = b
        .tasks_add(
            "Ler",
            "2026-12-07",
            "pt-BR",
            qn_core::NewTaskPlace::default(),
        )
        .unwrap();
    let view = b
        .pomodoro_start(Phase::Focus, Some(t.id.clone()), -180)
        .unwrap();
    let json = serde_json::to_value(&view).unwrap();
    assert_eq!(json["timer"]["phase"], "focus");
    assert_eq!(json["timer"]["task"], t.id);
    assert_eq!(json["timer"]["length_min"], 25);
    assert_eq!(json["timer"]["paused"], false);
    assert_eq!(json["next"], "focus");
    assert_eq!(
        json["today"],
        serde_json::json!({ "count": 0, "minutes": 0 })
    );
    assert_eq!(json["finished"], serde_json::Value::Null);
    assert_eq!(json["settings"]["focus_min"], 25);
    // A second phase while one runs is refused by name.
    assert_eq!(
        b.pomodoro_start(Phase::Short, None, -180).unwrap_err().code,
        "invalid_input"
    );
    let paused = b.pomodoro_pause(-180).unwrap();
    assert!(paused.timer.unwrap().paused);
    b.pomodoro_resume(-180).unwrap();
    // Stopped in the first minute: nothing to record.
    let stopped = b.pomodoro_stop(-180).unwrap();
    assert!(stopped.timer.is_none());
    assert_eq!(stopped.today.minutes, 0);
    let wanted = Settings {
        focus_min: 50,
        short_min: 10,
        long_min: 20,
        long_every: 3,
    };
    b.pomodoro_set(wanted).unwrap();
    assert_eq!(b.pomodoro(-180).unwrap().settings, wanted);
    let list = serde_json::to_value(b.tasks_list("2026-12-07").unwrap()).unwrap();
    assert_eq!(list["focus_min"], serde_json::json!({}));
}

/// The notices a test reads, and the switch that makes showing them fail.
type NoticeList = (
    std::sync::Arc<std::sync::Mutex<Vec<quark_notes_desktop::notices::Notice>>>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
);

/// Points the backend's system notices at a list the test reads (the window
/// counts as never focused), with a switch that makes the sink refuse as a
/// denied permission does, and writes the note the notices are about.
fn notice_list(b: &quark_notes_desktop::backend::Backend) -> NoticeList {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let shown: Arc<std::sync::Mutex<Vec<quark_notes_desktop::notices::Notice>>> = Arc::default();
    let refuse = Arc::new(AtomicBool::new(false));
    {
        let (shown, refuse) = (Arc::clone(&shown), Arc::clone(&refuse));
        b.set_notice_sink(
            move |n| {
                if refuse.load(Ordering::SeqCst) {
                    return Err("denied".into());
                }
                shown.lock().unwrap().push(n.clone());
                Ok(())
            },
            || false,
            |_| {},
        );
    }
    b.create("pão de queijo às três da tarde").unwrap();
    (shown, refuse)
}

/// The system notices (`notices.rs`): nothing before the window says its
/// time zone, a reminder shows once when its moment comes, hidden texts stay
/// hidden, turned off nothing shows, and the sample notice reports a refusal.
#[test]
fn the_notices_show_a_reminder_once_and_follow_the_choices() {
    use qn_core::ReminderPrefs;
    use qn_core::planner::{Reminder, Time};
    use std::time::Duration;

    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (shown, refuse) = notice_list(&b);
    let t = b
        .tasks_add(
            "Defesa",
            "2026-12-07",
            "pt-BR",
            qn_core::NewTaskPlace::default(),
        )
        .unwrap();
    let mut edited = t.clone();
    edited.due = qn_core::planner::Date::from_ymd(2026, 12, 7);
    edited.at = Time::from_hm(10, 0);
    edited.remind = Some(Reminder::Before(15));
    b.tasks_update(t, edited).unwrap();
    // 10:00 at UTC-3 is 13:00 UTC; fifteen minutes before is 12:45 UTC.
    let moment = 1_796_647_500_000_i64; // 2026-12-07T12:45:00Z
    assert_eq!(
        qn_core::planner::reminder::utc_ms(
            qn_core::planner::Date::from_ymd(2026, 12, 7).unwrap(),
            9 * 60 + 45,
            -180
        ),
        moment
    );

    // Without the window's time zone nothing is looked at.
    assert_eq!(b.notices_round(moment + 1000), Duration::from_secs(15));
    assert!(shown.lock().unwrap().is_empty());

    b.notices_zone(-180, "pt-BR");
    // The first look starts now: the coming moment wakes the thread in time.
    let wait = b.notices_round(moment - 5000);
    assert_eq!(wait, Duration::from_secs(5));
    b.notices_round(moment + 1000);
    assert_eq!(
        shown.lock().unwrap().clone(),
        vec![quark_notes_desktop::notices::Notice {
            title: "Defesa".into(),
            body: "Hoje · 10:00".into()
        }]
    );
    // Never twice.
    b.notices_round(moment + 60_000);
    assert_eq!(shown.lock().unwrap().len(), 1);

    // Hidden texts, then turned off.
    assert_eq!(b.notices_prefs().unwrap(), ReminderPrefs::default());
    b.notices_set_prefs(ReminderPrefs {
        on: true,
        private: true,
    })
    .unwrap();
    let t2 = b
        .tasks_add(
            "Banca",
            "2026-12-07",
            "pt-BR",
            qn_core::NewTaskPlace::default(),
        )
        .unwrap();
    let mut edited = t2.clone();
    edited.due = qn_core::planner::Date::from_ymd(2026, 12, 7);
    edited.at = Time::from_hm(11, 0);
    edited.remind = Some(Reminder::Before(0));
    b.tasks_update(t2, edited).unwrap();
    b.notices_round(moment + 75 * 60_000 + 1000);
    assert_eq!(
        shown.lock().unwrap()[1],
        quark_notes_desktop::notices::Notice {
            title: "Lembrete do Quark Notes".into(),
            body: "Hoje · 11:00".into()
        }
    );
    b.notices_set_prefs(ReminderPrefs {
        on: false,
        private: false,
    })
    .unwrap();
    assert!(!b.notices_prefs().unwrap().on);

    // The sample notice, shown and refused.
    b.notices_test().unwrap();
    assert_eq!(shown.lock().unwrap()[2].title, "Avisos do Quark Notes");
    refuse.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(b.notices_test().unwrap_err().code, "notice_failed");

    // Locked, a round does nothing and does not fail.
    b.lock();
    assert_eq!(
        b.notices_round(moment + 86_400_000),
        Duration::from_secs(15)
    );
    assert_eq!(shown.lock().unwrap().len(), 3);
}

/// A closed vault still tells that something is due: as it locks it keeps
/// the times of the reminders ahead and of the Pomodoro's end, and at each
/// one shows a notice with no title, day or project. Once open again, the
/// vault's own look fires the reminder with its text.
#[test]
fn a_locked_vault_still_tells_a_reminder_and_the_pomodoro_end_without_their_text() {
    use qn_core::planner::pomodoro::Phase;
    use qn_core::planner::{Date, Reminder, Time};

    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (shown, _refuse) = notice_list(&b);
    b.notices_zone(0, "pt-BR");
    // The first look while open starts the vault's mark, as the thread's
    // rounds do every few seconds.
    let now = qn_core::now_ms();
    b.notices_round(now);
    // Real time: the lock reads the moments still ahead with the system
    // clock. A reminder ten minutes from now, in UTC.
    let at_ms = now + 10 * 60_000;
    let day = Date::local(at_ms, 0);
    let minute = u32::try_from(at_ms.rem_euclid(86_400_000) / 60_000).unwrap();
    let moment = qn_core::planner::reminder::utc_ms(day, minute, 0);
    let t = b
        .tasks_add(
            "Ligar para a banca",
            &day.to_string(),
            "pt-BR",
            qn_core::NewTaskPlace::default(),
        )
        .unwrap();
    let mut edited = t.clone();
    edited.due = Some(day);
    edited.at = Time::from_hm(minute / 60, minute % 60);
    edited.remind = Some(Reminder::Before(0));
    b.tasks_update(t, edited).unwrap();
    // A focus of 25 minutes.
    let focus = b.pomodoro_start(Phase::Focus, None, 0).unwrap();
    assert!(focus.timer.is_some());
    let focus_end = now + 25 * 60_000;

    b.lock();
    assert_eq!(b.status(), "locked");
    // Before the moment nothing shows, and the thread wakes in time.
    assert!(b.notices_round(moment - 3000) <= std::time::Duration::from_secs(3));
    assert!(shown.lock().unwrap().is_empty());
    // At the moment: a notice with nothing of the task.
    b.notices_round(moment + 1000);
    let told = shown.lock().unwrap().clone();
    assert_eq!(
        told,
        vec![quark_notes_desktop::notices::Notice {
            title: "Lembrete do Quark Notes".into(),
            body: "Abra o cofre do Quark Notes para ver.".into()
        }]
    );
    assert!(!format!("{told:?}").contains("Ligar"));
    // Once.
    b.notices_round(moment + 2000);
    assert_eq!(shown.lock().unwrap().len(), 1);
    // The focus's end, whatever the window's focus (the tab is not on
    // screen with the vault closed); give a minute for the start's clock.
    b.notices_round(focus_end + 60_000);
    assert_eq!(shown.lock().unwrap()[1].title, "Foco concluído");
    b.notices_round(focus_end + 61_000);
    assert_eq!(shown.lock().unwrap().len(), 2);

    // Open again, the vault's own look fires the reminder with its text.
    b.unlock("pão de queijo às três da tarde").unwrap();
    assert!(
        b.pomodoro_end_told(),
        "closing the told focus shows no second notice"
    );
    b.notices_round(moment + 3000);
    let titles: Vec<String> = shown
        .lock()
        .unwrap()
        .iter()
        .map(|n| n.title.clone())
        .collect();
    assert_eq!(titles[2], "Ligar para a banca");
}

/// A Pomodoro's end the system refused to show while the vault was closed
/// is not taken as told: the open vault still tells it when it closes the
/// phase. The end is kept even before the window said its time zone.
#[test]
fn a_refused_closed_notice_leaves_the_pomodoro_end_to_tell() {
    use qn_core::planner::pomodoro::Phase;

    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let (shown, refuse) = notice_list(&b);
    // Closed before the window said its zone: the end is kept and told.
    b.pomodoro_start(Phase::Focus, None, 0).unwrap();
    let focus_end = qn_core::now_ms() + 25 * 60_000;
    b.lock();
    b.notices_zone(0, "pt-BR");
    b.notices_round(focus_end + 60_000);
    assert_eq!(shown.lock().unwrap().len(), 1);
    assert_eq!(shown.lock().unwrap()[0].title, "Foco concluído");
    b.unlock("pão de queijo às três da tarde").unwrap();
    assert!(b.pomodoro_end_told());

    // A new focus whose closed notice the system refuses stays to tell.
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.pomodoro_stop(0).unwrap();
    b.pomodoro_start(Phase::Focus, None, 0).unwrap();
    let focus_end = qn_core::now_ms() + 25 * 60_000;
    b.lock();
    refuse.store(true, std::sync::atomic::Ordering::SeqCst);
    b.notices_round(focus_end + 60_000);
    assert_eq!(shown.lock().unwrap().len(), 1);
    b.unlock("pão de queijo às três da tarde").unwrap();
    assert!(!b.pomodoro_end_told());
}

#[test]
fn a_manuscript_reads_writes_chapters_and_saves_in_the_shape_the_window_reads() {
    let (tmp, b, n) = vault_with_note("manuscript");
    let ops: Vec<qn_core::ManuscriptOp> = serde_json::from_str(
        r#"[{"op": "setTitle", "title": "Tese"}, {"op": "setGoal", "words": 50}]"#,
    )
    .unwrap();
    b.manuscript_apply(&n.id, ops).unwrap();
    let first = b
        .manuscript_add_chapter(&n.id, "a", "Introdução", 1)
        .unwrap();
    b.set_note_text(&first.id, "# Introdução\n\nO sono importa.\n")
        .unwrap();
    let second = b.manuscript_add_chapter(&n.id, "b", "Métodos", 2).unwrap();
    let view = serde_json::to_value(b.manuscript_read(&n.id).unwrap()).unwrap();
    assert_eq!(view["title"], "Tese");
    assert_eq!(
        (view["goal"].as_u64(), view["words"].as_u64()),
        (Some(50), Some(5))
    );
    assert_eq!(view["sections"][0]["state"], "ready");
    assert_eq!(view["sections"][1]["depth"], 2);
    assert_eq!(view["sections"][1]["note"], second.id.as_str());

    let out = tmp.path().join("saida");
    std::fs::create_dir(&out).unwrap();
    let saved = b.manuscript_save(&out, &n.id, None, false).unwrap();
    assert!(saved.path.ends_with("Tese.md"), "{}", saved.path);
    assert_eq!(saved.skipped, 0);
    assert_eq!(
        std::fs::read_to_string(&saved.path).unwrap(),
        "# Introdução\n\nO sono importa.\n\n## Métodos\n"
    );
    // A chapter in the trash is left out and counted; the file is new.
    b.trash_note(&first.id).unwrap();
    let again = b.manuscript_save(&out, &n.id, None, false).unwrap();
    assert_ne!(again.path, saved.path);
    assert_eq!(again.skipped, 1);
    let shape = serde_json::to_value(b.manuscript_read(&n.id).unwrap()).unwrap();
    assert_eq!(shape["sections"][0]["state"], "trashed");
}

#[test]
fn a_manuscript_goes_out_as_an_abnt_pdf_saying_what_it_left_out() {
    let (tmp, b, n) = vault_with_note("manuscript");
    let chapter = b
        .manuscript_add_chapter(&n.id, "a", "Introdução", 1)
        .unwrap();
    b.set_note_text(
        &chapter.id,
        "# Introdução\n\nO sono importa .cite {lima2021}.\n\n![Gráfico](grafico.png)\n",
    )
    .unwrap();
    let appendix = b
        .manuscript_add_chapter(&n.id, "b", "Questionário", 1)
        .unwrap();
    b.set_note_text(&appendix.id, "# Questionário\n\nPergunta 1.\n")
        .unwrap();
    // A chapter the engine reads with an error still goes out, named.
    let broken = b.manuscript_add_chapter(&n.id, "c", "Conta", 1).unwrap();
    b.set_note_text(&broken.id, "# Conta\n\nResultado: .divide {1} {0}.\n")
        .unwrap();
    let ops: Vec<qn_core::ManuscriptOp> = serde_json::from_value(serde_json::json!([
        {"op": "setTitle", "title": "Tese do sono"},
        {"op": "setPart", "id": "b", "part": "apendice"},
        {"op": "setThesis", "details": {"author": "Ana Lima", "city": "São Paulo", "year": "2026",
            "examiners": ["Profa. Bia Reis"], "keywords": ["sono"]}},
    ]))
    .unwrap();
    b.manuscript_apply(&n.id, ops).unwrap();
    let view = serde_json::to_value(b.manuscript_read(&n.id).unwrap()).unwrap();
    assert_eq!(view["sections"][1]["part"], "apendice");
    assert_eq!(view["thesis"]["author"], "Ana Lima");
    assert_eq!(view["thesis"]["examiners"][0], "Profa. Bia Reis");

    let out = tmp.path().join("saida");
    std::fs::create_dir(&out).unwrap();
    let saved = serde_json::to_value(b.manuscript_pdf(&out, &n.id, false).unwrap()).unwrap();
    let path = saved["path"].as_str().unwrap();
    assert!(path.ends_with(".pdf"), "{path}");
    assert!(std::fs::read(path).unwrap().starts_with(b"%PDF-"));
    // The image stays out, and the key no reference has is named.
    assert_eq!(saved["imagesLeftOut"], 1);
    assert_eq!(saved["unknownKeys"], serde_json::json!(["lima2021"]));
    assert_eq!(saved["sharedKeys"], serde_json::json!([]));
    assert_eq!(saved["skipped"], 0);
    assert!(saved["fontFound"].is_boolean());
    assert_eq!(saved["sectionErrors"], serde_json::json!(["Conta"]));
    assert_eq!(saved["equationsAsText"], 0);

    // The same manuscript as a Word document: the same notices, and the
    // parts inside a zip Word reads.
    let docx = serde_json::to_value(b.manuscript_docx(&out, &n.id, false).unwrap()).unwrap();
    let path = docx["path"].as_str().unwrap();
    assert!(path.ends_with("Tese do sono.docx"), "{path}");
    let files = qn_ooxml::read_stored(&std::fs::read(path).unwrap()).unwrap();
    let document = files
        .iter()
        .find(|(name, _)| name == "word/document.xml")
        .map(|(_, data)| String::from_utf8_lossy(data).into_owned())
        .unwrap();
    assert!(document.contains("TESE DO SONO"));
    assert!(document.contains("ANA LIMA"));
    assert!(document.contains("APÊNDICE A"));
    assert!(document.contains("[lima2021]"));
    assert_eq!(docx["imagesLeftOut"], 1);
    assert_eq!(docx["unknownKeys"], serde_json::json!(["lima2021"]));
    assert_eq!(docx["sectionErrors"], serde_json::json!(["Conta"]));
    assert_eq!(docx["fontFound"], true);

    // A thesis detail the PDF could not take is refused before it is kept.
    let bad: Vec<qn_core::ManuscriptOp> = serde_json::from_value(serde_json::json!([
        {"op": "setThesis", "details": {"author": "Ana\nLima"}},
    ]))
    .unwrap();
    assert_eq!(
        b.manuscript_apply(&n.id, bad).unwrap_err().code,
        "invalid_input"
    );
    // A chapter in the trash is left out and counted.
    b.trash_note(&appendix.id).unwrap();
    let again = serde_json::to_value(b.manuscript_pdf(&out, &n.id, false).unwrap()).unwrap();
    assert_eq!(again["skipped"], 1);
}

#[test]
fn a_manuscript_version_is_kept_compared_and_saved_in_the_shape_the_window_reads() {
    let (tmp, b, n) = vault_with_note("manuscript");
    let chapter = b.manuscript_add_chapter(&n.id, "a", "Sono", 1).unwrap();
    b.set_note_text(&chapter.id, "# Sono\n\nO sono curto piora a memória.\n")
        .unwrap();
    let kept = serde_json::to_value(
        b.manuscript_save_version(&n.id, "v1", "Orientador")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(kept["skipped"], 0);
    assert_eq!(kept["summary"]["id"], n.id.as_str());
    let view = serde_json::to_value(b.manuscript_read(&n.id).unwrap()).unwrap();
    assert_eq!(view["versions"][0]["id"], "v1");
    assert_eq!(view["versions"][0]["name"], "Orientador");
    assert!(view["versions"][0]["at"].as_i64().unwrap() > 0);
    assert_eq!(view["versions"][0]["words"], 7);

    b.set_note_text(
        &chapter.id,
        "# Sono\n\nO sono fragmentado piora a memória.\n",
    )
    .unwrap();
    let cmp = serde_json::to_value(
        b.manuscript_compare(&n.id, Some("v1"), None, false)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (cmp["addedWords"].as_u64(), cmp["removedWords"].as_u64()),
        (Some(1), Some(1))
    );
    assert_eq!(
        cmp["paragraphs"][0],
        serde_json::json!({"kind": "same", "text": "# Sono"})
    );
    assert_eq!(cmp["paragraphs"][1]["kind"], "changed");
    assert_eq!(
        cmp["paragraphs"][1]["pieces"][1],
        serde_json::json!({"change": "removed", "text": "curto"})
    );

    let out = tmp.path().join("saida");
    std::fs::create_dir(&out).unwrap();
    let saved = b.manuscript_save(&out, &n.id, Some("v1"), false).unwrap();
    assert!(saved.path.ends_with("Orientador.md"), "{}", saved.path);
    assert_eq!(
        std::fs::read_to_string(&saved.path).unwrap(),
        "# Sono\n\nO sono curto piora a memória.\n"
    );
    // A version that a refusal names reaches the window as its own code.
    let empty = vault_with_note("manuscript");
    let err = serde_json::to_value(
        empty
            .1
            .manuscript_save_version(&empty.2.id, "v1", "Vazia")
            .unwrap_err(),
    )
    .unwrap();
    assert_eq!(err["code"], "version_empty");
}

#[test]
fn the_choice_about_new_versions_is_kept_and_a_damaged_file_is_a_no() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("vault");
    let b = backend(&dir);
    assert!(b.updates_auto(), "yes until the person says no");
    b.set_updates_auto(false).unwrap();
    assert!(!backend(&dir).updates_auto());
    b.set_updates_auto(true).unwrap();
    assert!(b.updates_auto());
    assert!(!dir.join("atualizacao.json.novo").exists());
    std::fs::write(dir.join("atualizacao.json"), b"{nope").unwrap();
    assert!(!b.updates_auto());
}

#[test]
fn opening_the_app_again_does_not_look_for_a_new_version_again() {
    const HOUR: i64 = 60 * 60 * 1000;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("vault");
    let t0 = 1_800_000_000_000;
    assert!(backend(&dir).updates_take_turn(t0).unwrap());
    let again = backend(&dir);
    assert!(!again.updates_take_turn(t0 + 11 * HOUR).unwrap());
    // The person's choice does not start the count again, nor the reverse.
    again.set_updates_auto(true).unwrap();
    assert!(!again.updates_take_turn(t0 + 11 * HOUR).unwrap());
    assert!(again.updates_take_turn(t0 + 12 * HOUR).unwrap());
    again.set_updates_auto(false).unwrap();
    assert!(!again.updates_take_turn(t0 + 48 * HOUR).unwrap());
    // A file written before the time was kept there still holds the choice.
    std::fs::write(dir.join("atualizacao.json"), br#"{"auto":true}"#).unwrap();
    assert!(again.updates_take_turn(t0 + 48 * HOUR).unwrap());
}
