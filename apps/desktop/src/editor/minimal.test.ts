import { describe, expect, it } from "vitest";
import { applyEdits, minimalChange } from "./edits";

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
