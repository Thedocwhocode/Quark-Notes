import { describe, expect, it } from "vitest";
import { applyOp, cellText, coerce, filterRows, isIsoDate, newId, parseCell, parseOptions, sortRows } from "./model";
import type { TableColumn, TableView } from "../lib/types";

const col = (id: string, type: TableColumn["type"], options: string[] = []): TableColumn => ({ id, name: id, type, options });

const base: TableView = {
  title: "",
  columns: [col("a", "text"), col("n", "number")],
  rows: [
    { id: "r1", cells: { a: "beta", n: 10 } },
    { id: "r2", cells: { a: "Ação", n: 9 } },
    { id: "r3", cells: { a: "alfa" } },
  ],
};

describe("table model", () => {
  it("makes ids the vault takes", () => {
    for (let i = 0; i < 50; i++) expect(newId()).toMatch(/^[a-z0-9]{12}$/);
  });

  it("places, moves and removes columns and rows like the vault", () => {
    let v = applyOp(base, { op: "addColumn", id: "d", name: "Data", type: "date", after: "a" });
    expect(v.columns.map((c) => c.id)).toEqual(["a", "d", "n"]);
    v = applyOp(v, { op: "moveColumn", id: "n" });
    expect(v.columns.map((c) => c.id)).toEqual(["n", "a", "d"]);
    v = applyOp(v, { op: "addRow", id: "r0" });
    v = applyOp(v, { op: "moveRow", id: "r1", after: "r3" });
    expect(v.rows.map((r) => r.id)).toEqual(["r0", "r2", "r3", "r1"]);
    v = applyOp(v, { op: "removeColumn", id: "a" });
    expect(v.rows.every((r) => !("a" in r.cells))).toBe(true);
    v = applyOp(v, { op: "removeRow", id: "r0" });
    expect(v.rows).toHaveLength(3);
    v = applyOp(v, { op: "setCell", row: "r2", col: "n", value: null });
    expect(v.rows.find((r) => r.id === "r2")?.cells).toEqual({});
  });

  it("reads cells as a changed type the way the vault does", () => {
    const v = applyOp(base, { op: "setColumn", id: "a", type: "number" });
    expect(v.rows.map((r) => r.cells.a)).toEqual([undefined, undefined, undefined]);
    expect(coerce("number", [], "42")).toBe(42);
    expect(coerce("text", [], 3)).toBe("3");
    expect(coerce("date", [], "2026-02-30")).toBeUndefined();
    expect(coerce("check", [], "true")).toBeUndefined();
    expect(coerce("select", ["Sim"], "Sim")).toBe("Sim");
    expect(coerce("select", ["Sim"], "Não")).toBeUndefined();
  });

  it("hides select values the new options leave out, and clears unticked boxes", () => {
    const sel: TableView = {
      title: "",
      columns: [col("s", "select", ["Lido", "A ler"]), col("k", "check")],
      rows: [
        { id: "r1", cells: { s: "Lido", k: true } },
        { id: "r2", cells: { s: "A ler" } },
      ],
    };
    const v = applyOp(sel, { op: "setColumn", id: "s", options: ["Lido"] });
    expect(v.rows.map((r) => r.cells.s)).toEqual(["Lido", undefined]);
    const u = applyOp(sel, { op: "setCell", row: "r1", col: "k", value: false });
    expect("k" in u.rows[0].cells).toBe(false);
  });

  it("parses typed values for each column type", () => {
    expect(parseCell(col("n", "number"), "3,5")).toBe(3.5);
    expect(parseCell(col("n", "number"), " 1e3 ")).toBe(1000);
    expect(parseCell(col("n", "number"), "três")).toBeUndefined();
    expect(parseCell(col("n", "number"), "  ")).toBeNull();
    expect(parseCell(col("d", "date"), "2028-02-29")).toBe("2028-02-29");
    expect(parseCell(col("d", "date"), "2027-02-29")).toBeUndefined();
    expect(parseCell(col("s", "select", ["Sim"]), "Sim")).toBe("Sim");
    expect(parseCell(col("s", "select", ["Sim"]), "Não")).toBeUndefined();
    expect(parseCell(col("a", "text"), "x".repeat(5001))).toBeUndefined();
    expect(isIsoDate("2026-12-08")).toBe(true);
  });

  it("writes numbers and dates the person's way", () => {
    expect(cellText(col("n", "number"), 1234.5, "pt-BR")).toBe("1.234,5");
    expect(cellText(col("d", "date"), "2026-12-08", "pt-BR")).toBe("8 de dez. de 2026");
    expect(cellText(col("k", "check"), true, "pt-BR")).toBe("");
    expect(cellText(col("n", "number"), 0.1234567, "en")).toBe("0.1234567");
    // 16 and 17 significant digits come back whole, and 0.1 grows no tail.
    expect(cellText(col("n", "number"), 1.2345678901234567, "en")).toBe("1.2345678901234567");
    expect(cellText(col("n", "number"), 0.30000000000000004, "en")).toBe("0.30000000000000004");
    expect(cellText(col("n", "number"), 0.1, "en")).toBe("0.1");
    expect(cellText(col("n", "number"), 0.0001, "en")).toBe("0.0001");
  });

  it("sorts by value with empty cells last, both ways", () => {
    const up = sortRows(base.rows, base.columns, { col: "n", down: false }, "pt-BR");
    expect(up.map((r) => r.id)).toEqual(["r2", "r1", "r3"]);
    const down = sortRows(base.rows, base.columns, { col: "n", down: true }, "pt-BR");
    expect(down.map((r) => r.id)).toEqual(["r1", "r2", "r3"]);
    const text = sortRows(base.rows, base.columns, { col: "a", down: false }, "pt-BR");
    expect(text.map((r) => r.id)).toEqual(["r2", "r3", "r1"]);
    expect(sortRows(base.rows, base.columns, null, "pt-BR")).toBe(base.rows);
  });

  it("filters on the cells as they read, accents and case aside", () => {
    expect(filterRows(base.rows, base.columns, "acao", "pt-BR").map((r) => r.id)).toEqual(["r2"]);
    expect(filterRows(base.rows, base.columns, "10", "pt-BR").map((r) => r.id)).toEqual(["r1"]);
    expect(filterRows(base.rows, base.columns, "  ", "pt-BR")).toBe(base.rows);
  });

  it("reads options one per line or by commas, without repeats", () => {
    expect(parseOptions("Lido, A ler\nLido\n\n  Abandonado ")).toEqual(["Lido", "A ler", "Abandonado"]);
    const long = parseOptions("😀".repeat(200))[0];
    expect(Array.from(long).every((c) => c === "😀")).toBe(true);
  });
});
