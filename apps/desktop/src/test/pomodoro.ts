import type { PomodoroView } from "../lib/types";

/** A view with nothing on the clock, or with what a test names. */
export const pomodoroView = (more: Partial<PomodoroView> = {}): PomodoroView => ({
  settings: { focus_min: 25, short_min: 5, long_min: 15, long_every: 4 },
  timer: null,
  streak: 0,
  next: "focus",
  today: { count: 0, minutes: 0 },
  finished: null,
  ...more,
});
