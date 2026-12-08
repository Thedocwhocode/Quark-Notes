//! The task list kept in the vault (phase 13, deliverable 2): saved field by
//! field in a document the notes never show, kept across a restart, with
//! subtasks, a 30-day trash, drag order and project views.

mod common;

use common::{FAST, PW, fresh};
use qn_core::planner::{Completion, Date, Lang, Time};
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
