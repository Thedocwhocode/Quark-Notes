//! The Pomodoro in the vault (phase 13, deliverable 4): the clock lives on
//! this device and survives a restart, each focus becomes a record on its
//! task (or a loose one), and a record is never counted twice.

mod common;

use common::{FAST, PW, fresh};
use qn_core::planner::pomodoro::{Phase, Settings};
use qn_core::planner::{Date, Lang};
use qn_core::*;

/// One minute, in milliseconds.
const MIN: i64 = 60_000;
/// 2026-12-07 12:00 UTC: "now" when a test starts.
const T0: i64 = 1_796_644_800_000;
/// The window's time zone in every test: Brasília, three hours west.
const BRT: i32 = -180;

/// Monday, 7 December 2026, the day of [`T0`] in Brasília.
fn today() -> Date {
    Date::from_ymd(2026, 12, 7).unwrap()
}

/// Adds a task from a quick-entry line and returns its id.
fn add(ws: &mut Workspace, line: &str) -> String {
    ws.add_task(line, today(), Lang::Pt, NewTaskPlace::default())
        .unwrap()
        .id
}

/// Adds a task and starts a focus on it at [`T0`]; returns its id.
fn focus_on(ws: &mut Workspace, line: &str) -> String {
    let id = add(ws, line);
    ws.pomodoro_start(Phase::Focus, Some(id.clone()), T0, BRT)
        .unwrap();
    id
}

/// Minutes focused on a task, as the Tasks tab reads them.
fn focused(ws: &mut Workspace, id: &str) -> u32 {
    ws.tasks(today())
        .unwrap()
        .focus_min
        .get(id)
        .copied()
        .unwrap_or(0)
}

#[test]
fn a_focus_ends_on_its_own_and_is_counted_once() {
    let (_d, mut ws) = fresh();
    let id = add(&mut ws, "Ler o artigo 30min");
    let view = ws
        .pomodoro_start(Phase::Focus, Some(id.clone()), T0, BRT)
        .unwrap();
    let timer = view.timer.unwrap();
    assert_eq!(
        (timer.phase, timer.length_min, timer.paused),
        (Phase::Focus, 25, false)
    );
    assert_eq!(timer.task.as_deref(), Some(id.as_str()));
    // Ten minutes in, ten minutes gone; nothing recorded yet.
    let view = ws.pomodoro(T0 + 10 * MIN, BRT).unwrap();
    assert_eq!(view.timer.unwrap().left_ms, 15 * MIN);
    assert_eq!(view.finished, None);
    assert_eq!(focused(&mut ws, &id), 0);
    // Looked at long after the end (the app was closed): recorded once.
    let view = ws.pomodoro(T0 + 3 * 60 * MIN, BRT).unwrap();
    assert_eq!(view.finished, Some(Phase::Focus));
    assert_eq!(view.timer, None);
    assert_eq!(view.next, Phase::Short);
    assert_eq!(
        view.today,
        FocusDay {
            count: 1,
            minutes: 25
        }
    );
    let again = ws.pomodoro(T0 + 4 * 60 * MIN, BRT).unwrap();
    assert_eq!(again.finished, None);
    assert_eq!(
        again.today,
        FocusDay {
            count: 1,
            minutes: 25
        }
    );
    assert_eq!(focused(&mut ws, &id), 25);
    // The task's own time spent is untouched: the tab adds the two.
    let task = ws.tasks(today()).unwrap().tasks.remove(0);
    assert_eq!(task.spent_min, 0);
}

#[test]
fn the_clock_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    {
        let (mut ws, _) = Workspace::create(dir.path(), PW, FAST).unwrap();
        ws.pomodoro_start(Phase::Focus, None, T0, BRT).unwrap();
        ws.pomodoro_pause(T0 + 5 * MIN, BRT).unwrap();
    }
    let mut ws = Workspace::unlock(dir.path(), PW).unwrap();
    let timer = ws.pomodoro(T0 + 60 * MIN, BRT).unwrap().timer.unwrap();
    assert!(timer.paused);
    assert_eq!(timer.left_ms, 20 * MIN);
    let timer = ws
        .pomodoro_resume(T0 + 60 * MIN, BRT)
        .unwrap()
        .timer
        .unwrap();
    assert!(!timer.paused);
    assert_eq!(
        ws.pomodoro(T0 + 70 * MIN, BRT)
            .unwrap()
            .timer
            .unwrap()
            .left_ms,
        10 * MIN
    );
}

#[test]
fn stopping_early_keeps_the_minutes_on_the_task_but_not_the_count() {
    let (_d, mut ws) = fresh();
    let id = focus_on(&mut ws, "Escrever");
    let view = ws.pomodoro_stop(T0 + 12 * MIN + 30_000, BRT).unwrap();
    assert_eq!(view.timer, None);
    assert_eq!(
        view.today,
        FocusDay {
            count: 0,
            minutes: 12
        }
    );
    assert_eq!(focused(&mut ws, &id), 12);
    // Stopping with nothing on the clock changes nothing.
    let view = ws.pomodoro_stop(T0 + 20 * MIN, BRT).unwrap();
    assert_eq!(
        view.today,
        FocusDay {
            count: 0,
            minutes: 12
        }
    );
}

#[test]
fn a_stop_written_before_a_failed_clock_save_is_kept_as_a_stop() {
    let (_d, mut ws) = fresh();
    let id = focus_on(&mut ws, "Revisar");
    // The clock as it was kept before the stop.
    let before = ws.store().meta("pomodoro_clock").unwrap().unwrap();
    ws.pomodoro_stop(T0 + 12 * MIN, BRT).unwrap();
    // As if keeping the clock had failed after the record was written:
    // the old, running clock is back.
    ws.store().set_meta("pomodoro_clock", &before).unwrap();
    // Read long after the phase would have ended: the stop stands, it
    // does not become a full focus, and nothing is announced.
    let view = ws.pomodoro(T0 + 60 * MIN, BRT).unwrap();
    assert_eq!(view.timer, None);
    assert_eq!(view.finished, None);
    assert_eq!(view.next, Phase::Focus);
    assert_eq!(
        view.today,
        FocusDay {
            count: 0,
            minutes: 12
        }
    );
    assert_eq!(focused(&mut ws, &id), 12);
}

#[test]
fn one_phase_at_a_time_and_only_on_an_open_task() {
    let (_d, mut ws) = fresh();
    let done = add(&mut ws, "Feita");
    ws.complete_task(&done, today()).unwrap();
    let trashed = add(&mut ws, "Na lixeira");
    ws.trash_task(&trashed, today()).unwrap();
    for id in [done.as_str(), trashed.as_str(), "nao-existe"] {
        assert!(matches!(
            ws.pomodoro_start(Phase::Focus, Some(id.into()), T0, BRT),
            Err(CoreError::NotFound(_))
        ));
    }
    // A break takes no task, even one that is not open.
    let view = ws
        .pomodoro_start(Phase::Short, Some(done.clone()), T0, BRT)
        .unwrap();
    assert_eq!(view.timer.unwrap().task, None);
    assert!(matches!(
        ws.pomodoro_start(Phase::Focus, None, T0 + MIN, BRT),
        Err(CoreError::Invalid(_))
    ));
    // With nothing on the clock, pausing is refused.
    ws.pomodoro_stop(T0 + MIN, BRT).unwrap();
    assert!(matches!(
        ws.pomodoro_pause(T0 + MIN, BRT),
        Err(CoreError::Invalid(_))
    ));
}

#[test]
fn a_record_stays_through_edits_and_the_trash_and_goes_with_a_purge() {
    let (_d, mut ws) = fresh();
    let id = focus_on(&mut ws, "Revisar");
    ws.pomodoro(T0 + 25 * MIN, BRT).unwrap();
    let shown = ws.tasks(today()).unwrap().tasks.remove(0);
    let mut edited = shown.clone();
    edited.title = "Revisar o capítulo".into();
    ws.update_task(shown, edited).unwrap();
    ws.trash_task(&id, today()).unwrap();
    ws.restore_task(&id).unwrap();
    assert_eq!(focused(&mut ws, &id), 25);
    ws.trash_task(&id, today()).unwrap();
    ws.purge_task(&id).unwrap();
    // The record went with the task: the day no longer counts it.
    let view = ws.pomodoro(T0 + 30 * MIN, BRT).unwrap();
    assert_eq!(view.today, FocusDay::default());
}

#[test]
fn a_focus_whose_task_is_gone_counts_for_the_day_only() {
    let (_d, mut ws) = fresh();
    let id = focus_on(&mut ws, "Some no meio");
    ws.trash_task(&id, today()).unwrap();
    ws.purge_task(&id).unwrap();
    let view = ws.pomodoro(T0 + 25 * MIN, BRT).unwrap();
    assert_eq!(view.finished, Some(Phase::Focus));
    assert_eq!(
        view.today,
        FocusDay {
            count: 1,
            minutes: 25
        }
    );
    assert!(ws.tasks(today()).unwrap().focus_min.is_empty());
}

#[test]
fn a_focus_lands_on_the_local_day_it_ended_and_old_loose_ones_go() {
    let (_d, mut ws) = fresh();
    // Starts at 20:50 in Brasília and ends after midnight UTC, still on
    // the 7th there.
    let late = T0 + (11 * 60 + 50) * MIN;
    ws.pomodoro_start(Phase::Focus, None, late, BRT).unwrap();
    let view = ws.pomodoro(late + 25 * MIN, BRT).unwrap();
    assert_eq!(
        view.today,
        FocusDay {
            count: 1,
            minutes: 25
        }
    );
    // A loose focus 31 days later takes the old one away.
    let later = T0 + 31 * 24 * 60 * MIN;
    ws.pomodoro_start(Phase::Focus, None, later, BRT).unwrap();
    ws.pomodoro(later + 25 * MIN, BRT).unwrap();
    let back = ws.pomodoro(late + 25 * MIN, BRT).unwrap();
    assert_eq!(back.today, FocusDay::default());
}

#[test]
fn the_times_are_clamped_kept_and_a_running_phase_keeps_its_length() {
    let (_d, mut ws) = fresh();
    ws.pomodoro_start(Phase::Focus, None, T0, BRT).unwrap();
    ws.set_pomodoro_settings(Settings {
        focus_min: 500,
        short_min: 0,
        long_min: 30,
        long_every: 3,
    })
    .unwrap();
    let view = ws.pomodoro(T0 + MIN, BRT).unwrap();
    assert_eq!(
        view.settings,
        Settings {
            focus_min: 180,
            short_min: 1,
            long_min: 30,
            long_every: 3
        }
    );
    assert_eq!(view.timer.unwrap().length_min, 25);
    let finished = ws.pomodoro(T0 + 25 * MIN, BRT).unwrap();
    assert_eq!(finished.finished, Some(Phase::Focus));
    let next = ws
        .pomodoro_start(Phase::Focus, None, T0 + 30 * MIN, BRT)
        .unwrap();
    assert_eq!(next.timer.unwrap().length_min, 180);
}
