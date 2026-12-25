// Checks the mind map's screen-side rules: optimistic changes match what the
// vault keeps, the drawing places parents between their children, arrows
// walk the tree and drops never break it.
import { describe, expect, it } from "vitest";
import type { MindNode, MindmapView } from "../lib/types";
import { MAX_DEPTH, NODE_H, ROOT, applyOp, depthOf, dropOp, layout, shiftOp, step, zoneAt } from "./model";

/** Tese → (Método → Entrevistas, Questionário), Dados. */
const MAP: MindmapView = {
  nodes: [
    { id: ROOT, parent: null, text: "Tese", fold: false },
    { id: "m", parent: ROOT, text: "Método", fold: false },
    { id: "e", parent: "m", text: "Entrevistas", fold: false },
    { id: "q", parent: "m", text: "Questionário", fold: false },
    { id: "d", parent: ROOT, text: "Dados", fold: false },
  ],
};

const ids = (v: MindmapView) => v.nodes.map((n) => n.id);

/** A chain of `n` nodes below the root: c0 → c1 → … */
function chain(n: number): MindmapView {
  const nodes: MindNode[] = [{ id: ROOT, parent: null, text: "", fold: false }];
  for (let i = 0; i < n; i++) nodes.push({ id: `c${i}`, parent: i === 0 ? ROOT : `c${i - 1}`, text: "", fold: false });
  return { nodes };
}

describe("mind map model", () => {
  it("adds, moves and removes nodes keeping the depth-first order", () => {
    let v = applyOp(MAP, { op: "addNode", id: "n", parent: "m", after: "e", text: "Grupo focal" });
    expect(ids(v)).toEqual([ROOT, "m", "e", "n", "q", "d"]);
    v = applyOp(v, { op: "addNode", id: "f", parent: ROOT });
    expect(ids(v)).toEqual([ROOT, "f", "m", "e", "n", "q", "d"]);
    expect(v.nodes[1].text).toBe("");
    v = applyOp(v, { op: "moveNode", id: "m", parent: "d" });
    expect(ids(v)).toEqual([ROOT, "f", "d", "m", "e", "n", "q"]);
    expect(v.nodes.find((n) => n.id === "m")?.parent).toBe("d");
    v = applyOp(v, { op: "removeNode", id: "m" });
    expect(ids(v)).toEqual([ROOT, "f", "d"]);
  });

  it("takes off a dropped draft only while it has no name and no branches", () => {
    let v = applyOp(MAP, { op: "addNode", id: "n", parent: "d" });
    const before = ids(v);
    for (const id of [ROOT, "m", "e", "d", "never"]) v = applyOp(v, { op: "removeBlank", id });
    expect(ids(v)).toEqual(before);
    expect(ids(applyOp(v, { op: "removeBlank", id: "n" }))).toEqual(before.filter((id) => id !== "n"));
  });

  it("changes text and folds in place", () => {
    let v = applyOp(MAP, { op: "setText", id: "d", text: "Resultados" });
    v = applyOp(v, { op: "setFold", id: "m", fold: true });
    expect(v.nodes.find((n) => n.id === "d")?.text).toBe("Resultados");
    expect(v.nodes.find((n) => n.id === "m")?.fold).toBe(true);
    expect(ids(v)).toEqual(ids(MAP));
  });

  it("puts a parent halfway between its children and leaves out what a fold hides", () => {
    const { placed, width, height } = layout(MAP);
    const row = NODE_H + 12;
    expect(placed.get("e")?.y).toBe(0);
    expect(placed.get("q")?.y).toBe(row);
    expect(placed.get("m")?.y).toBe(row / 2);
    expect(placed.get("d")?.y).toBe(2 * row);
    expect(placed.get(ROOT)?.x).toBe(0);
    expect(placed.get("e")!.x).toBeGreaterThan(placed.get("m")!.x);
    expect(height).toBe(3 * row);
    expect(width).toBe(3 * (placed.get("m")!.x));
    // Parents come before their children, the order a screen reader reads.
    expect([...placed.keys()]).toEqual([ROOT, "m", "e", "q", "d"]);

    const folded = layout(applyOp(MAP, { op: "setFold", id: "m", fold: true }));
    expect(folded.placed.has("e")).toBe(false);
    expect(folded.placed.get("m")?.hidden).toBe(2);
    expect(folded.placed.get("m")?.kids).toEqual(["e", "q"]);
    expect(folded.height).toBe(2 * row);
  });

  it("walks the tree with the arrows, staying put at an edge", () => {
    expect(step(MAP, ROOT, "ArrowRight")).toBe("m");
    expect(step(MAP, "m", "ArrowDown")).toBe("d");
    expect(step(MAP, "d", "ArrowDown")).toBe("d");
    expect(step(MAP, "q", "ArrowUp")).toBe("e");
    expect(step(MAP, "e", "ArrowLeft")).toBe("m");
    expect(step(MAP, ROOT, "ArrowLeft")).toBe(ROOT);
    expect(step(applyOp(MAP, { op: "setFold", id: "m", fold: true }), "m", "ArrowRight")).toBe("m");
    expect(step(MAP, "gone", "ArrowUp")).toBe(ROOT);
  });

  it("reads a drop by the height of the pointer", () => {
    expect(zoneAt(102, 100, 40)).toBe("before");
    expect(zoneAt(120, 100, 40)).toBe("child");
    expect(zoneAt(138, 100, 40)).toBe("after");
    expect(zoneAt(5, 0, 0)).toBe("child");
  });

  it("turns a drop into a move, refusing one that would break the tree", () => {
    expect(dropOp(MAP, "d", "e", "before")).toEqual({ op: "moveNode", id: "d", parent: "m", after: undefined });
    expect(dropOp(MAP, "d", "e", "after")).toEqual({ op: "moveNode", id: "d", parent: "m", after: "e" });
    expect(dropOp(MAP, "e", "d", "child")).toEqual({ op: "moveNode", id: "e", parent: "d", after: undefined });
    expect(dropOp(MAP, "e", "m", "child")).toEqual({ op: "moveNode", id: "e", parent: "m", after: "q" });
    // The idea stays put, has no siblings, and nothing lands below itself.
    expect(dropOp(MAP, ROOT, "d", "child")).toBeNull();
    expect(dropOp(MAP, "d", ROOT, "before")).toBeNull();
    expect(dropOp(MAP, "m", "e", "child")).toBeNull();
    expect(dropOp(MAP, "m", "m", "after")).toBeNull();
    expect(dropOp(MAP, "gone", "d", "child")).toBeNull();
  });

  it("refuses a drop that would hang a branch deeper than the vault keeps", () => {
    const v = applyOp(chain(MAX_DEPTH), { op: "addNode", id: "x", parent: ROOT });
    expect(depthOf(v, `c${MAX_DEPTH - 1}`)).toBe(MAX_DEPTH);
    expect(dropOp(v, "x", `c${MAX_DEPTH - 1}`, "child")).toBeNull();
    expect(dropOp(v, "x", `c${MAX_DEPTH - 2}`, "child")).not.toBeNull();
    // A whole branch counts its own height too.
    expect(dropOp(v, "c0", "x", "child")).toBeNull();
  });

  it("moves a node one place among its siblings, not past either end", () => {
    expect(shiftOp(MAP, "q", -1)).toEqual({ op: "moveNode", id: "q", parent: "m", after: undefined });
    expect(shiftOp(MAP, "m", 1)).toEqual({ op: "moveNode", id: "m", parent: ROOT, after: "d" });
    expect(shiftOp(MAP, "m", -1)).toBeNull();
    expect(shiftOp(MAP, "d", 1)).toBeNull();
    expect(shiftOp(MAP, ROOT, 1)).toBeNull();
    expect(ids(applyOp(MAP, shiftOp(MAP, "m", 1)!))).toEqual([ROOT, "d", "m", "e", "q"]);
  });
});
