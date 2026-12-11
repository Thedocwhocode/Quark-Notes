// Checks the dashboard's screen-side rules: changes land the way the vault
// keeps them, moves and sizes stay inside the grid, and each block reads
// the right notes, tasks and numbers.
import { describe, expect, it } from "vitest";
import { applyOp, countOf, newestNotes, resizeOp, shiftOp, weekTasks } from "./model";
import { task } from "../test/tasks";
import type { DashboardView, NoteSummary } from "../lib/types";

const empty: DashboardView = { title: "", blocks: [] };

/** A board with blocks `a` (note), `b` (counter) and `c` (tasks), in that order. */
function board(): DashboardView {
  return [
    { op: "addBlock", id: "a", kind: "note" },
    { op: "addBlock", id: "b", kind: "counter", after: "a" },
    { op: "addBlock", id: "c", kind: "tasks", after: "b" },
  ].reduce((v, op) => applyOp(v, op as never), empty);
}

const note = (id: string, updated: number, folder: string | null = null) =>
  ({ id, title: id, folder_id: folder, updated_at: updated }) as NoteSummary;

describe("dashboard rules", () => {
  it("adds blocks with their kind's size and source, in order", () => {
    const v = board();
    expect(v.blocks.map((b) => b.id)).toEqual(["a", "b", "c"]);
    expect(v.blocks.map((b) => [b.w, b.h])).toEqual([
      [4, 2],
      [3, 1],
      [6, 3],
    ]);
    expect(v.blocks[1].source).toEqual({ count: "notes" });
    const first = applyOp(v, { op: "addBlock", id: "z", kind: "list" });
    expect(first.blocks[0]).toMatchObject({ id: "z", source: { folder: null, limit: 5 } });
    expect(applyOp(v, { op: "removeBlock", id: "b" }).blocks.map((b) => b.id)).toEqual(["a", "c"]);
  });

  it("moves a block one place and stops at the ends", () => {
    const v = board();
    expect(shiftOp(v, "a", -1)).toBeNull();
    expect(shiftOp(v, "c", 1)).toBeNull();
    const later = shiftOp(v, "a", 1)!;
    expect(later).toEqual({ op: "moveBlock", id: "a", after: "b" });
    expect(applyOp(v, later).blocks.map((b) => b.id)).toEqual(["b", "a", "c"]);
    const earlier = shiftOp(v, "b", -1)!;
    expect(applyOp(v, earlier).blocks.map((b) => b.id)).toEqual(["b", "a", "c"]);
  });

  it("keeps sizes inside the 12 columns and 6 rows", () => {
    let v = board();
    expect(resizeOp(v, "b", 0, -1)).toBeNull();
    v = applyOp(v, { op: "resize", id: "c", w: 12, h: 6 });
    expect(resizeOp(v, "c", 1, 1)).toBeNull();
    expect(resizeOp(v, "c", -1, 0)).toEqual({ op: "resize", id: "c", w: 11, h: 6 });
    expect(resizeOp(v, "zz", 1, 0)).toBeNull();
  });

  it("lists the week's open tasks, late ones first, without subtasks", () => {
    const today = "2026-12-11";
    const tasks = [
      task("hoje", { due: "2026-12-11" }),
      task("atrasada", { due: "2026-12-01" }),
      task("domingo", { due: "2026-12-17" }),
      task("longe", { due: "2026-12-18" }),
      task("feita", { due: "2026-12-12", done_on: "2026-12-10" }),
      task("lixo", { due: "2026-12-12", trashed_on: "2026-12-10" }),
      task("sem dia"),
      task("filha", { due: "2026-12-12", parent: "hoje" }),
    ];
    expect(weekTasks(tasks, today).map((t) => t.id)).toEqual(["atrasada", "hoje", "domingo"]);
    expect(countOf("dueWeek", [], tasks, today)).toBe(4);
    expect(countOf("openTasks", [], tasks, today)).toBe(6);
    const done = [task("a", { done_on: "2026-12-05" }), task("b", { done_on: "2026-12-04" })];
    expect(countOf("doneWeek", [], done, today)).toBe(1);
    expect(countOf("notes", [note("x", 1)], [], today)).toBe(1);
  });

  it("counts the week across the turn of the year", () => {
    const tasks = [task("ano novo", { due: "2027-01-03" }), task("depois", { due: "2027-01-04" })];
    expect(weekTasks(tasks, "2026-12-28").map((t) => t.id)).toEqual(["ano novo"]);
  });

  it("lists the newest notes of a folder, leaving the dashboard out", () => {
    const notes = [note("velha", 1, "f"), note("nova", 3, "f"), note("outra", 5, "g"), note("self", 9, "f")];
    expect(newestNotes(notes, "f", 5, "self").map((n) => n.id)).toEqual(["nova", "velha"]);
    expect(newestNotes(notes, null, 2, "self").map((n) => n.id)).toEqual(["outra", "nova"]);
  });
});
