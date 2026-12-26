import { describe, expect, it, vi } from "vitest";
import { Persister, toBatch } from "./persist";
import { noteSaves } from "../lib/noteSaves";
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
    const p = new Persister("q1", apply, saved, () => {});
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
      "q1",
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

  it("signs in at the note's save logbook, and a lost change is not called saved", async () => {
    let done = () => {};
    let ok = true;
    const p = new Persister(
      "q1",
      () => new Promise((res, rej) => (done = () => (ok ? res(summary) : rej(new Error("disco cheio"))))),
      () => {},
      () => {},
    );
    expect(noteSaves.state("q1")).toBe("untouched");
    p.push([{ op: "put", id: "a", element: {} }]);
    p.release();
    expect(noteSaves.busy("q1")).toBe(true);
    let settled = false;
    const wait = noteSaves.settle("q1").then(() => (settled = true));
    await Promise.resolve();
    expect(settled).toBe(false);
    done();
    await wait;
    await vi.waitFor(() => expect(noteSaves.state("q1")).toBe("saved"));
    ok = false;
    p.push([{ op: "put", id: "b", element: {} }]);
    done();
    await p.flush();
    expect(noteSaves.state("q1")).toBe("refused");
    // Not a mark that holds a manuscript back: the board has no way to lift it.
    expect(noteSaves.refused("q1")).toBe(false);
    // Opening the board again is not enough: it has to be read.
    new Persister("q1", async () => summary, () => {}, () => {});
    expect(noteSaves.state("q1")).toBe("refused");
    noteSaves.reread("q1");
    expect(noteSaves.state("q1")).toBe("saved");
  });

  it("counts pushes so a reader can tell its read went stale", async () => {
    const p = new Persister("q1", async () => summary, () => {}, () => {});
    const v0 = p.version;
    p.push([]);
    expect(p.version).toBe(v0);
    p.push([{ op: "put", id: "a", element: {} }]);
    await p.flush();
    expect(p.version).toBe(v0 + 1);
  });
});
