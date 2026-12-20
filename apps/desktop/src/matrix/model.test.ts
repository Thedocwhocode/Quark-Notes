// Checks the matrix's screen-side rules against what the vault keeps:
// cells cleaned the same way, changes shown in order, moves at the ends,
// rows added once per article and never past the limit.
import { describe, expect, it } from "vitest";
import type { MatrixView } from "../lib/types";
import { MAX_ROWS, addRows, applyOp, clip, heldView, needsReload, readPage, shiftColumn, shiftRow } from "./model";

const article = { title: "Sono", key: "rocha2025", year: 2025, doi: "", missing: false, guarded: false, held: false };

/** Two variables, two articles, one cell a reading filled. */
const VIEW: MatrixView = {
  title: "Revisão",
  columns: [
    { id: "a", name: "Amostra", ask: "" },
    { id: "d", name: "Desfecho", ask: "" },
  ],
  rows: [
    {
      id: "r1",
      note: "n1",
      article,
      cells: { a: { text: "84 adultos", page: 2, quote: "84", by_person: false, has_reading: true } },
    },
    { id: "r2", note: "n2", article, cells: {} },
  ],
};

describe("matrix model", () => {
  it("cleans a cell's words as the vault does", () => {
    expect(clip("  84\t adultos \n\n  de 3 países ", 2000)).toBe("84 adultos\nde 3 países");
    // Cut by code point, so an emoji is never split in half.
    expect(clip("ab😀cd", 3)).toBe("ab😀");
  });

  it("reads a page only as a whole number in range", () => {
    expect(readPage("")).toBeUndefined();
    expect(readPage(" 12 ")).toBe(12);
    for (const bad of ["0", "10001", "1.5", "-2", "doze"]) expect(readPage(bad)).toBeNull();
  });

  it("shows the person's entry over the reading and keeps that a reading exists", () => {
    const v = applyOp(VIEW, { op: "setCell", row: "r1", col: "a", text: "80 adultos", page: 3, quote: "80" });
    expect(v.rows[0].cells.a).toEqual({ text: "80 adultos", page: 3, quote: "80", by_person: true, has_reading: true });
    const silent = applyOp(VIEW, { op: "setCell", row: "r2", col: "d", text: "", page: 4, quote: "x" });
    // "Not in the article" points nowhere.
    expect(silent.rows[1].cells.d).toEqual({ text: "", page: null, quote: "", by_person: true, has_reading: false });
    expect(applyOp(v, { op: "resetCell", row: "r1", col: "a" }).rows[0].cells.a).toBeUndefined();
  });

  it("removes a variable with its cells and places moves after the one named", () => {
    const v = applyOp(VIEW, { op: "removeColumn", id: "a" });
    expect(v.columns.map((c) => c.id)).toEqual(["d"]);
    expect(v.rows[0].cells).toEqual({});
    const moved = applyOp(VIEW, shiftColumn(VIEW, "a", 1)!);
    expect(moved.columns.map((c) => c.id)).toEqual(["d", "a"]);
    expect(shiftColumn(VIEW, "a", -1)).toBeNull();
    expect(shiftRow(VIEW, "r2", 1)).toBeNull();
    expect(applyOp(VIEW, shiftRow(VIEW, "r2", -1)!).rows.map((r) => r.id)).toEqual(["r2", "r1"]);
  });

  it("adds each article once, after the last row, and never past the limit", () => {
    let n = 0;
    const ops = addRows(VIEW, ["n2", "n3", "n4", "n3"], () => `x${++n}`);
    expect(ops).toEqual([
      { op: "addRow", id: "x1", note: "n3", after: "r2" },
      { op: "addRow", id: "x2", note: "n4", after: "x1" },
    ]);
    const empty: MatrixView = { title: "", columns: [], rows: [] };
    expect(addRows(empty, ["n1"], () => "y")).toEqual([{ op: "addRow", id: "y", note: "n1" }]);
    const full: MatrixView = {
      ...empty,
      rows: Array.from({ length: MAX_ROWS - 1 }, (_, i) => ({ id: `r${i}`, note: `n${i}`, article, cells: {} })),
    };
    expect(addRows(full, ["a", "b"], () => `z${++n}`)).toHaveLength(1);
  });

  it("reads the vault again only when it knows more than the screen", () => {
    expect(needsReload([{ op: "addRow", id: "x", note: "n" }])).toBe(true);
    expect(needsReload([{ op: "resetCell", row: "r1", col: "a" }])).toBe(true);
    // An answer with no page may show the reading's page under it.
    expect(needsReload([{ op: "setCell", row: "r1", col: "a", text: "80" }])).toBe(true);
    expect(needsReload([{ op: "setCell", row: "r1", col: "a", text: "80", page: 3 }])).toBe(false);
    expect(needsReload([{ op: "setCell", row: "r1", col: "a", text: "" }])).toBe(false);
    expect(needsReload([{ op: "setTitle", title: "x" }])).toBe(false);
  });
});

describe("heldView", () => {
  it("empties a guarded article's row as a closed drawer reads it, and leaves the rest", () => {
    const v: MatrixView = { ...VIEW, rows: VIEW.rows.map((r) => (r.id === "r1" ? { ...r, article: { ...article, guarded: true } } : r)) };
    const held = heldView(v);
    const r1 = held.rows.find((r) => r.id === "r1")!;
    expect(r1.cells).toEqual({});
    expect(r1.article).toMatchObject({ title: "", key: "", year: null, doi: "", held: true, guarded: true });
    expect(held.rows.find((r) => r.id === "r2")).toBe(v.rows[1]);
    // Nothing guarded, or already held: the same view comes back.
    expect(heldView(VIEW)).toBe(VIEW);
    expect(heldView(held)).toBe(held);
  });
});
