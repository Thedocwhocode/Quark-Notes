import { describe, expect, it } from "vitest";
import { applyEdits, minimalChange, remoteChanges } from "./edits";

describe("minimalChange", () => {
  it("returns null when nothing changed", () => {
    expect(minimalChange("abc", "abc")).toBeNull();
  });

  it("touches only the part that differs", () => {
    expect(minimalChange("olá mundo", "olá novo mundo")).toEqual({ from: 4, to: 4, insert: "novo " });
    expect(minimalChange("abcdef", "abXYef")).toEqual({ from: 2, to: 4, insert: "XY" });
    expect(minimalChange("abc", "")).toEqual({ from: 0, to: 3, insert: "" });
  });

  it("never splits a surrogate pair and always rebuilds the target", () => {
    const pairs: [string, string][] = [
      ["a😀b", "a😃b"],
      ["😀", "😃"],
      ["x😀", "x"],
      ["aaa", "aa"],
      ["", "😀 novo"],
      ["linha 1\nlinha 2", "linha 1\nlinha 2\nlinha 3"],
    ];
    for (const [before, after] of pairs) {
      const c = minimalChange(before, after)!;
      expect(applyEdits(before, [c])).toBe(after);
      const cut = (s: string, i: number) => i > 0 && i < s.length && /[\udc00-\udfff]/.test(s[i]);
      expect(cut(before, c.from) || cut(before, c.to)).toBe(false);
    }
  });
});

describe("remoteChanges", () => {
  /** Applies edits given in `before`'s offsets (a CodeMirror change set). */
  const apply = (before: string, edits: { from: number; to: number; insert: string }[]) => {
    let out = "";
    let at = 0;
    for (const e of edits) {
      expect(e.from).toBeGreaterThanOrEqual(at);
      expect(e.to).toBeGreaterThanOrEqual(e.from);
      out += before.slice(at, e.from) + e.insert;
      at = e.to;
    }
    return out + before.slice(at);
  };

  it("keeps the words both share between two changes", () => {
    const edits = remoteChanges("aa target zz", "bb target yy");
    expect(edits).toEqual([
      { from: 0, to: 2, insert: "bb" },
      { from: 10, to: 12, insert: "yy" },
    ]);
    expect(edits.every((e) => e.to <= 3 || e.from >= 9)).toBe(true);
  });

  it("returns nothing for the same text and one edit for one change", () => {
    expect(remoteChanges("abc", "abc")).toEqual([]);
    expect(remoteChanges("o gato", "o gatos")).toEqual([{ from: 6, to: 6, insert: "s" }]);
  });

  /**
   * A seeded stand-in for `Math.random`: `rand(n)` is in `0..n`. The
   * multiply stays in 32-bit integers (`Math.imul`), since a float product
   * past 2^53 loses its low digits and the sequence turns to a few values;
   * the low bits of such a generator repeat quickly, so the high ones pick.
   */
  const seeded = (seed: number) => (n: number) => {
    seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
    return (seed >>> 16) % n;
  };
  /** `n` words `${p}0`, `${p}1`… joined by spaces. */
  const words = (p: string, n: number) => Array.from({ length: n }, (_, i) => `${p}${i}`).join(" ");
  /** No edit splits a surrogate pair of `before`. */
  const keepsPairs = (before: string, edits: { from: number; to: number }[]) => {
    const cut = (k: number) => k > 0 && k < before.length && /[\udc00-\udfff]/.test(before[k]);
    for (const e of edits) expect(cut(e.from) || cut(e.to)).toBe(false);
  };

  it("always rebuilds the target, surrogate pairs included", () => {
    const alphabet = ["a", "b", " ", "😀", "\n", "é", "x"];
    const rand = seeded(7);
    const word = () => Array.from({ length: rand(12) }, () => alphabet[rand(alphabet.length)]).join("");
    for (let i = 0; i < 400; i++) {
      const before = word();
      const after = rand(2) ? word() : before.slice(0, rand(before.length + 1)) + word() + before.slice(rand(before.length + 1));
      const edits = remoteChanges(before, after);
      expect(apply(before, edits)).toBe(after);
      keepsPairs(before, edits);
    }
  });

  it("falls back to one change when the texts differ too much to compare", () => {
    const edits = remoteChanges(words("a", 600), words("b", 600));
    expect(edits).toHaveLength(1);
    expect(apply(words("a", 600), edits)).toBe(words("b", 600));
  });

  it("keeps a word found once in each text even when far too much changed around it", () => {
    const before = `${words("a", 300)} target ${words("c", 300)}`;
    const after = `${words("b", 300)} target ${words("d", 300)}`;
    const edits = remoteChanges(before, after);
    expect(apply(before, edits)).toBe(after);
    const at = before.indexOf("target");
    expect(edits.length).toBeGreaterThan(1);
    expect(edits.every((e) => e.to <= at || e.from >= at + 6)).toBe(true);
  });

  it("keeps a word found the same few times in each text when no word stands once", () => {
    const before = `${words("a", 300)} x x ${words("c", 300)}`;
    const after = `${words("b", 300)} x x ${words("d", 300)}`;
    const edits = remoteChanges(before, after);
    expect(apply(before, edits)).toBe(after);
    const at = before.indexOf(" x x ") + 1;
    expect(edits.every((e) => e.to <= at || e.from >= at + 3)).toBe(true);
    // Found a different number of times in each: no pin, one replacement.
    const uneven = `${words("b", 300)} x ${words("d", 300)}`;
    expect(apply(before, remoteChanges(before, uneven))).toBe(uneven);
  });

  it("rebuilds long texts that differ too much to compare in one go", () => {
    const vocabulary = ["o", "gato", "😀", "dorme", ",", "\n", "é", "x"];
    const rand = seeded(11);
    const text = (separator: string) =>
      Array.from({ length: 900 }, (_, i) => (rand(5) ? vocabulary[rand(vocabulary.length)] : `w${i}`)).join(separator);
    // Each separator for both sides: words joined, and words run together.
    for (let i = 0; i < 32; i++) {
      const before = text(i % 2 ? " " : "");
      const after = text(i % 4 < 2 ? " " : "");
      const edits = remoteChanges(before, after);
      expect(apply(before, edits)).toBe(after);
      keepsPairs(before, edits);
    }
  });
});
