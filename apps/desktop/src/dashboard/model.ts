// The dashboard note's rules on the screen side (phase 11, deliverable 1c):
// a change shown at once the way the vault will keep it, the moves the
// keyboard makes, and what each block shows, worked out from the notes and
// the task list the app already reads.
//
// The vault checks every change again (crates/qn-core/src/dashboard.rs);
// these rules only spare a round trip and keep what is shown in step. What
// a block shows is never stored: it is read fresh each time the board is
// drawn, so it never goes stale.
//
// Analogy: a cork board of index cards. These functions are the person who
// pins the cards in order and reads what each card points to; the cards
// themselves only say how big they are and where to look.
import type {
  BlockKind,
  BlockSource,
  CountKind,
  DashBlock,
  DashboardOp,
  DashboardView,
  NoteSummary,
  Task,
} from "../lib/types";
import { placed } from "../lib/placed";
import { daysBetween, isOpen } from "../lib/tasks";

/** Limits the vault keeps (same values as in dashboard.rs). */
const COLUMNS = 12;
const MAX_ROWS = 6;
export const MAX_BLOCKS = 64;
export const MAX_TITLE = 200;
export const MAX_BLOCK_TITLE = 80;
export const LIST_MIN = 3;
export const LIST_MAX = 20;

/** The kinds in the order the "add" menu offers them. */
export const KINDS: BlockKind[] = ["note", "list", "tasks", "counter"];
/** The numbers a counter can show, in the order its menu offers them. */
export const COUNTS: CountKind[] = ["notes", "openTasks", "dueWeek", "doneWeek"];

/** Width and height a new block of `kind` starts with (same as dashboard.rs). */
function defaultSize(kind: BlockKind): { w: number; h: number } {
  switch (kind) {
    case "note":
      return { w: 4, h: 2 };
    case "list":
      return { w: 4, h: 3 };
    case "tasks":
      return { w: 6, h: 3 };
    case "counter":
      return { w: 3, h: 1 };
  }
}

/** What a new block of `kind` reads until told otherwise (same as dashboard.rs). */
function defaultSource(kind: BlockKind): BlockSource {
  switch (kind) {
    case "note":
      return { note: null };
    case "list":
      return { folder: null, limit: 5 };
    case "tasks":
      return {};
    case "counter":
      return { count: "notes" };
  }
}

/** The dashboard after one change, as the vault will keep it. */
export function applyOp(v: DashboardView, op: DashboardOp): DashboardView {
  const edit = (id: string, change: (b: DashBlock) => DashBlock) => ({
    ...v,
    blocks: v.blocks.map((b) => (b.id === id ? change(b) : b)),
  });
  switch (op.op) {
    case "setTitle":
      return { ...v, title: op.title };
    case "addBlock": {
      const size = defaultSize(op.kind);
      const block: DashBlock = {
        id: op.id,
        kind: op.kind,
        w: op.w ?? size.w,
        h: op.h ?? size.h,
        title: "",
        source: op.source ?? defaultSource(op.kind),
      };
      return { ...v, blocks: placed(v.blocks, block, op.after) };
    }
    case "moveBlock": {
      const b = v.blocks.find((x) => x.id === op.id);
      return b ? { ...v, blocks: placed(v.blocks, b, op.after) } : v;
    }
    case "resize":
      return edit(op.id, (b) => ({ ...b, w: op.w, h: op.h }));
    case "setBlockTitle":
      return edit(op.id, (b) => ({ ...b, title: op.title }));
    case "setSource":
      return edit(op.id, (b) => ({ ...b, source: op.source }));
    case "removeBlock":
      return { ...v, blocks: v.blocks.filter((b) => b.id !== op.id) };
  }
}

/** The change that moves block `id` one place earlier (`by` -1) or later
 * (`by` 1) in reading order; `null` at either end. */
export function shiftOp(v: DashboardView, id: string, by: -1 | 1): DashboardOp | null {
  const at = v.blocks.findIndex((b) => b.id === id);
  const to = at + by;
  if (at < 0 || to < 0 || to >= v.blocks.length) return null;
  const rest = v.blocks.filter((b) => b.id !== id);
  return { op: "moveBlock", id, after: rest[to - 1]?.id };
}

/** The change that grows or shrinks block `id` by `dw` columns and `dh`
 * rows, kept inside the grid; `null` when it would not change. */
export function resizeOp(v: DashboardView, id: string, dw: number, dh: number): DashboardOp | null {
  const b = v.blocks.find((x) => x.id === id);
  if (!b) return null;
  const w = Math.min(COLUMNS, Math.max(1, b.w + dw));
  const h = Math.min(MAX_ROWS, Math.max(1, b.h + dh));
  return w === b.w && h === b.h ? null : { op: "resize", id, w, h };
}

/** Whether open task `t` is due today or in the six days after it, late
 * ones too (their distance from today is negative). */
function dueThisWeek(t: Task, today: string): boolean {
  return isOpen(t) && !!t.due && daysBetween(today, t.due) <= 6;
}

/** The open tasks due by the end of the week ahead, late ones first, then
 * by day and title: what the tasks block lists. Subtasks are left out, as
 * their parent already stands for them. */
export function weekTasks(tasks: Task[], today: string): Task[] {
  return tasks
    .filter((t) => !t.parent && dueThisWeek(t, today))
    .sort((a, b) => (a.due ?? "").localeCompare(b.due ?? "") || a.title.localeCompare(b.title));
}

/** The number a counter of `kind` shows: notes in the vault, open tasks,
 * open tasks due by the end of the week ahead (late ones too), or tasks
 * done in the last seven days. Subtasks count like any task. */
export function countOf(kind: CountKind, notes: NoteSummary[], tasks: Task[], today: string): number {
  switch (kind) {
    case "notes":
      return notes.length;
    case "openTasks":
      return tasks.filter(isOpen).length;
    case "dueWeek":
      return tasks.filter((t) => dueThisWeek(t, today)).length;
    case "doneWeek":
      return tasks.filter((t) => !t.trashed_on && !!t.done_on && daysBetween(t.done_on, today) < 7).length;
  }
}

/** The `limit` notes changed most recently, of folder `folder` (all when
 * `null`), leaving out the dashboard `self`: what a list block shows. */
export function newestNotes(notes: NoteSummary[], folder: string | null, limit: number, self: string): NoteSummary[] {
  return notes
    .filter((n) => n.id !== self && (folder === null || n.folder_id === folder))
    .sort((a, b) => b.updated_at - a.updated_at)
    .slice(0, limit);
}
