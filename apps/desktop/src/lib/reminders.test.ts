// The editor's reminder choices and the time zone the window hands to the
// system notices (phase 13, deliverable 3b).
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderHook } from "@testing-library/react";
import { fakeApi } from "../test/app";
import { canFire, choiceOf, reminderOf, sameReminder, timeMissing, useNoticeZone, ZONE_EVERY_MS } from "./reminders";

describe("reminder choices", () => {
  it("names a reminder by the list fit for the task, or keeps one from elsewhere", () => {
    expect(choiceOf(null, true)).toBe("none");
    expect(choiceOf({ before: 15 }, true)).toBe("b15");
    // Minutes before a time the task does not have: kept, not lost.
    expect(choiceOf({ before: 15 }, false)).toBe("kept");
    // A number not on the list, set on another device.
    expect(choiceOf({ before: 45 }, true)).toBe("kept");
    expect(choiceOf({ at: "08:30" }, false)).toBe("d0");
    expect(choiceOf({ at: "08:30", days: 2 }, true)).toBe("d2");
    expect(choiceOf({ at: "08:30", days: 3 }, false)).toBe("kept");
  });

  it("turns a choice back into the reminder the vault keeps", () => {
    expect(reminderOf("none", "09:00", { before: 5 })).toBeNull();
    expect(reminderOf("kept", "09:00", { before: 45 })).toEqual({ before: 45 });
    expect(reminderOf("b0", "09:00", null)).toEqual({ before: 0 });
    expect(reminderOf("d0", "07:15", null)).toEqual({ at: "07:15" });
    expect(reminderOf("d7", "18:00", null)).toEqual({ at: "18:00", days: 7 });
    // A day reminder with its time cleared waits for one; nothing else does.
    expect(timeMissing("d7", "")).toBe(true);
    expect(timeMissing("d0", "08:00")).toBe(false);
    expect(timeMissing("b15", "")).toBe(false);
    expect(timeMissing("none", "")).toBe(false);
  });

  it("knows when a reminder can fire and when two are the same", () => {
    expect(canFire({ before: 5 }, "2026-12-11", "10:00")).toBe(true);
    expect(canFire({ before: 5 }, "2026-12-11", null)).toBe(false);
    expect(canFire({ at: "09:00" }, "2026-12-11", null)).toBe(true);
    expect(canFire({ at: "09:00" }, null, "10:00")).toBe(false);
    expect(sameReminder({ at: "09:00", days: 0 }, { at: "09:00" })).toBe(true);
    expect(sameReminder({ before: 0 }, { at: "09:00" })).toBe(false);
    expect(sameReminder(null, undefined)).toBe(true);
    expect(sameReminder({ before: 5 }, null)).toBe(false);
  });
});

describe("the notices' time zone", () => {
  afterEach(() => vi.useRealTimers());

  it("is told at once, every minute, on focus and when the language changes", () => {
    vi.useFakeTimers();
    const noticesZone = vi.fn(() => Promise.resolve());
    const api = fakeApi({ noticesZone });
    const hook = renderHook(({ lang }) => useNoticeZone(api, lang), { initialProps: { lang: "pt-BR" } });
    expect(noticesZone).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(ZONE_EVERY_MS);
    expect(noticesZone).toHaveBeenCalledTimes(2);
    window.dispatchEvent(new Event("focus"));
    expect(noticesZone).toHaveBeenCalledTimes(3);
    hook.rerender({ lang: "en" });
    expect(noticesZone).toHaveBeenLastCalledWith("en");
    hook.unmount();
    vi.advanceTimersByTime(ZONE_EVERY_MS * 2);
    window.dispatchEvent(new Event("focus"));
    expect(noticesZone).toHaveBeenCalledTimes(4);
  });

  it("shrugs off a failed call", async () => {
    const noticesZone = vi.fn(() => Promise.reject(new Error("locked")));
    renderHook(() => useNoticeZone(fakeApi({ noticesZone }), "pt-BR"));
    await Promise.resolve();
    expect(noticesZone).toHaveBeenCalledTimes(1);
  });
});
