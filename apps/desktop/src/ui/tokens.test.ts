import { describe, expect, it } from "vitest";
import { colorTokens } from "./tokens";

/** WCAG relative luminance contrast between two #rrggbb colors. */
function contrast(a: string, b: string): number {
  const lum = (hex: string) => {
    const [r, g, bl] = [1, 3, 5].map((i) => {
      const c = parseInt(hex.slice(i, i + 2), 16) / 255;
      return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
}

describe("color tokens", () => {
  for (const dark of [false, true]) {
    const t = colorTokens(dark);
    const c = (role: string) => t[`--md-sys-color-${role}`];
    it(`text on every container reads well in ${dark ? "dark" : "light"} mode`, () => {
      for (const [fg, bg] of [
        ["on-surface", "surface"],
        ["on-surface-variant", "surface"],
        ["on-primary", "primary"],
        ["on-primary-container", "primary-container"],
        ["on-secondary-container", "secondary-container"],
        ["on-error", "error"],
        ["on-error-container", "error-container"],
        ["primary", "surface"],
      ]) {
        expect(contrast(c(fg), c(bg)), `${fg} on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
    });
  }
  it("keeps the brand hue in the light primary", () => {
    const p = colorTokens(false)["--md-sys-color-primary"];
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(p.slice(i, i + 2), 16));
    expect(r).toBeGreaterThan(g);
    expect(r).toBeGreaterThan(b);
  });
});
