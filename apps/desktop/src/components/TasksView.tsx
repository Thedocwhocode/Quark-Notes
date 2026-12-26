// The Tasks tab (phase 13, deliverable 2; docs/PLANEJADOR.md, section 8):
// a quick-entry line read by the planner as it is typed, the Inbox,
// Upcoming, Done and Trash views, nested projects shown as a list or a
// board, subtasks with their progress, and drag to reorder (with "up" and
// "down" for the keyboard). Everything is kept in the vault, encrypted, and
// reaches the other devices through sync; `version` changes when it did.
import { useEffect, useMemo, useRef, useState, type Dispatch, type DragEvent, type FormEvent, type ReactNode, type SetStateAction } from "react";
import { Alert, Button, Checkbox, Chip, IconButton, Segmented, Select, TextField } from "../ui";
import { useApi } from "../lib/context";
import { type Run, useDayLabel, useTaskList } from "../lib/taskList";
import { getLocale, type I18n, useT } from "../i18n";
import type { NewTaskPlace, Priority, ProjectView, QuickTask, Reminder, Task, TaskMove } from "../lib/types";
import {
  BEFORE_PRESETS,
  canFire,
  choiceOf,
  DAY_PRESETS,
  DEFAULT_REMIND_AT,
  isBefore,
  reminderOf,
  timeMissing,
  type ReminderChoice,
  sameReminder,
} from "../lib/reminders";
import { NoticesDialog } from "./NoticesDialog";
import {
  boardColumns,
  childrenMap,
  type Children,
  DRAG_TYPE,
  dropBefore,
  isOverdue,
  progress,
  projectTree,
  stepMove,
  todayIso,
  trashDaysLeft,
  upcomingGroups,
  viewTasks,
  type TaskView,
} from "../lib/tasks";

/** The longest title the vault takes. */
const MAX_TITLE = 500;
/** The longest note the vault takes. */
const MAX_NOTE = 20_000;
/** The priorities, most urgent first. */
const PRIORITIES: Priority[] = ["p1", "p2", "p3", "p4"];
/** How long the preview waits after a key before reading the line again. */
const PREVIEW_DELAY_MS = 150;

/** Shared by every row: the whole list, the day, and how to change things. */
interface Ctx {
  tasks: Task[];
  /** Each task's subtasks, worked out once per list. */
  kids: Children;
  today: string;
  run: Run;
  editing: string | null;
  setEditing: Dispatch<SetStateAction<string | null>>;
  /** The task whose subtask line is open. */
  addingTo: string | null;
  setAddingTo: (id: string | null) => void;
  /** The id being dragged, known at once (the drag events carry no state). */
  dragging: { current: string | null };
  /** Minutes the Pomodoro focused on each task, added to its own time spent. */
  focus: Record<string, number>;
  /** The title of each note in the vault (not in the trash), for linked tasks; null
   * until they were read, so a link is not called missing before that. */
  noteTitles: Map<string, string> | null;
  /** Opens a linked note; no button without it. */
  onOpenNote?: (id: string) => void;
  /** Shows a project's list. */
  onOpenProject: (path: string) => void;
}

/** The titles of the notes in the vault, by id, read only while some task is linked to
 * a note (and again when `version` changes). A note in the trash or deleted is missing:
 * its tasks say so and offer to unlink. Null until a read succeeded, so a slow or failed
 * read never calls every link missing. */
function useNoteTitles(needed: boolean, version: number): Map<string, string> | null {
  const api = useApi();
  const [titles, setTitles] = useState<Map<string, string> | null>(null);
  useEffect(() => {
    if (!needed) return;
    let alive = true;
    api.notes(null).then(
      (notes) => alive && setTitles(new Map(notes.map((n) => [n.id, n.title]))),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api, needed, version]);
  return titles;
}

/** The tab. `version` changes when sync brought changes from another device;
 * `onOpenNote` opens a task's linked note. */
export function TasksView({ version, onOpenNote }: { version: number; onOpenNote?: (id: string) => void }) {
  const api = useApi();
  const { t } = useT();
  const { list, error, today, run } = useTaskList(version);
  const [view, setView] = useState<TaskView>({ kind: "inbox" });
  const [editing, setEditing] = useState<string | null>(null);
  const [addingTo, setAddingTo] = useState<string | null>(null);
  const [newProject, setNewProject] = useState<string | null>(null);
  const [notices, setNotices] = useState(false);
  const dragging = useRef<string | null>(null);

  // Kept the same between renders until the list changes, so what depends on it is not redone.
  const tasks = useMemo(() => list?.tasks ?? [], [list]);
  const kids = useMemo(() => childrenMap(tasks), [tasks]);
  const focus = useMemo(() => list?.focus_min ?? {}, [list]);
  const noteTitles = useNoteTitles(tasks.some((task) => !!task.link), version);
  const onOpenProject = (path: string) => setView({ kind: "project", path });
  const ctx: Ctx = { tasks, kids, today, run, editing, setEditing, addingTo, setAddingTo, dragging, focus, noteTitles, onOpenNote, onOpenProject };
  const project = view.kind === "project" ? (list?.projects.find((p) => p.path === view.path) ?? { path: view.path, board: false, columns: [] }) : null;

  const title =
    view.kind === "project" ? view.path : t(`tasks:view_${view.kind}`);
  const place: NewTaskPlace = { project: project?.path ?? null };

  const addProject = async (e: FormEvent) => {
    e.preventDefault();
    const path = newProject?.trim();
    if (!path) return;
    if (await run(() => api.tasksSetView(path, false))) {
      setNewProject(null);
      setView({ kind: "project", path: path.split("/").map((p) => p.trim()).filter(Boolean).join("/") });
    }
  };

  return (
    <div style={{ display: "grid", gridTemplateColumns: "220px minmax(0, 1fr)", height: "100%", minWidth: 0 }}>
      <nav aria-label={t("tasks:views_label")} style={{ borderRight: "1px solid var(--md-sys-color-outline-variant)", padding: "16px 8px 8px", overflow: "auto", display: "flex", flexDirection: "column", gap: 2 }}>
        {(["inbox", "upcoming", "done", "trash"] as const).map((kind) => (
          <NavButton key={kind} selected={view.kind === kind} onClick={() => setView({ kind })}>
            {t(`tasks:view_${kind}`)}
          </NavButton>
        ))}
        <p className="qn-caption qn-muted" style={{ margin: "12px 12px 4px" }}>
          {t("tasks:projects")}
        </p>
        {projectTree(list?.projects ?? []).map(({ project: p, depth, name }) => (
          <NavButton key={p.path} indent={depth} selected={view.kind === "project" && view.path === p.path} onClick={() => setView({ kind: "project", path: p.path })}>
            {name}
          </NavButton>
        ))}
        {newProject === null ? (
          <Button icon="add" onClick={() => setNewProject("")} className="qn-side-add">
            {t("tasks:new_project")}
          </Button>
        ) : (
          <form onSubmit={addProject} style={{ display: "flex", flexDirection: "column", gap: 4, padding: 4 }}>
            <TextField autoFocus label={t("tasks:project_name")} value={newProject} onValue={setNewProject} maxLength={200} />
            <div style={{ display: "flex", gap: 4 }}>
              <Button onClick={() => setNewProject(null)}>{t("tasks:cancel")}</Button>
              <Button type="submit" variant="filled" disabled={!newProject.trim()}>
                {t("tasks:create")}
              </Button>
            </div>
          </form>
        )}
      </nav>
      <section aria-label={title} style={{ display: "flex", flexDirection: "column", gap: 12, padding: "12px 16px 16px", overflow: "auto", minWidth: 0 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
          <h2 className="qn-page-title" style={{ flex: 1 }}>
            {title}
          </h2>
          {project && (
            <Segmented
              dense
              aria-label={t("tasks:show_as")}
              value={project.board ? "board" : "list"}
              onChange={(v) => void run(() => api.tasksSetView(project.path, v === "board"))}
              options={[
                { value: "list", icon: "format_list_bulleted", label: t("tasks:show_list") },
                { value: "board", icon: "table_chart", label: t("tasks:show_board") },
              ]}
            />
          )}
          <IconButton icon="notifications" label={t("notices:open")} onClick={() => setNotices(true)} />
        </div>
        <NoticesDialog open={notices} onClose={() => setNotices(false)} />
        {view.kind !== "done" && view.kind !== "trash" && <QuickEntry place={place} run={run} onOpenProject={onOpenProject} />}
        {error && <Alert severity="error">{error}</Alert>}
        {list && <Body ctx={ctx} view={view} project={project} />}
      </section>
    </div>
  );
}

/** One line of the side list: a view or a project. */
function NavButton({ selected, onClick, indent = 0, children }: { selected: boolean; onClick: () => void; indent?: number; children: ReactNode }) {
  return (
    <button
      type="button"
      aria-current={selected ? "page" : undefined}
      onClick={onClick}
      className={selected ? "qn-side-choice qn-selected" : "qn-side-choice"}
      style={indent ? { paddingInlineStart: 12 + indent * 14 } : undefined}
    >
      {children}
    </button>
  );
}

/** The view's body: a list, the upcoming days, the trash or a project's board. */
function Body({ ctx, view, project }: { ctx: Ctx; view: TaskView; project: ProjectView | null }) {
  const { t } = useT();
  const dayLabel = useDayLabel();
  const top = useMemo(() => viewTasks(ctx.tasks, view, ctx.kids), [ctx.tasks, ctx.kids, view]);
  if (project?.board) return <Board ctx={ctx} project={project} open={top} />;
  if (top.length === 0)
    return (
      <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
        {view.kind === "project" ? t("tasks:empty_project") : t(`tasks:empty_${view.kind}`)}
      </p>
    );
  if (view.kind === "upcoming")
    return (
      <>
        {upcomingGroups(top, ctx.today).map((g) => (
          <div key={g.day ?? "overdue"}>
            <h3 className="qn-caption qn-muted" style={{ margin: "4px 0", textTransform: "uppercase" }}>
              {g.day === null ? t("tasks:overdue") : dayLabel(g.day, ctx.today)}
            </h3>
            <Rows ctx={ctx} rows={g.tasks} flat />
          </div>
        ))}
      </>
    );
  return <Rows ctx={ctx} rows={top} flat={view.kind === "done" || view.kind === "trash"} />;
}

/** A run of sibling tasks; in the inbox and a project, each with its subtasks below.
 * `above` holds the ids of the rows this run is nested in, so a loop of parents (only a
 * bad sync makes one) stops instead of drawing itself forever. */
function Rows({ ctx, rows, flat = false, depth = 0, above = [] }: { ctx: Ctx; rows: Task[]; flat?: boolean; depth?: number; above?: string[] }) {
  const { t } = useT();
  const sortable = !flat && rows.every((r) => !r.trashed_on);
  return (
    <ul aria-label={t("tasks:list_label")} style={{ listStyle: "none", margin: 0, padding: 0, display: "flex", flexDirection: "column", gap: 2 }}>
      {rows.map((task) => (
        <TaskRow key={task.id} ctx={ctx} task={task} siblings={rows} flat={flat} depth={depth} above={above} />
      ))}
      {sortable && <EndDrop ctx={ctx} rows={rows} depth={depth} />}
    </ul>
  );
}

/** A thin strip after a run of rows: dropping one of them there sends it to the end. */
function EndDrop({ ctx, rows, depth }: { ctx: Ctx; rows: Task[]; depth: number }) {
  const api = useApi();
  const [over, setOver] = useState(false);
  // Only a row of this run is taken, as on the rows themselves.
  const mine = (e: DragEvent) => e.dataTransfer.types.includes(DRAG_TYPE) && rows.some((r) => r.id === ctx.dragging.current);
  return (
    <li
      aria-hidden
      data-end-drop
      onDragOver={(e) => {
        if (!mine(e)) return;
        e.preventDefault();
        e.stopPropagation();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        e.stopPropagation();
        setOver(false);
        const id = ctx.dragging.current;
        if (id && mine(e)) void ctx.run(() => api.tasksMove(id, dropBefore(rows, id, null)));
      }}
      style={{ height: 8, marginLeft: depth * 24, borderTop: over ? "2px solid var(--md-sys-color-primary)" : "2px solid transparent" }}
    />
  );
}

/** One task: its box, title and chips, the actions, the editor when open and its subtasks. */
function TaskRow({ ctx, task, siblings, flat, depth, above }: { ctx: Ctx; task: Task; siblings: Task[]; flat: boolean; depth: number; above: string[] }) {
  const api = useApi();
  const [over, setOver] = useState(false);
  const inTrash = !!task.trashed_on;
  const nested = [...above, task.id];
  const kids = flat ? [] : (ctx.kids.get(task.id) ?? []).filter((k) => !nested.includes(k.id));
  const sortable = !flat && !inTrash;
  const move = (to: TaskMove | null) => to && void ctx.run(() => api.tasksMove(task.id, to));

  // Rows nest (a subtask's row is inside its parent's), so each drag event
  // stops at the row it reached: otherwise the parent would take it over.
  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setOver(false);
    const id = ctx.dragging.current;
    if (!id || id === task.id || !e.dataTransfer.types.includes(DRAG_TYPE)) return;
    // Only among siblings: a drop elsewhere would change a parent, which "Edit" does.
    if (!siblings.some((s) => s.id === id)) return;
    // The dragged task moves, not the one it was dropped on.
    void ctx.run(() => api.tasksMove(id, dropBefore(siblings, id, task.id)));
  };

  return (
    <li
      draggable={sortable}
      onDragStart={(e) => {
        e.stopPropagation();
        ctx.dragging.current = task.id;
        e.dataTransfer.setData(DRAG_TYPE, task.id);
        e.dataTransfer.effectAllowed = "move";
      }}
      onDragEnd={() => (ctx.dragging.current = null)}
      onDragOver={(e) => {
        if (!sortable) return;
        e.preventDefault();
        e.stopPropagation();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={onDrop}
      style={{ marginLeft: depth * 24, borderTop: over ? "2px solid var(--md-sys-color-primary)" : "2px solid transparent" }}
    >
      <TaskLine ctx={ctx} task={task} siblings={sortable ? siblings : null} onStep={(step) => move(stepMove(siblings, task.id, step))} />
      {ctx.editing === task.id && <TaskEditor ctx={ctx} task={task} />}
      {kids.length > 0 && <Rows ctx={ctx} rows={kids} depth={depth + 1} above={nested} />}
      {ctx.addingTo === task.id && (
        <div style={{ marginLeft: (depth + 1) * 24 }}>
          <QuickEntry place={{ parent: task.id }} run={ctx.run} compact onDone={() => ctx.setAddingTo(null)} />
        </div>
      )}
    </li>
  );
}

/** The visible line of a task. `siblings` is null where it cannot be reordered. */
function TaskLine({ ctx, task, siblings, onStep }: { ctx: Ctx; task: Task; siblings: Task[] | null; onStep: (step: -1 | 1) => void }) {
  const api = useApi();
  const { t } = useT();
  const dayLabel = useDayLabel();
  const inTrash = !!task.trashed_on;
  const done = !!task.done_on;
  const p = progress(ctx.kids, task.id);
  const i = siblings?.findIndex((s) => s.id === task.id) ?? -1;
  // Time spent is the task's own plus what the Pomodoro focused on it,
  // shown against the estimate when there is one.
  const spent = task.spent_min + (ctx.focus[task.id] ?? 0);
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 8, padding: "4px 8px", borderRadius: 12, background: "var(--md-sys-color-surface-container)" }}>
      {!inTrash && (
        <Checkbox
          checked={done}
          aria-label={done ? t("tasks:reopen_label", { title: task.title }) : t("tasks:complete_label", { title: task.title })}
          onChange={(on) => void ctx.run(() => (on ? api.tasksComplete(task.id, todayIso()) : api.tasksReopen(task.id)))}
        />
      )}
      <div style={{ flex: 1, minWidth: 0, display: "flex", flexWrap: "wrap", alignItems: "center", gap: 6 }}>
        <button
          type="button"
          className="qn-text"
          aria-expanded={ctx.editing === task.id}
          onClick={() => !inTrash && ctx.setEditing(ctx.editing === task.id ? null : task.id)}
          style={{ border: 0, background: "none", padding: 0, cursor: inTrash ? "default" : "pointer", fontSize: 15, textAlign: "left", color: "var(--md-sys-color-on-surface)", textDecoration: done ? "line-through" : undefined, opacity: done ? 0.7 : 1 }}
        >
          {task.title}
        </button>
        {task.due && <Chip label={dayLabel(task.due, ctx.today) + (task.at ? ` ${task.at}` : "")} tone={isOverdue(task, ctx.today) ? "error" : undefined} />}
        {task.priority !== "p4" && <Chip label={task.priority.toUpperCase()} tone={task.priority === "p1" ? "error" : task.priority === "p2" ? "warning" : "primary"} />}
        {task.repeat && <Chip label={t("tasks:repeats")} />}
        {task.remind && !done && !inTrash && canFire(task.remind, task.due, task.at) && (
          <ReminderChip reminder={task.remind} />
        )}
        {task.project && <Chip label={`#${task.project}`} outlined />}
        {(task.labels ?? []).map((l) => (
          <Chip key={l} label={`@${l}`} outlined />
        ))}
        {task.link && <LinkChip ctx={ctx} link={task.link} />}
        {spent > 0 && (
          <Chip
            label={task.estimate_min ? t("tasks:spent_of", { spent, estimate: task.estimate_min }) : t("tasks:spent", { count: spent })}
            tone={task.estimate_min && spent > task.estimate_min ? "warning" : undefined}
            outlined
          />
        )}
        {p.total > 0 && <Chip label={t("tasks:progress", { done: p.done, total: p.total })} tone={p.done === p.total ? "success" : undefined} />}
        {inTrash && (
          <span className="qn-caption qn-muted">{t("tasks:days_left", { count: trashDaysLeft(task, ctx.today) })}</span>
        )}
      </div>
      {inTrash ? (
        <div style={{ display: "flex", gap: 4 }}>
          <Button onClick={() => void ctx.run(() => api.tasksRestore(task.id))}>{t("tasks:restore")}</Button>
          <Button tone="error" onClick={() => void ctx.run(() => api.tasksPurge(task.id))}>
            {t("tasks:purge")}
          </Button>
        </div>
      ) : (
        <div style={{ display: "flex" }}>
          {siblings && (
            <>
              <IconButton size="small" icon="arrow_upward" label={t("tasks:move_up", { title: task.title })} disabled={i <= 0} onClick={() => onStep(-1)} />
              <IconButton size="small" icon="arrow_downward" label={t("tasks:move_down", { title: task.title })} disabled={i < 0 || i >= siblings.length - 1} onClick={() => onStep(1)} />
            </>
          )}
          {!done && <IconButton size="small" icon="add" label={t("tasks:add_subtask", { title: task.title })} onClick={() => ctx.setAddingTo(task.id)} />}
          <IconButton size="small" icon="delete" tone="error" label={t("tasks:trash_label", { title: task.title })} onClick={() => void ctx.run(() => api.tasksTrash(task.id, todayIso()))} />
        </div>
      )}
    </div>
  );
}

/** A task's reminder, with a bell: "15 minutes before", "1 day before, at 09:00". */
function ReminderChip({ reminder }: { reminder: Reminder }) {
  const { t } = useT();
  const text = useReminderText()(reminder);
  return <Chip icon="notifications" label={text} title={t("tasks:remind_chip", { text })} aria-label={t("tasks:remind_chip", { text })} outlined />;
}

/** How a reminder reads: "At the time", "2 hours before", "On the day, at 09:00". */
function useReminderText(): (r: Reminder) => string {
  const { t } = useT();
  return (r) => {
    if (isBefore(r)) {
      const n = r.before;
      if (n === 0) return t("tasks:remind_at_time");
      if (n % 1440 === 0) return t("tasks:remind_days", { count: n / 1440 });
      if (n % 60 === 0) return t("tasks:remind_hours", { count: n / 60 });
      return t("tasks:remind_minutes", { count: n });
    }
    return t("tasks:remind_with_time", { when: dayWords(t, r.days ?? 0), at: r.at });
  };
}

/** "On the day" or "N days before". */
const dayWords = (t: I18n["t"], days: number) =>
  days === 0 ? t("tasks:remind_on_day") : t("tasks:remind_days", { count: days });

/** The editor's reminder: a list fit for the task (minutes before its time, or a time
 * some days before its day), the time of a day reminder, and a hint when the reminder
 * cannot fire as the task stands. A reminder from another device that is not on the
 * list shows as it is and is kept unless changed. */
function ReminderField({
  choice,
  at,
  kept,
  due,
  time,
  onChoice,
  onAt,
}: {
  choice: ReminderChoice;
  at: string;
  /** The reminder the editor opened with. */
  kept: Reminder | null;
  due: string;
  time: string;
  onChoice: (c: ReminderChoice) => void;
  onAt: (at: string) => void;
}) {
  const { t } = useT();
  const text = useReminderText();
  const label = (c: ReminderChoice): string => {
    if (c === "none") return t("tasks:remind_none");
    if (c === "kept") return kept ? text(kept) : t("tasks:remind_none");
    const n = Number(c.slice(1));
    return c.startsWith("b") ? text({ before: n }) : dayWords(t, n);
  };
  const presets: ReminderChoice[] = time ? BEFORE_PRESETS.map((n) => `b${n}` as const) : DAY_PRESETS.map((n) => `d${n}` as const);
  const choices: ReminderChoice[] = ["none", ...presets];
  // A choice of the other list (the time was just set or cleared) or one kept from
  // elsewhere stays shown, so the field never reads empty.
  if (!choices.includes(choice)) choices.push(choice);
  const reminder = reminderOf(choice, at, kept);
  const hint = timeMissing(choice, at)
    ? t("tasks:remind_time_empty")
    : reminder && !canFire(reminder, due, time)
      ? due
        ? t("tasks:remind_needs_time")
        : t("tasks:remind_needs_day")
      : null;
  return (
    <div className="qn-captioned">
      <span aria-hidden="true">{t("tasks:remind_label")}</span>
      <div className="qn-remind">
        <Select dense aria-label={t("tasks:remind_label")} value={choice} onChange={onChoice} options={choices.map((c) => ({ value: c, label: label(c) }))} />
        {choice.startsWith("d") && <NativeField label={t("tasks:remind_time")} hideLabel type="time" value={at} onValue={onAt} />}
      </div>
      {hint && <span className="qn-caption qn-muted">{hint}</span>}
    </div>
  );
}

/** The note a task is linked to: its title, a click opens it. A note not in the vault
 * (in the trash, deleted, or not here yet from another device) is named as such. */
function LinkChip({ ctx, link }: { ctx: Ctx; link: string }) {
  const { t } = useT();
  // The titles not read yet: say nothing rather than a warning that may be wrong.
  if (!ctx.noteTitles) return null;
  const title = ctx.noteTitles.get(link);
  if (title === undefined) return <Chip icon="description" label={t("notetasks:link_missing")} tone="warning" outlined />;
  const label = title.trim() || t("notetasks:untitled");
  return ctx.onOpenNote ? (
    <Chip icon="description" label={label} title={t("notetasks:open_note", { title: label })} onClick={() => ctx.onOpenNote?.(link)} outlined />
  ) : (
    <Chip icon="description" label={label} outlined />
  );
}

/** The quick-entry line, with what the planner understood shown before saving.
 * `compact` drops the hint (under a task or in a board column); `onDone`, when given,
 * adds a cancel button and runs after a task is added. A subtask line takes the focus,
 * since it opened on a click; the others leave it where it is. A task that goes to a
 * project other than the one on screen is said where it went, with a way there. */
function QuickEntry({ place, run, compact = false, onDone, onOpenProject }: { place: NewTaskPlace; run: Run; compact?: boolean; onDone?: () => void; onOpenProject?: (path: string) => void }) {
  const api = useApi();
  const { t } = useT();
  const dayLabel = useDayLabel();
  const [line, setLine] = useState("");
  // The preview with the line it was read for: only a preview of the line as it is
  // now may stop a save.
  const [read, setRead] = useState<{ line: string; quick: QuickTask } | null>(null);
  const preview = read?.quick ?? null;
  const today = todayIso();
  // A preview read for an older line is dropped when it comes back late.
  const asked = useRef(0);
  // The line as typed now, for a save that ends after more was typed.
  const typed = useRef(line);
  typed.current = line;
  // One save at a time: a second click or Enter while one runs would add the task twice.
  const saving = useRef(false);
  const [busy, setBusy] = useState(false);
  // The project the last task went to, when it is not the one on screen.
  const [wentTo, setWentTo] = useState<string | null>(null);
  // The project on screen now: another may be opened while a task is saved.
  const onScreen = useRef(place.project ?? null);
  onScreen.current = place.project ?? null;
  useEffect(() => setWentTo(null), [place.project]);
  useEffect(() => {
    const n = ++asked.current;
    if (!line.trim()) {
      setRead(null);
      return;
    }
    const timer = setTimeout(() => {
      api.tasksParse(line, today, getLocale()).then(
        (quick) => n === asked.current && setRead({ line, quick }),
        () => undefined,
      );
    }, PREVIEW_DELAY_MS);
    return () => clearTimeout(timer);
  }, [api, line, today]);

  const add = async (e: FormEvent) => {
    e.preventDefault();
    const sent = line;
    const text = sent.trim();
    const untitled = read?.line === sent && read.quick.issues.some((i) => i.kind === "no_title");
    if (!text || untitled || saving.current) return;
    saving.current = true;
    setBusy(true);
    try {
      let kept: Task | undefined;
      if (await run(async () => (kept = await api.tasksAdd(text, todayIso(), getLocale(), place)))) {
        const project = kept?.project ?? null;
        setWentTo(!place.parent && project !== onScreen.current ? project : null);
        // What was typed after pressing Add stays, to be added next.
        if (typed.current === sent) {
          setLine("");
          onDone?.();
        }
      }
    } finally {
      saving.current = false;
      setBusy(false);
    }
  };

  const chips: string[] = [];
  if (preview) {
    if (preview.due) chips.push(dayLabel(preview.due, today) + (preview.at ? ` ${preview.at}` : ""));
    if (preview.priority !== "p4") chips.push(preview.priority.toUpperCase());
    if (preview.project) chips.push(`#${preview.project}`);
    for (const l of preview.labels) chips.push(`@${l}`);
    if (preview.repeat) chips.push(t("tasks:repeats"));
    if (preview.estimate_min) chips.push(t("tasks:estimate", { count: preview.estimate_min }));
  }
  return (
    <form onSubmit={add} style={{ display: "flex", flexDirection: "column", gap: 4 }}>
      <div className="qn-field-row">
        <TextField
          autoFocus={!!place.parent}
          label={place.parent ? t("tasks:subtask_label") : t("tasks:quick_label")}
          placeholder={t("tasks:quick_placeholder")}
          helperText={compact ? undefined : t("tasks:quick_hint")}
          value={line}
          onValue={setLine}
          maxLength={MAX_TITLE * 2}
          style={{ flex: 1 }}
        />
        {onDone && <Button onClick={onDone}>{t("tasks:cancel")}</Button>}
        <Button type="submit" variant="filled" disabled={!line.trim() || busy}>
          {t("tasks:add")}
        </Button>
      </div>
      {wentTo && onOpenProject && (
        <div role="status" className="qn-small qn-row-flex" style={{ flexWrap: "wrap" }}>
          {t("tasks:kept_in", { project: wentTo })}
          <Button onClick={() => onOpenProject(wentTo)}>{t("tasks:open_project")}</Button>
        </div>
      )}
      {(chips.length > 0 || (preview?.issues.length ?? 0) > 0) && (
        <div aria-label={t("tasks:preview_label")} style={{ display: "flex", flexWrap: "wrap", gap: 6, alignItems: "center" }}>
          {preview?.title && <span className="qn-text" style={{ fontSize: 14 }}>{preview.title}</span>}
          {chips.map((c) => (
            <Chip key={c} label={c} />
          ))}
          {preview?.issues.map((i, n) => (
            <span key={n} className="qn-caption" style={{ color: "var(--md-sys-color-error)" }}>
              {i.kind === "bad_date" ? t("tasks:issue_bad_date", { text: i.text }) : t(`tasks:issue_${i.kind}`)}
            </span>
          ))}
        </div>
      )}
    </form>
  );
}

/** A task's editor, open under its line: title, note, day, time, priority, labels and
 * project. Saving sends the task as the editor opened it and as edited; the vault keeps
 * only the fields that differ, so a change that came in while it was open stays. */
function TaskEditor({ ctx, task: live }: { ctx: Ctx; task: Task }) {
  const api = useApi();
  const { t } = useT();
  // The task as the editor opened it: a refresh while it is open must not move the base
  // of the edit, or a field changed elsewhere would read as changed here and be undone.
  const [task] = useState(live);
  const [draft, setDraft] = useState({
    title: task.title,
    note: task.note ?? "",
    due: task.due ?? "",
    at: task.at ?? "",
    priority: task.priority,
    labels: (task.labels ?? []).join(", "),
    project: task.project ?? "",
    remind: choiceOf(task.remind, !!task.at),
    remindAt: task.remind && !isBefore(task.remind) ? task.remind.at : DEFAULT_REMIND_AT,
  });
  const set = (field: keyof typeof draft) => (value: string) => setDraft((d) => ({ ...d, [field]: value }));
  const save = async (e: FormEvent) => {
    e.preventDefault();
    if (!draft.title.trim()) return;
    const next: Task = {
      ...task,
      title: draft.title.trim(),
      note: draft.note.trim() ? draft.note : null,
      due: draft.due || null,
      // A time needs a day.
      at: draft.due && draft.at ? draft.at : null,
      priority: draft.priority,
      labels: draft.labels.split(",").map((l) => l.trim()).filter(Boolean),
      project: draft.project.trim() || null,
    };
    // A day reminder waits for its time (the save button says so too).
    if (timeMissing(draft.remind, draft.remindAt)) return;
    // An unchanged reminder is sent as it came, so the vault sees no edit of it.
    const remind = reminderOf(draft.remind, draft.remindAt, task.remind ?? null);
    next.remind = sameReminder(remind, task.remind) ? task.remind : remind;
    // Closes only this editor: another one opened while saving stays, with its draft.
    if (await ctx.run(() => api.tasksUpdate(task, next))) ctx.setEditing((open) => (open === task.id ? null : open));
  };
  return (
    <form onSubmit={save} aria-label={t("tasks:edit_label", { title: task.title })} style={{ display: "flex", flexDirection: "column", gap: 12, padding: "8px 8px 12px 48px" }}>
      <TextField label={t("tasks:field_title")} value={draft.title} onValue={set("title")} maxLength={MAX_TITLE} autoFocus />
      <TextField label={t("tasks:field_note")} value={draft.note} onValue={set("note")} maxLength={MAX_NOTE} multiline rows={3} />
      <div className="qn-pairs">
        <NativeField label={t("tasks:field_due")} type="date" value={draft.due} onValue={set("due")} />
        <NativeField label={t("tasks:field_time")} type="time" value={draft.at} onValue={set("at")} />
        <div className="qn-captioned">
          <span aria-hidden="true">{t("tasks:field_priority")}</span>
          <Select
            dense
            aria-label={t("tasks:field_priority")}
            value={draft.priority}
            onChange={(p) => setDraft((d) => ({ ...d, priority: p }))}
            options={PRIORITIES.map((p) => ({ value: p, label: t(`tasks:priority_${p}`) }))}
          />
        </div>
        <ReminderField
          choice={draft.remind}
          at={draft.remindAt}
          kept={task.remind ?? null}
          due={draft.due}
          time={draft.due ? draft.at : ""}
          onChoice={(c) => setDraft((d) => ({ ...d, remind: c }))}
          onAt={set("remindAt")}
        />
      </div>
      {live.link && (
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <span className="qn-caption qn-muted">{t("notetasks:linked_to")}</span>
          <LinkChip ctx={ctx} link={live.link} />
          {/* Unlinking saves at once; the draft keeps its own base, where the
              link is unchanged, so saving it later does not link it again. */}
          <Button icon="link_off" onClick={() => void ctx.run(() => api.tasksUpdate(live, { ...live, link: null }))}>
            {t("notetasks:unlink")}
          </Button>
        </div>
      )}
      <div className="qn-pairs">
        <TextField label={t("tasks:field_labels")} value={draft.labels} onValue={set("labels")} />
        <TextField label={t("tasks:field_project")} value={draft.project} onValue={set("project")} maxLength={200} />
      </div>
      <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
        <Button onClick={() => ctx.setEditing(null)}>{t("tasks:cancel")}</Button>
        <Button type="submit" variant="filled" disabled={!draft.title.trim() || timeMissing(draft.remind, draft.remindAt)}>
          {t("tasks:save")}
        </Button>
      </div>
    </form>
  );
}

/** A native day or time field (the Material text field has neither), named by its label,
 * which `hideLabel` leaves only to screen readers. */
function NativeField({ label, hideLabel, type, value, onValue }: { label: string; hideLabel?: boolean; type: "date" | "time"; value: string; onValue: (v: string) => void }) {
  const { t } = useT();
  return (
    <label className="qn-captioned">
      <span className={hideLabel ? "qn-sr-only" : undefined}>{label}</span>
      <span className="qn-native" data-empty={value ? undefined : type === "date" ? t("tasks:no_date") : t("tasks:no_time")}>
        <input
          type={type}
          value={value}
          onChange={(e) => onValue(e.target.value)}
        />
      </span>
    </label>
  );
}

/** A project's board: the first column, the named ones and "Done". Dropping a card on a
 * column moves it there (to the end, or before the card it lands on); dropping it on
 * "Done" completes it. */
function Board({ ctx, project, open }: { ctx: Ctx; project: ProjectView; open: Task[] }) {
  const api = useApi();
  const { t } = useT();
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const columns = boardColumns(project, open);
  const done = ctx.tasks.filter((x) => x.project === project.path && !!x.done_on && !x.trashed_on && !x.parent);

  const dropOn = (column: string | null, cards: Task[], target: string | null) => {
    const id = ctx.dragging.current;
    // A card dropped on itself stays where it is.
    if (!id || (id === target && cards.some((c) => c.id === id))) return;
    const move = dropBefore(cards, id, target);
    void ctx.run(() => api.tasksMove(id, { ...move, set_column: true, column }));
  };
  const addColumn = async (e: FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    if (await ctx.run(() => api.tasksSetColumns(project.path, [...project.columns, name.trim()]))) {
      setName("");
      setAdding(false);
    }
  };

  return (
    <div style={{ display: "flex", gap: 12, overflowX: "auto", alignItems: "flex-start", paddingBottom: 8 }}>
      {columns.map((c) => (
        <Column
          key={c.name ?? ""}
          title={c.name ?? t("tasks:column_first")}
          onDrop={(target) => dropOn(c.name, c.tasks, target)}
          onRemove={c.name === null ? undefined : () => void ctx.run(() => api.tasksSetColumns(project.path, project.columns.filter((x) => x !== c.name)))}
        >
          {c.tasks.map((card) => (
            <Card key={card.id} ctx={ctx} task={card} />
          ))}
          <QuickEntry place={{ project: project.path, column: c.name }} run={ctx.run} compact onOpenProject={ctx.onOpenProject} />
        </Column>
      ))}
      <Column
        title={t("tasks:column_done")}
        onDrop={() => {
          const id = ctx.dragging.current;
          if (id) void ctx.run(() => api.tasksComplete(id, todayIso()));
        }}
      >
        {done.map((card) => (
          <Card key={card.id} ctx={ctx} task={card} />
        ))}
      </Column>
      <div style={{ minWidth: 200 }}>
        {adding ? (
          <form onSubmit={addColumn} style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <TextField autoFocus label={t("tasks:column_name")} value={name} onValue={setName} maxLength={200} />
            <div style={{ display: "flex", gap: 4 }}>
              <Button onClick={() => setAdding(false)}>{t("tasks:cancel")}</Button>
              <Button type="submit" variant="filled" disabled={!name.trim()}>
                {t("tasks:create")}
              </Button>
            </div>
          </form>
        ) : (
          <Button icon="add" onClick={() => setAdding(true)}>
            {t("tasks:add_column")}
          </Button>
        )}
      </div>
    </div>
  );
}

/** One board column, a drop target for cards. `onDrop` gets the card the drop landed on
 * (to go just before it), or null for the column's empty part (to go to the end). */
function Column({ title, onDrop, onRemove, children }: { title: string; onDrop: (target: string | null) => void; onRemove?: () => void; children: ReactNode }) {
  const { t } = useT();
  const [over, setOver] = useState(false);
  return (
    <section
      aria-label={title}
      onDragOver={(e) => {
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setOver(false);
        if (!e.dataTransfer.types.includes(DRAG_TYPE)) return;
        const card = e.target instanceof Element ? e.target.closest("[data-task]") : null;
        onDrop(card?.getAttribute("data-task") ?? null);
      }}
      style={{ minWidth: 240, maxWidth: 280, flex: "0 0 auto", display: "flex", flexDirection: "column", gap: 6, padding: 8, borderRadius: 16, background: over ? "var(--md-sys-color-secondary-container)" : "var(--md-sys-color-surface-container-low)" }}
    >
      <div style={{ display: "flex", alignItems: "center" }}>
        <h3 className="qn-text" style={{ fontSize: 14, fontWeight: 650, flex: 1, margin: 0 }}>
          {title}
        </h3>
        {onRemove && <IconButton size="small" icon="close" label={t("tasks:remove_column", { name: title })} onClick={onRemove} />}
      </div>
      {children}
    </section>
  );
}

/** A task on the board, dragged between columns. A drop on it is handled by its column,
 * which reads `data-task` to put the dragged card just before this one. */
function Card({ ctx, task }: { ctx: Ctx; task: Task }) {
  return (
    <div
      data-task={task.id}
      draggable={!task.done_on}
      onDragStart={(e) => {
        ctx.dragging.current = task.id;
        e.dataTransfer.setData(DRAG_TYPE, task.id);
      }}
      onDragEnd={() => (ctx.dragging.current = null)}
    >
      <TaskLine ctx={ctx} task={task} siblings={null} onStep={() => undefined} />
      {ctx.editing === task.id && <TaskEditor ctx={ctx} task={task} />}
      <CardSubtasks ctx={ctx} task={task} above={[task.id]} />
      {ctx.addingTo === task.id && <QuickEntry place={{ parent: task.id }} run={ctx.run} compact onDone={() => ctx.setAddingTo(null)} />}
    </div>
  );
}

/** A card's subtasks, under it, so the board shows every task the list shows. They go
 * with the card when it is dragged (a drag that starts on one of them moves the card);
 * their order is changed in the list view. `above` stops a loop of parents. */
function CardSubtasks({ ctx, task, above }: { ctx: Ctx; task: Task; above: string[] }) {
  const kids = (ctx.kids.get(task.id) ?? []).filter((k) => !above.includes(k.id));
  if (kids.length === 0) return null;
  return (
    <ul style={{ listStyle: "none", margin: 0, paddingLeft: 16 }}>
      {kids.map((kid) => (
        <li key={kid.id}>
          <TaskLine ctx={ctx} task={kid} siblings={null} onStep={() => undefined} />
          {ctx.editing === kid.id && <TaskEditor ctx={ctx} task={kid} />}
          <CardSubtasks ctx={ctx} task={kid} above={[...above, kid.id]} />
          {ctx.addingTo === kid.id && <QuickEntry place={{ parent: kid.id }} run={ctx.run} compact onDone={() => ctx.setAddingTo(null)} />}
        </li>
      ))}
    </ul>
  );
}
