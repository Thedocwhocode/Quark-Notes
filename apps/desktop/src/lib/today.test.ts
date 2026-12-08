import { describe, expect, it } from "vitest";
import { addDays, blockLength, dayBlocks, dayLength, dayTasks, fromMinutes, lengthLabel, plannedMinutes, resizedEnd, toMinutes, toSlot, weekOf } from "./today";
import type { Task } from "./types";

/** A task with only what a test names. */
const task = (id: string, more: Partial<Task> = {}): Task => ({ id, title: id, priority: "p4", spent_min: 0, ...more });

const TODAY = "2026-12-08";

describe("today rules", () => {
  it("reads and writes times, snapping to the 15-minute slot", () => {
    expect(toMinutes("09:30")).toBe(570);
    expect(toMinutes("24:00")).toBeNull();
    expect(toMinutes("9:30")).toBeNull();
    expect(toMinutes(null)).toBeNull();
    expect(fromMinutes(570)).toBe("09:30");
    expect(fromMinutes(-5)).toBe("00:00");
    expect(fromMinutes(5000)).toBe("23:59");
    expect(toSlot(574)).toBe(570);
    expect(toSlot(-20)).toBe(0);
    // The last slot starts at 23:45, so a drop at the bottom still fits.
    expect(toSlot(1439)).toBe(1425);
    // A moved block's top goes to the nearest slot edge, not the one below.
    expect(toSlot(538, true)).toBe(540);
    expect(toSlot(532, true)).toBe(525);
  });

  it("grows a block from its own start, 15 minutes at a time, one slot at least", () => {
    expect(resizedEnd(540, 700)).toBe(705); // 160 minutes from 09:00 rounds to 165
    expect(resizedEnd(550, 600)).toBe(595); // 09:10 + 45
    expect(resizedEnd(540, 500)).toBe(555);
    expect(resizedEnd(1400, 2000)).toBe(1440);
  });

  it("walks the calendar and finds the week, Monday first", () => {
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(addDays("2026-03-01", -1)).toBe("2026-02-28");
    const week = weekOf(TODAY); // a Tuesday
    expect(week[0]).toBe("2026-12-07");
    expect(week[6]).toBe("2026-12-13");
    expect(weekOf("2026-12-13")[0]).toBe("2026-12-07"); // Sunday ends its week
  });

  it("lists the day's open tasks, late ones first on today, then by time", () => {
    const tasks = [
      task("noon", { due: TODAY, at: "12:00" }),
      task("free", { due: TODAY }),
      task("early", { due: TODAY, at: "08:00" }),
      task("late", { due: "2026-12-01" }),
      task("done", { due: TODAY, done_on: TODAY }),
      task("binned", { due: TODAY, trashed_on: TODAY }),
      task("later", { due: "2026-12-09" }),
    ];
    expect(dayTasks(tasks, TODAY, TODAY).map((t) => t.id)).toEqual(["late", "early", "noon", "free"]);
    // Late tasks belong to today only, not to another day looked at.
    expect(dayTasks(tasks, "2026-12-09", TODAY).map((t) => t.id)).toEqual(["later"]);
  });

  it("draws blocks with their estimate, 30 minutes without one, cut at midnight", () => {
    const blocks = dayBlocks(
      [
        task("a", { due: TODAY, at: "09:00", estimate_min: 90 }),
        task("b", { due: TODAY, at: "23:45", estimate_min: 60 }),
        task("c", { due: TODAY, at: "14:00" }),
        task("d", { due: TODAY }), // no time: not on the grid
        task("e", { due: TODAY, at: "10:00", trashed_on: TODAY }),
        task("f", { due: TODAY, at: "16:00", done_on: TODAY }), // planned, so drawn
      ],
      TODAY,
    );
    const byId = Object.fromEntries(blocks.map((b) => [b.task.id, b]));
    expect(Object.keys(byId).sort()).toEqual(["a", "b", "c", "f"]);
    expect([byId.a.start, byId.a.end]).toEqual([540, 630]);
    expect(byId.b.end).toBe(1440);
    expect(byId.c.end - byId.c.start).toBe(30);
    expect(blockLength(task("x", { estimate_min: 0 }))).toBe(30);
    expect(plannedMinutes(blocks)).toBe(90 + 15 + 30 + 30);
  });

  it("puts overlapping blocks side by side and gives the whole group one width", () => {
    const blocks = dayBlocks(
      [
        task("a", { due: TODAY, at: "09:00", estimate_min: 120 }),
        task("b", { due: TODAY, at: "09:30", estimate_min: 30 }),
        task("c", { due: TODAY, at: "10:15", estimate_min: 30 }),
        task("d", { due: TODAY, at: "09:45", estimate_min: 30 }),
        task("alone", { due: TODAY, at: "13:00", estimate_min: 30 }),
      ],
      TODAY,
    );
    const byId = Object.fromEntries(blocks.map((b) => [b.task.id, b]));
    expect(byId.a.lane).toBe(0);
    expect(byId.b.lane).toBe(1);
    expect(byId.d.lane).toBe(2); // a and b are both still running at 09:45
    expect(byId.c.lane).toBe(1); // b ended at 10:00, so its lane is free again
    for (const id of ["a", "b", "c", "d"]) expect(byId[id].lanes).toBe(3);
    expect([byId.alone.lane, byId.alone.lanes]).toEqual([0, 1]);
  });

  it("measures the planned day and writes lengths as the bar reads them", () => {
    expect(dayLength({ start: "09:00", end: "17:30" })).toBe(510);
    expect(dayLength({ start: "nope", end: "17:00" })).toBe(1020);
    expect(lengthLabel(45)).toBe("45min");
    expect(lengthLabel(120)).toBe("2h");
    expect(lengthLabel(150)).toBe("2h30");
    expect(lengthLabel(65)).toBe("1h05");
  });
});
