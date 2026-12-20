// Times as the person reads them: a length of time as a clock, for meetings
// (phase 20, deliverables 5 and 6), and a day with its time, for the meeting
// list and the access diary (8c).

import type { Locale } from "../i18n";

/** `seconds` as a clock: "4:05", or "1:02:09" past an hour. */
export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const two = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h > 0 ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

/** A day and time in the person's language: "20 de dez. de 2026, 14:30". */
export function dayAndTime(ms: number, locale: Locale): string {
  return new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" }).format(new Date(ms));
}
