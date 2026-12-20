//! The Tasks tab for the window (phase 13, deliverable 2): the task list
//! kept in the vault (see `qn_core`'s task list) and the quick-entry
//! reader, behind commands that take the window's day and language. Like
//! the rest of the backend it has no Tauri types.
//!
//! The window passes "today" as its own calendar day: the planner reads no
//! clock, so a day is the day of whoever is typing, wherever they are.
//!
//! The Pomodoro (deliverable 4) is the one place the system clock is read:
//! here, at each call, so the window's clock never decides how much was
//! focused. The window only passes its time zone, for the day a focus
//! lands on.

use qn_core::planner::pomodoro::{Phase, Settings};
use qn_core::planner::{Completion, Date, Lang, QuickTask, Task, quick};
use qn_core::{NewTaskPlace, NoteTasksAdded, PomodoroView, TaskList, TaskMove, now_ms};

use crate::backend::{Backend, CmdResult, user_error};
use crate::msg::Msg;

/// The window's calendar day ("2026-12-07"), or a message naming it.
fn day(today: &str) -> CmdResult<Date> {
    today
        .parse()
        .map_err(|_| Msg::new("invalid_input").with("detail", format!("day {today}")))
}

impl Backend {
    /// What a quick-entry line means, read as it is typed. Nothing is kept.
    pub fn tasks_parse(&self, line: &str, today: &str, lang: &str) -> CmdResult<QuickTask> {
        Ok(quick::parse(line, day(today)?, Lang::from_tag(lang)))
    }

    /// Every task and project, in list order; the trash older than 30 days
    /// is emptied first.
    pub fn tasks_list(&self, today: &str) -> CmdResult<TaskList> {
        let today = day(today)?;
        self.change(|ws| ws.tasks(today))
    }

    /// Adds a task from a quick-entry line, in `place` when the line does
    /// not say otherwise.
    pub fn tasks_add(
        &self,
        line: &str,
        today: &str,
        lang: &str,
        place: NewTaskPlace,
    ) -> CmdResult<Task> {
        let today = day(today)?;
        self.change(|ws| ws.add_task(line, today, Lang::from_tag(lang), place))
    }

    /// Turns the open boxes of `text` (the note on screen, or an
    /// "Assistente" task list) into tasks linked to note `note`; boxes the
    /// note already has as tasks are skipped.
    ///
    /// Refused for a guarded note (`tasks_note_sensitive`), drawer open or
    /// not (phase 20, 8b2b3): the Tasks tab, its reminders and the other
    /// devices show a task's title with no drawer, so a box's words would
    /// leave the note's guard. Checked under the same hold of the vault as
    /// the write, so a mark set meanwhile cannot slip past.
    pub fn tasks_from_note(
        &self,
        note: &str,
        text: &str,
        today: &str,
        lang: &str,
    ) -> CmdResult<NoteTasksAdded> {
        let today = day(today)?;
        let made = {
            let mut guard = self.lock_ws();
            let ws = guard.as_mut().ok_or_else(crate::backend::locked)?;
            if ws.note_guarded(note).map_err(user_error)? {
                return Err(Msg::new("tasks_note_sensitive"));
            }
            ws.add_note_tasks(note, text, today, Lang::from_tag(lang))
                .map_err(user_error)
        };
        self.poke();
        made
    }

    /// Saves a task as edited in the tab: `shown` is the task as the editor
    /// opened it, so only what was changed there is written.
    pub fn tasks_update(&self, shown: Task, edited: Task) -> CmdResult<Task> {
        self.change(|ws| ws.update_task(shown, edited))
    }

    /// Completes a task; a repeating one gets its next date instead.
    pub fn tasks_complete(&self, id: &str, today: &str) -> CmdResult<Completion> {
        let today = day(today)?;
        self.change(|ws| ws.complete_task(id, today))
    }

    /// Takes back a task's completion.
    pub fn tasks_reopen(&self, id: &str) -> CmdResult<()> {
        self.change(|ws| ws.reopen_task(id))
    }

    /// Puts a task and its subtasks in the trash.
    pub fn tasks_trash(&self, id: &str, today: &str) -> CmdResult<()> {
        let today = day(today)?;
        self.change(|ws| ws.trash_task(id, today))
    }

    /// Takes a task, and the subtasks that went with it, out of the trash.
    pub fn tasks_restore(&self, id: &str) -> CmdResult<()> {
        self.change(|ws| ws.restore_task(id))
    }

    /// Deletes a task in the trash for good, with its subtasks.
    pub fn tasks_purge(&self, id: &str) -> CmdResult<()> {
        self.change(|ws| ws.purge_task(id))
    }

    /// Moves a dragged task (and, on a board, to another column).
    pub fn tasks_move(&self, id: &str, to: TaskMove) -> CmdResult<Task> {
        self.change(|ws| ws.move_task(id, to))
    }

    /// Shows a project as a board or a list.
    pub fn tasks_set_view(&self, path: &str, board: bool) -> CmdResult<()> {
        self.change(|ws| ws.set_project_view(path, board))
    }

    /// Sets a project's board columns.
    pub fn tasks_set_columns(&self, path: &str, columns: &[String]) -> CmdResult<()> {
        self.change(|ws| ws.set_project_columns(path, columns))
    }

    /// Sets the planned hours of the day the Today tab plans against.
    pub fn tasks_set_day(&self, day: qn_core::DayHours) -> CmdResult<()> {
        self.change(|ws| ws.set_day_hours(day))
    }

    /// The Pomodoro now; a phase that ended is closed and its focus
    /// recorded. `offset_min` is the window's time zone, minutes east of
    /// UTC.
    pub fn pomodoro(&self, offset_min: i32) -> CmdResult<PomodoroView> {
        self.settle(|ws| ws.pomodoro(now_ms(), offset_min))
    }

    /// Starts a phase, a focus optionally on an open task.
    pub fn pomodoro_start(
        &self,
        phase: Phase,
        task: Option<String>,
        offset_min: i32,
    ) -> CmdResult<PomodoroView> {
        self.settle(|ws| ws.pomodoro_start(phase, task, now_ms(), offset_min))
    }

    /// Pauses the phase running.
    pub fn pomodoro_pause(&self, offset_min: i32) -> CmdResult<PomodoroView> {
        self.settle(|ws| ws.pomodoro_pause(now_ms(), offset_min))
    }

    /// Resumes the phase paused.
    pub fn pomodoro_resume(&self, offset_min: i32) -> CmdResult<PomodoroView> {
        self.settle(|ws| ws.pomodoro_resume(now_ms(), offset_min))
    }

    /// Stops the phase; a focus keeps the whole minutes already focused.
    pub fn pomodoro_stop(&self, offset_min: i32) -> CmdResult<PomodoroView> {
        self.settle(|ws| ws.pomodoro_stop(now_ms(), offset_min))
    }

    /// Runs a Pomodoro call on the vault and passes its view on, first
    /// showing a system notice for a phase that ended in that call (see
    /// `notices.rs`). Whoever closes the phase, the window or the notices'
    /// thread, the notice comes once, and not at all when that end was
    /// already told while the vault was closed.
    fn settle(
        &self,
        f: impl FnOnce(&mut qn_core::Workspace) -> qn_core::Result<PomodoroView>,
    ) -> CmdResult<PomodoroView> {
        let told = self.pomodoro_end_told();
        let view = self.change(f);
        if !told && let Ok(v) = &view {
            self.after_pomodoro(v);
        }
        view
    }

    /// Sets the Pomodoro's times (each clamped into its range).
    pub fn pomodoro_set(&self, settings: Settings) -> CmdResult<()> {
        self.change(|ws| ws.set_pomodoro_settings(settings))
    }
}
