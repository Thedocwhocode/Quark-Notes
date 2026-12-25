// The Today tab (phase 13, deliverable 3; docs/PLANEJADOR.md, section 9):
// the day's tasks on one side and the day's grid in 15-minute slots on the
// other. Dragging a task onto the grid books its time (the task gets that
// day and hour); its block lasts its estimate, and dragging the block's
// lower edge changes the estimate. A bar shows the time booked against the
// planned hours of the day, and a week view gives the same grid for seven
// days. Every change goes through the same task list as the Tasks tab, so
// it is kept in the vault and synced; `version` changes when sync brought
// changes from another device.
import { useCallback, useEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { Alert, Button, Checkbox, IconButton, Popover, Progress, Segmented, Select } from "../ui";
import { useApi } from "../lib/context";
import { getLocale, useT } from "../i18n";
import type { DayHours, Task } from "../lib/types";
import { DRAG_TYPE, parseIso, todayIso } from "../lib/tasks";
import { type Run, useTaskList } from "../lib/taskList";
import {
  addDays,
  type Block,
  blockLength,
  dayBlocks,
  dayLength,
  dayTasks,
  DAY_MIN,
  fromMinutes,
  GRAB_TYPE,
  isLateOn,
  lengthLabel,
  plannedMinutes,
  resizedEnd,
  SLOT_MIN,
  toMinutes,
  toSlot,
  weekOf,
} from "../lib/today";

/** Pixels per minute on the grid: an hour is 48 px, a slot 12 px. */
const PX_PER_MIN = 0.8;
/** The lengths offered for a block from the keyboard, in minutes. */
const LENGTHS = [15, 30, 45, 60, 90, 120, 180, 240];

/** Saves a task with only the given fields changed; true when it was saved. */
type Book = (task: Task, change: Partial<Task>) => Promise<boolean>;

/** The one way the tab saves a task. The vault writes only the fields that
 * differ from the task given as shown, so two quick changes of the same task
 * made over the same read would lose the second when it puts a field back
 * (10:00, then 09:00 again over a list that still says 09:00). So saves of
 * one task run one after another, and while the list has not been read
 * again each starts from what the save before it left: its change when it
 * was kept, the task as it was when it was refused. */
function useBook(run: Run): Book {
  const api = useApi();
  // Per task: the copy from the list the last save was asked over, and the
  // task as stored once that save is over.
  const pending = useRef(new Map<string, { from: Task; stored: Promise<Task> }>());
  return useCallback(
    (task: Task, change: Partial<Task>) => {
      const prev = pending.current.get(task.id);
      const after = prev ? prev.stored.then((stored) => (prev.from === task ? stored : task)) : Promise.resolve(task);
      const job = after.then(async (shown) => {
        const edited = { ...shown, ...change };
        const ok = await run(() => api.tasksUpdate(shown, edited));
        return { ok, stored: ok ? edited : shown };
      });
      pending.current.set(task.id, { from: task, stored: job.then((r) => r.stored) });
      return job.then((r) => r.ok);
    },
    [api, run],
  );
}

/** The tab. `version` changes when sync brought changes from another device. */
export function TodayView({ version }: { version: number }) {
  const { t } = useT();
  const api = useApi();
  const { list, error, setError, today, run } = useTaskList(version);
  const book = useBook(run);
  const [mode, setMode] = useState<"day" | "week">("day");
  // The day being looked at; null follows today, also when the day turns.
  const [picked, setPicked] = useState<string | null>(null);
  const day = picked ?? today;
  const tasks = useMemo(() => list?.tasks ?? [], [list]);
  const side = useMemo(() => dayTasks(tasks, day, today), [tasks, day, today]);
  // Each shown day's blocks, worked out once per list and not on every draw.
  const blocks = useMemo(() => {
    const days = mode === "day" ? [day] : weekOf(day);
    return new Map(days.map((d) => [d, dayBlocks(tasks, d)]));
  }, [tasks, mode, day]);
  // The bar counts the picked day (the header's title), also in the week view.
  const planned = plannedMinutes(blocks.get(day) ?? []);

  /** Moves the view one day or one week, back (`-1`) or ahead (`1`). */
  const step = (n: number) => setPicked(addDays(day, mode === "day" ? n : 7 * n));
  /** Saves the planned hours of the day; true when they were saved. */
  const setHours = (next: DayHours) => run(() => api.tasksSetDay(next));

  return (
    <div style={{ display: "grid", gridTemplateRows: "auto minmax(0, 1fr)", height: "100%", minWidth: 0 }}>
      {/* The header and the error share the first row, so the planner keeps
          the row that takes the rest of the height while an error shows. */}
      <div>
        <header style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 8, padding: "12px 16px", borderBottom: "1px solid var(--md-sys-color-outline-variant)" }}>
          <h2 className="qn-title" style={{ margin: 0, marginRight: 8 }}>
            {dayTitle(day, today, t("today:today"))}
          </h2>
          {/* Keyed by the view: the Material button keeps its first label in its own
              shadow, so a new label for the week view draws a new button. */}
          <IconButton key={`prev-${mode}`} size="small" icon="chevron_left" label={mode === "day" ? t("today:previous_day") : t("today:previous_week")} onClick={() => step(-1)} />
          <IconButton size="small" icon="today" label={t("today:go_today")} disabled={day === today} onClick={() => setPicked(null)} />
          <IconButton key={`next-${mode}`} size="small" icon="chevron_right" label={mode === "day" ? t("today:next_day") : t("today:next_week")} onClick={() => step(1)} />
          <Segmented
            dense
            aria-label={t("today:show_as")}
            value={mode}
            onChange={setMode}
            options={[
              { value: "day", label: t("today:show_day"), text: t("today:show_day") },
              { value: "week", label: t("today:show_week"), text: t("today:show_week") },
            ]}
          />
          <div style={{ flex: 1 }} />
          {/* The hours and the bar wait for the first read, so a change made
              before it never writes the default hours over the saved ones. */}
          {list && <DayBar hours={list.day} planned={planned} onHours={setHours} />}
        </header>
        {error && (
          <div style={{ padding: "8px 16px 0" }}>
            <Alert severity="error" onClose={() => setError(null)}>
              {error}
            </Alert>
          </div>
        )}
      </div>
      {list && (
        <div style={{ display: "grid", gridTemplateColumns: "280px minmax(0, 1fr)", minHeight: 0 }}>
          <SideList day={day} today={today} tasks={side} run={run} book={book} />
          <Grid blocks={blocks} today={today} tasks={tasks} hours={list.day} run={run} book={book} onPick={(d) => setPicked(d === today ? null : d)} picked={day} />
        </div>
      )}
    </div>
  );
}

/** The planned hours of the day and the bar of time booked against them. */
function DayBar({ hours, planned, onHours }: { hours: DayHours; planned: number; onHours: (next: DayHours) => Promise<boolean> }) {
  const { t } = useT();
  const capacity = dayLength(hours);
  // The pair as last sent, and the saves in order: the vault keeps the
  // whole pair, so a quick change of both ends must send the second over
  // the first, not over the old pair. A read only replaces the draft once no
  // save is waiting: a read between two saves holds the first but not the
  // second, and a third change made over it would drop the second.
  const draft = useRef(hours);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const pending = useRef(0);
  useEffect(() => {
    if (pending.current === 0) draft.current = hours;
  }, [hours]);
  /** Saves one end over the pair as last sent; an end not after the start is refused. */
  const save = (change: Partial<DayHours>) => {
    const before = draft.current;
    const next = { ...before, ...change };
    if (next.start >= next.end) return false;
    draft.current = next;
    pending.current += 1;
    const job = queue.current.then(() => onHours(next));
    queue.current = job;
    return job.then((ok) => {
      pending.current -= 1;
      // Refused: the pair goes back, unless a newer one was sent since.
      if (!ok && draft.current === next) draft.current = before;
      return ok;
    });
  };
  return (
    <>
      <TimeInput label={t("today:day_start")} value={hours.start} onCommit={(start) => save({ start })} />
      <TimeInput label={t("today:day_end")} value={hours.end} onCommit={(end) => save({ end })} />
      <div style={{ minWidth: 180 }}>
        <span className="qn-caption" aria-live="polite">
          {t("today:planned", { planned: lengthLabel(planned), capacity: lengthLabel(capacity) })}
        </span>
        <Progress value={capacity ? Math.min(1, planned / capacity) : 0} aria-label={t("today:planned_label")} tone={planned > capacity ? "error" : undefined} />
      </div>
    </>
  );
}

/** The header's title: "Hoje" for today, else the date in the person's language. */
function dayTitle(day: string, today: string, todayWord: string): string {
  if (day === today) return todayWord;
  return new Intl.DateTimeFormat(getLocale(), { weekday: "long", day: "numeric", month: "long" }).format(parseIso(day));
}

/** The day's open tasks: each can be dragged onto the grid, or given a time
 * and a length from the keyboard; late ones are marked. */
function SideList({ day, today, tasks, run, book }: { day: string; today: string; tasks: Task[]; run: Run; book: Book }) {
  const { t } = useT();
  const api = useApi();
  return (
    <section aria-label={t("today:list_label")} style={{ borderRight: "1px solid var(--md-sys-color-outline-variant)", overflow: "auto", padding: 8 }}>
      {tasks.length === 0 && <p className="qn-body qn-muted" style={{ margin: 8 }}>{t("today:empty")}</p>}
      <ul style={{ listStyle: "none", margin: 0, padding: 0, display: "flex", flexDirection: "column", gap: 4 }}>
        {tasks.map((task) => {
          const late = isLateOn(task, day, today);
          return (
            <li
              key={task.id}
              draggable
              onDragStart={(e) => {
                e.dataTransfer.setData(DRAG_TYPE, task.id);
                e.dataTransfer.effectAllowed = "move";
              }}
              style={{ padding: 8, borderRadius: 12, background: "var(--md-sys-color-surface-container)", cursor: "grab" }}
            >
              <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <Checkbox checked={false} aria-label={t("tasks:complete_label", { title: task.title })} onChange={() => void run(() => api.tasksComplete(task.id, todayIso()))} />
                <span className="qn-body" style={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>{task.title}</span>
                {late && <span className="qn-caption" style={{ color: "var(--md-sys-color-error)" }}>{t("today:late")}</span>}
              </div>
              <div style={{ display: "flex", gap: 6, marginTop: 4 }}>
                <TimeInput
                  label={t("today:time_label", { title: task.title })}
                  value={task.due === day && task.at ? task.at : ""}
                  clearable
                  onCommit={(at) => book(task, at ? { due: day, at } : { at: null })}
                />
                <Select
                  dense
                  aria-label={t("today:length_label", { title: task.title })}
                  value={String(blockLength(task))}
                  options={withCurrent(LENGTHS, blockLength(task)).map((n) => ({ value: String(n), label: lengthLabel(n) }))}
                  onChange={(n) => void book(task, { estimate_min: Number(n) })}
                />
              </div>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/** A time typed or picked with the system's own time field, kept to the
 * 15-minute grid. It is saved when the field is left or Enter is pressed,
 * and only when it was edited, so a time typed digit by digit is written
 * once and leaving after Enter writes nothing more; an emptied field clears
 * the time only where `clearable` allows it, and anything refused goes back
 * to the saved value. The field is never redrawn, so focus stays on it
 * after Enter; a new saved value is shown when the field is not in use, or
 * when it is left with nothing typed.
 * One plain field per row keeps a long day light, where a list of 96 slots
 * per row would not. */
function TimeInput({ label, value, clearable, onCommit }: { label: string; value: string; clearable?: boolean; onCommit: (value: string) => false | Promise<boolean> }) {
  const { t } = useT();
  const field = useRef<HTMLInputElement>(null);
  /** Marks a field with no time in it, since some webviews draw the time now
   * in an empty one, as if it were set. By hand: a redraw here would put the
   * saved value over what is being typed. */
  const markEmpty = (el: HTMLInputElement) => {
    const box = el.parentElement!;
    if (el.value) delete box.dataset.empty;
    else box.dataset.empty = t("tasks:no_time");
  };
  /** Puts `v` in the field. */
  const put = (el: HTMLInputElement, v: string) => {
    el.value = v;
    markEmpty(el);
  };
  // Typed since the last save; and what was last sent, until the saved value catches up.
  const edited = useRef(false);
  const sent = useRef<string | null>(null);
  // The saved value as of now, for a refusal that comes back later; and a
  // number per save, so only the latest one may put the field back.
  const latest = useRef(value);
  const saves = useRef(0);
  useEffect(() => {
    latest.current = value;
    sent.current = null;
    const el = field.current;
    if (el && document.activeElement !== el) el.value = value;
  }, [value]);
  // On every drawing, so the words follow the app's language.
  useEffect(() => markEmpty(field.current!));

  /** Saves what the field holds, snapped to its slot, or puts the saved value back. */
  const commit = (el: HTMLInputElement) => {
    if (!edited.current) {
      // Nothing typed: show the saved value, which may have changed (by
      // sync) while the field was in use.
      put(el, sent.current ?? value);
      return;
    }
    edited.current = false;
    const minutes = toMinutes(el.value);
    const next = minutes === null ? "" : fromMinutes(toSlot(minutes));
    const shown = sent.current ?? value;
    if (next === shown || (!next && !clearable)) {
      put(el, shown);
      return;
    }
    sent.current = next;
    put(el, next);
    const mine = ++saves.current;
    void Promise.resolve(onCommit(next)).then((ok) => {
      // Kept, or a later save owns the field now.
      if (ok !== false || mine !== saves.current) return;
      // Refused, now or once the save came back: show the saved value again,
      // unless something new was typed meanwhile.
      sent.current = null;
      if (field.current && !edited.current) put(field.current, latest.current);
    });
  };
  return (
    <span className="qn-native">
      <input
        ref={field}
        type="time"
        step={SLOT_MIN * 60}
        aria-label={label}
        defaultValue={value}
        onChange={(e) => {
          edited.current = true;
          markEmpty(e.target);
        }}
        onBlur={(e) => commit(e.currentTarget)}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit(e.currentTarget);
        }}
        style={{ font: "inherit", fontSize: 14, padding: "4px 6px", borderRadius: 8, border: "1px solid var(--md-sys-color-outline)", background: "transparent", color: "var(--md-sys-color-on-surface)", minWidth: 0 }}
      />
    </span>
  );
}

/** The offered lengths, with the task's own when it is not one of them. */
function withCurrent(lengths: number[], current: number): number[] {
  return lengths.includes(current) ? lengths : [...lengths, current].sort((a, b) => a - b);
}

/** One grid column per day, sharing the hour ruler; scrolled to the start
 * of the planned day when it opens. */
function Grid({ blocks, today, tasks, hours, run, book, onPick, picked }: { blocks: Map<string, Block[]>; today: string; tasks: Task[]; hours: DayHours; run: Run; book: Book; onPick: (day: string) => void; picked: string }) {
  const { t } = useT();
  const days = [...blocks.keys()];
  const scroller = useRef<HTMLDivElement>(null);
  const start = toMinutes(hours.start) ?? 0;
  const end = toMinutes(hours.end) ?? DAY_MIN;
  // Only when the tab opens (the first start), so a change of hours does not jump the view.
  const opening = useRef(start);
  useEffect(() => {
    if (scroller.current) scroller.current.scrollTop = Math.max(0, opening.current - 30) * PX_PER_MIN;
  }, []);
  const week = days.length > 1;
  const locale = getLocale();
  const format = useMemo(() => new Intl.DateTimeFormat(locale, { weekday: "short", day: "numeric" }), [locale]);
  /** A day's short name for its header and its grid's label ("ter., 9"). */
  const label = (d: string) => format.format(parseIso(d));
  return (
    <div ref={scroller} style={{ overflow: "auto", minWidth: 0 }}>
      {week && (
        <div style={{ display: "grid", gridTemplateColumns: `48px repeat(${days.length}, minmax(96px, 1fr))`, position: "sticky", top: 0, zIndex: 2, background: "var(--md-sys-color-surface-container-low)" }}>
          <span />
          {days.map((d) => (
            <button
              key={d}
              type="button"
              aria-pressed={d === picked}
              onClick={() => onPick(d)}
              className="qn-label"
              style={{ border: 0, padding: 6, cursor: "pointer", background: d === picked ? "var(--md-sys-color-secondary-container)" : "transparent", fontWeight: d === today ? 700 : 400 }}
            >
              {label(d)}
            </button>
          ))}
        </div>
      )}
      <div style={{ display: "grid", gridTemplateColumns: `48px repeat(${days.length}, minmax(96px, 1fr))`, position: "relative" }}>
        <div aria-hidden style={{ position: "relative", height: DAY_MIN * PX_PER_MIN }}>
          {Array.from({ length: 24 }, (_, h) => (
            <span key={h} className="qn-caption qn-muted" style={{ position: "absolute", top: h * 60 * PX_PER_MIN - 7, right: 6 }}>
              {h ? fromMinutes(h * 60) : ""}
            </span>
          ))}
        </div>
        {days.map((d) => (
          <DayColumn key={d} day={d} today={today} blocks={blocks.get(d) ?? []} tasks={tasks} start={start} end={end} run={run} book={book} label={t("today:grid_label", { day: label(d) })} />
        ))}
      </div>
    </div>
  );
}

/** One day's grid: hour lines, the planned hours shaded, a line at the
 * current time today, and the blocks. A task dropped here is booked at the
 * slot under the pointer (a dragged block keeps where it was grabbed). */
function DayColumn({ day, today, blocks, tasks, start, end, run, book, label }: { day: string; today: string; blocks: Block[]; tasks: Task[]; start: number; end: number; run: Run; book: Book; label: string }) {
  const column = useRef<HTMLDivElement>(null);
  const now = useNow(day === today);
  // While a block's edge is dragged: its id and the end under the pointer.
  const [resize, setResize] = useState<{ id: string; end: number } | null>(null);

  /** The minute of the day under a pointer height on the screen. */
  const minuteAt = (clientY: number) => {
    const top = column.current?.getBoundingClientRect().top ?? 0;
    return (clientY - top) / PX_PER_MIN;
  };
  /** Books a dropped task at the slot under the pointer; a moved block keeps
   * where it was grabbed and lands on the nearest slot edge. A block let go
   * where it already was writes nothing. */
  const drop = (e: DragEvent) => {
    if (!e.dataTransfer.types.includes(DRAG_TYPE)) return;
    e.preventDefault();
    const id = e.dataTransfer.getData(DRAG_TYPE);
    const task = tasks.find((x) => x.id === id);
    if (!task) return;
    const grabbed = e.dataTransfer.types.includes(GRAB_TYPE);
    const grab = Number(e.dataTransfer.getData(GRAB_TYPE)) || 0;
    const at = fromMinutes(toSlot(minuteAt(e.clientY) - grab, grabbed));
    if (task.due === day && task.at === at) return;
    void book(task, { due: day, at });
  };

  return (
    <div
      ref={column}
      role="group"
      aria-label={label}
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes(DRAG_TYPE)) e.preventDefault();
      }}
      onDrop={drop}
      style={{
        position: "relative",
        height: DAY_MIN * PX_PER_MIN,
        borderLeft: "1px solid var(--md-sys-color-outline-variant)",
        // An hour line every 60 minutes over the shaded planned hours.
        background: `repeating-linear-gradient(to bottom, var(--md-sys-color-outline-variant) 0 1px, transparent 1px ${60 * PX_PER_MIN}px), linear-gradient(to bottom, transparent ${start * PX_PER_MIN}px, var(--md-sys-color-surface-container) ${start * PX_PER_MIN}px ${end * PX_PER_MIN}px, transparent ${end * PX_PER_MIN}px)`,
      }}
    >
      {now !== null && <div aria-hidden style={{ position: "absolute", left: 0, right: 0, top: now * PX_PER_MIN, borderTop: "2px solid var(--md-sys-color-error)", zIndex: 1 }} />}
      {blocks.map((b) => (
        <BlockCard key={b.task.id} block={b} run={run} book={book} end={resize?.id === b.task.id ? resize.end : b.end} onResize={(e) => setResize(e)} minuteAt={minuteAt} />
      ))}
    </div>
  );
}

/** Minutes since midnight on this device's clock. */
function minutesNow(): number {
  const d = new Date();
  return d.getHours() * 60 + d.getMinutes();
}

/** Minutes since midnight now, read again when it is switched on and at the
 * turn of every minute; null when not shown. */
function useNow(on: boolean): number | null {
  const [now, setNow] = useState(minutesNow);
  useEffect(() => {
    if (!on) return;
    setNow(minutesNow());
    /** Waits for the next turn of the minute, reads the clock, and waits again. */
    const next = () => setTimeout(tick, 60_000 - (Date.now() % 60_000));
    const tick = () => {
      setNow(minutesNow());
      timer = next();
    };
    let timer = next();
    return () => clearTimeout(timer);
  }, [on]);
  return on ? now : null;
}

/** Blocks shorter than this many minutes are too low for their controls
 * (a 30-minute block is 22 px high), so they show one line that opens them. */
const COMPACT_MIN = 60;
/** Blocks lower than this many pixels get no resize edge: on a few-minute
 * block the edge would cover the whole line and hide its panel from the
 * mouse. Their length is changed from the side list, as by keyboard. */
const HANDLE_MIN_PX = 8;

/** A booked task on the grid: drag it to another slot or day, drag its
 * lower edge to change its length, tick it done or take it off the grid.
 * The card is exactly as tall as its time, so blocks side by side never
 * overlap; a short one shows its title and time on one line, and a click
 * (or Enter) on it opens a small panel with the same actions. */
function BlockCard({ block, run, book, end, onResize, minuteAt }: { block: Block; run: Run; book: Book; end: number; onResize: (r: { id: string; end: number } | null) => void; minuteAt: (clientY: number) => number }) {
  const { t } = useT();
  const api = useApi();
  const { task, start, lane, lanes } = block;
  const done = !!task.done_on;
  const resizing = useRef(false);
  const length = end - start;
  const compact = length < COMPACT_MIN;
  // The block's own time, less a gap, and 2 px at least to stay visible, but
  // never taller than its time: a one-minute block at 09:00 must not cover
  // one at 09:01 in the same lane, nor one at 23:59 run past midnight (its
  // length is already cut there).
  const exact = length * PX_PER_MIN;
  const height = Math.min(exact, Math.max(2, exact - 2));
  // The short block's own line, while its panel is open.
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const time = `${fromMinutes(start)}–${end >= DAY_MIN ? "24:00" : fromMinutes(end)}`;
  const completeLabel = done ? t("tasks:reopen_label", { title: task.title }) : t("tasks:complete_label", { title: task.title });
  const unbookLabel = t("today:unbook_label", { title: task.title });
  /** Ticks the task done, or takes that back. */
  const toggle = (on: boolean) => void run(() => (on ? api.tasksComplete(task.id, todayIso()) : api.tasksReopen(task.id)));
  /** Takes the task off the grid, keeping its day. */
  const unbook = () => void book(task, { at: null });

  /** Where the block ends with its lower edge under this pointer height. */
  const edgeEnd = (clientY: number) => resizedEnd(start, minuteAt(clientY));
  return (
    <div
      draggable={!done}
      onDragStart={(e) => {
        if (resizing.current) return e.preventDefault();
        e.dataTransfer.setData(DRAG_TYPE, task.id);
        // Where in the block it was grabbed, so it lands where it is let go.
        e.dataTransfer.setData(GRAB_TYPE, String(Math.max(0, minuteAt(e.clientY) - start)));
        e.dataTransfer.effectAllowed = "move";
      }}
      style={{
        position: "absolute",
        top: start * PX_PER_MIN,
        height,
        left: `calc(${(lane / lanes) * 100}% + 2px)`,
        width: `calc(${100 / lanes}% - 4px)`,
        borderRadius: compact ? 4 : 8,
        padding: compact ? "0 4px" : "2px 4px",
        boxSizing: "border-box",
        overflow: "hidden",
        background: done ? "var(--md-sys-color-surface-container-highest)" : "var(--md-sys-color-primary-container)",
        color: "var(--md-sys-color-on-primary-container)",
        cursor: done ? "default" : "grab",
        zIndex: 1,
      }}
    >
      {compact ? (
        <>
          <div
            role="button"
            tabIndex={0}
            aria-haspopup="dialog"
            aria-expanded={!!anchor}
            title={`${task.title} ${time}`}
            onClick={(e) => setAnchor(e.currentTarget)}
            onKeyDown={(e) => {
              if (e.key !== "Enter" && e.key !== " ") return;
              e.preventDefault();
              setAnchor(e.currentTarget);
            }}
            style={{ height: "100%", fontSize: 11, lineHeight: "14px", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis", textDecoration: done ? "line-through" : undefined }}
          >
            <span>{task.title}</span> <span style={{ opacity: 0.8 }}>{time}</span>
          </div>
          <Popover anchor={anchor} open={!!anchor} onClose={() => setAnchor(null)} aria-label={task.title} width={280}>
            <div style={{ padding: 12, display: "flex", flexDirection: "column", gap: 8 }}>
              <span className="qn-body" style={{ overflowWrap: "anywhere" }}>{task.title}</span>
              <span className="qn-caption qn-muted">{time}</span>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
                <Button
                  autoFocus
                  icon={done ? "undo" : "check"}
                  onClick={() => {
                    setAnchor(null);
                    toggle(!done);
                  }}
                >
                  {completeLabel}
                </Button>
                <Button
                  icon="close"
                  onClick={() => {
                    setAnchor(null);
                    unbook();
                  }}
                >
                  {unbookLabel}
                </Button>
              </div>
            </div>
          </Popover>
        </>
      ) : (
        <div style={{ display: "flex", alignItems: "flex-start", gap: 2 }}>
          <Checkbox checked={done} aria-label={completeLabel} onChange={toggle} />
          <span className="qn-label" style={{ flex: 1, minWidth: 0, textDecoration: done ? "line-through" : undefined, overflowWrap: "anywhere" }}>
            {task.title}
            <span className="qn-caption" style={{ display: "block", opacity: 0.8 }}>
              {time}
            </span>
          </span>
          <IconButton size="small" icon="close" label={unbookLabel} onClick={unbook} />
        </div>
      )}
      {!done && height >= HANDLE_MIN_PX && (
        // Mouse and touch only: the length choice in the side list is the
        // keyboard's way, so screen readers are not offered a handle they
        // cannot move. Thinner on a one-slot block, to leave it room to grab.
        <div
          aria-hidden
          data-testid="resize-handle"
          title={t("today:resize_label", { title: task.title })}
          onPointerDown={(e) => {
            e.preventDefault();
            e.stopPropagation();
            resizing.current = true;
            e.currentTarget.setPointerCapture(e.pointerId);
          }}
          onPointerMove={(e) => {
            if (resizing.current) onResize({ id: task.id, end: edgeEnd(e.clientY) });
          }}
          onPointerUp={(e) => {
            if (!resizing.current) return;
            resizing.current = false;
            const next = edgeEnd(e.clientY) - start;
            onResize(null);
            if (next !== blockLength(task)) void book(task, { estimate_min: next });
          }}
          onPointerCancel={() => {
            resizing.current = false;
            onResize(null);
          }}
          style={{ position: "absolute", left: 0, right: 0, bottom: 0, height: length <= SLOT_MIN ? 3 : 6, cursor: "ns-resize" }}
        />
      )}
    </div>
  );
}
