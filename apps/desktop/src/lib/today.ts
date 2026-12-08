// The rules of the Today tab (phase 13, deliverable 3; docs/PLANEJADOR.md,
// section 9), kept apart from the screen so they are tested on their own:
// which tasks belong to a day, where each block sits on the 15-minute grid,
// how blocks that overlap share the width, and the planned time against
// the planned hours of the day.
import { isOpen, isOverdue, parseIso, todayIso } from "./tasks";
import type { DayHours, Task } from "./types";

/** Minutes in one slot of the grid. */
export const SLOT_MIN = 15;
/** Minutes in a day. */
export const DAY_MIN = 24 * 60;
/** How long a block lasts when its task has no estimate. */
const DEFAULT_BLOCK_MIN = 30;
/** The drag payload that says where in a block it was grabbed, in minutes
 * from its start, so a moved block lands where it is let go. */
export const GRAB_TYPE = "application/x-quark-grab";

/** "HH:MM" as minutes since midnight; `null` for anything else. */
export function toMinutes(hm: string | null | undefined): number | null {
  const m = /^(\d{2}):(\d{2})$/.exec(hm ?? "");
  if (!m) return null;
  const h = Number(m[1]);
  const min = Number(m[2]);
  return h < 24 && min < 60 ? h * 60 + min : null;
}

/** Minutes since midnight as "HH:MM", held inside the day. */
export function fromMinutes(minutes: number): string {
  const m = Math.min(DAY_MIN - 1, Math.max(0, Math.round(minutes)));
  return `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
}

/** A minute as the start of a slot, held inside the day: the slot it falls
 * in (a pointer over the grid), or with `nearest` the closest slot edge (a
 * moved block's top, so a small slip does not drop it a whole slot). */
export function toSlot(minutes: number, nearest = false): number {
  const slot = (nearest ? Math.round : Math.floor)(minutes / SLOT_MIN) * SLOT_MIN;
  return Math.min(DAY_MIN - SLOT_MIN, Math.max(0, slot));
}

/** Where a block that starts at `start` ends while its lower edge is held at
 * minute `edge`: a whole number of slots from its own start (so a block put
 * at 09:10 grows 15 minutes at a time too), one slot at least, cut at midnight. */
export function resizedEnd(start: number, edge: number): number {
  const length = Math.max(SLOT_MIN, Math.round((edge - start) / SLOT_MIN) * SLOT_MIN);
  return Math.min(DAY_MIN, start + length);
}

/** An ISO date moved by `n` days, on the local calendar. */
export function addDays(day: string, n: number): string {
  const date = parseIso(day);
  date.setDate(date.getDate() + n);
  return todayIso(date);
}

/** The seven days of the week that holds `day`, Monday first. */
export function weekOf(day: string): string[] {
  // getDay: Sunday is 0; Monday-first puts it at the end.
  const back = (parseIso(day).getDay() + 6) % 7;
  const monday = addDays(day, -back);
  return Array.from({ length: 7 }, (_, i) => addDays(monday, i));
}

/** Whether the side list of `day` marks a task late: only on today. */
export function isLateOn(t: Task, day: string, today: string): boolean {
  return day === today && isOverdue(t, today);
}

/** The tasks the side list shows for `day`: open ones due that day and,
 * on today, the late ones too (late first, then by time, then list order). */
export function dayTasks(tasks: Task[], day: string, today: string): Task[] {
  const late = (t: Task) => isLateOn(t, day, today);
  return tasks
    .map((t, i) => ({ t, i }))
    .filter(({ t }) => isOpen(t) && (t.due === day || late(t)))
    .sort((a, b) => {
      const byLate = Number(late(b.t)) - Number(late(a.t));
      if (byLate) return byLate;
      const at = toMinutes(a.t.at) ?? DAY_MIN;
      const bt = toMinutes(b.t.at) ?? DAY_MIN;
      return at - bt || a.i - b.i;
    })
    .map(({ t }) => t);
}

/** How long a task's block lasts: its estimate, or the default without one. */
export function blockLength(t: Task): number {
  return t.estimate_min && t.estimate_min > 0 ? t.estimate_min : DEFAULT_BLOCK_MIN;
}

/** A task drawn on a day's grid. */
export interface Block {
  task: Task;
  /** Minutes since midnight. */
  start: number;
  /** Minutes since midnight, cut at the end of the day. */
  end: number;
  /** Which of the side-by-side lanes it takes, from 0. */
  lane: number;
  /** How many lanes its group of overlapping blocks needs. */
  lanes: number;
}

/** The blocks of `day`: every task with that day and a time, done ones
 * included (they were planned), none from the trash. Blocks that overlap
 * share the width: each takes the first free lane, and every block in a
 * group of overlapping blocks is drawn with the group's lane count. */
export function dayBlocks(tasks: Task[], day: string): Block[] {
  const placed = tasks
    .filter((t) => !t.trashed_on && t.due === day && toMinutes(t.at) !== null)
    .map((task) => {
      const start = toMinutes(task.at) as number;
      return { task, start, end: Math.min(DAY_MIN, start + blockLength(task)), lane: 0, lanes: 1 };
    })
    .sort((a, b) => a.start - b.start || b.end - a.end);
  let group: Block[] = [];
  let groupEnd = -1;
  /** Gives every block of the finished group the group's lane count. */
  const close = () => {
    const lanes = group.reduce((n, b) => Math.max(n, b.lane + 1), 1);
    for (const b of group) b.lanes = lanes;
    group = [];
  };
  for (const block of placed) {
    if (block.start >= groupEnd) close();
    // The first lane whose last block in this group has ended.
    let lane = 0;
    while (group.some((b) => b.lane === lane && b.end > block.start)) lane++;
    block.lane = lane;
    group.push(block);
    groupEnd = Math.max(groupEnd, block.end);
  }
  close();
  return placed;
}

/** Minutes booked on the grid that day (the sum of its blocks). */
export function plannedMinutes(blocks: Block[]): number {
  return blocks.reduce((sum, b) => sum + (b.end - b.start), 0);
}

/** Minutes in the planned hours of the day. */
export function dayLength(hours: DayHours): number {
  const start = toMinutes(hours.start) ?? 0;
  const end = toMinutes(hours.end) ?? 0;
  return Math.max(0, end - start);
}

/** A length in minutes as the bar reads it: "2h30", "45min", "3h". */
export function lengthLabel(minutes: number): string {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (!h) return `${m}min`;
  return m ? `${h}h${String(m).padStart(2, "0")}` : `${h}h`;
}
