//! Reminders in the vault (phase 13, deliverable 3b;
//! `docs/PLANEJADOR.md`, section 12).
//!
//! A task's reminder is one of its fields (`t:<id>:remind`), synced like
//! the rest. What is kept only on this device, in the vault's local
//! settings, is up to when the reminders were already looked at
//! (`reminders_seen`) and this device's two choices (`reminders_prefs`):
//! whether the system's notices are on, and whether they hide the task's
//! text.
//!
//! Each look fires what fell between that mark and now, and moves the mark
//! first, so opening the app after a while shows only what fell in the last
//! 24 hours. Two more local records close the gaps a single mark leaves:
//! the reminders already fired (`reminders_fired`, by task, local day and
//! minute, so a change of time zone or a clock set back never fires the
//! same one twice), and when each reminder was set on this device
//! (`reminders_armed`, so one set for a moment already past never fires,
//! even when the look that follows the save still reaches that moment).
//!
//! Analogy: a bedside alarm that only rings for what is ahead. Setting the
//! clock at 10 for an 8 o'clock meeting does not wake the house with a late
//! alarm.

use std::collections::{BTreeMap, HashSet};

use qn_planner::reminder::utc_ms;
use qn_planner::{Date, Task, Time};
use serde::{Deserialize, Serialize};

use crate::{Result, Workspace};

/// The local setting that holds up to when reminders were looked at, in
/// milliseconds since 1970.
const SEEN: &str = "reminders_seen";
/// The local setting that holds this device's choices.
const PREFS: &str = "reminders_prefs";
/// The local setting that holds the reminders already fired: the key
/// `task|day|minute` (the local moment, whatever the time zone) and the
/// moment it fell, in milliseconds since 1970.
const FIRED: &str = "reminders_fired";
/// The local setting that holds, per task, when its reminder (or the day
/// and time it counts from) was last set on this device.
const ARMED: &str = "reminders_armed";
/// How far back a look reaches when the app was closed (or the vault
/// locked): 24 hours. Older reminders are left out.
pub const CATCH_UP_MS: i64 = 24 * 60 * 60 * 1000;
/// The most moments [`Workspace::reminders_pending`] hands back, so a
/// vault with thousands of reminders keeps the list of a closed vault
/// small; the nearest ones come first.
const MAX_PENDING: usize = 512;
/// How many of the newest fired moments are kept even when older than two
/// days, besides each task's current one, so a clock that ran ahead and was
/// then set back cannot fire them again (a few kilobytes at most).
const KEEP_NEWEST: usize = 256;

/// This device's choices for the system's notices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReminderPrefs {
    /// Whether reminders (and the Pomodoro's end) show a system notice.
    pub on: bool,
    /// Whether a notice hides the task's title and project.
    pub private: bool,
}

impl Default for ReminderPrefs {
    /// On, showing the task's text, until the person chooses otherwise.
    fn default() -> Self {
        ReminderPrefs {
            on: true,
            private: false,
        }
    }
}

/// One reminder whose moment has come.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DueReminder {
    /// The task's id.
    pub task: String,
    /// The task's title.
    pub title: String,
    /// Its project, if any.
    pub project: Option<String>,
    /// The day it is marked for.
    pub due: Date,
    /// Its time, if it has one.
    pub at: Option<Time>,
    /// When the reminder fell, in milliseconds since 1970.
    pub moment_ms: i64,
}

/// What one look found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct RemindersDue {
    /// The reminders that fell since the last look, oldest first. Empty
    /// when the notices are off.
    pub due: Vec<DueReminder>,
    /// The next moment still ahead, so the caller can wake for it.
    pub next_ms: Option<i64>,
    /// This device's choices, as read in the same look.
    pub prefs: ReminderPrefs,
}

/// The mark to look from: the one kept (now on the first look), brought
/// into the last 24 hours. A mark ahead of now (the system clock went
/// back) stays where it is, so nothing fires again until the clock
/// catches up; one more than a day ahead (a clock that was set years
/// ahead and then fixed) would freeze the reminders for that long, so it
/// starts over at now.
fn look_from(kept: Option<i64>, now: i64) -> i64 {
    match kept {
        Some(mark) if mark > now.saturating_add(CATCH_UP_MS) => now,
        Some(mark) => mark.max(now.saturating_sub(CATCH_UP_MS)),
        None => now,
    }
}

/// The key of one reminder's moment: the same whatever the time zone, and a
/// new one for each day a repeating task comes back.
fn fired_key(task: &str, day: Date, minute: u32) -> String {
    format!("{task}|{day}|{minute}")
}

/// A task's reminder as the looks read it: the key of its moment (see
/// [`fired_key`]) and that moment in milliseconds since 1970, in the time
/// zone `offset_min`. None when the task has no reminder, no day, or a
/// reminder that points at no moment.
fn reminder_at(task: &Task, offset_min: i32) -> Option<(String, i64)> {
    let (Some(reminder), Some(day)) = (task.remind, task.due) else {
        return None;
    };
    let (on, minute) = reminder.moment(day, task.at)?;
    Some((
        fired_key(&task.id, on, minute),
        utc_ms(on, minute, offset_min),
    ))
}

/// Whether a reminder that fell at `moment` was set on this device only
/// after it (so it never fires). A mark ahead of `now` (the clock went back)
/// says nothing and is left out.
fn set_too_late(armed: Option<i64>, moment: i64, now: i64) -> bool {
    armed.is_some_and(|at| at <= now && at > moment)
}

/// Drops the fired moments at or before `keep_after`, but never the
/// [`KEEP_NEWEST`] newest ones, nor any in `current`: the moment each task's
/// reminder points at now. Those could still fire after a clock set back,
/// however old, and there is at most one per task, so keeping them all
/// stays small.
fn prune_fired(fired: &mut BTreeMap<String, i64>, keep_after: i64, current: &HashSet<String>) {
    if fired.len() <= KEEP_NEWEST {
        return;
    }
    let mut moments: Vec<i64> = fired.values().copied().collect();
    moments.sort_unstable_by(|a, b| b.cmp(a));
    // The oldest moment still among the newest ones; ties all stay.
    let floor = moments[KEEP_NEWEST - 1].min(keep_after.saturating_add(1));
    fired.retain(|key, at| *at >= floor || current.contains(key));
}

impl Workspace {
    /// A small JSON map kept in the local settings; missing or unreadable
    /// is empty.
    fn local_map(&self, key: &str) -> Result<BTreeMap<String, i64>> {
        Ok(self
            .store
            .meta(key)?
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default())
    }

    /// Keeps a small JSON map in the local settings.
    fn set_local_map(&self, key: &str, map: &BTreeMap<String, i64>) -> Result<()> {
        Ok(self.store.set_meta(key, &serde_json::to_vec(map)?)?)
    }

    /// Notes that a task's reminder was set (or the day or time it counts
    /// from changed) at `now`: a moment already past then never fires.
    pub(crate) fn arm_reminder(&self, task: &str, now: i64) -> Result<()> {
        let mut armed = self.local_map(ARMED)?;
        armed.insert(task.to_owned(), now);
        self.set_local_map(ARMED, &armed)
    }

    /// This device's choices; missing or unreadable ones are the defaults.
    pub fn reminder_prefs(&self) -> Result<ReminderPrefs> {
        Ok(self
            .store
            .meta(PREFS)?
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default())
    }

    /// Keeps this device's choices.
    pub fn set_reminder_prefs(&self, prefs: ReminderPrefs) -> Result<()> {
        Ok(self.store.set_meta(PREFS, &serde_json::to_vec(&prefs)?)?)
    }

    /// The mark the next look starts from (see [`look_from`]).
    fn look_mark(&self, now: i64) -> Result<i64> {
        let kept = self
            .store
            .meta(SEEN)?
            .and_then(|bytes| std::str::from_utf8(&bytes).ok()?.parse::<i64>().ok());
        Ok(look_from(kept, now))
    }

    /// The moments (milliseconds since 1970, in the time zone `offset_min`)
    /// of the reminders the next look would still fire: open tasks whose
    /// reminder falls after the look's mark and was not fired yet, without
    /// the ones set only after their moment. Sorted, one per reminder (two
    /// reminders at one moment are there twice, so a notice can count
    /// them), at most [`MAX_PENDING`] of the nearest. Empty with the
    /// notices off.
    /// Changes nothing.
    ///
    /// The vault reads this as it locks, so the app can still say "you
    /// have a reminder" at those moments while the vault is closed, holding
    /// times only, never a title. The vault's own look, once it opens
    /// again, fires them as usual with their text.
    pub fn reminders_pending(&mut self, now: i64, offset_min: i32) -> Result<Vec<i64>> {
        if !self.reminder_prefs()?.on {
            return Ok(Vec::new());
        }
        let from = self.look_mark(now)?;
        let lists = self.read_task_lists()?;
        let fired = self.local_map(FIRED)?;
        let armed = self.local_map(ARMED)?;
        let mut out: Vec<i64> = lists
            .tasks
            .iter()
            .filter(|(_, task)| task.is_open())
            .filter_map(|(_, task)| {
                let (key, moment) = reminder_at(task, offset_min)?;
                let waits = moment > from
                    && !fired.contains_key(&key)
                    && !set_too_late(armed.get(&task.id).copied(), moment, now);
                waits.then_some(moment)
            })
            .collect();
        // Two reminders at one moment stay two, so the notice counts them.
        out.sort_unstable();
        out.truncate(MAX_PENDING);
        Ok(out)
    }

    /// The reminders whose moment fell after the last look and up to `now`
    /// (milliseconds since 1970), in the time zone `offset_min` (minutes
    /// east of UTC). The mark moves to `now` (never back) before anything
    /// is returned:
    /// if keeping it fails, nothing is returned and the next look tries
    /// again. On the first look in a vault the mark starts at `now`. With
    /// the notices off, the mark still moves, so turning them back on does
    /// not pour out what passed.
    pub fn reminders_due(&mut self, now: i64, offset_min: i32) -> Result<RemindersDue> {
        let from = self.look_mark(now)?;
        let prefs = self.reminder_prefs()?;
        let lists = self.read_task_lists()?;
        let mut fired = self.local_map(FIRED)?;
        let mut armed = self.local_map(ARMED)?;
        let fired_before = fired.clone();
        let armed_before = armed.clone();
        let mut due = Vec::new();
        let mut next_ms: Option<i64> = None;
        // The moment each task's reminder points at now, open or not (a done
        // task can be reopened): its fired mark is never pruned.
        let mut current = HashSet::new();
        for (_, task) in &lists.tasks {
            let Some((key, moment)) = reminder_at(task, offset_min) else {
                continue;
            };
            current.insert(key.clone());
            // Read by `reminder_at` already; a done task fires nothing.
            let (Some(day), true) = (task.due, task.is_open()) else {
                continue;
            };
            if moment > now {
                next_ms = Some(next_ms.map_or(moment, |n| n.min(moment)));
            } else if moment > from
                && !fired.contains_key(&key)
                && !set_too_late(armed.get(&task.id).copied(), moment, now)
            {
                // Recorded as fired even with the notices off, so turning
                // them back on does not pour it out.
                fired.insert(key, moment);
                if !prefs.on {
                    continue;
                }
                due.push(DueReminder {
                    task: task.id.clone(),
                    title: task.title.clone(),
                    project: task.project.clone(),
                    due: day,
                    at: task.at,
                    moment_ms: moment,
                });
            }
        }
        due.sort_by(|a, b| a.moment_ms.cmp(&b.moment_ms).then(a.task.cmp(&b.task)));
        // Fired moments older than two days can no longer come back (a look
        // reaches one day back), except after a clock that ran ahead is set
        // back, so the newest ones and every task's current one stay anyway;
        // tasks gone need no mark.
        prune_fired(&mut fired, now.saturating_sub(2 * CATCH_UP_MS), &current);
        let ids: HashSet<&str> = lists.tasks.iter().map(|(_, t)| t.id.as_str()).collect();
        armed.retain(|id, _| ids.contains(id.as_str()));
        // The mark first: if keeping it fails, nothing was kept and the next
        // look sees the same reminders again.
        self.store
            .set_meta(SEEN, from.max(now).to_string().as_bytes())?;
        if fired != fired_before {
            self.set_local_map(FIRED, &fired)?;
        }
        if armed != armed_before {
            self.set_local_map(ARMED, &armed)?;
        }
        Ok(RemindersDue {
            due,
            next_ms,
            prefs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_stays_within_the_last_day_and_never_passes_now() {
        let now = 10 * CATCH_UP_MS;
        assert_eq!(look_from(None, now), now);
        assert_eq!(look_from(Some(now - 1000), now), now - 1000);
        assert_eq!(look_from(Some(0), now), now - CATCH_UP_MS);
        // A clock that went back keeps the mark ahead, firing nothing.
        assert_eq!(look_from(Some(now + 5000), now), now + 5000);
        // More than a day ahead starts over.
        assert_eq!(look_from(Some(now + CATCH_UP_MS + 1), now), now);
    }

    #[test]
    fn a_reminder_set_after_its_moment_is_too_late_unless_the_mark_is_ahead() {
        assert!(set_too_late(Some(100), 50, 200));
        assert!(!set_too_late(Some(40), 50, 200));
        assert!(!set_too_late(None, 50, 200));
        // Set "later than now" (the clock went back since): says nothing.
        assert!(!set_too_late(Some(300), 50, 200));
    }

    #[test]
    fn pruning_keeps_the_recent_moments_and_the_newest_old_ones() {
        let mut fired: BTreeMap<String, i64> = (0..300i64).map(|i| (format!("t{i}"), i)).collect();
        // Everything is "old" (before 1000): only the 256 newest stay.
        let none = HashSet::new();
        prune_fired(&mut fired, 1000, &none);
        assert_eq!(fired.len(), KEEP_NEWEST);
        assert!(fired.contains_key("t299") && fired.contains_key("t44"));
        assert!(!fired.contains_key("t43"));
        // A task's current moment stays, however old.
        let mut fired: BTreeMap<String, i64> = (0..300i64).map(|i| (format!("t{i}"), i)).collect();
        prune_fired(&mut fired, 1000, &HashSet::from(["t0".to_owned()]));
        assert_eq!(fired.len(), KEEP_NEWEST + 1);
        assert!(fired.contains_key("t0") && !fired.contains_key("t1"));
        // With a recent window wider than the newest ones, all recent stay.
        let mut fired: BTreeMap<String, i64> = (0..300i64).map(|i| (format!("t{i}"), i)).collect();
        prune_fired(&mut fired, 9, &none);
        assert_eq!(fired.len(), 290);
        // A small map is left alone.
        let mut few = BTreeMap::from([("a".to_owned(), 1)]);
        prune_fired(&mut few, 1000, &none);
        assert_eq!(few.len(), 1);
    }
}
