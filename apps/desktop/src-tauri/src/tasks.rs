//! The Tasks tab for the window (phase 13, deliverable 2): the task list
//! kept in the vault (see `qn_core`'s task list) and the quick-entry
//! reader, behind commands that take the window's day and language. Like
//! the rest of the backend it has no Tauri types.
//!
//! The window passes "today" as its own calendar day: the planner reads no
//! clock, so a day is the day of whoever is typing, wherever they are.

use qn_core::planner::{Completion, Date, Lang, QuickTask, Task, quick};
use qn_core::{NewTaskPlace, TaskList, TaskMove};

use crate::backend::{Backend, CmdResult};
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
}
