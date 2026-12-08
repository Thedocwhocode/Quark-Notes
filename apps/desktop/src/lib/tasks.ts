// What the Tasks tab shows, worked out from the task list the vault gives
// (phase 13, deliverable 2; docs/PLANEJADOR.md, sections 7 and 8). Pure
// functions only, so each view's rule is tested without a window.
import type { ProjectView, Task, TaskMove } from "./types";

/** Days a task stays in the trash before it is deleted for good. */
const TRASH_DAYS = 30;

/** The drag payload's type for a task, so a drop of anything else is ignored. */
export const DRAG_TYPE = "application/x-quark-task";

/** The views of the tab: the fixed ones and each project. */
export type TaskView =
  | { kind: "inbox" }
  | { kind: "upcoming" }
  | { kind: "done" }
  | { kind: "trash" }
  | { kind: "project"; path: string };

/** This device's calendar day as "YYYY-MM-DD": the planner reads no clock. */
export function todayIso(now: Date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

/** A "YYYY-MM-DD" day as a local date at midnight, the inverse of `todayIso`. */
export function parseIso(day: string): Date {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d);
}

/** Whole days from `from` to `to`, both "YYYY-MM-DD". */
export function daysBetween(from: string, to: string): number {
  const ms = (iso: string) => Date.UTC(Number(iso.slice(0, 4)), Number(iso.slice(5, 7)) - 1, Number(iso.slice(8, 10)));
  return Math.round((ms(to) - ms(from)) / 86_400_000);
}

/** Neither done nor in the trash. */
export function isOpen(t: Task): boolean {
  return !t.done_on && !t.trashed_on;
}

/** Open and with its day already past. */
export function isOverdue(t: Task, today: string): boolean {
  return isOpen(t) && !!t.due && t.due < today;
}

/** Days left before a task in the trash is deleted for good (0 at the most). */
export function trashDaysLeft(t: Task, today: string): number {
  return t.trashed_on ? Math.max(0, TRASH_DAYS - daysBetween(t.trashed_on, today)) : TRASH_DAYS;
}

/** Each task's subtasks outside the trash, in list order, by the parent's id: worked
 * out once per list, so drawing a row does not go through every task again. */
export type Children = Map<string, Task[]>;

/** The subtasks of every task (see `Children`). */
export function childrenMap(tasks: Task[]): Children {
  const kids: Children = new Map();
  for (const t of tasks) {
    if (!t.parent || t.trashed_on) continue;
    const list = kids.get(t.parent);
    if (list) list.push(t);
    else kids.set(t.parent, [t]);
  }
  return kids;
}

/** How many of a task's subtasks are done, of how many (those in the trash do not count). */
export function progress(kids: Children, id: string): { done: number; total: number } {
  const list = kids.get(id) ?? [];
  return { done: list.filter((t) => !!t.done_on).length, total: list.length };
}

/** The tasks of a nested view shown on their own line: those whose parent is not shown
 * there (done, in another project, missing), plus one task of each loop of parents,
 * which only a bad sync could make, so that no task of the view is ever hidden. */
function topLevel(kids: Children, picked: Task[]): Task[] {
  const ids = new Set(picked.map((t) => t.id));
  const parentOf = new Map<string, string>();
  for (const [parent, list] of kids) for (const k of list) parentOf.set(k.id, parent);
  // A task the rows already draw under a shown ancestor (even through a done task in
  // between, which the rows draw too) is not drawn again on its own line.
  const underShown = (t: Task) => {
    const seen = new Set([t.id]);
    for (let up = parentOf.get(t.id); up && !seen.has(up); up = parentOf.get(up)) {
      if (ids.has(up)) return true;
      seen.add(up);
    }
    return false;
  };
  const top = new Set(picked.filter((t) => !underShown(t)).map((t) => t.id));
  const reached = new Set<string>();
  // Marks what the tab draws under `t` (the same subtasks the rows draw), each task once.
  const reach = (t: Task) => {
    const stack = [t];
    while (stack.length) {
      const next = stack.pop() as Task;
      if (reached.has(next.id)) continue;
      reached.add(next.id);
      stack.push(...(kids.get(next.id) ?? []));
    }
  };
  picked.filter((t) => top.has(t.id)).forEach(reach);
  for (const t of picked) {
    if (reached.has(t.id)) continue;
    top.add(t.id);
    reach(t);
  }
  return picked.filter((t) => top.has(t.id));
}

/** Whether a task in the trash went in with its parent (the same day), so restoring the
 * parent brings it back and it is not listed again. A loop of parents shows them all. */
function wentWithParent(t: Task, byId: Map<string, Task>): boolean {
  const seen = new Set<string>();
  let at = t;
  for (;;) {
    const up = at.parent ? byId.get(at.parent) : undefined;
    if (!up || up.trashed_on !== at.trashed_on) return at !== t;
    if (seen.has(up.id)) return false;
    seen.add(up.id);
    at = up;
  }
}

/** The tasks a list view shows at its top level, in order. Subtasks show under their
 * parent in the inbox and a project; the other views list every task flat. */
export function viewTasks(tasks: Task[], view: TaskView, kids: Children = childrenMap(tasks)): Task[] {
  switch (view.kind) {
    case "inbox":
      return topLevel(kids, tasks.filter((t) => isOpen(t) && !t.project));
    case "project":
      return topLevel(kids, tasks.filter((t) => isOpen(t) && t.project === view.path));
    case "upcoming":
      return tasks
        .filter((t) => isOpen(t) && !!t.due)
        .sort((a, b) => (a.due ?? "").localeCompare(b.due ?? "") || (a.at ?? "").localeCompare(b.at ?? ""));
    case "done":
      return tasks.filter((t) => !!t.done_on && !t.trashed_on).sort((a, b) => (b.done_on ?? "").localeCompare(a.done_on ?? ""));
    case "trash": {
      const byId = new Map(tasks.map((t) => [t.id, t]));
      return tasks
        .filter((t) => !!t.trashed_on && !wentWithParent(t, byId))
        .sort((a, b) => (b.trashed_on ?? "").localeCompare(a.trashed_on ?? ""));
    }
  }
}

/** Upcoming tasks by day, the overdue ones together first (`day` null). */
export function upcomingGroups(tasks: Task[], today: string): { day: string | null; tasks: Task[] }[] {
  const groups: { day: string | null; tasks: Task[] }[] = [];
  for (const t of tasks) {
    const day = t.due && t.due < today ? null : (t.due ?? null);
    const last = groups[groups.length - 1];
    if (last && last.day === day) last.tasks.push(t);
    else groups.push({ day, tasks: [t] });
  }
  return groups;
}

/** A board column: `name` null is the first one, for tasks without a column. */
export interface BoardColumn {
  name: string | null;
  tasks: Task[];
}

/** A project's board: the first column (tasks without one, or in a column no longer
 * there), then its named columns; the "Done" column is drawn apart. */
export function boardColumns(project: ProjectView, open: Task[]): BoardColumn[] {
  const named = project.columns.map((name) => ({ name, tasks: open.filter((t) => t.column === name) }));
  const first = open.filter((t) => !t.column || !project.columns.includes(t.column));
  return [{ name: null, tasks: first }, ...named];
}

/** Projects as a tree for the side list: each with its depth, parents first and each
 * project's subprojects right under it ("A/B" before "A-Other", which plain text order
 * would put between them). */
export function projectTree(projects: ProjectView[]): { project: ProjectView; depth: number; name: string }[] {
  const bySegments = (a: ProjectView, b: ProjectView) => {
    const x = a.path.split("/");
    const y = b.path.split("/");
    for (let i = 0; i < Math.min(x.length, y.length); i++) {
      if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1;
    }
    return x.length - y.length;
  };
  return [...projects].sort(bySegments).map((project) => {
    const parts = project.path.split("/");
    return { project, depth: parts.length - 1, name: parts[parts.length - 1] };
  });
}

/** Where a task dropped on `target` lands among `siblings` (in order): just before it.
 * Without a target, at the end. The dragged task itself is left out of the count. */
export function dropBefore(siblings: Task[], dragged: string, target: string | null): TaskMove {
  // Dropped on itself: its own neighbours, so it stays where it is.
  const self = target === dragged ? siblings.findIndex((t) => t.id === dragged) : -1;
  if (self >= 0) return { after: siblings[self - 1]?.id ?? null, before: siblings[self + 1]?.id ?? null };
  const rest = siblings.filter((t) => t.id !== dragged);
  const at = target === null ? rest.length : rest.findIndex((t) => t.id === target);
  const i = at < 0 ? rest.length : at;
  return { after: rest[i - 1]?.id ?? null, before: rest[i]?.id ?? null };
}

/** Where a task lands one step up (-1) or down (+1) among `siblings`, or null when it is
 * already at that end. */
export function stepMove(siblings: Task[], id: string, step: -1 | 1): TaskMove | null {
  const i = siblings.findIndex((t) => t.id === id);
  const j = i + step;
  if (i < 0 || j < 0 || j >= siblings.length) return null;
  // Down: after the next one. Up: before the previous one.
  return step === 1
    ? { after: siblings[j].id, before: siblings[j + 1]?.id ?? null }
    : { after: siblings[j - 1]?.id ?? null, before: siblings[j].id };
}
