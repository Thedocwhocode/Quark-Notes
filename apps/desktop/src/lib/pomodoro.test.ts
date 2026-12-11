// The window's side of the Pomodoro: the clock text, the countdown and the
// hook that follows the vault's clock.
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { createElement, type ReactNode } from "react";
import { countdownOf, formatClock, msLeft, usePomodoro } from "./pomodoro";
import { ApiContext } from "./context";
import { fakeApi } from "../test/app";
import type { Api } from "./api";
import type { PomodoroView } from "./types";
import { pomodoroView } from "../test/pomodoro";

/** A focus running with `left_ms` to go. */
const running = (left_ms: number, more: Partial<PomodoroView> = {}) =>
  pomodoroView({ timer: { phase: "focus", task: null, left_ms, length_min: 25, paused: false }, ...more });

/** The hook over an api made of `api`, telling `onFinished`. */
function follow(api: Partial<Api>, onFinished = vi.fn()) {
  const wrapper = ({ children }: { children: ReactNode }) => createElement(ApiContext.Provider, { value: fakeApi(api) }, children);
  const hook = renderHook(({ v }) => usePomodoro(v, onFinished), { wrapper, initialProps: { v: 0 } });
  return { ...hook, onFinished };
}

afterEach(() => vi.useRealTimers());

describe("formatClock", () => {
  it("shows minutes and seconds, rounding seconds up, and hours from an hour", () => {
    expect(formatClock(25 * 60_000)).toBe("25:00");
    expect(formatClock(59_001)).toBe("01:00");
    expect(formatClock(1)).toBe("00:01");
    expect(formatClock(0)).toBe("00:00");
    expect(formatClock(-5)).toBe("00:00");
    expect(formatClock(65 * 60_000)).toBe("1:05:00");
  });
});

describe("countdown", () => {
  it("counts down to a moment while running and holds still while paused", () => {
    expect(countdownOf(null)).toBeNull();
    expect(countdownOf(pomodoroView())).toBeNull();
    const c = countdownOf(running(60_000), 1000);
    expect(c).toEqual({ endsAt: 61_000, left: 60_000 });
    expect(msLeft(c, 31_000)).toBe(30_000);
    expect(msLeft(c, 99_000)).toBe(0);
    const paused = pomodoroView({ timer: { phase: "short", task: null, left_ms: 7000, length_min: 5, paused: true } });
    expect(msLeft(countdownOf(paused), 10 ** 12)).toBe(7000);
    expect(msLeft(null)).toBe(0);
  });
});

describe("usePomodoro", () => {
  it("reads the clock, and tells once when a phase ended", async () => {
    const pomodoro = vi.fn().mockResolvedValueOnce(pomodoroView()).mockResolvedValueOnce(pomodoroView({ finished: "focus" }));
    const { result, rerender, onFinished } = follow({ pomodoro });
    await waitFor(() => expect(result.current.view).not.toBeNull());
    expect(result.current.countdown).toBeNull();
    expect(onFinished).not.toHaveBeenCalled();
    // Sync brought changes: read again.
    rerender({ v: 1 });
    await waitFor(() => expect(onFinished).toHaveBeenCalledWith("focus"));
    expect(onFinished).toHaveBeenCalledTimes(1);
  });

  it("asks the vault to close a running phase at its end", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const pomodoro = vi.fn().mockResolvedValueOnce(running(2000)).mockResolvedValue(pomodoroView({ finished: "focus", next: "short" }));
    const { result, onFinished } = follow({ pomodoro });
    await waitFor(() => expect(result.current.countdown).not.toBeNull());
    expect(pomodoro).toHaveBeenCalledTimes(1);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2500);
    });
    await waitFor(() => expect(onFinished).toHaveBeenCalledWith("focus"));
    expect(result.current.view?.next).toBe("short");
    expect(result.current.countdown).toBeNull();
  });

  it("never lets a slow read undo what an action showed", async () => {
    let answer: (v: PomodoroView) => void = () => {};
    const pomodoro = vi.fn(() => new Promise<PomodoroView>((r) => (answer = r)));
    const pomodoroStart = vi.fn(() => Promise.resolve(running(25 * 60_000)));
    const { result } = follow({ pomodoro, pomodoroStart });
    await act(async () => {
      await result.current.start("focus", null);
    });
    expect(result.current.view?.timer?.phase).toBe("focus");
    // The first read, asked before the start, comes back last.
    await act(async () => answer(pomodoroView()));
    expect(result.current.view?.timer?.phase).toBe("focus");
  });

  it("tells a phase that ended even when its answer came back late", async () => {
    let first: (v: PomodoroView) => void = () => {};
    const pomodoro = vi
      .fn()
      .mockImplementationOnce(() => new Promise<PomodoroView>((r) => (first = r)))
      .mockResolvedValue(pomodoroView());
    const { result, rerender, onFinished } = follow({ pomodoro });
    // A second read, asked later, comes back first.
    rerender({ v: 1 });
    await waitFor(() => expect(result.current.view).not.toBeNull());
    // The first read closed the focus but comes back last: it is still told.
    await act(async () => first(pomodoroView({ finished: "focus" })));
    expect(onFinished).toHaveBeenCalledWith("focus");
    expect(result.current.recorded).toBe(1);
  });

  it("takes a phase the vault closed while the window was out of focus", async () => {
    let push: (v: PomodoroView) => void = () => {};
    const off = vi.fn();
    const onPomodoro = vi.fn((cb: (v: PomodoroView) => void) => {
      push = cb;
      return Promise.resolve(off);
    });
    const pomodoro = vi.fn().mockResolvedValue(running(60_000));
    const { result, onFinished, unmount } = follow({ pomodoro, onPomodoro });
    await waitFor(() => expect(onPomodoro).toHaveBeenCalled());
    await waitFor(() => expect(result.current.view?.timer).toBeTruthy());
    await act(async () => push(pomodoroView({ finished: "focus" })));
    expect(onFinished).toHaveBeenCalledWith("focus");
    expect(result.current.recorded).toBe(1);
    expect(result.current.view?.timer).toBeNull();
    unmount();
    expect(off).toHaveBeenCalled();
  });

  it("tries again when the read at the end of a phase fails", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const pomodoro = vi
      .fn()
      .mockResolvedValueOnce(running(1000))
      .mockRejectedValueOnce(new Error("busy"))
      .mockResolvedValue(pomodoroView({ finished: "focus" }));
    const { result, onFinished } = follow({ pomodoro });
    await waitFor(() => expect(result.current.countdown).not.toBeNull());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1500);
    });
    expect(result.current.error).toContain("busy");
    expect(onFinished).not.toHaveBeenCalled();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2500);
    });
    await waitFor(() => expect(onFinished).toHaveBeenCalledWith("focus"));
    expect(result.current.countdown).toBeNull();
  });

  it("counts a stopped focus as maybe recorded, not a stopped break", async () => {
    const pomodoro = vi.fn().mockResolvedValue(running(60_000));
    const pomodoroStop = vi.fn(() => Promise.resolve(pomodoroView()));
    const { result } = follow({ pomodoro, pomodoroStop });
    await waitFor(() => expect(result.current.view?.timer).toBeTruthy());
    await act(async () => {
      await result.current.stop();
    });
    expect(result.current.recorded).toBe(1);
    // Nothing on the clock: stopping again records nothing.
    await act(async () => {
      await result.current.stop();
    });
    expect(result.current.recorded).toBe(1);
  });

  it("shows a refusal and reads the clock again", async () => {
    const pomodoro = vi.fn().mockResolvedValueOnce(pomodoroView()).mockResolvedValue(running(60_000));
    const pomodoroStart = vi.fn(() => Promise.reject(new Error("a phase is already on the clock")));
    const { result } = follow({ pomodoro, pomodoroStart });
    await waitFor(() => expect(result.current.view).not.toBeNull());
    let ok = true;
    await act(async () => {
      ok = await result.current.start("focus", null);
    });
    expect(ok).toBe(false);
    expect(result.current.error).toContain("already on the clock");
    expect(result.current.view?.timer).not.toBeNull();
  });

  it("saves the times and shows the clock read after", async () => {
    const saved = { focus_min: 50, short_min: 10, long_min: 20, long_every: 3 };
    const pomodoroSet = vi.fn(() => Promise.resolve());
    const pomodoro = vi.fn().mockResolvedValueOnce(pomodoroView()).mockResolvedValue(pomodoroView({ settings: saved }));
    const { result } = follow({ pomodoro, pomodoroSet });
    await waitFor(() => expect(result.current.view).not.toBeNull());
    await act(async () => {
      await result.current.saveSettings(saved);
    });
    expect(pomodoroSet).toHaveBeenCalledWith(saved);
    expect(result.current.view?.settings).toEqual(saved);
  });
});
