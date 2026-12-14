import { describe, expect, it, vi } from "vitest";
import { ChangeSet, Text } from "@codemirror/state";
import { applyEdits, changesToEdits, EditQueue } from "./edits";
import type { TextEdit } from "../lib/types";

function rng(seed: number) {
  return () => {
    seed = (seed * 1103515245 + 12345) & 0x7fffffff;
    return seed / 0x7fffffff;
  };
}

describe("changesToEdits", () => {
  it("turns any multi-range change into sequential edits", () => {
    const rand = rng(7);
    const alphabet = ["a", "b", "é", "😀", "\n", " "];
    for (let round = 0; round < 300; round++) {
      let doc = "";
      const len = Math.floor(rand() * 40);
      for (let i = 0; i < len; i++) doc += alphabet[Math.floor(rand() * alphabet.length)];
      // Build non-overlapping ranges in ascending order.
      const specs: { from: number; to: number; insert: string }[] = [];
      let pos = 0;
      while (pos < doc.length && specs.length < 4) {
        const from = pos + Math.floor(rand() * 4);
        if (from > doc.length) break;
        const to = Math.min(doc.length, from + Math.floor(rand() * 4));
        specs.push({ from, to, insert: rand() < 0.5 ? "" : alphabet[Math.floor(rand() * alphabet.length)].repeat(1 + Math.floor(rand() * 3)) });
        pos = to + 1;
      }
      const cs = ChangeSet.of(specs, doc.length);
      const expected = cs.apply(Text.of(doc.split("\n"))).toString();
      expect(applyEdits(doc, changesToEdits(cs))).toBe(expected);
    }
  });
});

describe("EditQueue", () => {
  it("sends in order and merges edits made during a send", async () => {
    const sent: TextEdit[][] = [];
    let release!: () => void;
    const send = vi.fn((batch: TextEdit[]) => {
      sent.push(batch);
      return sent.length === 1 ? new Promise<void>((r) => (release = r)) : Promise.resolve();
    });
    const q = new EditQueue(send, () => {});
    q.push([{ from: 0, to: 0, insert: "a" }]);
    q.push([{ from: 1, to: 1, insert: "b" }]);
    q.push([{ from: 2, to: 2, insert: "c" }]);
    release();
    expect(await q.flush()).toBe(true);
    expect(sent).toEqual([
      [{ from: 0, to: 0, insert: "a" }],
      [
        { from: 1, to: 1, insert: "b" },
        { from: 2, to: 2, insert: "c" },
      ],
    ]);
  });

  it("drops pending edits and reports when a send fails", async () => {
    const onError = vi.fn();
    const q = new EditQueue(() => Promise.reject(new Error("disk full")), onError);
    q.push([{ from: 0, to: 0, insert: "a" }]);
    // The flush says the store did not take it: what reads offsets in the
    // screen's text after it must not go on.
    expect(await q.flush()).toBe(false);
    expect(onError).toHaveBeenCalledOnce();
    expect(q.size).toBe(0);
    // A refusal before the call is not this flush's.
    expect(await q.flush()).toBe(true);
  });

  it("ignores empty pushes", async () => {
    const send = vi.fn(() => Promise.resolve());
    const q = new EditQueue(send, () => {});
    q.push([]);
    await q.flush();
    expect(send).not.toHaveBeenCalled();
  });
});
