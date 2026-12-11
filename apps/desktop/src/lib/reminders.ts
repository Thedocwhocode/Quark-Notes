// Reminders as the task editor offers them (phase 13, deliverable 3b;
// docs/PLANEJADOR.md, section 12). A task with a time gets "minutes before
// the time"; a task with only a day gets "this time, some days before". The
// editor shows a short list of each; a reminder set on another device that
// is not on the list is shown as it is and kept unless changed.
import { useEffect } from "react";
import type { Api } from "./api";
import type { Reminder } from "./types";

/** Minutes before the task's time the editor offers (0 is "at the time"). */
export const BEFORE_PRESETS = [0, 5, 15, 30, 60, 120, 1440] as const;
/** Days before the task's day the editor offers (0 is "on the day"). */
export const DAY_PRESETS = [0, 1, 2, 7] as const;
/** The time a day reminder starts at when none was chosen. */
export const DEFAULT_REMIND_AT = "09:00";

/** One choice in the editor's list: "none", "b<minutes>", "d<days>", or "kept" for a
 * reminder that matches no item of the list. */
export type ReminderChoice = "none" | "kept" | `b${number}` | `d${number}`;

/** Whether a reminder counts minutes before the task's time. */
export const isBefore = (r: Reminder): r is { before: number } => "before" in r;

/** The choice a reminder shows as, for a task with or without a time. A "before"
 * reminder on a task with no time does not fire; it is shown as "kept" so it is
 * neither lost nor mistaken for a list item. */
export function choiceOf(r: Reminder | null | undefined, hasTime: boolean): ReminderChoice {
  if (!r) return "none";
  if (isBefore(r)) {
    return hasTime && (BEFORE_PRESETS as readonly number[]).includes(r.before) ? `b${r.before}` : "kept";
  }
  const days = r.days ?? 0;
  return (DAY_PRESETS as readonly number[]).includes(days) ? `d${days}` : "kept";
}

/** The reminder a choice stands for; `at` is the time of a day reminder (see
 * [`timeMissing`]: an empty one is not saved). "kept" gives back `kept`, the reminder
 * the editor opened with. */
export function reminderOf(choice: ReminderChoice, at: string, kept: Reminder | null): Reminder | null {
  if (choice === "none") return null;
  if (choice === "kept") return kept;
  const n = Number(choice.slice(1));
  if (choice.startsWith("b")) return { before: n };
  return n > 0 ? { at, days: n } : { at };
}

/** Whether a day reminder is chosen with its time cleared: the editor then waits for
 * a time rather than saving one the person did not pick. */
export const timeMissing = (choice: ReminderChoice, at: string) => choice.startsWith("d") && !at;

/** Whether a reminder can fire for a task: a day is needed, and a "before" reminder
 * also needs the task's time. */
export const canFire = (r: Reminder, due: string | null | undefined, at: string | null | undefined) =>
  !!due && (!isBefore(r) || !!at);

/** Whether two reminders are the same (a missing `days` is 0). */
export function sameReminder(a: Reminder | null | undefined, b: Reminder | null | undefined): boolean {
  if (!a || !b) return !a && !b;
  if (isBefore(a) || isBefore(b)) return isBefore(a) && isBefore(b) && a.before === b.before;
  return a.at === b.at && (a.days ?? 0) === (b.days ?? 0);
}

/** How often the window tells the notices its time zone again, so a change of zone
 * (a trip, summer time) reaches them within a minute. */
export const ZONE_EVERY_MS = 60_000;

/** Tells the system notices the window's time zone and language: now, every minute,
 * when the window comes back into focus and when the language changes. Until then the
 * notices show nothing. A failed call is retried by the next one. */
export function useNoticeZone(api: Api, lang: string) {
  useEffect(() => {
    const tell = () => void api.noticesZone(lang).catch(() => undefined);
    tell();
    const every = setInterval(tell, ZONE_EVERY_MS);
    window.addEventListener("focus", tell);
    return () => {
      clearInterval(every);
      window.removeEventListener("focus", tell);
    };
  }, [api, lang]);
}
