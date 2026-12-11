//! The Pomodoro in the vault (phase 13, deliverable 4;
//! `docs/PLANEJADOR.md`, section 10).
//!
//! Two things are kept, in two places:
//!
//! - **The clock that is running** lives only on this device, in the
//!   vault's local settings (`pomodoro_clock`), never synced: two devices
//!   can then never record the same focus twice.
//! - **What was focused** goes to the task list, which syncs: each focus
//!   is a record of its own (`t:<id>:f:<cycle>` on its task, `f:<cycle>`
//!   without one). A record per focus, not a sum in one field, so two
//!   devices focusing on the same task at once keep both, where a sum
//!   would keep only the last one written. Writing the same cycle twice
//!   writes the same key, so a retry never counts it twice.
//!
//! Analogy: the kitchen timer stays on this device's counter; the page
//! where each finished tomato is ticked off is in the shared notebook.
//!
//! Every call first asks the clock whether its phase has ended, so a focus
//! that ended while the app was closed is recorded the next time anything
//! looks, with the day it ended on.

use std::collections::{BTreeMap, HashSet};

use qn_planner::pomodoro::{Clock, FocusRecord, Focused, Phase, PomodoroError, Settings};
use qn_planner::{Date, Task};
use serde::Serialize;

use super::{FOCUS, Focus, Lists, POMO, TASK};
use crate::{CoreError, Result, Workspace, new_id};

/// The local setting that holds this device's clock.
const CLOCK: &str = "pomodoro_clock";

/// Loose focus records (those without a task) older than this many days
/// are removed when a new one is written: they only ever counted for
/// their day.
const LOOSE_DAYS: i64 = 30;

/// The phase on the clock, as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TimerView {
    /// The phase.
    pub phase: Phase,
    /// The task linked to the focus, if any.
    pub task: Option<String>,
    /// What is left, in milliseconds, at the moment of the call.
    pub left_ms: i64,
    /// How long the phase lasts, in minutes.
    pub length_min: u32,
    /// Whether it is paused.
    pub paused: bool,
}

/// What was focused on one day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct FocusDay {
    /// Focuses that went all the way.
    pub count: u32,
    /// Minutes focused, those of stopped focuses too.
    pub minutes: u32,
}

/// What the Pomodoro tab shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PomodoroView {
    /// The times chosen.
    pub settings: Settings,
    /// The phase running or paused, if any.
    pub timer: Option<TimerView>,
    /// Full focuses since the last long break.
    pub streak: u32,
    /// The phase the tab suggests next.
    pub next: Phase,
    /// What was focused today (the local day of the call).
    pub today: FocusDay,
    /// The phase that ended in this very call, so the window can tell the
    /// person once.
    pub finished: Option<Phase>,
}

/// Minutes focused by task id, for the tasks that exist (records whose
/// task is gone are left out). The same cycle read from two lists (a task
/// copied to a list made offline) counts once.
pub(super) fn minutes_by_task(
    records: &[(String, Focus)],
    tasks: &[Task],
) -> BTreeMap<String, u32> {
    let ids: HashSet<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    let mut seen = HashSet::new();
    let mut out: BTreeMap<String, u32> = BTreeMap::new();
    for (_, (task, cycle, record)) in records {
        if let Some(id) = task
            && ids.contains(id.as_str())
            && seen.insert(cycle.as_str())
        {
            let sum = out.entry(id.clone()).or_default();
            *sum = sum.saturating_add(record.min);
        }
    }
    out
}

/// What was focused on `day`. The same cycle read from two lists (a list
/// copied before they met) counts once.
fn focus_day(records: &[(String, Focus)], day: Date) -> FocusDay {
    let mut seen = HashSet::new();
    let mut out = FocusDay::default();
    for (_, (_, cycle, record)) in records {
        if record.day == day && seen.insert(cycle.as_str()) {
            out.minutes = out.minutes.saturating_add(record.min);
            out.count += u32::from(record.full);
        }
    }
    out
}

/// The record already written for `cycle`, in any list.
fn recorded<'a>(lists: &'a Lists, cycle: &str) -> Option<&'a FocusRecord> {
    lists
        .focus
        .iter()
        .find(|(_, (_, c, _))| c == cycle)
        .map(|(_, (_, _, r))| r)
}

/// A refusal of the clock as the error the window shows.
fn refused(e: PomodoroError) -> CoreError {
    CoreError::Invalid(e.to_string())
}

impl Workspace {
    /// This device's clock; a missing or damaged one is a fresh clock.
    fn pomodoro_clock(&self) -> Result<Clock> {
        Ok(self
            .store
            .meta(CLOCK)?
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default())
    }

    /// When the phase running on this device's clock ends, with the phase,
    /// or `None` when no phase runs or it is paused. Only reads: nothing is
    /// settled or recorded, so the reminder clock (`docs/PLANEJADOR.md`,
    /// section 12) can tell the system the phase ended without taking that
    /// over from the window.
    pub fn pomodoro_end(&self) -> Result<Option<(Phase, i64)>> {
        Ok(self
            .pomodoro_clock()?
            .timer
            .filter(|t| t.paused_at.is_none())
            .map(|t| (t.phase, t.ends_ms())))
    }

    /// Keeps this device's clock.
    fn save_pomodoro_clock(&self, clock: &Clock) -> Result<()> {
        Ok(self.store.set_meta(CLOCK, &serde_json::to_vec(clock)?)?)
    }

    /// Writes a focus record: on its task when the task still exists in
    /// `lists` (read in the same call), loose in the home list otherwise.
    /// A cycle is written once: when `lists` already holds a record of
    /// it, that record stands and nothing is written (false). So a stop
    /// that was written is never turned into a full focus by a later
    /// retry, and a retry under another time zone keeps the first day.
    /// Writing a loose record also removes the loose records older than
    /// [`LOOSE_DAYS`] from every list: the other lists before the record
    /// is written (so a failed clean is retried with it), the home list in
    /// the same change as the record.
    fn record_focus(&mut self, lists: &Lists, focused: &Focused, offset_min: i32) -> Result<bool> {
        if recorded(lists, &focused.cycle).is_some() {
            return Ok(false);
        }
        let record = focused.record(offset_min);
        let json = serde_json::to_string(&record)?;
        let owner = focused.task.as_ref().and_then(|id| {
            lists
                .tasks
                .iter()
                .find(|(_, t)| &t.id == id)
                .map(|(list, _)| (list.clone(), id))
        });
        if let Some((list, id)) = owner {
            let key = format!("{TASK}{id}:{FOCUS}{}", focused.cycle);
            self.write_task_list(&list, &[(key, json)], &[])?;
            return Ok(true);
        }
        let home = self.home_task_list()?;
        let oldest = record.day.add_days(-LOOSE_DAYS);
        // The old loose records, by the list that holds them.
        let mut old: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (list, (task, cycle, r)) in &lists.focus {
            if task.is_none() && r.day < oldest {
                old.entry(list.as_str())
                    .or_default()
                    .push(format!("{FOCUS}{cycle}"));
            }
        }
        let removes = old.remove(home.as_str()).unwrap_or_default();
        // The other lists are cleaned first: if one of those writes fails,
        // the new record is not written yet, so the retry cleans again.
        for (list, removes) in old {
            self.write_task_list(list, &[], &removes)?;
        }
        let key = format!("{FOCUS}{}", focused.cycle);
        self.write_task_list(&home, &[(key, json)], &removes)?;
        Ok(true)
    }

    /// Runs `change` on this device's clock after settling it, records a
    /// focus that ended or was stopped, keeps the clock and returns the
    /// view. The task lists are read once, and once more only when a record
    /// was written. Everything that can fail is done before the clock is
    /// kept: a failure leaves the clock as it was, so the next call settles
    /// the same phase again (and tells the window it ended), while the
    /// record already written stands (a cycle is written once). A stop
    /// whose record was written but whose clock was not kept is closed as
    /// that record says, never left running to become a full focus.
    ///
    /// At most one record comes out of a call: a phase that ended is closed
    /// by the settling, so `change` then finds no phase to stop.
    fn with_pomodoro(
        &mut self,
        now: i64,
        offset_min: i32,
        change: impl FnOnce(&mut Clock, Settings, &Lists) -> Result<Option<Focused>>,
    ) -> Result<PomodoroView> {
        let mut lists = self.read_task_lists()?;
        let settings = lists.pomo.unwrap_or_default();
        let kept = self.pomodoro_clock()?;
        let mut clock = kept.clone();
        let stopped_before = clock
            .timer
            .as_ref()
            .and_then(|t| recorded(&lists, &t.cycle))
            .is_some_and(|r| !r.full);
        if stopped_before {
            clock.stop(now);
        }
        let finished = clock.settle(settings, now);
        let ended = finished.as_ref().and_then(|f| f.focused.clone());
        let stopped = change(&mut clock, settings, &lists)?;
        let mut wrote = false;
        for focused in ended.iter().chain(stopped.iter()) {
            wrote |= self.record_focus(&lists, focused, offset_min)?;
        }
        if wrote {
            lists = self.read_task_lists()?;
        }
        // A plain look changes nothing: only a changed clock is written.
        if clock != kept {
            self.save_pomodoro_clock(&clock)?;
        }
        let records = lists.focus;
        Ok(PomodoroView {
            settings,
            timer: clock.timer.as_ref().map(|t| TimerView {
                phase: t.phase,
                task: t.task.clone(),
                left_ms: t.left_ms(now),
                length_min: t.length_min,
                paused: t.paused_at.is_some(),
            }),
            streak: clock.streak,
            next: clock.next,
            today: focus_day(&records, Date::local(now, offset_min)),
            finished: finished.map(|f| f.phase),
        })
    }

    /// The Pomodoro as it is at `now` (milliseconds since 1970), the
    /// window's time zone `offset_min` minutes east of UTC. A phase that
    /// ended is closed first, and its focus recorded.
    pub fn pomodoro(&mut self, now: i64, offset_min: i32) -> Result<PomodoroView> {
        self.with_pomodoro(now, offset_min, |_, _, _| Ok(None))
    }

    /// Starts a phase; a focus can be linked to an open task. Refused
    /// while another phase is running or paused, and for a task that is
    /// not open (done, in the trash or not there).
    pub fn pomodoro_start(
        &mut self,
        phase: Phase,
        task: Option<String>,
        now: i64,
        offset_min: i32,
    ) -> Result<PomodoroView> {
        let task = task.filter(|_| phase == Phase::Focus);
        self.with_pomodoro(now, offset_min, |clock, settings, lists| {
            if let Some(id) = &task {
                let open = lists
                    .tasks
                    .iter()
                    .any(|(_, t)| &t.id == id && t.done_on.is_none() && t.trashed_on.is_none());
                if !open {
                    return Err(CoreError::NotFound(format!("open task {id}")));
                }
            }
            clock
                .start(phase, task, settings, new_id(), now)
                .map_err(refused)?;
            Ok(None)
        })
    }

    /// Pauses the phase running.
    pub fn pomodoro_pause(&mut self, now: i64, offset_min: i32) -> Result<PomodoroView> {
        self.with_pomodoro(now, offset_min, |clock, _, _| {
            clock.pause(now).map_err(refused)?;
            Ok(None)
        })
    }

    /// Resumes the phase paused.
    pub fn pomodoro_resume(&mut self, now: i64, offset_min: i32) -> Result<PomodoroView> {
        self.with_pomodoro(now, offset_min, |clock, _, _| {
            clock.resume(now).map_err(refused)?;
            Ok(None)
        })
    }

    /// Stops the phase before its end; a focus keeps the whole minutes
    /// already focused, as a focus that did not go all the way. With no
    /// phase on the clock, nothing changes.
    pub fn pomodoro_stop(&mut self, now: i64, offset_min: i32) -> Result<PomodoroView> {
        self.with_pomodoro(now, offset_min, |clock, _, _| Ok(clock.stop(now)))
    }

    /// Sets the Pomodoro's times, each clamped into its range; a phase
    /// already running keeps the length it started with.
    pub fn set_pomodoro_settings(&mut self, settings: Settings) -> Result<()> {
        self.set_project_key(POMO.to_owned(), serde_json::to_string(&settings.clamped())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(day: Date, min: u32, full: bool) -> FocusRecord {
        FocusRecord { day, min, full }
    }

    #[test]
    fn a_day_counts_full_focuses_and_every_minute_once_per_cycle() {
        let day = Date::from_ymd(2026, 12, 8).unwrap();
        let other = day.add_days(-1);
        let records: Vec<(String, Focus)> = vec![
            (
                "a".into(),
                (Some("t1".into()), "c1".into(), rec(day, 25, true)),
            ),
            ("a".into(), (None, "c2".into(), rec(day, 12, false))),
            // The same cycle in a second list counts once.
            (
                "b".into(),
                (Some("t1".into()), "c1".into(), rec(day, 25, true)),
            ),
            (
                "a".into(),
                (Some("t1".into()), "c3".into(), rec(other, 25, true)),
            ),
        ];
        assert_eq!(
            focus_day(&records, day),
            FocusDay {
                count: 1,
                minutes: 37
            }
        );
        let tasks = vec![Task {
            id: "t1".into(),
            title: "Ler".into(),
            ..Task::default()
        }];
        let by_task = minutes_by_task(&records, &tasks);
        // c1 read from two lists counts once: 25 + 25 (c3), not 75.
        assert_eq!(by_task.get("t1"), Some(&50));
        assert!(minutes_by_task(&records, &[]).is_empty());
    }
}
