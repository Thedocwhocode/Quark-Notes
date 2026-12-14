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

  it("always rebuilds the target, surrogate pairs included", () => {
    const alphabet = ["a", "b", " ", "😀", "\n", "é", "x"];
    let seed = 7;
    const rand = (n: number) => {
      seed = (seed * 1103515245 + 12345) % 2147483648;
      return seed % n;
    };
    const word = () => Array.from({ length: rand(12) }, () => alphabet[rand(alphabet.length)]).join("");
    for (let i = 0; i < 400; i++) {
      const before = word();
      const after = rand(2) ? word() : before.slice(0, rand(before.length + 1)) + word() + before.slice(rand(before.length + 1));
      const edits = remoteChanges(before, after);
      expect(apply(before, edits)).toBe(after);
      const cut = (s: string, k: number) => k > 0 && k < s.length && /[\udc00-\udfff]/.test(s[k]);
      for (const e of edits) expect(cut(before, e.from) || cut(before, e.to)).toBe(false);
    }
  });

  it("falls back to one change when the texts differ too much to compare", () => {
    const before = Array.from({ length: 600 }, (_, i) => `a${i}`).join(" ");
    const after = Array.from({ length: 600 }, (_, i) => `b${i}`).join(" ");
    const edits = remoteChanges(before, after);
    expect(edits).toHaveLength(1);
    expect(apply(before, edits)).toBe(after);
  });
});
