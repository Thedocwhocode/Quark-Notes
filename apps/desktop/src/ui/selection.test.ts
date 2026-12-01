import { describe, expect, it } from "vitest";
import css from "./ui.css?raw";
import { colorTokens } from "./tokens";

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const hex = (c: number[]) => "#" + c.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");

/** CSS `color-mix(in srgb, a p%, b)`. */
function mix(a: string, p: number, b: string): string {
  const [x, y] = [rgb(a), rgb(b)];
  return hex(x.map((v, i) => v * p + y[i] * (1 - p)));
}

function contrast(a: string, b: string): number {
  const lum = (h: string) =>
    rgb(h)
      .map((v) => v / 255)
      .map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
      .reduce((s, c, i) => s + c * [0.2126, 0.7152, 0.0722][i], 0);
  const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
}

function hue(h: string): number {
  const [r, g, b] = rgb(h).map((v) => v / 255);
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  if (d === 0) return 0;
  const raw = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return (raw * 60 + 360) % 360;
}

/** The value a `var(--name)` declaration gets in ui.css. */
function declared(name: string): string {
  const m = css.match(new RegExp(`${name}:\\s*([^;]+);`));
  if (!m) throw new Error(`${name} is not declared in ui.css`);
  return m[1].trim();
}

describe("chosen rows", () => {
  it("draw every row, segment and tab chip with the selection tokens", () => {
    for (const rule of [".qn-list-item.qn-selected", ".qn-segment.qn-selected", '.qn-tab-chip[aria-selected="true"]']) {
      const body = css.slice(css.indexOf(rule)).split("}")[0];
      expect(body, rule).toContain("var(--qn-selected)");
      expect(body, rule).toContain("var(--qn-on-selected)");
    }
  });

  for (const dark of [false, true]) {
    it(`keep the time and preview of a note readable in ${dark ? "dark" : "light"} mode`, () => {
      const t = colorTokens(dark);
      const c = (role: string) => t[`--md-sys-color-${role}`];
      const m = declared("--qn-selected").match(/color-mix\(in srgb, var\(--md-sys-color-([a-z-]+)\) (\d+)%, var\(--md-sys-color-([a-z-]+)\)\)/);
      expect(m, "--qn-selected is a color-mix of two roles").not.toBeNull();
      const bg = mix(c(m![1]), Number(m![2]) / 100, c(m![3]));
      const fg = c(declared("--qn-on-selected").replace(/var\(--md-sys-color-([a-z-]+)\)/, "$1"));
      // The note's time and preview use on-surface-variant over the row.
      expect(contrast(fg, bg)).toBeGreaterThanOrEqual(4.5);
      expect(contrast(c("on-surface-variant"), bg)).toBeGreaterThanOrEqual(4.5);
    });
  }
});

describe("info alerts", () => {
  it("do not share the error color's hue, so they don't read as an error", () => {
    const role = css.match(/\.qn-alert-info \{ --qn-alert-color: var\(--md-sys-color-([a-z-]+)\); \}/)?.[1];
    expect(role).toBeTruthy();
    for (const dark of [false, true]) {
      const t = colorTokens(dark);
      const gap = Math.abs(hue(t[`--md-sys-color-${role}`]) - hue(t["--md-sys-color-error"]));
      expect(Math.min(gap, 360 - gap)).toBeGreaterThan(60);
    }
  });
});
