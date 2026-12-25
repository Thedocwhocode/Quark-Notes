// Checks the screening's screen-side rules against what the vault keeps:
// a decision shown at once only when no other reviewer decided, the full
// text opening and closing with the first stage, which records each list
// shows, the moves of the reasons, which changes read the vault again and
// which days a search may carry; and (deliverable 3b) blind stages that
// keep the outcome for the vault, each reviewer's name and finish, the
// settled disagreements listed with the others, and the bands of kappa.
import { describe, expect, it } from "vitest";
import type { ScreeningRecord, ScreeningStageState, ScreeningView } from "../lib/types";
import { applyOp, heldScreening, kappaBand, listed, needsReload, readDay, reviewerNames, shiftReason, validDay } from "./model";

const article = { title: "Sono", key: "rocha2025", year: 2025, doi: "", missing: false, guarded: false, held: false };
const stage = (over: Partial<ScreeningStageState> = {}): ScreeningStageState => ({
  mine: null,
  outcome: "pending",
  reason: "",
  voters: 0,
  resolved: false,
  hidden: false,
  votes: [],
  ...over,
});
const record = (id: string, over: Partial<ScreeningRecord> = {}): ScreeningRecord => ({
  id,
  note: `n-${id}`,
  article,
  sources: ["s1"],
  duplicate: false,
  same_as: null,
  ta: stage(),
  ft: null,
  ...over,
});

/** Four records: one to decide, one included (full text open), one the
 * reviewers disagree on, one marked a duplicate. */
const VIEW: ScreeningView = {
  title: "Revisão do sono",
  me: "a".repeat(24),
  sources: [{ id: "s1", name: "PubMed", date: "2026-03-02", format: "ris", found: 4 }],
  reasons: [
    { id: "x", label: "População errada" },
    { id: "y", label: "Desenho errado" },
  ],
  records: [
    record("r1"),
    record("r2", { ta: stage({ mine: { verdict: "include", reason: "" }, outcome: "include", voters: 1 }), ft: stage() }),
    record("r3", { ta: stage({ mine: { verdict: "include", reason: "" }, outcome: "conflict", voters: 2 }) }),
    record("r4", { duplicate: true }),
  ],
  prisma: {
    sources: [{ name: "PubMed", found: 4 }],
    identified: 4,
    duplicates: 1,
    screened: 3,
    ta_excluded: 0,
    ta_pending: 2,
    sought: 1,
    not_retrieved: 0,
    assessed: 0,
    ft_excluded: [],
    ft_excluded_total: 0,
    ft_pending: 1,
    included: 0,
  },
  blind: false,
  reviewers: [],
  ta: { records: 3, revealed: true },
  ft: { records: 1, revealed: true },
  agreement: [],
};

const ids = (rs: ScreeningRecord[]) => rs.map((r) => r.id);
const at = (v: ScreeningView, id: string) => v.records.find((r) => r.id === id)!;

describe("screening model", () => {
  it("shows a lone reviewer's decision as the outcome and opens the full text on include", () => {
    const v = applyOp(VIEW, { op: "decide", stage: "ta", record: "r1", verdict: "include" });
    expect(at(v, "r1").ta).toEqual(stage({ mine: { verdict: "include", reason: "" }, outcome: "include", voters: 1 }));
    // The full text opens with the read that follows: the vault may keep
    // decisions on it that this screen does not see.
    expect(at(v, "r1").ft).toBeNull();
    expect(needsReload([{ op: "decide", stage: "ta", record: "r1", verdict: "include" }])).toBe(true);
    // A full text already open stays as it is.
    expect(at(applyOp(VIEW, { op: "decide", stage: "ta", record: "r2", verdict: "include" }), "r2").ft).toEqual(stage());
    // Taken back and given again: never shown as undecided before the read.
    const back = applyOp(VIEW, { op: "decide", stage: "ta", record: "r2" });
    expect(at(applyOp(back, { op: "decide", stage: "ta", record: "r2", verdict: "include" }), "r2").ft).toBeNull();
    // A reason goes only with an exclusion.
    const out = applyOp(VIEW, { op: "decide", stage: "ta", record: "r1", verdict: "exclude", reason: "x" });
    expect(at(out, "r1").ta).toMatchObject({ outcome: "exclude", reason: "x" });
    expect(at(out, "r1").ft).toBeNull();
    const kept = applyOp(VIEW, { op: "decide", stage: "ta", record: "r1", verdict: "maybe", reason: "x" });
    expect(at(kept, "r1").ta.mine).toEqual({ verdict: "maybe", reason: "" });
  });

  it("closes the full text when the first stage stops letting the record through", () => {
    const back = applyOp(VIEW, { op: "decide", stage: "ta", record: "r2" });
    expect(at(back, "r2").ta).toEqual(stage());
    expect(at(back, "r2").ft).toBeNull();
    // Deciding the full text of a record whose full text is closed changes nothing.
    expect(at(applyOp(VIEW, { op: "decide", stage: "ft", record: "r1", verdict: "missing" }), "r1")).toEqual(at(VIEW, "r1"));
    const ft = applyOp(VIEW, { op: "decide", stage: "ft", record: "r2", verdict: "exclude", reason: "y" });
    expect(at(ft, "r2").ft).toMatchObject({ outcome: "exclude", reason: "y", voters: 1 });
  });

  it("leaves the outcome to the vault when another reviewer decided too", () => {
    const v = applyOp(VIEW, { op: "decide", stage: "ta", record: "r3", verdict: "exclude", reason: "x" });
    // Only this reviewer's own decision changes; the vault says where it stands.
    expect(at(v, "r3").ta).toEqual(stage({ mine: { verdict: "exclude", reason: "x" }, outcome: "conflict", voters: 2 }));
  });

  it("lists each stage's records by what is left, disagreements or all", () => {
    expect(ids(listed(VIEW.records, "ta", "all"))).toEqual(["r1", "r2", "r3", "r4"]);
    // A duplicate is never screened, so it is not left to do.
    expect(ids(listed(VIEW.records, "ta", "todo"))).toEqual(["r1"]);
    expect(ids(listed(VIEW.records, "ta", "conflict"))).toEqual(["r3"]);
    expect(ids(listed(VIEW.records, "ft", "all"))).toEqual(["r2"]);
    const dup = VIEW.records.map((r) => (r.id === "r2" ? { ...r, duplicate: true } : r));
    expect(listed(dup, "ft", "all")).toEqual([]);
  });

  it("marks duplicates, renames and removes searches", () => {
    expect(at(applyOp(VIEW, { op: "markDuplicate", record: "r1", duplicate: true }), "r1").duplicate).toBe(true);
    const named = applyOp(VIEW, { op: "setSource", id: "s1", name: "Embase" });
    expect(named.sources[0]).toMatchObject({ name: "Embase", date: "" });
    expect(applyOp(VIEW, { op: "removeSource", id: "s1" }).sources).toEqual([]);
    // A record another search also found stays; one only that search found goes.
    const two: ScreeningView = {
      ...VIEW,
      sources: [...VIEW.sources, { id: "s2", name: "Scopus", date: "", format: "ris", found: 1 }],
      records: [record("r1", { sources: ["s1", "s2"] }), record("r2")],
    };
    const left = applyOp(two, { op: "removeSource", id: "s1" });
    expect(ids(left.records)).toEqual(["r1"]);
    expect(at(left, "r1").sources).toEqual(["s2"]);
    expect(applyOp(VIEW, { op: "removeSource", id: "s1" }).records).toEqual([]);
  });

  it("adds, renames, moves and removes reasons", () => {
    const added = applyOp(VIEW, { op: "addReason", id: "z", label: "Idioma", after: "x" });
    expect(added.reasons.map((r) => r.id)).toEqual(["x", "z", "y"]);
    expect(applyOp(VIEW, { op: "setReason", id: "y", label: "Outro desenho" }).reasons[1].label).toBe("Outro desenho");
    expect(shiftReason(VIEW, "x", -1)).toBeNull();
    expect(shiftReason(VIEW, "y", 1)).toBeNull();
    expect(applyOp(VIEW, shiftReason(VIEW, "x", 1)!).reasons.map((r) => r.id)).toEqual(["y", "x"]);
    expect(applyOp(VIEW, { op: "removeReason", id: "x" }).reasons.map((r) => r.id)).toEqual(["y"]);
  });

  it("reads the vault again after every change that can move a count", () => {
    expect(needsReload([{ op: "setTitle", title: "T" }, { op: "addReason", id: "z", label: "Z" }])).toBe(false);
    expect(needsReload([{ op: "decide", stage: "ta", record: "r1", verdict: "include" }])).toBe(true);
    expect(needsReload([{ op: "removeReason", id: "x" }])).toBe(true);
    expect(needsReload([{ op: "setSource", id: "s1", name: "B" }])).toBe(true);
    // A reviewer's name moves nothing; finishing, settling or the blind
    // switch can each make a stage show.
    expect(needsReload([{ op: "setName", name: "Ana" }])).toBe(false);
    expect(needsReload([{ op: "finish", stage: "ta", done: true }])).toBe(true);
    expect(needsReload([{ op: "resolve", stage: "ta", record: "r3", verdict: "include" }])).toBe(true);
    expect(needsReload([{ op: "setBlind", blind: true }])).toBe(true);
  });

  it("keeps a hidden stage's outcome for the vault, even for a lone reviewer", () => {
    const blind: ScreeningView = { ...VIEW, blind: true, records: [record("r1", { ta: stage({ hidden: true }) })] };
    const v = applyOp(blind, { op: "decide", stage: "ta", record: "r1", verdict: "include" });
    expect(at(v, "r1").ta).toEqual(stage({ hidden: true, mine: { verdict: "include", reason: "" }, voters: 1 }));
    expect(applyOp(VIEW, { op: "setBlind", blind: true }).blind).toBe(true);
  });

  it("names, finishes for this reviewer only and leaves a settlement to the vault", () => {
    const me = VIEW.me;
    const other = "b".repeat(24);
    const two: ScreeningView = {
      ...VIEW,
      reviewers: [
        { id: me, name: "", ta: { decided: 3, finished: false }, ft: { decided: 0, finished: false } },
        { id: other, name: "", ta: { decided: 1, finished: false }, ft: { decided: 0, finished: false } },
      ],
    };
    const named = applyOp(two, { op: "setName", name: "  Ana  " });
    expect(named.reviewers.map((r) => r.name)).toEqual(["Ana", ""]);
    const done = applyOp(two, { op: "finish", stage: "ta", done: true });
    expect(done.reviewers.map((r) => r.ta.finished)).toEqual([true, false]);
    expect(done.reviewers[0].ft.finished).toBe(false);
    expect(applyOp(two, { op: "resolve", stage: "ta", record: "r3", verdict: "include" })).toBe(two);
    // This reviewer shows as "you", with their name when they gave one;
    // the others by name, or numbered in the reviewers' order.
    const names = (v: ScreeningView) => [...reviewerNames(v, "você", (n) => `Revisor ${n}`).values()];
    expect(names(two)).toEqual(["você", "Revisor 2"]);
    expect(names({ ...named, reviewers: [named.reviewers[0], { ...named.reviewers[1], name: "Bia" }] })).toEqual(["Ana (você)", "Bia"]);
  });

  it("hides a blind stage at once when it may close, and never shows one before the vault", () => {
    const other = "b".repeat(24);
    const settled = stage({
      mine: { verdict: "include", reason: "" },
      outcome: "include",
      voters: 2,
      resolved: true,
      votes: [
        { reviewer: VIEW.me, verdict: "include", reason: "" },
        { reviewer: other, verdict: "exclude", reason: "x" },
      ],
    });
    const open: ScreeningView = {
      ...VIEW,
      blind: true,
      records: [record("r1", { ta: settled, ft: stage({ voters: 1, outcome: "include" }) }), record("r2", { ta: stage({ voters: 1, outcome: "exclude" }) })],
      reviewers: [{ id: VIEW.me, name: "", ta: { decided: 2, finished: true }, ft: { decided: 0, finished: false } }],
      agreement: [{ stage: "ta", a: VIEW.me, b: other, records: 2, agreed: 1, kappa: 0 }],
    };
    // "Not finished yet": only this reviewer's own decision stays, not even
    // how many others decided, and the full text closes with the first stage.
    const undone = applyOp(open, { op: "finish", stage: "ta", done: false });
    expect(undone.ta.revealed).toBe(false);
    expect(undone.ft).toEqual({ records: 0, revealed: false });
    expect(undone.agreement).toEqual([]);
    expect(at(undone, "r1").ta).toEqual(stage({ mine: { verdict: "include", reason: "" }, hidden: true, voters: 1 }));
    expect(at(undone, "r1").ft).toBeNull();
    expect(at(undone, "r2").ta).toEqual(stage({ hidden: true }));
    expect(undone.reviewers[0].ta.finished).toBe(false);
    // Hiding the full text leaves the first stage as it was.
    const ftUndone = applyOp(open, { op: "finish", stage: "ft", done: false });
    expect(ftUndone.ta.revealed).toBe(true);
    expect(at(ftUndone, "r1").ta).toBe(settled);
    expect(at(ftUndone, "r1").ft).toEqual(stage({ hidden: true }));
    expect(ftUndone.ft.revealed).toBe(false);
    // A decision taken back, or blindness turned on, hides it the same way;
    // finishing never shows a stage before the read that follows.
    expect(applyOp(open, { op: "decide", stage: "ta", record: "r2" }).ta.revealed).toBe(false);
    expect(applyOp(VIEW, { op: "setBlind", blind: true }).ta.revealed).toBe(false);
    expect(at(applyOp(VIEW, { op: "setBlind", blind: true }), "r3").ta.outcome).toBe("pending");
    const hidden = { ...open, ta: { records: 3, revealed: false } };
    expect(applyOp(hidden, { op: "finish", stage: "ta", done: true }).ta.revealed).toBe(false);
    // Turned off, what shows again waits for the vault too.
    expect(applyOp(hidden, { op: "setBlind", blind: false }).ta.revealed).toBe(false);
  });

  it("lists a settled disagreement with the disagreements", () => {
    const settled = [record("r5", { ta: stage({ outcome: "include", resolved: true, voters: 2 }) })];
    expect(ids(listed(settled, "ta", "conflict"))).toEqual(["r5"]);
  });

  it("reads kappa in the bands of Landis and Koch", () => {
    const cases: [number, string][] = [
      [-0.3, "poor"],
      [0, "slight"],
      [0.2, "slight"],
      [0.21, "fair"],
      [0.4, "fair"],
      [0.5, "moderate"],
      [0.61, "substantial"],
      [0.8, "substantial"],
      [0.81, "perfect"],
      [1, "perfect"],
    ];
    for (const [k, band] of cases) expect([k, kappaBand(k)]).toEqual([k, band]);
  });

  it("takes only real days for a search, as the vault does", () => {
    for (const ok of ["", "2026-03-02", "2024-02-29"]) expect(validDay(ok)).toBe(true);
    for (const bad of ["2026-02-31", "2026-13-01", "2025-02-29", "2026-3-2", "ontem"]) expect(validDay(bad)).toBe(false);
  });
});

describe("readDay", () => {
  it("takes a day in the order the language writes it, and always the vault's own form", () => {
    for (const locale of ["pt-BR", "es", "en", "zh-CN"]) {
      expect(readDay("2026-12-24", locale)).toBe("2026-12-24");
      expect(readDay(" 2026/3/5 ", locale)).toBe("2026-03-05");
      // Only one order makes a day of it.
      expect(readDay("24/12/2026", locale)).toBe("2026-12-24");
      expect(readDay("  ", locale)).toBe("");
      for (const bad of ["31/02/2026", "24/12/26", "24/12", "24/12/2026/1", "ontem", "0/1/2026"]) expect(readDay(bad, locale)).toBeNull();
    }
    expect(readDay("05/03/2026", "pt-BR")).toBe("2026-03-05");
    expect(readDay("5.3.2026", "es")).toBe("2026-03-05");
    expect(readDay("05/03/2026", "en")).toBe("2026-05-03");
  });
});

describe("heldScreening", () => {
  it("names a guarded article's record by nothing of its record while the drawer is closed", () => {
    const first = VIEW.records[0];
    const v: ScreeningView = { ...VIEW, records: VIEW.records.map((r) => (r === first ? { ...r, article: { ...r.article, guarded: true } } : r)) };
    const held = heldScreening(v);
    expect(at(held, first.id).article).toMatchObject({ title: "", key: "", year: null, doi: "", held: true });
    // Where it stands in the screening stays: only the record is held back.
    expect(at(held, first.id).ta).toEqual(first.ta);
    expect(held.records.slice(1)).toEqual(v.records.slice(1));
    expect(heldScreening(VIEW)).toBe(VIEW);
  });

  it("holds every record of a view read open, which may miss a mark made since", () => {
    const held = heldScreening(VIEW, true);
    expect(held.records.every((r) => r.article.held && r.article.title === "")).toBe(true);
    expect(held.records.map((r) => r.ta)).toEqual(VIEW.records.map((r) => r.ta));
  });
});
