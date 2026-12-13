// The manuscript's screen-side rules: each change as the vault keeps it,
// moves and levels at the ends, the picker's additions and typed goals,
// versions renamed and removed, and a comparison folded for the screen.
import { describe, expect, it } from "vitest";
import type { ManuscriptSection, ManuscriptView } from "../lib/types";
import { MAX_SECTIONS, addSections, applyOp, compareRows, needsReload, reached, readGoal, shiftDepth, shiftSection } from "./model";

const section = (id: string, words: number, extra: Partial<ManuscriptSection> = {}): ManuscriptSection => ({
  id,
  note: `n-${id}`,
  depth: 1,
  goal: 0,
  title: id.toUpperCase(),
  words,
  state: "ready",
  ...extra,
});
const view = (): ManuscriptView => ({
  title: "Tese",
  goal: 0,
  words: 30,
  sections: [section("a", 10), section("b", 20), section("c", 5, { state: "trashed" })],
  versions: [],
});
const ids = (v: ManuscriptView) => v.sections.map((s) => s.id);

describe("applyOp", () => {
  it("sets the title and the goal", () => {
    const v = applyOp(applyOp(view(), { op: "setTitle", title: "Dissertação" }), { op: "setGoal", words: 80_000 });
    expect([v.title, v.goal]).toEqual(["Dissertação", 80_000]);
  });

  it("adds, moves and removes sections where the vault puts them", () => {
    let v = applyOp(view(), { op: "addSection", id: "d", note: "n-d", after: "a", depth: 2 });
    expect(ids(v)).toEqual(["a", "d", "b", "c"]);
    expect(v.sections[1]).toMatchObject({ depth: 2, words: 0, state: "ready" });
    v = applyOp(v, { op: "addSection", id: "e", note: "n-e" });
    expect(ids(v)[0]).toBe("e");
    expect(v.sections[0].depth).toBe(1);
    v = applyOp(v, { op: "moveSection", id: "e", after: "c" });
    expect(ids(v)).toEqual(["a", "d", "b", "c", "e"]);
    v = applyOp(v, { op: "removeSection", id: "b" });
    expect(ids(v)).toEqual(["a", "d", "c", "e"]);
    // The trashed section's words never counted.
    expect(v.words).toBe(10);
  });

  it("changes one section's level and goal", () => {
    const v = applyOp(applyOp(view(), { op: "setDepth", id: "b", depth: 3 }), { op: "setSectionGoal", id: "b", words: 500 });
    expect(v.sections[1]).toMatchObject({ depth: 3, goal: 500 });
    expect(v.sections[0]).toMatchObject({ depth: 1, goal: 0 });
  });
});

describe("helpers", () => {
  it("reads again only after a new section", () => {
    expect(needsReload([{ op: "setGoal", words: 1 }])).toBe(false);
    expect(needsReload([{ op: "setGoal", words: 1 }, { op: "addSection", id: "x", note: "n" }])).toBe(true);
  });

  it("moves a section by one place, not past either end", () => {
    expect(shiftSection(view(), "a", -1)).toBeNull();
    expect(shiftSection(view(), "c", 1)).toBeNull();
    expect(shiftSection(view(), "a", 1)).toEqual({ op: "moveSection", id: "a", after: "b" });
    expect(shiftSection(view(), "b", -1)).toEqual({ op: "moveSection", id: "b", after: undefined });
  });

  it("keeps the level between 1 and 3", () => {
    expect(shiftDepth(section("a", 0), -1)).toBeNull();
    expect(shiftDepth(section("a", 0), 1)).toEqual({ op: "setDepth", id: "a", depth: 2 });
    expect(shiftDepth(section("a", 0, { depth: 3 }), 1)).toBeNull();
  });

  it("adds picked notes in order after the last section, once each, within the limit", () => {
    let n = 0;
    const next = () => `s${++n}`;
    expect(addSections(view(), ["n-a", "x", "y", "x"], next)).toEqual([
      { op: "addSection", id: "s1", note: "x", after: "c" },
      { op: "addSection", id: "s2", note: "y", after: "s1" },
    ]);
    const empty: ManuscriptView = { title: "", goal: 0, words: 0, sections: [], versions: [] };
    expect(addSections(empty, ["x"], next)).toEqual([{ op: "addSection", id: "s3", note: "x" }]);
    const full = { ...empty, sections: Array.from({ length: MAX_SECTIONS - 1 }, (_, i) => section(`f${i}`, 0)) };
    expect(addSections(full, ["x", "y"], next)).toHaveLength(1);
  });

  it("reads a typed goal, thousands separators included", () => {
    expect(readGoal("")).toBe(0);
    expect(readGoal(" 80000 ")).toBe(80_000);
    expect(readGoal("80.000")).toBe(80_000);
    expect(readGoal("1,500,000")).toBe(1_500_000);
    expect(readGoal("1.500.000")).toBe(1_500_000);
    expect(readGoal("10 000")).toBe(10_000);
    expect(readGoal("10000000")).toBe(10_000_000);
    expect(readGoal("10000001")).toBeNull();
    expect(readGoal("-5")).toBeNull();
    expect(readGoal("1.5")).toBeNull();
    expect(readGoal("mil")).toBeNull();
  });

  it("measures the way to a goal", () => {
    expect(reached(50, 0)).toBe(0);
    expect(reached(50, 200)).toBe(0.25);
    expect(reached(500, 200)).toBe(1);
  });
});

describe("versions", () => {
  const kept = (): ManuscriptView => ({
    ...view(),
    versions: [
      { id: "v2", name: "Banca", at: 2, words: 30 },
      { id: "v1", name: "Orientador", at: 1, words: 20 },
    ],
  });

  it("renames and removes a version, leaving the others and the sections alone", () => {
    const renamed = applyOp(kept(), { op: "renameVersion", id: "v1", name: "Primeira" });
    expect(renamed.versions.map((v) => v.name)).toEqual(["Banca", "Primeira"]);
    const removed = applyOp(renamed, { op: "removeVersion", id: "v2" });
    expect(removed.versions.map((v) => v.id)).toEqual(["v1"]);
    expect(ids(removed)).toEqual(["a", "b", "c"]);
    expect(needsReload([{ op: "removeVersion", id: "v1" }])).toBe(false);
  });
});

describe("compareRows", () => {
  const same = (text: string) => ({ kind: "same" as const, text });

  it("folds runs of unchanged paragraphs and keeps a lone one in view", () => {
    const added = { kind: "added" as const, text: "novo" };
    expect(compareRows([same("a"), same("b"), added, same("c"), added, same("d"), same("e"), same("f")])).toEqual([
      { kind: "folded", texts: ["a", "b"] },
      { kind: "paragraph", paragraph: added },
      { kind: "paragraph", paragraph: same("c") },
      { kind: "paragraph", paragraph: added },
      { kind: "folded", texts: ["d", "e", "f"] },
    ]);
  });

  it("gives nothing for nothing", () => {
    expect(compareRows([])).toEqual([]);
  });
});
