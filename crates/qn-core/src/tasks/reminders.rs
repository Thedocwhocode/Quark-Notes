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
//! first, so a reminder set for a moment already past never fires, a
//! notice is never shown twice, and opening the app after a while shows
//! only what fell in the last 24 hours.
//!
//! Analogy: a bedside alarm that only rings for what is ahead. Setting the
//! clock at 10 for an 8 o'clock meeting does not wake the house with a late
//! alarm.

use qn_planner::reminder::utc_ms;
use qn_planner::{Date, Time};
use serde::{Deserialize, Serialize};

use crate::{Result, Workspace};

/// The local setting that holds up to when reminders were looked at, in
/// milliseconds since 1970.
const SEEN: &str = "reminders_seen";
/// The local setting that holds this device's choices.
const PREFS: &str = "reminders_prefs";
/// How far back a look reaches when the app was closed (or the vault
/// locked): 24 hours. Older reminders are left out.
pub const CATCH_UP_MS: i64 = 24 * 60 * 60 * 1000;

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

impl Workspace {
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

    /// The reminders whose moment fell after the last look and up to `now`
    /// (milliseconds since 1970), in the time zone `offset_min` (minutes
    /// east of UTC). The mark moves to `now` (never back) before anything
    /// is returned:
    /// if keeping it fails, nothing is returned and the next look tries
    /// again. On the first look in a vault the mark starts at `now`. With
    /// the notices off, the mark still moves, so turning them back on does
    /// not pour out what passed.
    pub fn reminders_due(&mut self, now: i64, offset_min: i32) -> Result<RemindersDue> {
        let kept = self
            .store
            .meta(SEEN)?
            .and_then(|bytes| std::str::from_utf8(&bytes).ok()?.parse::<i64>().ok());
        let from = look_from(kept, now);
        let prefs = self.reminder_prefs()?;
        let lists = self.read_task_lists()?;
        let mut due = Vec::new();
        let mut next_ms: Option<i64> = None;
        for (_, task) in &lists.tasks {
            let (Some(reminder), Some(day)) = (task.remind, task.due) else {
                continue;
            };
            if !task.is_open() {
                continue;
            }
            let Some((on, minute)) = reminder.moment(day, task.at) else {
                continue;
            };
            let moment = utc_ms(on, minute, offset_min);
            if moment > now {
                next_ms = Some(next_ms.map_or(moment, |n| n.min(moment)));
            } else if moment > from && prefs.on {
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
        self.store
            .set_meta(SEEN, from.max(now).to_string().as_bytes())?;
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
}
