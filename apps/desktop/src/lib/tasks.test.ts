import { describe, expect, it } from "vitest";
import type { Task } from "./types";
import {
  boardColumns,
  childrenMap,
  daysBetween,
  dropBefore,
  progress,
  projectTree,
  stepMove,
  todayIso,
  trashDaysLeft,
  upcomingGroups,
  viewTasks,
} from "./tasks";

/** A task with only what a test names. */
const task = (id: string, more: Partial<Task> = {}): Task => ({ id, title: id, priority: "p4", spent_min: 0, ...more });

describe("task views", () => {
  const all = [
    task("a"),
    task("b", { project: "Tese" }),
    task("a1", { parent: "a" }),
    task("c", { done_on: "2026-12-06" }),
    task("d", { due: "2026-12-09" }),
    task("e", { due: "2026-12-01" }),
    task("f", { trashed_on: "2026-12-05" }),
    task("f1", { parent: "f", trashed_on: "2026-12-05" }),
  ];

  it("shows each view's tasks, subtasks under their parent", () => {
    const ids = (v: Parameters<typeof viewTasks>[1]) => viewTasks(all, v).map((t) => t.id);
    expect(ids({ kind: "inbox" })).toEqual(["a", "d", "e"]);
    expect(ids({ kind: "project", path: "Tese" })).toEqual(["b"]);
    expect(ids({ kind: "upcoming" })).toEqual(["e", "d"]);
    expect(ids({ kind: "done" })).toEqual(["c"]);
    // The subtask that went to the trash with its parent is not listed again.
    expect(ids({ kind: "trash" })).toEqual(["f"]);
  });

  it("groups the upcoming days with the overdue ones first", () => {
    const groups = upcomingGroups(viewTasks(all, { kind: "upcoming" }), "2026-12-07");
    expect(groups.map((g) => g.day)).toEqual([null, "2026-12-09"]);
  });

  it("counts subtask progress without the trash", () => {
    const tasks = [task("m"), task("x", { parent: "m", done_on: "2026-12-07" }), task("y", { parent: "m" }), task("z", { parent: "m", trashed_on: "2026-12-07" })];
    expect(progress(childrenMap(tasks), "m")).toEqual({ done: 1, total: 2 });
  });

  it("never hides an open task: under a done parent it shows on its own line", () => {
    const tasks = [task("m", { done_on: "2026-12-06" }), task("k", { parent: "m" }), task("g", { parent: "k" })];
    expect(viewTasks(tasks, { kind: "inbox" }).map((t) => t.id)).toEqual(["k"]);
  });

  it("draws a task under an open ancestor once, even through a done task in between", () => {
    const tasks = [task("a"), task("b", { parent: "a", done_on: "2026-12-06" }), task("c", { parent: "b" })];
    expect(viewTasks(tasks, { kind: "inbox" }).map((t) => t.id)).toEqual(["a"]);
  });

  it("shows one task of a loop of parents, so the others show under it", () => {
    const tasks = [task("x", { parent: "y" }), task("y", { parent: "x" }), task("z")];
    expect(viewTasks(tasks, { kind: "inbox" }).map((t) => t.id)).toEqual(["x", "z"]);
  });

  it("lists in the trash a subtask that went in on another day than its parent", () => {
    const tasks = [
      task("m", { trashed_on: "2026-12-07" }),
      task("same", { parent: "m", trashed_on: "2026-12-07" }),
      task("before", { parent: "m", trashed_on: "2026-12-05" }),
      task("l1", { parent: "l2", trashed_on: "2026-12-07" }),
      task("l2", { parent: "l1", trashed_on: "2026-12-07" }),
    ];
    expect(viewTasks(tasks, { kind: "trash" }).map((t) => t.id)).toEqual(["m", "l1", "l2", "before"]);
  });

  it("puts tasks without a known column in the first one", () => {
    const columns = boardColumns({ path: "P", board: true, columns: ["Lendo"] }, [task("a"), task("b", { column: "Lendo" }), task("c", { column: "Sumiu" })]);
    expect(columns.map((c) => [c.name, c.tasks.map((t) => t.id)])).toEqual([
      [null, ["a", "c"]],
      ["Lendo", ["b"]],
    ]);
  });

  it("nests projects by their path", () => {
    const tree = projectTree([{ path: "Tese", board: false, columns: [] }, { path: "Tese/Cap2", board: false, columns: [] }]);
    expect(tree.map((n) => [n.name, n.depth])).toEqual([
      ["Tese", 0],
      ["Cap2", 1],
    ]);
    // Each project's subprojects right under it, not after a sibling with a longer name.
    const sorted = projectTree(["A", "A-Outro", "A/B"].map((path) => ({ path, board: false, columns: [] })));
    expect(sorted.map((n) => n.project.path)).toEqual(["A", "A/B", "A-Outro"]);
  });
});

describe("moving tasks", () => {
  const list = [task("a"), task("b"), task("c")];

  it("drops a task just before the one it lands on, or at the end", () => {
    expect(dropBefore(list, "c", "a")).toEqual({ after: null, before: "a" });
    expect(dropBefore(list, "a", "c")).toEqual({ after: "b", before: "c" });
    expect(dropBefore(list, "a", null)).toEqual({ after: "c", before: null });
    // Dropped on itself, it stays.
    expect(dropBefore(list, "a", "a")).toEqual({ after: null, before: "b" });
  });

  it("steps up and down, and not past either end", () => {
    expect(stepMove(list, "b", -1)).toEqual({ after: null, before: "a" });
    expect(stepMove(list, "b", 1)).toEqual({ after: "c", before: null });
    expect(stepMove(list, "a", -1)).toBeNull();
    expect(stepMove(list, "c", 1)).toBeNull();
  });
});

describe("days", () => {
  it("reads the local day and counts days across months", () => {
    expect(todayIso(new Date(2026, 0, 5))).toBe("2026-01-05");
    expect(daysBetween("2026-11-30", "2026-12-07")).toBe(7);
    expect(trashDaysLeft(task("t", { trashed_on: "2026-12-01" }), "2026-12-07")).toBe(24);
    expect(trashDaysLeft(task("t", { trashed_on: "2026-10-01" }), "2026-12-07")).toBe(0);
  });
});
