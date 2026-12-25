//! The task list kept in the vault (phase 13, deliverable 2): saved field by
//! field in a document the notes never show, kept across a restart, with
//! subtasks, a 30-day trash, drag order and project views.

mod common;

use common::{FAST, PW, fresh};
use qn_core::planner::{self, Completion, Date, Lang, Time};
use qn_core::*;

/// A calendar day, for short tests.
fn day(y: i32, m: u32, d: u32) -> Date {
    Date::from_ymd(y, m, d).unwrap()
}

/// Monday, 7 December 2026: "today" in every test.
fn today() -> Date {
    day(2026, 12, 7)
}

/// Adds a task from a quick-entry line, nowhere in particular.
fn add(ws: &mut Workspace, line: &str) -> qn_core::planner::Task {
    ws.add_task(line, today(), Lang::Pt, NewTaskPlace::default())
        .unwrap()
}

#[test]
fn a_task_from_the_quick_entry_is_kept_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let id;
    {
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        let t = add(&mut ws, "Ler o artigo amanhã #Tese @leitura p2");
        assert_eq!(t.title, "Ler o artigo");
        assert_eq!(t.due, Some(day(2026, 12, 8)));
        assert_eq!(t.project.as_deref(), Some("Tese"));
        id = t.id;
        // The list is not a note: nothing shows in the notes or the search.
        assert!(ws.notes(None).unwrap().is_empty());
        assert!(ws.search("artigo").unwrap().is_empty());
    }
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    let list = ws.tasks(today()).unwrap();
    assert_eq!(list.tasks.len(), 1);
    assert_eq!(list.tasks[0].id, id);
    assert_eq!(list.tasks[0].labels, vec!["leitura"]);
    assert_eq!(list.projects.len(), 1);
    assert_eq!(list.projects[0].path, "Tese");
}

#[test]
fn a_line_without_a_title_is_refused() {
    let (_d, mut ws) = fresh();
    assert!(matches!(
        ws.add_task("amanhã p1", today(), Lang::Pt, NewTaskPlace::default()),
        Err(CoreError::Invalid(_))
    ));
    assert!(ws.tasks(today()).unwrap().tasks.is_empty());
}

#[test]
fn new_tasks_go_to_the_end_and_dragging_changes_only_the_order() {
    let (_d, mut ws) = fresh();
    let a = add(&mut ws, "A");
    let b = add(&mut ws, "B");
    let c = add(&mut ws, "C");
    let titles = |ws: &mut Workspace| -> Vec<String> {
        ws.tasks(today())
            .unwrap()
            .tasks
            .into_iter()
            .map(|t| t.title)
            .collect()
    };
    assert_eq!(titles(&mut ws), ["A", "B", "C"]);
    // C between A and B.
    let to = TaskMove {
        after: Some(a.id.clone()),
        before: Some(b.id.clone()),
        ..TaskMove::default()
    };
    ws.move_task(&c.id, to).unwrap();
    assert_eq!(titles(&mut ws), ["A", "C", "B"]);
    // B to the top, and to a board column.
    let to = TaskMove {
        before: Some(a.id),
        set_column: true,
        column: Some("Fazendo".into()),
        ..TaskMove::default()
    };
    let moved = ws.move_task(&b.id, to).unwrap();
    assert_eq!(moved.column.as_deref(), Some("Fazendo"));
    assert_eq!(titles(&mut ws), ["B", "A", "C"]);
}

#[test]
fn editing_completing_and_reopening() {
    let (_d, mut ws) = fresh();
    let shown = add(&mut ws, "Escrever resumo");
    let mut t = shown.clone();
    t.title = "Escrever o resumo".into();
    t.note = Some("Até 250 palavras".into());
    t.priority = qn_core::planner::Priority::P1;
    ws.update_task(shown.clone(), t.clone()).unwrap();
    assert_eq!(ws.complete_task(&t.id, today()).unwrap(), Completion::Done);
    let kept = &ws.tasks(today()).unwrap().tasks[0];
    assert_eq!(kept.title, "Escrever o resumo");
    assert_eq!(kept.note.as_deref(), Some("Até 250 palavras"));
    assert_eq!(kept.done_on, Some(today()));
    ws.reopen_task(&t.id).unwrap();
    assert!(ws.tasks(today()).unwrap().tasks[0].is_open());
    // A missing task and an empty title are refused.
    assert!(matches!(
        ws.complete_task("nao-existe", today()),
        Err(CoreError::NotFound(_))
    ));
    t.title = " ".into();
    assert!(matches!(
        ws.update_task(shown, t),
        Err(CoreError::Invalid(_))
    ));
}

#[test]
fn an_edit_keeps_what_changed_meanwhile() {
    let (_d, mut ws) = fresh();
    let shown = add(&mut ws, "Ler o artigo");
    // The editor is open while the task is completed (here, or by sync).
    ws.complete_task(&shown.id, today()).unwrap();
    let mut edited = shown.clone();
    edited.title = "Ler o artigo todo".into();
    let saved = ws.update_task(shown, edited).unwrap();
    assert_eq!(saved.title, "Ler o artigo todo");
    assert_eq!(saved.done_on, Some(today()));
}

#[test]
fn a_repeating_task_moves_to_its_next_date_when_completed() {
    let (_d, mut ws) = fresh();
    let t = add(&mut ws, "Backup toda segunda");
    let first = t.due.unwrap();
    match ws.complete_task(&t.id, first).unwrap() {
        Completion::Rescheduled(next) => assert_eq!(next, first.add_days(7)),
        other => panic!("expected a new date, got {other:?}"),
    }
    assert!(ws.tasks(today()).unwrap().tasks[0].is_open());
}

#[test]
fn subtasks_take_the_parent_project_and_go_to_the_trash_with_it() {
    let (_d, mut ws) = fresh();
    let mother = add(&mut ws, "Capítulo 2 #Tese");
    let place = NewTaskPlace {
        parent: Some(mother.id.clone()),
        ..NewTaskPlace::default()
    };
    let child = ws
        .add_task("Revisar figuras", today(), Lang::Pt, place.clone())
        .unwrap();
    let older = ws
        .add_task("Rascunho velho", today(), Lang::Pt, place)
        .unwrap();
    assert_eq!(child.project.as_deref(), Some("Tese"));
    assert_eq!(child.parent.as_deref(), Some(mother.id.as_str()));
    // One subtask went to the trash a day earlier.
    ws.trash_task(&older.id, today().add_days(-1)).unwrap();
    ws.trash_task(&mother.id, today()).unwrap();
    let all = ws.tasks(today()).unwrap().tasks;
    assert!(all.iter().all(|t| t.trashed_on.is_some()));
    // Back from the trash: the child that went with it returns, the one
    // trashed before stays.
    ws.restore_task(&mother.id).unwrap();
    let all = ws.tasks(today()).unwrap().tasks;
    let by = |id: &str| all.iter().find(|t| t.id == id).unwrap().clone();
    assert!(by(&mother.id).trashed_on.is_none());
    assert!(by(&child.id).trashed_on.is_none());
    assert_eq!(by(&older.id).trashed_on, Some(today().add_days(-1)));
}

#[test]
fn a_task_cannot_go_under_its_own_subtask() {
    let (_d, mut ws) = fresh();
    let mother = add(&mut ws, "Mãe");
    let place = NewTaskPlace {
        parent: Some(mother.id.clone()),
        ..NewTaskPlace::default()
    };
    let child = ws.add_task("Filha", today(), Lang::Pt, place).unwrap();
    let mut looped = mother.clone();
    looped.parent = Some(child.id.clone());
    assert!(matches!(
        ws.update_task(mother, looped),
        Err(CoreError::Invalid(_))
    ));
    let mut orphan = child.clone();
    orphan.parent = Some("nao-existe".into());
    assert!(matches!(
        ws.update_task(child, orphan),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn the_trash_empties_itself_after_thirty_days_and_on_demand() {
    let (_d, mut ws) = fresh();
    let old = add(&mut ws, "Velha");
    let recent = add(&mut ws, "Recente");
    let open = add(&mut ws, "Aberta");
    ws.trash_task(&old.id, today().add_days(-30)).unwrap();
    ws.trash_task(&recent.id, today().add_days(-29)).unwrap();
    // Only a task in the trash can be deleted for good.
    assert!(matches!(
        ws.purge_task(&open.id),
        Err(CoreError::Invalid(_))
    ));
    let ids: Vec<String> = ws
        .tasks(today())
        .unwrap()
        .tasks
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ids, [recent.id.clone(), open.id.clone()]);
    ws.purge_task(&recent.id).unwrap();
    let left = ws.tasks(today()).unwrap().tasks;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, open.id);
}

#[test]
fn deleting_for_good_keeps_a_subtask_still_open() {
    let (_d, mut ws) = fresh();
    let mother = add(&mut ws, "Mãe");
    ws.trash_task(&mother.id, today()).unwrap();
    // Another device added a subtask while the parent was in the trash.
    let place = NewTaskPlace {
        parent: Some(mother.id.clone()),
        ..NewTaskPlace::default()
    };
    let late = ws.add_task("Filha nova", today(), Lang::Pt, place).unwrap();
    ws.purge_task(&mother.id).unwrap();
    let left = ws.tasks(today()).unwrap().tasks;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, late.id);
    assert!(left[0].is_open());
}

#[test]
fn ranks_stay_short_after_many_moves_and_ties() {
    let (_d, mut ws) = fresh();
    let a = add(&mut ws, "A");
    let b = add(&mut ws, "B");
    // Dragging just before B again and again halves the room each time:
    // without a fresh spread the ranks would pass 32 characters.
    let mut last = a.id.clone();
    for i in 0..200 {
        let t = add(&mut ws, &format!("T{i}"));
        let to = TaskMove {
            after: Some(last),
            before: Some(b.id.clone()),
            ..TaskMove::default()
        };
        ws.move_task(&t.id, to).unwrap();
        last = t.id;
    }
    let list = ws.tasks(today()).unwrap().tasks;
    assert_eq!(list.len(), 202);
    assert_eq!(list[0].id, a.id);
    assert_eq!(list[201].id, b.id);
    let longest = list
        .iter()
        .filter_map(|t| t.rank.as_ref())
        .map(String::len)
        .max();
    assert!(longest.unwrap() <= 33, "ranks grew to {longest:?}");
    // Each one sits where it was dropped, the newest just before B.
    assert_eq!(list[1].title, "T0");
    assert_eq!(list[200].title, "T199");
}

#[test]
fn projects_keep_their_view_and_columns_even_without_tasks() {
    let (_d, mut ws) = fresh();
    add(&mut ws, "Comprar café #Casa/Cozinha");
    ws.set_project_view("Leituras", true).unwrap();
    ws.set_project_columns(
        "Leituras",
        &["Ler".into(), " ".into(), "Ler".into(), "Fichar".into()],
    )
    .unwrap();
    let projects = ws.tasks(today()).unwrap().projects;
    let paths: Vec<&str> = projects.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(paths, ["Casa", "Casa/Cozinha", "Leituras"]);
    let reading = &projects[2];
    assert!(reading.board);
    assert_eq!(reading.columns, ["Ler", "Fichar"]);
    let too_many: Vec<String> = (0..=MAX_BOARD_COLUMNS).map(|i| format!("c{i}")).collect();
    assert!(ws.set_project_columns("Leituras", &too_many).is_err());
    assert!(ws.set_project_view(" / ", true).is_err());
    // A project with only settings still brings its parents.
    ws.set_project_view("Tese/Cap2", true).unwrap();
    let paths: Vec<String> = ws
        .tasks(today())
        .unwrap()
        .projects
        .into_iter()
        .map(|p| p.path)
        .collect();
    assert!(paths.contains(&"Tese".to_owned()) && paths.contains(&"Tese/Cap2".to_owned()));
}

#[test]
fn a_new_task_goes_after_one_that_lost_its_rank() {
    let (_d, mut ws) = fresh();
    add(&mut ws, "A");
    let b = add(&mut ws, "B");
    let mut unranked = b.clone();
    unranked.rank = None;
    ws.update_task(b, unranked).unwrap();
    add(&mut ws, "C");
    let titles: Vec<String> = ws
        .tasks(today())
        .unwrap()
        .tasks
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert_eq!(titles, ["A", "B", "C"]);
}

#[test]
fn an_empty_parent_is_refused() {
    let (_d, mut ws) = fresh();
    let a = add(&mut ws, "A");
    let mut orphan = a.clone();
    orphan.parent = Some(String::new());
    assert!(ws.update_task(a, orphan).is_err());
}

#[test]
fn the_planned_hours_of_the_day_are_kept_and_checked() {
    let dir = tempfile::tempdir().unwrap();
    let hm = |h, m| Time::from_hm(h, m).unwrap();
    {
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        // Until set, the day is 09:00 to 17:00.
        assert_eq!(ws.tasks(today()).unwrap().day, DayHours::default());
        assert_eq!(DayHours::default().start, hm(9, 0));
        ws.set_day_hours(DayHours {
            start: hm(8, 30),
            end: hm(18, 0),
        })
        .unwrap();
        // A day that ends before (or when) it starts is refused, and the
        // one kept stays.
        for end in [hm(8, 0), hm(8, 30)] {
            assert!(matches!(
                ws.set_day_hours(DayHours {
                    start: hm(8, 30),
                    end
                }),
                Err(CoreError::Invalid(_))
            ));
        }
        // The hours are not a note either.
        assert!(ws.notes(None).unwrap().is_empty());
    }
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    let day = ws.tasks(today()).unwrap().day;
    assert_eq!((day.start, day.end), (hm(8, 30), hm(18, 0)));
}

// ── Links to notes (deliverable 5) ──────────────────────────────────────

/// The tasks linked to `note`, by title, in list order.
fn linked(ws: &mut Workspace, note: &str) -> Vec<String> {
    ws.tasks(today())
        .unwrap()
        .tasks
        .into_iter()
        .filter(|t| t.link.as_deref() == Some(note))
        .map(|t| t.title)
        .collect()
}

#[test]
fn a_notes_open_boxes_become_linked_tasks_once() {
    let (_d, mut ws) = fresh();
    let note = ws.create_note(None, NoteKind::Doc).unwrap().id;
    add(&mut ws, "Antes");
    let text = "# Plano\n- [ ] Ler o capítulo até sexta\n- [x] Marcar a banca\n\
                ```\n- [ ] exemplo\n```\n- [ ] Escrever #Tese";
    let made = ws.add_note_tasks(&note, text, today(), Lang::Pt).unwrap();
    assert_eq!(made.added.len(), 2);
    assert_eq!((made.skipped, made.over), (0, 0));
    // Each box is read like a quick-entry line, and lands after the list.
    assert_eq!(made.added[0].title, "Ler o capítulo");
    assert_eq!(made.added[0].due, Some(day(2026, 12, 11)));
    assert_eq!(made.added[1].project.as_deref(), Some("Tese"));
    let all: Vec<String> = ws
        .tasks(today())
        .unwrap()
        .tasks
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert_eq!(all, vec!["Antes", "Ler o capítulo", "Escrever"]);
    // Pressing again makes nothing new, even after one is done; a new box
    // is the only one added.
    ws.complete_task(&made.added[0].id, today()).unwrap();
    let again = ws
        .add_note_tasks(&note, &format!("{text}\n- [ ] Revisar"), today(), Lang::Pt)
        .unwrap();
    assert_eq!(again.added.len(), 1);
    assert_eq!(again.skipped, 2);
    assert_eq!(
        linked(&mut ws, &note),
        vec!["Ler o capítulo", "Escrever", "Revisar"]
    );
    // One in the trash no longer counts: its box makes a task again.
    ws.trash_task(&again.added[0].id, today()).unwrap();
    let back = ws
        .add_note_tasks(&note, "- [ ] Revisar", today(), Lang::Pt)
        .unwrap();
    assert_eq!(back.added.len(), 1);
}

#[test]
fn a_box_made_before_the_weekday_rule_changed_is_not_made_again() {
    let (_d, mut ws) = fresh();
    let note = ws.create_note(None, NoteKind::Doc).unwrap().id;
    // Up to v0.10.31 this box kept "sexta" in its title; the task made
    // then still counts as the box's task.
    let made = ws
        .add_note_tasks(&note, "- [ ] Mandar o resumo", today(), Lang::Pt)
        .unwrap();
    let shown = made.added[0].clone();
    let mut edited = shown.clone();
    edited.title = "Mandar o resumo sexta".into();
    ws.update_task(shown, edited).unwrap();
    let again = ws
        .add_note_tasks(
            &note,
            "- [ ] Mandar o resumo sexta #Tese p2",
            today(),
            Lang::Pt,
        )
        .unwrap();
    assert!(again.added.is_empty());
    assert_eq!(again.skipped, 1);
    assert_eq!(linked(&mut ws, &note), vec!["Mandar o resumo sexta"]);
}

#[test]
fn boxes_made_before_months_and_ordinals_were_read_are_not_made_again() {
    let (_d, mut ws) = fresh();
    let note = ws.create_note(None, NoteKind::Doc).unwrap().id;
    // The titles v0.10.33 gave these two boxes.
    let old = ["Prova em 15 de março", "Ler edição do Harrison"];
    let quoted = "- [ ] \"Prova em 15 de março\"\n- [ ] Ler edição do Harrison";
    let made = ws.add_note_tasks(&note, quoted, today(), Lang::Pt).unwrap();
    assert_eq!(made.added.len(), 2);
    let boxes = "- [ ] Prova em 15 de março às 8\n- [ ] Ler a quinta edição do Harrison";
    let again = ws.add_note_tasks(&note, boxes, today(), Lang::Pt).unwrap();
    assert_eq!((again.added.len(), again.skipped), (0, 2));
    assert_eq!(linked(&mut ws, &note), old);
    // A line whose title only v0.10.33 gave: v0.10.31 kept "sexta" in it.
    let newer = "- [ ] Prova em 15 de março sexta #Tese";
    let again = ws.add_note_tasks(&note, newer, today(), Lang::Pt).unwrap();
    assert_eq!((again.added.len(), again.skipped), (0, 1));
}

#[test]
fn a_box_from_a_meetings_minutes_counts_from_the_meeting_day() {
    let (_d, mut ws) = fresh();
    let note = ws.create_note(None, NoteKind::Doc).unwrap().id;
    // The meeting was on Wednesday, December 2; the boxes become tasks on
    // Monday, December 7 (`today`).
    let text = "- [ ] Bia envia amanhã «· 01:14 · 2026-12-02»\n\
                - [ ] Caio revisa sexta «· 02:00 · 2026-12-02»\n\
                - [ ] Dani liga às 15h «· 03:00 · 2026-12-02»\n\
                - [ ] Edu lê toda segunda «· 04:00 · 2026-12-02»\n\
                - [ ] Flora envia amanhã";
    let made = ws.add_note_tasks(&note, text, today(), Lang::Pt).unwrap();
    let due: Vec<_> = made
        .added
        .iter()
        .map(|t| (t.title.as_str(), t.due))
        .collect();
    assert_eq!(
        due,
        [
            ("Bia envia · 01:14 · 2026-12-02", Some(day(2026, 12, 3))),
            ("Caio revisa · 02:00 · 2026-12-02", Some(day(2026, 12, 4))),
            ("Dani liga · 03:00 · 2026-12-02", Some(day(2026, 12, 2))),
            // A repetition starts from today, not in the past.
            ("Edu lê · 04:00 · 2026-12-02", Some(day(2026, 12, 7))),
            // A box without the stamp counts from today.
            ("Flora envia", Some(day(2026, 12, 8))),
        ]
    );
}

#[test]
fn a_full_page_of_boxes_lands_in_order_up_to_the_cap() {
    let (_d, mut ws) = fresh();
    let note = ws.create_note(None, NoteKind::Doc).unwrap().id;
    add(&mut ws, "Antes");
    let text: String = (0..planner::checklist::MAX_ITEMS + 3)
        .map(|i| format!("- [ ] Item {i:03}\n"))
        .collect();
    let made = ws.add_note_tasks(&note, &text, today(), Lang::Pt).unwrap();
    assert_eq!(made.added.len(), planner::checklist::MAX_ITEMS);
    assert_eq!(made.over, 3);
    // Every new task is ranked after the one before it, in page order, and
    // the ranks stay short enough to drag between later.
    let titles: Vec<String> = ws
        .tasks(today())
        .unwrap()
        .tasks
        .into_iter()
        .map(|t| t.title)
        .collect();
    let mut want = vec!["Antes".to_owned()];
    want.extend((0..planner::checklist::MAX_ITEMS).map(|i| format!("Item {i:03}")));
    assert_eq!(titles, want);
    assert!(made.added.windows(2).all(|w| w[0].rank < w[1].rank));
    assert!(
        made.added
            .iter()
            .all(|t| planner::rank::has_room(t.rank.as_deref().unwrap()))
    );
    // A second press makes the three that were left, after the first 100.
    let rest = ws.add_note_tasks(&note, &text, today(), Lang::Pt).unwrap();
    assert_eq!(rest.added.len(), 3);
    assert_eq!(
        (rest.skipped, rest.over),
        (planner::checklist::MAX_ITEMS, 0)
    );
    assert_eq!(
        rest.added[0].title,
        format!("Item {:03}", planner::checklist::MAX_ITEMS)
    );
}

#[test]
fn a_box_without_a_title_is_skipped_not_fatal() {
    let (_d, mut ws) = fresh();
    let note = ws.create_note(None, NoteKind::Doc).unwrap().id;
    let long = "x".repeat(MAX_TASK_TITLE + 1);
    let text = format!("- [ ] amanhã p1\n- [ ] {long}\n- [ ] Ler");
    let made = ws.add_note_tasks(&note, &text, today(), Lang::Pt).unwrap();
    assert_eq!(made.added.len(), 1);
    assert_eq!(made.skipped, 2);
    // A text with no open box adds nothing and writes nothing.
    let none = ws
        .add_note_tasks(&note, "Só texto", today(), Lang::Pt)
        .unwrap();
    assert!(none.added.is_empty());
}

#[test]
fn only_a_note_in_the_vault_can_be_linked() {
    let (_d, mut ws) = fresh();
    let missing = "00000000-0000-4000-8000-000000000000";
    assert!(matches!(
        ws.add_note_tasks(missing, "- [ ] Ler", today(), Lang::Pt),
        Err(CoreError::NotFound(_))
    ));
    let gone = ws.create_note(None, NoteKind::Doc).unwrap().id;
    ws.trash_note(&gone).unwrap();
    assert!(matches!(
        ws.add_note_tasks(&gone, "- [ ] Ler", today(), Lang::Pt),
        Err(CoreError::Invalid(_))
    ));
    let place = NewTaskPlace {
        note: Some("../não é um id".into()),
        ..NewTaskPlace::default()
    };
    assert!(ws.add_task("Ler", today(), Lang::Pt, place).is_err());
    assert!(ws.tasks(today()).unwrap().tasks.is_empty());
}

#[test]
fn a_task_typed_under_a_note_is_linked_and_can_be_unlinked() {
    let (_d, mut ws) = fresh();
    let note = ws.create_note(None, NoteKind::Doc).unwrap().id;
    let place = NewTaskPlace {
        note: Some(note.clone()),
        ..NewTaskPlace::default()
    };
    let t = ws.add_task("Ler amanhã", today(), Lang::Pt, place).unwrap();
    assert_eq!(t.link.as_deref(), Some(note.as_str()));
    // Linking to another note checks that note; unlinking always works.
    let other = ws.create_note(None, NoteKind::Doc).unwrap().id;
    let moved = qn_core::planner::Task {
        link: Some(other.clone()),
        ..t.clone()
    };
    let moved = ws.update_task(t, moved).unwrap();
    assert_eq!(moved.link.as_deref(), Some(other.as_str()));
    let bad = qn_core::planner::Task {
        link: Some("00000000-0000-4000-8000-000000000000".into()),
        ..moved.clone()
    };
    assert!(ws.update_task(moved.clone(), bad).is_err());
    let free = qn_core::planner::Task {
        link: None,
        ..moved.clone()
    };
    assert_eq!(ws.update_task(moved, free).unwrap().link, None);
    assert!(linked(&mut ws, &other).is_empty());
}

#[test]
fn a_link_to_a_note_trashed_later_is_kept_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let note;
    {
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        note = ws.create_note(None, NoteKind::Doc).unwrap().id;
        ws.add_note_tasks(&note, "- [ ] Ler", today(), Lang::Pt)
            .unwrap();
        // The note goes to the trash: the task keeps its link (the screen
        // says the note is gone and offers to unlink), and edits that do
        // not touch the link still save.
        ws.trash_note(&note).unwrap();
        let t = ws.tasks(today()).unwrap().tasks.remove(0);
        let edited = qn_core::planner::Task {
            title: "Ler tudo".into(),
            ..t.clone()
        };
        ws.update_task(t, edited).unwrap();
    }
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    assert_eq!(linked(&mut ws, &note), vec!["Ler tudo"]);
}
