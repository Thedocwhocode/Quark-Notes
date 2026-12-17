//! Reminders (phase 13, deliverable 3b): a task's reminder is kept and
//! synced as one of its fields, and each look fires only what fell since
//! the last one, once, within the last 24 hours.

mod common;

use common::fresh;
use qn_core::planner::reminder::Reminder;
use qn_core::planner::{Date, Lang, Task, Time};
use qn_core::*;

/// One minute, in milliseconds.
const MIN: i64 = 60_000;
/// 2026-12-07 12:00 UTC, 09:00 in Brasília: "now" when a test starts.
const T0: i64 = 1_796_644_800_000;
/// The window's time zone in every test: Brasília, three hours west.
const BRT: i32 = -180;

/// Monday, 7 December 2026, the day of [`T0`] in Brasília.
fn today() -> Date {
    Date::from_ymd(2026, 12, 7).unwrap()
}

fn hm(h: u32, m: u32) -> Time {
    Time::from_hm(h, m).unwrap()
}

/// Adds a task from a quick-entry line and gives it `remind`.
fn add(ws: &mut Workspace, line: &str, remind: Reminder) -> Task {
    let task = ws
        .add_task(line, today(), Lang::Pt, NewTaskPlace::default())
        .unwrap();
    let edited = Task {
        remind: Some(remind),
        ..task.clone()
    };
    ws.update_task(task, edited).unwrap()
}

/// The titles a look at `now` fires.
fn fired(ws: &mut Workspace, now: i64) -> Vec<String> {
    ws.reminders_due(now, BRT)
        .unwrap()
        .due
        .into_iter()
        .map(|r| r.title)
        .collect()
}

/// Starts the look at [`T0`], adds a 10:00 meeting reminded 15 minutes
/// before and checks it fires at 09:45; returns that moment.
fn meeting_fired(ws: &mut Workspace) -> i64 {
    assert!(fired(ws, T0).is_empty());
    add(ws, "Reunião hoje 10h", Reminder::Before(15));
    let moment = T0 + 45 * MIN;
    assert_eq!(fired(ws, moment), ["Reunião"]);
    moment
}

#[test]
fn a_reminder_fires_once_when_its_moment_comes() {
    let (_d, mut ws) = fresh();
    // The first look starts the mark.
    assert!(fired(&mut ws, T0).is_empty());
    let task = add(&mut ws, "Reunião hoje 10h", Reminder::Before(15));
    assert_eq!(task.remind, Some(Reminder::Before(15)));
    // 09:44 in Brasília: not yet, and the next moment is 09:45.
    let look = ws.reminders_due(T0 + 44 * MIN, BRT).unwrap();
    assert!(look.due.is_empty());
    assert_eq!(look.next_ms, Some(T0 + 45 * MIN));
    // 09:45: it fires, with the task's day and time.
    let look = ws.reminders_due(T0 + 45 * MIN, BRT).unwrap();
    assert_eq!(look.due.len(), 1);
    let r = &look.due[0];
    assert_eq!(
        (r.title.as_str(), r.due, r.at),
        ("Reunião", today(), Some(hm(10, 0)))
    );
    assert_eq!(r.moment_ms, T0 + 45 * MIN);
    assert_eq!(look.next_ms, None);
    // Never twice.
    assert!(fired(&mut ws, T0 + 46 * MIN).is_empty());
}

#[test]
fn a_moment_already_past_when_set_does_not_fire() {
    let (_d, mut ws) = fresh();
    assert!(fired(&mut ws, T0).is_empty());
    // At 09:00, a task for 08:00 with "15 minutes before" (07:45).
    add(&mut ws, "Café hoje 8h", Reminder::Before(15));
    assert!(fired(&mut ws, T0 + MIN).is_empty());
}

#[test]
fn after_a_while_closed_only_the_last_day_fires() {
    let (_d, mut ws) = fresh();
    assert!(fired(&mut ws, T0).is_empty());
    add(&mut ws, "Correr amanhã 7h", Reminder::Before(0));
    add(&mut ws, "Nadar depois de amanhã 8h", Reminder::Before(0));
    // Next look two days later, at 09:00 on the 9th: the 8th at 07:00 is
    // more than 24 hours back; the 9th at 08:00 is within them.
    assert_eq!(fired(&mut ws, T0 + 48 * 60 * MIN), vec!["Nadar"]);
}

#[test]
fn done_trashed_and_dateless_tasks_stay_quiet_and_a_repeat_reminds_of_its_next_date() {
    let (_d, mut ws) = fresh();
    assert!(fired(&mut ws, T0).is_empty());
    let done = add(&mut ws, "Feita hoje 10h", Reminder::Before(0));
    ws.complete_task(&done.id, today()).unwrap();
    let trashed = add(&mut ws, "Na lixeira hoje 10h", Reminder::Before(0));
    ws.trash_task(&trashed.id, today()).unwrap();
    add(&mut ws, "Sem dia", Reminder::At(hm(10, 0), 0));
    // "Before" needs a time: a task without one never fires it.
    add(&mut ws, "Sem hora hoje", Reminder::Before(0));
    let daily = add(&mut ws, "Remédio todo dia 10h", Reminder::Before(0));
    assert_eq!(daily.due, Some(today()));
    assert_eq!(fired(&mut ws, T0 + 60 * MIN), vec!["Remédio"]);
    // Completing moves it to tomorrow, and tomorrow it reminds again.
    ws.complete_task(&daily.id, today()).unwrap();
    assert_eq!(fired(&mut ws, T0 + 25 * 60 * MIN), vec!["Remédio"]);
}

#[test]
fn a_fixed_time_some_days_before_fires_for_a_task_without_a_time() {
    let (_d, mut ws) = fresh();
    assert!(fired(&mut ws, T0).is_empty());
    // Due Wednesday the 9th, reminded on the eve (the 8th) at 09:30.
    add(
        &mut ws,
        "Entregar o capítulo quarta",
        Reminder::At(hm(9, 30), 1),
    );
    assert!(fired(&mut ws, T0 + 24 * 60 * MIN).is_empty());
    assert_eq!(
        fired(&mut ws, T0 + (24 * 60 + 30) * MIN),
        vec!["Entregar o capítulo"]
    );
}

#[test]
fn turned_off_nothing_fires_and_turning_back_on_does_not_pour_out_the_past() {
    let (_d, mut ws) = fresh();
    assert_eq!(ws.reminder_prefs().unwrap(), ReminderPrefs::default());
    assert!(fired(&mut ws, T0).is_empty());
    add(&mut ws, "Ligar hoje 10h", Reminder::Before(0));
    add(&mut ws, "Escrever hoje 11h", Reminder::Before(0));
    let off = ReminderPrefs {
        on: false,
        private: true,
    };
    ws.set_reminder_prefs(off).unwrap();
    let look = ws.reminders_due(T0 + 61 * MIN, BRT).unwrap();
    assert!(look.due.is_empty());
    assert_eq!(look.prefs, off);
    // The next moment is still known while off.
    assert_eq!(look.next_ms, Some(T0 + 120 * MIN));
    ws.set_reminder_prefs(ReminderPrefs::default()).unwrap();
    assert!(fired(&mut ws, T0 + 62 * MIN).is_empty());
    assert_eq!(fired(&mut ws, T0 + 120 * MIN), vec!["Escrever"]);
}

#[test]
fn a_clock_that_goes_back_fires_nothing_again() {
    let (_d, mut ws) = fresh();
    assert!(fired(&mut ws, T0).is_empty());
    add(&mut ws, "Aula hoje 10h", Reminder::Before(0));
    assert_eq!(fired(&mut ws, T0 + 61 * MIN), vec!["Aula"]);
    // The clock goes back half an hour and forward again.
    assert!(fired(&mut ws, T0 + 31 * MIN).is_empty());
    assert!(fired(&mut ws, T0 + 62 * MIN).is_empty());
}

#[test]
fn the_reminder_and_the_mark_survive_a_restart_and_the_reminder_can_be_taken_off() {
    let dir = tempfile::tempdir().unwrap();
    let id;
    {
        let (mut ws, _) = Workspace::create(dir.path(), common::PW, common::FAST).unwrap();
        assert!(fired(&mut ws, T0).is_empty());
        id = add(&mut ws, "Prova hoje 18h", Reminder::Before(60)).id;
        ws.set_reminder_prefs(ReminderPrefs {
            on: true,
            private: true,
        })
        .unwrap();
    }
    let mut ws = Workspace::unlock(dir.path(), common::PW).unwrap();
    assert!(ws.reminder_prefs().unwrap().private);
    let task = ws
        .tasks(today())
        .unwrap()
        .tasks
        .into_iter()
        .find(|t| t.id == id)
        .unwrap();
    assert_eq!(task.remind, Some(Reminder::Before(60)));
    // The mark was kept: reopening later fires what fell in between.
    assert_eq!(fired(&mut ws, T0 + 8 * 60 * MIN), vec!["Prova"]);
    // Taken off, the field is removed.
    let edited = Task {
        remind: None,
        ..task.clone()
    };
    let saved = ws.update_task(task, edited).unwrap();
    assert_eq!(saved.remind, None);
}

#[test]
fn the_pomodoro_end_is_read_without_settling_the_clock() {
    use qn_core::planner::pomodoro::Phase;
    let (_d, mut ws) = fresh();
    assert_eq!(ws.pomodoro_end().unwrap(), None);
    ws.pomodoro_start(Phase::Focus, None, T0, BRT).unwrap();
    assert_eq!(
        ws.pomodoro_end().unwrap(),
        Some((Phase::Focus, T0 + 25 * MIN))
    );
    // Paused, there is no end to wait for.
    ws.pomodoro_pause(T0 + 5 * MIN, BRT).unwrap();
    assert_eq!(ws.pomodoro_end().unwrap(), None);
    // Resumed after 2 minutes, it ends 2 minutes later.
    ws.pomodoro_resume(T0 + 7 * MIN, BRT).unwrap();
    assert_eq!(
        ws.pomodoro_end().unwrap(),
        Some((Phase::Focus, T0 + 27 * MIN))
    );
    // Reading the end past it settles nothing: the window still gets to
    // close the phase and say so.
    assert!(ws.pomodoro_end().unwrap().is_some());
    let view = ws.pomodoro(T0 + 28 * MIN, BRT).unwrap();
    assert_eq!(view.finished, Some(Phase::Focus));
}

#[test]
fn a_change_of_time_zone_never_fires_the_same_reminder_twice() {
    let (_d, mut ws) = fresh();
    assert!(fired(&mut ws, T0).is_empty());
    add(&mut ws, "Reunião hoje 10h", Reminder::Before(15));
    assert_eq!(fired(&mut ws, T0 + 45 * MIN), ["Reunião"]);
    // The window moves one hour west: 09:45 there is an hour later in UTC,
    // still within the look, but it is the same reminder.
    let look = ws.reminders_due(T0 + 106 * MIN, BRT - 60).unwrap();
    assert!(look.due.is_empty());
}

#[test]
fn a_clock_set_back_days_after_a_reminder_never_fires_it_again() {
    let (_d, mut ws) = fresh();
    let moment = meeting_fired(&mut ws);
    // Two days and an hour later, then the clock goes back to before the
    // moment (the mark, far ahead, starts over) and catches up again.
    assert!(fired(&mut ws, moment + 49 * 60 * MIN).is_empty());
    assert!(fired(&mut ws, moment - 60 * MIN).is_empty());
    assert!(fired(&mut ws, moment).is_empty());
}

#[test]
fn hundreds_of_later_reminders_never_push_out_one_still_current() {
    let (_d, mut ws) = fresh();
    let moment = meeting_fired(&mut ws);
    // 300 more reminders, one a minute from 11:00, all fired later on.
    for i in 0..300u32 {
        let task = ws
            .add_task(
                &format!("Tarefa {i}"),
                today(),
                Lang::Pt,
                NewTaskPlace::default(),
            )
            .unwrap();
        let edited = Task {
            due: Some(today()),
            at: Some(hm(11 + i / 60, i % 60)),
            remind: Some(Reminder::Before(0)),
            ..task.clone()
        };
        ws.update_task(task, edited).unwrap();
    }
    let late = T0 + 7 * 60 * MIN;
    assert_eq!(fired(&mut ws, late).len(), 300);
    // Two days later, then the clock goes back to before the first moment
    // and catches up again: none of the 301 fires twice.
    assert!(fired(&mut ws, late + 49 * 60 * MIN).is_empty());
    assert!(fired(&mut ws, moment - 60 * MIN).is_empty());
    assert!(fired(&mut ws, moment).is_empty());
    assert!(fired(&mut ws, late).is_empty());
}

#[test]
fn a_reminder_set_after_its_moment_never_fires_even_inside_the_look() {
    let (_d, mut ws) = fresh();
    // Real time here: the edit marks when the reminder was set with the
    // system clock. The last look was ten minutes ago.
    let now = now_ms();
    assert!(ws.reminders_due(now - 10 * MIN, 0).unwrap().due.is_empty());
    // Saved now for a moment five minutes ago, between that look and now.
    let at_ms = now - 5 * MIN;
    let day = Date::local(at_ms, 0);
    let minute = u32::try_from(at_ms.rem_euclid(1_440 * MIN) / MIN).unwrap();
    let task = ws
        .add_task("Ligar", day, Lang::Pt, NewTaskPlace::default())
        .unwrap();
    let edited = Task {
        due: Some(day),
        at: Some(hm(minute / 60, minute % 60)),
        remind: Some(Reminder::Before(0)),
        ..task.clone()
    };
    ws.update_task(task, edited).unwrap();
    assert!(ws.reminders_due(now + 1_000, 0).unwrap().due.is_empty());
}

#[test]
fn the_pending_moments_are_what_the_next_look_would_fire_and_reading_them_changes_nothing() {
    let (_d, mut ws) = fresh();
    assert!(fired(&mut ws, T0).is_empty());
    add(&mut ws, "Reunião hoje 10h", Reminder::Before(15));
    add(&mut ws, "Correr amanhã 7h", Reminder::Before(0));
    // No day: no moment.
    add(&mut ws, "Ler", Reminder::Before(0));
    let meeting = T0 + 45 * MIN;
    // Tomorrow 07:00 in Brasília is 10:00 UTC, 22 hours after T0.
    let run = T0 + 22 * 60 * MIN;
    assert_eq!(
        ws.reminders_pending(T0 + MIN, BRT).unwrap(),
        vec![meeting, run]
    );
    // Reading them fired nothing: the look still fires the meeting once.
    assert_eq!(fired(&mut ws, meeting), ["Reunião"]);
    assert_eq!(ws.reminders_pending(meeting + MIN, BRT).unwrap(), vec![run]);
    // A moment already past but not looked at yet still waits.
    assert_eq!(
        ws.reminders_pending(run + 60 * MIN, BRT).unwrap(),
        vec![run]
    );
    // With the notices off, nothing waits.
    ws.set_reminder_prefs(ReminderPrefs {
        on: false,
        private: false,
    })
    .unwrap();
    assert!(ws.reminders_pending(meeting + MIN, BRT).unwrap().is_empty());
}

/// Two reminders at the same moment are two moments, so the closed vault's
/// notice says "2 reminders", not one.
#[test]
fn two_reminders_at_one_moment_are_both_pending() {
    let (_d, mut ws) = fresh();
    assert!(fired(&mut ws, T0).is_empty());
    add(&mut ws, "Reunião hoje 10h", Reminder::Before(15));
    add(&mut ws, "Ligar hoje 10h", Reminder::Before(15));
    let meeting = T0 + 45 * MIN;
    assert_eq!(
        ws.reminders_pending(T0 + MIN, BRT).unwrap(),
        vec![meeting, meeting]
    );
}
