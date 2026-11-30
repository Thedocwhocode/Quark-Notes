import { describe, expect, it, vi } from "vitest";
import { Persister, toBatch } from "./persist";
import type { NoteSummary } from "../lib/types";

const summary = { id: "n" } as NoteSummary;

describe("canvas persistence", () => {
  it("keeps only the last state of each element", () => {
    const b = toBatch([
      { op: "put", id: "a", element: { x: 1 } },
      { op: "put", id: "b", element: { x: 2 } },
      { op: "put", id: "a", element: { x: 3 } },
      { op: "remove", id: "b" },
    ]);
    expect(b.puts).toEqual([{ id: "a", json: '{"x":3}' }]);
    expect(b.removes).toEqual(["b"]);
  });

  it("writes in order and coalesces what arrives while a write runs", async () => {
    const calls: [string[], string[]][] = [];
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    const apply = vi.fn(async (puts: { id: string }[], removes: string[]) => {
      calls.push([puts.map((p) => p.id), removes]);
      if (calls.length === 1) await gate;
      return summary;
    });
    const saved = vi.fn();
    const p = new Persister(apply, saved, () => {});
    p.push([{ op: "put", id: "a", element: {} }]);
    p.push([{ op: "put", id: "b", element: {} }]);
    p.push([{ op: "remove", id: "a" }]);
    expect(p.pending).toBe(true);
    release();
    await p.flush();
    expect(calls).toEqual([
      [["a"], []],
      [["b"], ["a"]],
    ]);
    expect(saved).toHaveBeenCalledTimes(2);
    expect(p.pending).toBe(false);
  });

  it("reports a failed write and keeps going", async () => {
    const err = vi.fn();
    let n = 0;
    const p = new Persister(
      async () => {
        n += 1;
        if (n === 1) throw new Error("disco cheio");
        return summary;
      },
      () => {},
      err,
    );
    p.push([{ op: "put", id: "a", element: {} }]);
    await p.flush();
    p.push([{ op: "put", id: "b", element: {} }]);
    await p.flush();
    expect(err).toHaveBeenCalledTimes(1);
    expect(n).toBe(2);
  });

  it("counts pushes so a reader can tell its read went stale", async () => {
    const p = new Persister(async () => summary, () => {}, () => {});
    const v0 = p.version;
    p.push([]);
    expect(p.version).toBe(v0);
    p.push([{ op: "put", id: "a", element: {} }]);
    await p.flush();
    expect(p.version).toBe(v0 + 1);
  });
});
