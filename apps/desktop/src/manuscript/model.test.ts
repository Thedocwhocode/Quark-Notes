// The manuscript's screen-side rules: each change as the vault keeps it,
// moves and levels at the ends, the picker's additions and typed goals,
// versions renamed and removed, and a comparison folded for the screen.
import { describe, expect, it } from "vitest";
import type { ManuscriptSection, ManuscriptView } from "../lib/types";
import { MAX_SECTIONS, NO_THESIS, addSections, mergeThesis, readLines, readThesis, thesisForm, applyOp, compareRows, needsReload, reached, readGoal, shiftDepth, shiftSection } from "./model";

const section = (id: string, words: number, extra: Partial<ManuscriptSection> = {}): ManuscriptSection => ({
  id,
  note: `n-${id}`,
  depth: 1,
  goal: 0,
  title: id.toUpperCase(),
  words,
  state: "ready",
  part: "texto",
  guarded: false,
  ...extra,
});
const view = (): ManuscriptView => ({
  title: "Tese",
  goal: 0,
  words: 30,
  sections: [section("a", 10), section("b", 20), section("c", 5, { state: "trashed" })],
  versions: [],
  thesis: NO_THESIS,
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
    const empty: ManuscriptView = { title: "", goal: 0, words: 0, sections: [], versions: [], thesis: NO_THESIS };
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

  it("keeps the thesis details and a section's part as the vault will", () => {
    const details = { ...NO_THESIS, author: "Ana Lima", keywords: ["sono"] };
    expect(applyOp(view(), { op: "setThesis", details }).thesis).toEqual(details);
    const parted = applyOp(view(), { op: "setPart", id: "b", part: "apendice" });
    expect(parted.sections.map((s) => s.part)).toEqual(["texto", "apendice", "texto"]);
  });

  it("writes over only the thesis fields the dialog changed", () => {
    const before = { ...NO_THESIS, author: "Ana", city: "Recife" };
    // Another device changed the city while the dialog was open here.
    const now = { ...before, city: "Natal" };
    const details = { ...before, author: "Ana Lima" };
    expect(mergeThesis(now, details, before)).toEqual({ ...now, author: "Ana Lima" });
    expect(applyOp({ ...view(), thesis: now }, { op: "setThesis", details, before }).thesis.city).toBe("Natal");
    // Without what the dialog opened with, the details are taken whole.
    expect(mergeThesis(now, details)).toEqual(details);
  });

  it("takes an empty kind and \"tese\" as the same stored default, as the vault does", () => {
    const opened = { ...NO_THESIS, author: "Ana", kind: "" as const };
    // Another device chose "dissertacao"; here the kind went to "tcc" and back to "tese".
    const now = { ...opened, kind: "dissertacao" as const };
    const details = { ...opened, author: "Ana Lima", kind: "tese" as const };
    expect(mergeThesis(now, details, opened)).toEqual({ ...now, author: "Ana Lima" });
    // A real change of kind still goes in.
    expect(mergeThesis(now, { ...details, kind: "tcc" }, opened).kind).toBe("tcc");
  });

  it("keeps a list the dialog left alone as it was, semicolons and all", () => {
    const opened = { ...NO_THESIS, keywords: ["a;b", "c"] };
    const form = { ...thesisForm(opened), author: "Ana" };
    expect(readThesis(form, opened).details.keywords).toEqual(["a;b", "c"]);
    // Once the person edits it, it is read again as typed.
    expect(readThesis({ ...form, keywords: "a;b; c; d" }, opened).details.keywords).toEqual(["a", "b", "c", "d"]);
  });

  it("keeps a one-line field the dialog left alone exactly as stored, so a newer value elsewhere survives", () => {
    // Stored with spaces around it (another device's app took it as is).
    const opened = { ...NO_THESIS, author: "Ana", city: " Recife " };
    const form = { ...thesisForm(opened), author: "Ana Lima" };
    const { details } = readThesis(form, opened);
    expect(details).toMatchObject({ author: "Ana Lima", city: " Recife " });
    // The city was not touched, so a city changed meanwhile is kept.
    const now = { ...opened, city: "Natal" };
    expect(mergeThesis(now, details, opened)).toEqual({ ...now, author: "Ana Lima" });
    // Once the person edits the city, it is tidied as typed.
    expect(readThesis({ ...form, city: " Olinda " }, opened).details.city).toBe("Olinda");
  });

  it("reads typed lists one item a line, keywords also by semicolons", () => {
    expect(readLines(" a \n\n b\tc \n")).toEqual(["a", "b c"]);
    expect(readLines("sono; memória\nvigília;;", true)).toEqual(["sono", "memória", "vigília"]);
    expect(readLines("a;b")).toEqual(["a;b"]);
  });

  it("turns the thesis details into the dialog's text and back", () => {
    const details = { ...NO_THESIS, kind: "tcc" as const, examiners: ["Bia", "Caio"], keywords: ["sono", "memória"], keywordsEn: ["sleep"] };
    const form = thesisForm(details);
    expect(form.examiners).toBe("Bia\nCaio");
    expect(form.keywords).toBe("sono; memória");
    expect(readThesis(form)).toEqual({ details, problem: null });
  });

  it("cleans the details typed and names the list the vault would refuse", () => {
    const form = { ...thesisForm(NO_THESIS), city: " São\u0007Paulo ", ficha: "Lima, Ana\r\nTese.\t2026\n\n" };
    expect(readThesis(form).details).toMatchObject({ city: "São Paulo", ficha: "Lima, Ana\nTese. 2026" });
    const keywords = Array.from({ length: 13 }, (_, i) => `k${i}`).join(";");
    expect(readThesis({ ...form, keywords }).problem).toBe("keywords");
    expect(readThesis({ ...form, keywordsEn: "x".repeat(101) }).problem).toBe("keywordsEn");
    expect(readThesis({ ...form, examiners: "y".repeat(301) }).problem).toBe("examiners");
    // Astral characters count once, as the vault counts them.
    expect(readThesis({ ...form, keywords: "😀".repeat(100) }).problem).toBeNull();
  });
});
