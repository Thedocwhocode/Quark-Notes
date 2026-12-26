//! The task list (phase 13, deliverable 2): tasks kept in the vault and
//! synced encrypted like any note (`docs/PLANEJADOR.md`, sections 6 and 7).
//!
//! All of an account's tasks live in a document of kind
//! [`NoteKind::Tasks`], never listed with the notes, searched or shared.
//! Each field of each task is one value of the document's element map,
//! keyed `t:<id>:<field>`, so two devices that change different fields of
//! the same task keep both changes. Saving writes only the fields that
//! changed and removes the ones that became empty; a field this version
//! does not know (written by a newer one) is never touched.
//!
//! Analogy: a card file instead of a notebook page. Each field is its own
//! card, so two people filing at once only clash when they rewrite the
//! very same card.
//!
//! Two devices that make their list before they meet each keep theirs:
//! reading joins every list, each task is written back to the list that
//! holds it, and new tasks go to the list with the lowest id, the same on
//! every device.
//!
//! A task deleted for good leaves a tombstone (`t:<id>:gone`), so an edit
//! made elsewhere at the same time cannot bring half of it back. Projects
//! come from the tasks' project paths; a project's way of being shown
//! (`p:view:<path>`) and its board columns (`p:cols:<path>`) are values of
//! their own, and so are the hours of the day planned in the Today tab
//! (`p:day`, section 9) and the Pomodoro's times (`p:pomo`, section 10).
//! Each finished focus is a record of its own: `t:<id>:f:<cycle>` on the
//! task it was linked to, or `f:<cycle>` when it had none (see
//! [`pomodoro`]).
//!
//! A task's reminder is one more field (`t:<id>:remind`); what fires it,
//! and the mark of what was already shown, stay on the device (see
//! [`reminders`]).
//!
//! The spaced review of PDF marks keeps its cards (`r:card:<mark>`) and
//! answers (`r:log:<id>`) here too, being personal like the tasks (see
//! [`review`]); the task reader leaves those elements alone.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use qn_planner::pomodoro::{FocusRecord, Settings};
use qn_planner::{Completion, Date, Lang, QuickTask, Task, Time, quick, rank};
use qn_store::NoteKind;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{CoreError, Result, Workspace, new_id};

mod pomodoro;
mod reminders;
mod review;
pub use pomodoro::{FocusDay, PomodoroView, TimerView};
pub use reminders::{CATCH_UP_MS, DueReminder, ReminderPrefs, RemindersDue};
pub use review::{
    MAX_REVIEW_CARDS, MAX_REVIEW_QUEUE, MIN_FIT_ANSWERS, ReviewCard, ReviewQueue, ReviewTraining,
    ReviewWeights,
};

/// Prefix of a task's field keys: `t:<id>:<field>`.
const TASK: &str = "t:";
/// The field that marks a task deleted for good.
const GONE: &str = "gone";
/// Prefix of a project's view key: `p:view:<path>`, "list" or "board".
const VIEW: &str = "p:view:";
/// Prefix of a project's board columns key: `p:cols:<path>`.
const COLUMNS: &str = "p:cols:";
/// Key of the planned hours of the day: `p:day`, `{"start": .., "end": ..}`.
const DAY: &str = "p:day";
/// Key of the Pomodoro's times: `p:pomo` (section 10).
const POMO: &str = "p:pomo";
/// Prefix of a focus record: `f:<cycle>` alone, or after a task's prefix
/// (`t:<id>:f:<cycle>`) when the focus was linked to it.
const FOCUS: &str = "f:";

/// Longest title, in characters.
pub const MAX_TASK_TITLE: usize = 500;
/// Longest note, in characters.
pub const MAX_TASK_NOTE: usize = 20_000;
/// Most labels on one task.
pub const MAX_TASK_LABELS: usize = 30;
/// Longest project path, label or column name, in characters.
pub const MAX_TASK_NAME: usize = 200;
/// Most columns on one project's board.
pub const MAX_BOARD_COLUMNS: usize = 20;
/// Longest note id a task may link to, in characters (a UUID has 36).
const MAX_LINK: usize = 64;

/// How one project is shown.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectView {
    /// The project's path, sub-projects after a slash ("Tese/Cap2").
    pub path: String,
    /// Shown as a board (true) or a list (false, the default).
    pub board: bool,
    /// The board's named columns, in order. The board always adds a first
    /// column for tasks without one and a last "Done" column.
    pub columns: Vec<String>,
}

/// The hours of the day the Today tab plans against (section 9): the bar
/// shows the time booked on the grid out of these. Kept in the list, so
/// every device plans against the same day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayHours {
    /// When the planned day starts.
    pub start: Time,
    /// When it ends; always after `start`.
    pub end: Time,
}

impl Default for DayHours {
    /// 09:00 to 17:00, eight hours, until the person sets their own.
    fn default() -> Self {
        DayHours {
            start: Time::from_hm(9, 0).expect("a valid time"),
            end: Time::from_hm(17, 0).expect("a valid time"),
        }
    }
}

/// What the Tasks and Today tabs show: every task, in order, every project
/// and the planned hours of the day.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct TaskList {
    /// Every task kept (open, done and in the trash), in list order.
    pub tasks: Vec<Task>,
    /// Every project: those the tasks name, their parents, and those with
    /// a view of their own, sorted by path.
    pub projects: Vec<ProjectView>,
    /// The planned hours of the day (the default until set).
    pub day: DayHours,
    /// Minutes focused in the Pomodoro, by task id: a task's time spent is
    /// its own `spent_min` plus these (section 10). Tasks without a focus
    /// are left out.
    pub focus_min: BTreeMap<String, u32>,
}

/// Where a new task goes when the quick-entry line does not say.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct NewTaskPlace {
    /// The project being shown, used when the line names none.
    pub project: Option<String>,
    /// The task it is a subtask of.
    pub parent: Option<String>,
    /// The board column it was typed into.
    pub column: Option<String>,
    /// The note it was typed under (the note's own task panel): the new
    /// task is linked to it.
    pub note: Option<String>,
}

/// What [`Workspace::add_note_tasks`] did with a text's open boxes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct NoteTasksAdded {
    /// The tasks made, in the order of the page.
    pub added: Vec<Task>,
    /// Boxes left out because the note already has a task with that title
    /// (open or done), or because the line has no title of its own or one
    /// too long to keep.
    pub skipped: usize,
    /// New boxes past [`qn_planner::checklist::MAX_ITEMS`], left for the
    /// next press (boxes already tasks do not count toward the cap).
    pub over: usize,
}

/// Where a dragged task lands.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct TaskMove {
    /// The task it now follows, if any.
    pub after: Option<String>,
    /// The task it now precedes, if any.
    pub before: Option<String>,
    /// Whether it changes board column.
    pub set_column: bool,
    /// The new column (`None`: the first one), when `set_column`.
    pub column: Option<String>,
}

/// The keys to write (with their values) and the keys to remove in one list.
type Edits = (Vec<(String, String)>, Vec<String>);

/// One task to save: the list it lives in, how it was (none when new) and
/// how it is now.
type Change = (String, Option<Task>, Task);

/// One focus record read: the task it was linked to (none for a loose
/// one), its cycle and the record.
type Focus = (Option<String>, String, FocusRecord);

/// What the lists hold, read: each task with the list it lives in.
#[derive(Default)]
struct Lists {
    /// `(list id, task)`, in no particular order.
    tasks: Vec<(String, Task)>,
    /// Project path → shown as a board.
    views: BTreeMap<String, bool>,
    /// Project path → board columns.
    columns: BTreeMap<String, Vec<String>>,
    /// The planned hours of the day, when set.
    day: Option<DayHours>,
    /// The Pomodoro's times, when set.
    pomo: Option<Settings>,
    /// Every focus record, each with the list it lives in.
    focus: Vec<(String, Focus)>,
}

/// What one list document holds, read from its element map.
#[derive(Default)]
struct Read {
    /// Its tasks, those deleted for good and those without a title left out.
    tasks: Vec<Task>,
    /// Project path → shown as a board.
    views: BTreeMap<String, bool>,
    /// Project path → board columns.
    columns: BTreeMap<String, Vec<String>>,
    /// The planned hours of the day, when set (and readable).
    day: Option<DayHours>,
    /// The Pomodoro's times, when set (and readable), already clamped.
    pomo: Option<Settings>,
    /// Its focus records; those of a task deleted for good are left out.
    focus: Vec<Focus>,
}

/// Reads one list document's elements. A field that does not read (from a
/// newer version, or damaged) is left out instead of hiding its task.
fn read_elements(elements: &[(String, String)]) -> Read {
    let mut fields: BTreeMap<&str, Map<String, Value>> = BTreeMap::new();
    let mut gone: BTreeSet<&str> = BTreeSet::new();
    let mut out = Read::default();
    for (key, json) in elements {
        if let Some(rest) = key.strip_prefix(TASK) {
            let Some((id, field)) = rest.split_once(':') else {
                continue;
            };
            if id.is_empty() || field.is_empty() || field == "id" {
                continue;
            }
            if field == GONE {
                gone.insert(id);
            } else if let Some(cycle) = field.strip_prefix(FOCUS) {
                // A focus record rides on the task's prefix, so deleting
                // the task for good takes it along; it is not a field.
                if let Some(record) = focus_record(cycle, json) {
                    out.focus
                        .push((Some(id.to_owned()), cycle.to_owned(), record));
                }
            } else if let Ok(value) = serde_json::from_str::<Value>(json) {
                fields
                    .entry(id)
                    .or_default()
                    .insert(field.to_owned(), value);
            }
        } else if let Some(path) = key.strip_prefix(VIEW) {
            if let Ok(view) = serde_json::from_str::<String>(json)
                && let Some(path) = tidy_path(path)
            {
                out.views.insert(path, view == "board");
            }
        } else if let Some(path) = key.strip_prefix(COLUMNS)
            && let Ok(columns) = serde_json::from_str::<Vec<String>>(json)
            && let Some(path) = tidy_path(path)
        {
            out.columns.insert(path, columns);
        } else if key == DAY
            && let Ok(day) = serde_json::from_str::<DayHours>(json)
            && day.start < day.end
        {
            out.day = Some(day);
        } else if key == POMO
            && let Ok(pomo) = serde_json::from_str::<Settings>(json)
        {
            out.pomo = Some(pomo.clamped());
        } else if let Some(cycle) = key.strip_prefix(FOCUS)
            && let Some(record) = focus_record(cycle, json)
        {
            out.focus.push((None, cycle.to_owned(), record));
        }
    }
    out.focus
        .retain(|(task, _, _)| task.as_deref().is_none_or(|id| !gone.contains(id)));
    for (id, map) in fields {
        if gone.contains(id) {
            continue;
        }
        if let Some(mut task) = task_from_fields(id, map) {
            // A path from another device is tidied as this one would have
            // saved it, so "/Tese" does not show as a project without a name.
            task.project = task.project.as_deref().and_then(tidy_path);
            out.tasks.push(task);
        }
    }
    out
}

/// A focus record read from its key's cycle and its JSON, or `None` when
/// either is empty or does not read.
fn focus_record(cycle: &str, json: &str) -> Option<FocusRecord> {
    if cycle.is_empty() {
        return None;
    }
    serde_json::from_str(json).ok()
}

/// Builds a task from its fields, or `None` without a readable title (half
/// of a task, left by an edit that crossed its deletion).
fn task_from_fields(id: &str, map: Map<String, Value>) -> Option<Task> {
    let title = map.get("title").filter(|t| t.is_string())?.clone();
    let mut whole = map.clone();
    whole.insert("id".into(), Value::String(id.to_owned()));
    if let Ok(task) = serde_json::from_value::<Task>(Value::Object(whole)) {
        return Some(task);
    }
    // Some field does not read: keep each field that reads on its own.
    let mut kept = Map::new();
    kept.insert("id".into(), Value::String(id.to_owned()));
    kept.insert("title".into(), title);
    for (field, value) in map {
        let mut trial = kept.clone();
        trial.insert(field.clone(), value.clone());
        if serde_json::from_value::<Task>(Value::Object(trial)).is_ok() {
            kept.insert(field, value);
        }
    }
    serde_json::from_value(Value::Object(kept)).ok()
}

/// A task's fields as element-map entries (key → JSON), the id left out
/// since it is in every key.
fn task_fields(task: &Task) -> Result<BTreeMap<String, String>> {
    let Value::Object(map) = serde_json::to_value(task)? else {
        return Err(CoreError::Invalid("a task must be an object".into()));
    };
    Ok(map
        .into_iter()
        .filter(|(field, _)| field != "id")
        .map(|(field, value)| (format!("{TASK}{}:{field}", task.id), value.to_string()))
        .collect())
}

/// What saving `new` over `old` writes: the fields that changed or are new,
/// and the fields that became empty.
fn task_diff(old: Option<&Task>, new: &Task) -> Result<Edits> {
    let before = old.map(task_fields).transpose()?.unwrap_or_default();
    let after = task_fields(new)?;
    let puts = after
        .iter()
        .filter(|(key, value)| before.get(*key) != Some(*value))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let removes = before
        .keys()
        .filter(|key| !after.contains_key(*key))
        .cloned()
        .collect();
    Ok((puts, removes))
}

/// A name (label, column) trimmed, or an error when too long; empty
/// becomes `None`.
fn clean_name(name: &str, what: &str) -> Result<Option<String>> {
    let name = name.trim();
    if name.chars().count() > MAX_TASK_NAME {
        return Err(CoreError::Invalid(format!(
            "a {what} holds at most {MAX_TASK_NAME} characters"
        )));
    }
    Ok((!name.is_empty()).then(|| name.to_owned()))
}

/// A project path tidied: each part trimmed, empty parts dropped; `None`
/// when nothing is left.
fn tidy_path(path: &str) -> Option<String> {
    let parts: Vec<&str> = path
        .split('/')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// A project path tidied, or an error when too long.
fn clean_project(path: &str) -> Result<Option<String>> {
    clean_name(&tidy_path(path).unwrap_or_default(), "project")
}

/// A linked note's id trimmed, or an error when it cannot be one (too long,
/// or with characters a note id never has); empty becomes `None`.
fn clean_link(link: &str) -> Result<Option<String>> {
    let link = link.trim();
    if link.chars().count() > MAX_LINK
        || !link.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(CoreError::Invalid(
            "a task links to a note by its id".into(),
        ));
    }
    Ok((!link.is_empty()).then(|| link.to_owned()))
}

/// A task checked and tidied before it is saved: a title, names within
/// their limits, no empty note, labels without repeats and a valid rank.
fn clean_task(mut task: Task) -> Result<Task> {
    task.title = task.title.trim().to_owned();
    if task.title.is_empty() {
        return Err(CoreError::Invalid("a task needs a title".into()));
    }
    if task.title.chars().count() > MAX_TASK_TITLE {
        return Err(CoreError::Invalid(format!(
            "a task's title holds at most {MAX_TASK_TITLE} characters"
        )));
    }
    if let Some(note) = task.note.take() {
        if note.chars().count() > MAX_TASK_NOTE {
            return Err(CoreError::Invalid(format!(
                "a task's note holds at most {MAX_TASK_NOTE} characters"
            )));
        }
        task.note = (!note.trim().is_empty()).then_some(note);
    }
    let mut labels = Vec::new();
    for label in &task.labels {
        let label = clean_name(label.trim_start_matches('@'), "label")?;
        if let Some(label) = label
            && !labels.contains(&label)
        {
            labels.push(label);
        }
    }
    if labels.len() > MAX_TASK_LABELS {
        return Err(CoreError::Invalid(format!(
            "a task holds at most {MAX_TASK_LABELS} labels"
        )));
    }
    task.labels = labels;
    task.project = match task.project.take() {
        Some(p) => clean_project(&p)?,
        None => None,
    };
    task.column = match task.column.take() {
        Some(c) => clean_name(&c, "column")?,
        None => None,
    };
    task.rank = task.rank.filter(|r| rank::is_valid(r));
    task.link = match task.link.take() {
        Some(link) => clean_link(&link)?,
        None => None,
    };
    if task.parent.as_deref() == Some(task.id.as_str()) {
        return Err(CoreError::Invalid(
            "a task cannot be its own subtask".into(),
        ));
    }
    Ok(task)
}

/// The order of the list: by rank, tasks without a valid one last, ties
/// (two devices that gave the same rank) by id.
fn list_order(a: &Task, b: &Task) -> std::cmp::Ordering {
    let key = |t: &Task| {
        let rank = t.rank.as_deref().filter(|r| rank::is_valid(r));
        (rank.is_none(), rank.map(str::to_owned), t.id.clone())
    };
    key(a).cmp(&key(b))
}

/// `id` and every task below it (subtasks, theirs, and so on), `id` first.
/// A loop of parents (from a damaged list) stops at the first repeat.
/// The children are indexed once, so a large subtree costs one pass.
fn with_descendants(tasks: &[(String, Task)], id: &str) -> Vec<String> {
    let mut kids: HashMap<&str, Vec<&str>> = HashMap::new();
    for (_, t) in tasks {
        if let Some(parent) = t.parent.as_deref() {
            kids.entry(parent).or_default().push(&t.id);
        }
    }
    let mut out = vec![id.to_owned()];
    let mut seen: HashSet<String> = out.iter().cloned().collect();
    let mut i = 0;
    while i < out.len() {
        let below = kids.get(out[i].as_str()).cloned().unwrap_or_default();
        for kid in below {
            if seen.insert(kid.to_owned()) {
                out.push(kid.to_owned());
            }
        }
        i += 1;
    }
    out
}

/// Every project path and its parents ("Tese/Cap2" also gives "Tese").
fn with_parents(path: &str) -> impl Iterator<Item = String> + '_ {
    path.match_indices('/')
        .map(|(i, _)| path[..i].to_owned())
        .chain(std::iter::once(path.to_owned()))
}

impl Workspace {
    /// The task lists this account keeps, lowest id first. A list the
    /// manifest does not list is a leftover, not a list.
    fn task_list_ids(&self) -> Result<Vec<String>> {
        let mut ids: Vec<String> = self
            .store
            .notes_of_kind(NoteKind::Tasks)?
            .into_iter()
            .map(|r| r.id)
            .filter(|id| self.manifest.has_note(id))
            .collect();
        ids.sort();
        Ok(ids)
    }

    /// The list new tasks and project views go to: the one with the lowest
    /// id, made (and listed in the manifest, before any task is written to
    /// it) when there is none yet.
    fn home_task_list(&mut self) -> Result<String> {
        match self.task_list_ids()?.into_iter().next() {
            Some(id) => Ok(id),
            None => Ok(self.create_note(None, NoteKind::Tasks)?.id),
        }
    }

    /// Reads every list. The first list to name a task or a project's view
    /// wins, so the home list's say is the one shown.
    fn read_task_lists(&mut self) -> Result<Lists> {
        let mut out = Lists::default();
        let mut seen: HashSet<String> = HashSet::new();
        for list in self.task_list_ids()? {
            let read = read_elements(&self.doc(&list)?.canvas_elements());
            for task in read.tasks {
                if seen.insert(task.id.clone()) {
                    out.tasks.push((list.clone(), task));
                }
            }
            for (path, board) in read.views {
                out.views.entry(path).or_insert(board);
            }
            for (path, columns) in read.columns {
                out.columns.entry(path).or_insert(columns);
            }
            out.day = out.day.or(read.day);
            out.pomo = out.pomo.or(read.pomo);
            out.focus
                .extend(read.focus.into_iter().map(|f| (list.clone(), f)));
        }
        Ok(out)
    }

    /// Writes element changes to one list as one stored change. The change
    /// counts as saved once it is stored: the title, excerpt and tidying
    /// after it are best effort, so a caller never repeats (and doubles) a
    /// change that was kept. On a failure before that, the list is dropped
    /// from memory, so the next read comes from what was kept and not from
    /// the change that was not.
    fn write_task_list(
        &mut self,
        list: &str,
        puts: &[(String, String)],
        removes: &[String],
    ) -> Result<()> {
        if puts.is_empty() && removes.is_empty() {
            return Ok(());
        }
        let stored = self.store_task_list(list, puts, removes);
        match stored {
            Ok(true) => self.after_stored_change(list),
            Ok(false) => {}
            Err(_) => {
                self.docs.remove(list);
            }
        }
        stored.map(|_| ())
    }

    /// The part of [`Self::write_task_list`] that can fail: checks, merges
    /// and stores. Returns whether there was anything to store.
    fn store_task_list(
        &mut self,
        list: &str,
        puts: &[(String, String)],
        removes: &[String],
    ) -> Result<bool> {
        self.ensure_writable(list)?;
        for (_, json) in puts {
            serde_json::from_str::<serde_json::Value>(json)?;
        }
        let update = self.doc(list)?.canvas_apply(puts, removes)?;
        Ok(self.store_change_kept(list, update)?.is_some())
    }

    /// Saves changed tasks, `(list, as read, as now)`, one stored change
    /// per list. The list of the last change is written last: callers put
    /// there the change that makes the rest count (a new task, the parent
    /// of a restore), so a failure halfway leaves something a retry
    /// finishes, never a task made twice or half a restore it cannot see.
    fn save_tasks(&mut self, changes: &[Change]) -> Result<()> {
        let mut by_list: BTreeMap<&str, Edits> = BTreeMap::new();
        for (list, old, new) in changes {
            let (puts, removes) = task_diff(old.as_ref(), new)?;
            let entry = by_list.entry(list.as_str()).or_default();
            entry.0.extend(puts);
            entry.1.extend(removes);
        }
        let last = changes.last().map(|(list, _, _)| list.as_str());
        for (list, (puts, removes)) in last_written_last(by_list, last) {
            self.write_task_list(list, &puts, &removes)?;
        }
        Ok(())
    }

    /// Changes one task with `change` and saves what changed.
    fn change_task<R>(&mut self, id: &str, change: impl FnOnce(&mut Task) -> R) -> Result<R> {
        let lists = self.read_task_lists()?;
        let (list, old) = find_task(&lists, id)?;
        let mut new = old.clone();
        let out = change(&mut new);
        self.save_tasks(&[(list, Some(old), new)])?;
        Ok(out)
    }

    /// Deletes tasks for good: every field goes and a tombstone stays. The
    /// list of the last id is written last (see `save_tasks`): a purge cut
    /// short keeps the top task, and doing it again erases what is left.
    fn erase_tasks(&mut self, lists: &Lists, ids: &[String]) -> Result<()> {
        let last = ids.last().and_then(|id| {
            lists
                .tasks
                .iter()
                .find(|(_, t)| &t.id == id)
                .map(|(list, _)| list.as_str())
        });
        let ids: HashSet<&String> = ids.iter().collect();
        let mut by_list: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (list, task) in &lists.tasks {
            if ids.contains(&task.id) {
                by_list.entry(list.as_str()).or_default().push(&task.id);
            }
        }
        for (list, ids) in last_written_last(by_list, last) {
            let prefixes: Vec<String> = ids.iter().map(|id| format!("{TASK}{id}:")).collect();
            // Every field, those of a newer version too.
            let removes: Vec<String> = self
                .doc(list)?
                .canvas_elements()
                .into_iter()
                .map(|(key, _)| key)
                .filter(|key| prefixes.iter().any(|p| key.starts_with(p.as_str())))
                .collect();
            let puts: Vec<(String, String)> = prefixes
                .iter()
                .map(|p| (format!("{p}{GONE}"), "true".to_owned()))
                .collect();
            self.write_task_list(list, &puts, &removes)?;
        }
        Ok(())
    }

    /// Every task and project, in list order. Tasks in the trash for
    /// [`qn_planner::model::TRASH_DAYS`] days or more are deleted for good
    /// first (best effort: one that cannot be deleted now is shown, and
    /// tried again next time).
    pub fn tasks(&mut self, today: Date) -> Result<TaskList> {
        let mut lists = self.read_task_lists()?;
        let due: Vec<String> = lists
            .tasks
            .iter()
            .filter(|(_, t)| t.purge_due(today))
            .map(|(_, t)| t.id.clone())
            .collect();
        if !due.is_empty() {
            if self.erase_tasks(&lists, &due).is_ok() {
                let due: HashSet<&String> = due.iter().collect();
                lists.tasks.retain(|(_, t)| !due.contains(&t.id));
            } else if let Ok(kept) = self.read_task_lists() {
                // Cut short: some lists may be erased already, so show
                // what was kept (the rest is tried again next time).
                lists = kept;
            }
        }
        let mut tasks: Vec<Task> = lists.tasks.into_iter().map(|(_, t)| t).collect();
        tasks.sort_by(list_order);
        // A project and its parents, whether it has tasks or only settings.
        let named = lists.views.keys().chain(lists.columns.keys());
        let mut paths: BTreeSet<String> = named.flat_map(|p| with_parents(p)).collect();
        for task in &tasks {
            if let Some(p) = &task.project {
                paths.extend(with_parents(p));
            }
        }
        let projects = paths
            .into_iter()
            .map(|path| ProjectView {
                board: lists.views.get(&path).copied().unwrap_or(false),
                columns: lists.columns.get(&path).cloned().unwrap_or_default(),
                path,
            })
            .collect();
        let day = lists.day.unwrap_or_default();
        let focus_min = pomodoro::minutes_by_task(&lists.focus, &tasks);
        Ok(TaskList {
            tasks,
            projects,
            day,
            focus_min,
        })
    }

    /// Whether some task, in the trash or not, is linked to note `id`.
    pub(crate) fn has_task_of(&mut self, id: &str) -> Result<bool> {
        let lists = self.read_task_lists()?;
        Ok(lists
            .tasks
            .iter()
            .any(|(_, t)| t.link.as_deref() == Some(id)))
    }

    /// Adds a task from a quick-entry line, at the end of the list. The
    /// line's own project wins over the one being shown; a subtask takes
    /// its parent's project when the line names none. A task typed under a
    /// note is linked to it.
    pub fn add_task(
        &mut self,
        line: &str,
        today: Date,
        lang: Lang,
        place: NewTaskPlace,
    ) -> Result<Task> {
        let parsed: QuickTask = quick::parse(line, today, lang);
        if let Some(note) = &place.note {
            self.linkable_note(note)?;
        }
        let lists = self.read_task_lists()?;
        let mut task = Task::from_quick(new_id(), parsed);
        if let Some(parent) = &place.parent {
            let (_, mother) = find_task(&lists, parent)?;
            task.project = task.project.or(mother.project);
            task.parent = Some(parent.clone());
        }
        task.project = task.project.or(place.project);
        task.column = place.column;
        task.link = place.note;
        let (mut changes, ranks) = end_ranks(&lists, 1);
        task.rank = ranks.into_iter().next();
        let task = clean_task(task)?;
        let home = self.home_task_list()?;
        changes.push((home, None, task.clone()));
        self.save_tasks(&changes)?;
        Ok(task)
    }

    /// Turns the open boxes of `text` (`- [ ] ...` lines, see
    /// [`qn_planner::checklist`]) into tasks linked to note `note`, at the
    /// end of the list, each line read like a quick-entry line (so
    /// "- [ ] Ler até sexta" gets its day). `text` is the note as the
    /// editor shows it, or an "Assistente" task list made from it. A box
    /// that ends with the stamp of a meeting's minutes reads its dates from
    /// the meeting's day ([`qn_planner::checklist::said_on`]).
    ///
    /// A box whose title the note already has as a task (open or done; one
    /// in the trash does not count) is skipped, so pressing the button
    /// twice makes nothing new. So is a box whose title in an older version
    /// was another ("Mandar o resumo sexta #Tese" kept "sexta" in the title
    /// up to v0.10.31, and "Prova em 15 de março" the whole line up to
    /// v0.10.33) and that the note has under that title. The note's text is left as
    /// it is.
    pub fn add_note_tasks(
        &mut self,
        note: &str,
        text: &str,
        today: Date,
        lang: Lang,
    ) -> Result<NoteTasksAdded> {
        self.linkable_note(note)?;
        let items = qn_planner::checklist::open_items(text);
        let lists = self.read_task_lists()?;
        let mut titles: HashSet<String> = lists
            .tasks
            .iter()
            .filter(|(_, t)| t.link.as_deref() == Some(note) && t.trashed_on.is_none())
            .map(|(_, t)| t.title.clone())
            .collect();
        let mut fresh = Vec::new();
        let (mut skipped, mut over) = (0, 0);
        for item in &items {
            // A box from a meeting's minutes counts its dates from the
            // meeting's day; a repetition still starts from today, so it
            // does not begin in the past.
            let said = qn_planner::checklist::said_on(item);
            let mut quick = quick::parse(item, said.unwrap_or(today), lang);
            if said.is_some() && quick.repeat.is_some() {
                quick = quick::parse(item, today, lang);
            }
            // The titles older versions gave this box, if they differ.
            let made_before = quick::legacy_titles(item, said.unwrap_or(today), lang)
                .iter()
                .any(|old| titles.contains(old.trim()));
            let mut task = Task::from_quick(new_id(), quick);
            task.link = Some(note.to_owned());
            // A box with no title of its own (only a date, say) or one too
            // long to keep is left out rather than failing the whole page.
            // The cap counts only new tasks, so a second press makes the rest.
            match clean_task(task) {
                Ok(task) if !made_before && titles.insert(task.title.clone()) => {
                    if fresh.len() < qn_planner::checklist::MAX_ITEMS {
                        fresh.push(task);
                    } else {
                        over += 1;
                    }
                }
                _ => skipped += 1,
            }
        }
        if fresh.is_empty() {
            return Ok(NoteTasksAdded {
                added: fresh,
                skipped,
                over,
            });
        }
        let (mut changes, ranks) = end_ranks(&lists, fresh.len());
        let home = self.home_task_list()?;
        for (task, rank) in fresh.iter_mut().zip(ranks) {
            task.rank = Some(rank);
            changes.push((home.clone(), None, task.clone()));
        }
        self.save_tasks(&changes)?;
        Ok(NoteTasksAdded {
            added: fresh,
            skipped,
            over,
        })
    }

    /// Checks that `id` is a note a task can link to: one that exists, is
    /// not in the trash, and is a note the person writes (not a chat, a
    /// memory or the task list itself).
    fn linkable_note(&self, id: &str) -> Result<()> {
        let row = match self.store.note(id) {
            Err(qn_store::StoreError::NotFound(_)) => {
                return Err(CoreError::NotFound(format!("note {id}")));
            }
            other => other?,
        };
        if row.trashed_at.is_some() || !row.kind.is_note() {
            return Err(CoreError::Invalid(
                "a task links only to a note in the vault".into(),
            ));
        }
        Ok(())
    }

    /// Saves a task as edited in the tab: only the fields that differ
    /// between `shown` (the task as the editor opened it) and `edited` are
    /// changed, over the task as it is now, so a completion, a move or a
    /// change from another device made meanwhile is kept. Its parent must be
    /// another task that is not below it, and a new link a note in the vault.
    pub fn update_task(&mut self, shown: Task, edited: Task) -> Result<Task> {
        if shown.id != edited.id {
            return Err(CoreError::Invalid("an edit must keep the task's id".into()));
        }
        let lists = self.read_task_lists()?;
        let (list, old) = find_task(&lists, &edited.id)?;
        let (puts, removes) = task_diff(Some(&shown), &edited)?;
        let mut fields = task_fields(&old)?;
        fields.extend(puts);
        for key in removes {
            fields.remove(&key);
        }
        let prefix = format!("{TASK}{}:", old.id);
        let map: Map<String, Value> = fields
            .into_iter()
            .filter_map(|(key, json)| {
                Some((
                    key.strip_prefix(&prefix)?.to_owned(),
                    serde_json::from_str(&json).ok()?,
                ))
            })
            .collect();
        let merged = task_from_fields(&old.id, map)
            .ok_or_else(|| CoreError::Invalid("a task needs a title".into()))?;
        let task = clean_task(merged)?;
        if let Some(parent) = &task.parent
            && old.parent.as_ref() != Some(parent)
        {
            find_task(&lists, parent)?;
            if with_descendants(&lists.tasks, &task.id).contains(parent) {
                return Err(CoreError::Invalid(
                    "a task cannot go under one of its own subtasks".into(),
                ));
            }
        }
        // A new link must name a note here; one kept from before (maybe a
        // note another device has and this one not yet) stays as it is.
        if let Some(link) = &task.link
            && old.link.as_ref() != Some(link)
        {
            self.linkable_note(link)?;
        }
        // A reminder set (or moved by a new day or time) counts from now:
        // one whose moment is already past never fires.
        let reminder_moved = task.remind.is_some()
            && (old.remind, old.due, old.at) != (task.remind, task.due, task.at);
        self.save_tasks(&[(list, Some(old), task.clone())])?;
        if reminder_moved {
            self.arm_reminder(&task.id, crate::now_ms())?;
        }
        Ok(task)
    }

    /// Completes a task on `today`: a repeating one moves to its next date
    /// instead (see [`Task::complete`]).
    pub fn complete_task(&mut self, id: &str, today: Date) -> Result<Completion> {
        self.change_task(id, |t| t.complete(today))
    }

    /// Takes back a task's completion.
    pub fn reopen_task(&mut self, id: &str) -> Result<()> {
        self.change_task(id, Task::reopen)
    }

    /// Puts a task in the trash on `today`, with its subtasks that are not
    /// there already.
    pub fn trash_task(&mut self, id: &str, today: Date) -> Result<()> {
        let lists = self.read_task_lists()?;
        find_task(&lists, id)?;
        let ids: HashSet<String> = with_descendants(&lists.tasks, id).into_iter().collect();
        let changes = changed_where(
            &lists,
            |t| ids.contains(&t.id) && t.trashed_on.is_none(),
            |t| t.trash(today),
        );
        self.save_tasks(&root_last(changes, id))
    }

    /// Takes a task out of the trash, with the subtasks that went in with
    /// it (on the same day); those trashed before it stay.
    pub fn restore_task(&mut self, id: &str) -> Result<()> {
        let lists = self.read_task_lists()?;
        let (_, task) = find_task(&lists, id)?;
        let Some(day) = task.trashed_on else {
            return Ok(());
        };
        let ids: HashSet<String> = with_descendants(&lists.tasks, id).into_iter().collect();
        let changes = changed_where(
            &lists,
            |t| ids.contains(&t.id) && (t.id == id || t.trashed_on == Some(day)),
            Task::restore,
        );
        self.save_tasks(&root_last(changes, id))
    }

    /// Deletes a task in the trash for good, with its subtasks that are in
    /// the trash too. A subtask still open (added by another device while
    /// its parent was in the trash) stays, on its own line.
    pub fn purge_task(&mut self, id: &str) -> Result<()> {
        let lists = self.read_task_lists()?;
        let (_, task) = find_task(&lists, id)?;
        if task.trashed_on.is_none() {
            return Err(CoreError::Invalid(
                "only a task in the trash can be deleted for good".into(),
            ));
        }
        let below: HashSet<String> = with_descendants(&lists.tasks, id).into_iter().collect();
        let mut ids: Vec<String> = lists
            .tasks
            .iter()
            .filter(|(_, t)| t.id != id && below.contains(&t.id) && t.trashed_on.is_some())
            .map(|(_, t)| t.id.clone())
            .collect();
        ids.push(id.to_owned());
        self.erase_tasks(&lists, &ids)
    }

    /// Moves a dragged task between two others (and to another board
    /// column, when asked), changing only its own rank. When the neighbours'
    /// ranks leave no room (equal, missing, or the new one would be too
    /// long), every task gets a fresh rank first.
    pub fn move_task(&mut self, id: &str, to: TaskMove) -> Result<Task> {
        let lists = self.read_task_lists()?;
        let (list, old) = find_task(&lists, id)?;
        for other in [&to.after, &to.before].into_iter().flatten() {
            find_task(&lists, other)?;
        }
        let place = |ranks: &HashMap<String, String>| -> Option<(String, bool)> {
            let rank_of = |other: &Option<String>| match other {
                Some(o) => ranks.get(o).map(|r| Some(r.as_str())),
                None => Some(None),
            };
            let (after, before) = (rank_of(&to.after)?, rank_of(&to.before)?);
            let rank = rank::between(after, before);
            let roomy = !(after.is_some() && after == before) && rank::has_room(&rank);
            Some((rank, roomy))
        };
        let mut changes = Vec::new();
        let rank = match place(&valid_ranks(&lists)) {
            Some((rank, true)) => rank,
            _ => {
                let (moved, ranks) = respread(&lists);
                changes = moved.into_iter().filter(|(_, _, t)| t.id != id).collect();
                place(&ranks).map_or_else(|| rank::between(None, None), |(rank, _)| rank)
            }
        };
        let mut new = old.clone();
        new.rank = Some(rank);
        if to.set_column {
            new.column = to.column;
        }
        let new = clean_task(new)?;
        changes.push((list, Some(old), new.clone()));
        self.save_tasks(&changes)?;
        Ok(new)
    }

    /// Shows a project as a board or as a list. A project without tasks is
    /// kept this way too.
    pub fn set_project_view(&mut self, path: &str, board: bool) -> Result<()> {
        let path = clean_project(path)?
            .ok_or_else(|| CoreError::Invalid("a project needs a name".into()))?;
        let view = if board { "\"board\"" } else { "\"list\"" };
        self.set_project_key(format!("{VIEW}{path}"), view.to_owned())
    }

    /// Sets a project's board columns, in order, without repeats.
    pub fn set_project_columns(&mut self, path: &str, columns: &[String]) -> Result<()> {
        let path = clean_project(path)?
            .ok_or_else(|| CoreError::Invalid("a project needs a name".into()))?;
        let mut kept: Vec<String> = Vec::new();
        for c in columns {
            if let Some(c) = clean_name(c, "column")?
                && !kept.contains(&c)
            {
                kept.push(c);
            }
        }
        if kept.len() > MAX_BOARD_COLUMNS {
            return Err(CoreError::Invalid(format!(
                "a board holds at most {MAX_BOARD_COLUMNS} columns"
            )));
        }
        let json = serde_json::to_string(&kept)?;
        self.set_project_key(format!("{COLUMNS}{path}"), json)
    }

    /// Sets the planned hours of the day (section 9); the end must come
    /// after the start.
    pub fn set_day_hours(&mut self, day: DayHours) -> Result<()> {
        if day.start >= day.end {
            return Err(CoreError::Invalid(
                "the planned day must end after it starts".into(),
            ));
        }
        self.set_project_key(DAY.to_owned(), serde_json::to_string(&day)?)
    }

    /// Writes a project setting to the home list and takes it out of any
    /// other list (one made offline on another device), so the newest
    /// choice is the one read, not the home list's older one.
    fn set_project_key(&mut self, key: String, value: String) -> Result<()> {
        let home = self.home_task_list()?;
        self.write_task_list(&home, &[(key.clone(), value)], &[])?;
        for list in self.task_list_ids()? {
            if list != home
                && self
                    .doc(&list)?
                    .canvas_elements()
                    .iter()
                    .any(|(k, _)| *k == key)
            {
                self.write_task_list(&list, &[], std::slice::from_ref(&key))?;
            }
        }
        Ok(())
    }
}

/// `n` ranks for new tasks at the end of the list, in order, and the tasks
/// that must get a short rank again first. That happens when the end of
/// the list got long, or when a task without a valid rank (shown last)
/// would end up after the new ones.
fn end_ranks(lists: &Lists, n: usize) -> (Vec<Change>, Vec<String>) {
    let chain = |last: Option<String>| {
        let mut prev = last;
        (0..n)
            .map(|_| {
                let next = rank::between(prev.as_deref(), None);
                prev = Some(next.clone());
                next
            })
            .collect::<Vec<_>>()
    };
    let last_of = |ranks: &HashMap<String, String>| ranks.values().max().cloned();
    let valid = valid_ranks(lists);
    let unranked = lists.tasks.iter().any(|(_, t)| !valid.contains_key(&t.id));
    let ranks = chain(last_of(&valid));
    if !unranked && ranks.iter().all(|r| rank::has_room(r)) {
        return (Vec::new(), ranks);
    }
    let (moved, spread) = respread(lists);
    (moved, chain(last_of(&spread)))
}

/// Each task's valid rank, by id.
fn valid_ranks(lists: &Lists) -> HashMap<String, String> {
    lists
        .tasks
        .iter()
        .filter_map(|(_, t)| {
            let rank = t.rank.as_deref().filter(|r| rank::is_valid(r))?;
            Some((t.id.clone(), rank.to_owned()))
        })
        .collect()
}

/// Fresh, short, evenly spaced ranks for every task, in the order shown
/// (ties and tasks without a rank keep their place): the changes to save
/// and every task's new rank.
fn respread(lists: &Lists) -> (Vec<Change>, HashMap<String, String>) {
    let mut order: Vec<&(String, Task)> = lists.tasks.iter().collect();
    order.sort_by(|a, b| list_order(&a.1, &b.1));
    let mut changes = Vec::new();
    let mut ranks = HashMap::new();
    for ((list, task), rank) in order.into_iter().zip(rank::spread(lists.tasks.len())) {
        if task.rank.as_deref() != Some(rank.as_str()) {
            let mut new = task.clone();
            new.rank = Some(rank.clone());
            changes.push((list.clone(), Some(task.clone()), new));
        }
        ranks.insert(task.id.clone(), rank);
    }
    (changes, ranks)
}

/// The tasks that `keep` picks, each with the change `apply` makes, as
/// `(list, old, new)` for saving.
fn changed_where(
    lists: &Lists,
    keep: impl Fn(&Task) -> bool,
    apply: impl Fn(&mut Task),
) -> Vec<Change> {
    lists
        .tasks
        .iter()
        .filter(|(_, t)| keep(t))
        .map(|(list, t)| {
            let mut new = t.clone();
            apply(&mut new);
            (list.clone(), Some(t.clone()), new)
        })
        .collect()
}

/// The entries of `by_list` in id order, with the one for `last` moved to
/// the end, so that list is written after the others.
fn last_written_last<'a, T>(
    mut by_list: BTreeMap<&'a str, T>,
    last: Option<&str>,
) -> Vec<(&'a str, T)> {
    let tail = last.and_then(|list| by_list.remove_entry(list));
    by_list.into_iter().chain(tail).collect()
}

/// Puts the change to task `id` last, so its list is written last (see
/// `save_tasks`): a trash or restore cut short leaves the top task as it
/// was, and doing it again picks up the subtasks still to change.
fn root_last(mut changes: Vec<Change>, id: &str) -> Vec<Change> {
    if let Some(at) = changes.iter().position(|(_, _, t)| t.id == id) {
        let root = changes.remove(at);
        changes.push(root);
    }
    changes
}

/// A task and the list it lives in, or not found.
fn find_task(lists: &Lists, id: &str) -> Result<(String, Task)> {
    lists
        .tasks
        .iter()
        .find(|(_, t)| t.id == id)
        .cloned()
        .ok_or_else(|| CoreError::NotFound(format!("task {id}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NoteDoc;

    /// A task with only a title and a rank.
    fn task(id: &str, title: &str) -> Task {
        Task {
            id: id.into(),
            title: title.into(),
            ..Task::default()
        }
    }

    /// Writes a task's fields into a document, as a save would.
    fn put(doc: &NoteDoc, old: Option<&Task>, new: &Task) -> Option<Vec<u8>> {
        let (puts, removes) = task_diff(old, new).unwrap();
        doc.canvas_apply(&puts, &removes).unwrap()
    }

    #[test]
    fn a_task_round_trips_through_its_fields() {
        let mut t = task("a", "Ler o capítulo");
        t.labels = vec!["leitura".into()];
        t.due = Date::from_ymd(2026, 12, 9);
        t.rank = Some("V".into());
        let doc = NoteDoc::new(1).unwrap();
        put(&doc, None, &t);
        let read = read_elements(&doc.canvas_elements());
        assert_eq!(read.tasks, vec![t]);
    }

    #[test]
    fn saving_writes_only_what_changed_and_removes_what_emptied() {
        let mut old = task("a", "Ler");
        old.note = Some("nota".into());
        let mut new = old.clone();
        new.title = "Ler tudo".into();
        new.note = None;
        let (puts, removes) = task_diff(Some(&old), &new).unwrap();
        assert_eq!(puts, vec![("t:a:title".into(), "\"Ler tudo\"".into())]);
        assert_eq!(removes, vec!["t:a:note".to_owned()]);
    }

    #[test]
    fn two_devices_changing_different_fields_keep_both() {
        let a = NoteDoc::new(1).unwrap();
        let b = NoteDoc::new(2).unwrap();
        let first = task("x", "Revisar");
        b.import(&put(&a, None, &first).unwrap()).unwrap();
        // One renames, the other completes, without seeing each other.
        let mut renamed = first.clone();
        renamed.title = "Revisar a tese".into();
        let mut done = first.clone();
        done.done_on = Date::from_ymd(2026, 12, 7);
        let from_a = put(&a, Some(&first), &renamed).unwrap();
        let from_b = put(&b, Some(&first), &done).unwrap();
        a.import(&from_b).unwrap();
        b.import(&from_a).unwrap();
        for doc in [&a, &b] {
            let read = read_elements(&doc.canvas_elements());
            assert_eq!(read.tasks.len(), 1);
            assert_eq!(read.tasks[0].title, "Revisar a tese");
            assert_eq!(read.tasks[0].done_on, Date::from_ymd(2026, 12, 7));
        }
    }

    #[test]
    fn a_tombstone_keeps_a_crossed_edit_from_bringing_a_task_back() {
        let a = NoteDoc::new(1).unwrap();
        let b = NoteDoc::new(2).unwrap();
        let t = task("x", "Apagar");
        b.import(&put(&a, None, &t).unwrap()).unwrap();
        // A deletes it for good; B renames it meanwhile.
        let erased = a
            .canvas_apply(&[("t:x:gone".into(), "true".into())], &["t:x:title".into()])
            .unwrap()
            .unwrap();
        let mut renamed = t.clone();
        renamed.title = "Ainda aqui".into();
        let edit = put(&b, Some(&t), &renamed).unwrap();
        a.import(&edit).unwrap();
        b.import(&erased).unwrap();
        for doc in [&a, &b] {
            assert!(read_elements(&doc.canvas_elements()).tasks.is_empty());
        }
    }

    #[test]
    fn a_field_that_does_not_read_is_left_out_not_the_task() {
        let elements = vec![
            ("t:x:title".to_owned(), "\"Tarefa\"".to_owned()),
            ("t:x:due".to_owned(), "\"não é data\"".to_owned()),
            ("t:x:priority".to_owned(), "\"p1\"".to_owned()),
            // Half a task: no title.
            ("t:y:priority".to_owned(), "\"p2\"".to_owned()),
            // A field of a newer version is ignored.
            ("t:x:color".to_owned(), "\"red\"".to_owned()),
            // A key without a field is ignored.
            ("t:z".to_owned(), "1".to_owned()),
        ];
        let read = read_elements(&elements);
        assert_eq!(read.tasks.len(), 1);
        assert_eq!(read.tasks[0].due, None);
        assert_eq!(read.tasks[0].priority, qn_planner::Priority::P1);
    }

    #[test]
    fn project_views_and_columns_are_read() {
        let elements = vec![
            ("p:view:Tese/Cap 2".to_owned(), "\"board\"".to_owned()),
            (
                "p:cols:Tese/Cap 2".to_owned(),
                "[\"Lendo\",\"Escrevendo\"]".to_owned(),
            ),
            ("p:view:Casa".to_owned(), "\"list\"".to_owned()),
        ];
        let read = read_elements(&elements);
        assert_eq!(read.views.get("Tese/Cap 2"), Some(&true));
        assert_eq!(read.views.get("Casa"), Some(&false));
        assert_eq!(read.columns["Tese/Cap 2"], vec!["Lendo", "Escrevendo"]);
    }

    #[test]
    fn the_planned_day_is_read_and_a_backwards_one_is_left_out() {
        let read = read_elements(&[(
            "p:day".to_owned(),
            "{\"start\":\"08:30\",\"end\":\"18:00\"}".to_owned(),
        )]);
        let day = read.day.unwrap();
        assert_eq!((day.start.hm(), day.end.hm()), ((8, 30), (18, 0)));
        // One that ends before it starts, or does not read, is ignored.
        for json in ["{\"start\":\"18:00\",\"end\":\"08:00\"}", "\"09:00-17:00\""] {
            assert!(
                read_elements(&[("p:day".to_owned(), json.to_owned())])
                    .day
                    .is_none()
            );
        }
    }

    #[test]
    fn focus_records_and_pomodoro_times_are_read_beside_the_tasks() {
        let rec = r#"{"day":"2026-12-07","min":25,"full":true}"#.to_owned();
        let read = read_elements(&[
            ("t:a:title".to_owned(), "\"Ler\"".to_owned()),
            ("t:a:f:c1".to_owned(), rec.clone()),
            ("f:c2".to_owned(), rec.clone()),
            // Those of a task deleted for good, damaged or without a cycle
            // are left out.
            ("t:b:f:c3".to_owned(), rec.clone()),
            ("t:b:gone".to_owned(), "true".to_owned()),
            ("f:c4".to_owned(), "\"25\"".to_owned()),
            ("f:".to_owned(), rec),
            (
                "p:pomo".to_owned(),
                r#"{"focus_min":0,"long_every":99}"#.to_owned(),
            ),
        ]);
        // The record is not a field: the task reads whole.
        assert_eq!(read.tasks.len(), 1);
        assert_eq!(read.tasks[0].title, "Ler");
        let cycles: Vec<(Option<&str>, &str)> = read
            .focus
            .iter()
            .map(|(task, cycle, _)| (task.as_deref(), cycle.as_str()))
            .collect();
        assert_eq!(cycles, [(Some("a"), "c1"), (None, "c2")]);
        assert_eq!(read.focus[0].2.min, 25);
        let pomo = read.pomo.unwrap();
        assert_eq!(
            (pomo.focus_min, pomo.short_min, pomo.long_every),
            (1, 5, 12)
        );
    }

    #[test]
    fn cleaning_tidies_names_and_refuses_what_is_too_big() {
        let mut t = task("a", "  Título  ");
        t.labels = vec!["@ler".into(), "ler".into(), " ".into()];
        t.project = Some(" Tese / / Cap2 /".into());
        t.note = Some("   ".into());
        t.rank = Some("V0".into());
        let t = clean_task(t).unwrap();
        assert_eq!(t.title, "Título");
        assert_eq!(t.labels, vec!["ler"]);
        assert_eq!(t.project.as_deref(), Some("Tese/Cap2"));
        assert_eq!((t.note, t.rank), (None, None));
        assert!(clean_task(task("a", "   ")).is_err());
        assert!(clean_task(task("a", &"x".repeat(MAX_TASK_TITLE + 1))).is_err());
        let mut own = task("a", "x");
        own.parent = Some("a".into());
        assert!(clean_task(own).is_err());
    }

    #[test]
    fn the_top_task_is_saved_last() {
        let change = |list: &str, id: &str| (list.to_owned(), None, task(id, id));
        let changes = vec![
            change("L1", "top"),
            change("L2", "kid"),
            change("L1", "kid2"),
        ];
        let order: Vec<String> = root_last(changes, "top")
            .into_iter()
            .map(|(_, _, t)| t.id)
            .collect();
        assert_eq!(order, ["kid", "kid2", "top"]);
        // A task not among the changes leaves the order alone.
        let kept = root_last(vec![change("L1", "a")], "zzz");
        assert_eq!(kept[0].2.id, "a");
    }

    #[test]
    fn descendants_stop_at_a_loop() {
        let mut a = task("a", "a");
        a.parent = Some("b".into());
        let mut b = task("b", "b");
        b.parent = Some("a".into());
        let tasks = vec![("l".to_owned(), a), ("l".to_owned(), b)];
        assert_eq!(with_descendants(&tasks, "a"), vec!["a", "b"]);
    }

    #[test]
    fn a_path_brings_its_parents() {
        let all: Vec<String> = with_parents("Tese/Cap2/Notas").collect();
        assert_eq!(all, vec!["Tese", "Tese/Cap2", "Tese/Cap2/Notas"]);
    }
}
