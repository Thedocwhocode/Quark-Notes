import { describe, expect, it } from "vitest";
import { byteToUtf16, utf16ToByte } from "./offsets";

describe("offsets", () => {
  const text = "aé😀b\nção";
  it("round-trips every character boundary", () => {
    for (let i = 0; i <= text.length; i++) {
      const isLowSurrogate = i > 0 && text.charCodeAt(i) >= 0xdc00 && text.charCodeAt(i) <= 0xdfff;
      if (isLowSurrogate) continue;
      expect(byteToUtf16(text, utf16ToByte(text, i))).toBe(i);
    }
  });
  it("rounds a byte inside a character down to its start", () => {
    expect(byteToUtf16("é", 1)).toBe(0);
    expect(byteToUtf16("a😀", 3)).toBe(1);
  });
  it("clamps", () => {
    expect(byteToUtf16(text, -5)).toBe(0);
    expect(byteToUtf16(text, 10_000)).toBe(text.length);
  });
});
