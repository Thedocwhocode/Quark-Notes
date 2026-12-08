// The Pomodoro as the window follows it (phase 13, deliverable 4;
// docs/PLANEJADOR.md, section 10). The clock lives in the vault, which
// keeps moments, not ticks: the window only counts down on screen from the
// time left the vault gave it, and at the end asks the vault to close the
// phase. Closing the window or letting the computer sleep loses nothing;
// the next look gets the right time from the vault.
//
// Analogy: the window is the dial everyone glances at; the vault is the
// note that says when the timer was wound. The dial can stop, the note is
// what counts.
import { useCallback, useEffect, useRef, useState } from "react";
import { useApi } from "./context";
import { useAlive } from "./alive";
import { errorText } from "./api";
import type { PomodoroPhase, PomodoroSettings, PomodoroView } from "./types";

/** A moment the window counts down to (`Date.now()` time) with what was
 * left when the vault was read, or what is left of a paused phase. None
 * when no phase is on the clock. */
export type Countdown = { endsAt: number; left: number } | { pausedLeft: number } | null;

/** The countdown a view describes, read at `now`. */
export function countdownOf(view: PomodoroView | null, now: number = Date.now()): Countdown {
  const timer = view?.timer;
  if (!timer) return null;
  return timer.paused ? { pausedLeft: timer.left_ms } : { endsAt: now + timer.left_ms, left: timer.left_ms };
}

/** Milliseconds left on a countdown at `now`, never below zero. */
export function msLeft(countdown: Countdown, now: number = Date.now()): number {
  if (!countdown) return 0;
  return "pausedLeft" in countdown ? countdown.pausedLeft : Math.max(0, countdown.endsAt - now);
}

/** Time left as a clock: "24:59", or "1:05:00" from an hour up. Seconds
 * round up, so the clock shows 00:00 only at the very end. */
export function formatClock(ms: number): string {
  const total = Math.ceil(Math.max(0, ms) / 1000);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const two = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${two(m)}:${two(s)}` : `${two(m)}:${two(s)}`;
}

/** Milliseconds left on `countdown`, redrawn every half second while it runs.
 * The time read on each tick is kept per countdown, so the first draw of a
 * new countdown never uses a moment from before it began (which would show
 * a second more than it has). */
export function useMsLeft(countdown: Countdown): number {
  const [tick, setTick] = useState<{ of: Countdown; now: number } | null>(null);
  const running = !!countdown && "endsAt" in countdown;
  useEffect(() => {
    if (!running) return;
    const read = () => setTick({ of: countdown, now: Date.now() });
    read();
    const timer = setInterval(read, 500);
    return () => clearInterval(timer);
  }, [running, countdown]);
  if (!countdown || "pausedLeft" in countdown) return msLeft(countdown);
  // Until the first tick of this countdown, it is shown whole as it came.
  return tick?.of === countdown ? msLeft(countdown, tick.now) : countdown.left;
}

/** A short, soft tone when a phase ends, where the web view can play one.
 * Nothing is loaded from disk or the network. */
function chime(): void {
  if (typeof AudioContext === "undefined") return;
  try {
    const ctx = new AudioContext();
    const tone = ctx.createOscillator();
    const gain = ctx.createGain();
    tone.frequency.value = 880;
    gain.gain.setValueAtTime(0.0001, ctx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.2, ctx.currentTime + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + 0.8);
    tone.connect(gain).connect(ctx.destination);
    tone.onended = () => void ctx.close();
    tone.start();
    tone.stop(ctx.currentTime + 0.8);
  } catch {
    // No sound is no harm: the message on screen still says it.
  }
}

/** Grace after the moment a phase should end before asking the vault to
 * close it, so the vault's clock is surely past the end too. */
const SETTLE_GRACE_MS = 300;

/** The Pomodoro for the whole window: read when the vault opens, when sync
 * brought changes (`version`) and when the window comes back to the front;
 * asked again at the end of a running phase. `onFinished` is told once per
 * phase that ended, whatever tab is showing. */
export function usePomodoro(version: number, onFinished: (phase: PomodoroPhase) => void) {
  const api = useApi();
  const alive = useAlive();
  const [view, setView] = useState<PomodoroView | null>(null);
  const [countdown, setCountdown] = useState<Countdown>(null);
  const [error, setError] = useState<string | null>(null);
  const told = useRef(onFinished);
  told.current = onFinished;
  // Each answer takes a number; one that comes back under an older number
  // than the last shown is dropped, so a slow read never undoes an action.
  const asked = useRef(0);
  const shown = useRef(0);

  const take = useCallback(
    (seq: number, next: PomodoroView) => {
      if (!alive.current || seq < shown.current) return;
      shown.current = seq;
      setView(next);
      setCountdown(countdownOf(next));
      if (next.finished) {
        chime();
        told.current(next.finished);
      }
    },
    [alive],
  );

  const load = useCallback(async () => {
    const seq = ++asked.current;
    try {
      take(seq, await api.pomodoro());
    } catch (e) {
      if (alive.current && seq >= shown.current) setError(errorText(e));
    }
  }, [api, alive, take]);

  useEffect(() => {
    void load();
  }, [load, version]);

  // After sleep or a long time in the background, read the clock again.
  useEffect(() => {
    const again = () => {
      if (document.visibilityState !== "hidden") void load();
    };
    window.addEventListener("focus", again);
    document.addEventListener("visibilitychange", again);
    return () => {
      window.removeEventListener("focus", again);
      document.removeEventListener("visibilitychange", again);
    };
  }, [load]);

  // At the end of a running phase, ask the vault to close it.
  useEffect(() => {
    if (!countdown || !("endsAt" in countdown)) return;
    const wait = Math.max(0, countdown.endsAt - Date.now()) + SETTLE_GRACE_MS;
    const timer = setTimeout(() => void load(), wait);
    return () => clearTimeout(timer);
  }, [countdown, load]);

  /** Runs an action; true when it worked. A refusal is shown and the clock
   * read again, so the screen never shows a phase the vault does not have. */
  const act = useCallback(
    async (action: () => Promise<PomodoroView>) => {
      const seq = ++asked.current;
      try {
        take(seq, await action());
        if (alive.current) setError(null);
        return true;
      } catch (e) {
        if (alive.current) setError(errorText(e));
        await load();
        return false;
      }
    },
    [alive, load, take],
  );

  const start = useCallback(
    (phase: PomodoroPhase, task: string | null) => act(() => api.pomodoroStart(phase, task)),
    [act, api],
  );
  const pause = useCallback(() => act(() => api.pomodoroPause()), [act, api]);
  const resume = useCallback(() => act(() => api.pomodoroResume()), [act, api]);
  const stop = useCallback(() => act(() => api.pomodoroStop()), [act, api]);
  const saveSettings = useCallback(
    (settings: PomodoroSettings) =>
      act(async () => {
        await api.pomodoroSet(settings);
        return api.pomodoro();
      }),
    [act, api],
  );

  return { view, countdown, error, setError, start, pause, resume, stop, saveSettings };
}

/** What `usePomodoro` hands the tab and the sidebar. */
export type Pomodoro = ReturnType<typeof usePomodoro>;
