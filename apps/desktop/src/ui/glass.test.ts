import { afterEach, describe, expect, it, vi } from "vitest";
import css from "./ui.css?raw";
import appCss from "../styles.css?raw";
import { colorTokens, glassTokens } from "./tokens";
import { contrast } from "../lib/folderStyle";

const unit = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
const clamp = (v: number) => Math.min(1, Math.max(0, v));
const toHex = (c: number[]) => "#" + c.map((v) => Math.round(clamp(v) * 255).toString(16).padStart(2, "0")).join("");
const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const toSrgb = (c: number) => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);

/** The number inside `name(…)` of the backdrop filter that ships. */
function filterArg(filter: string, name: string): number {
  const m = filter.match(new RegExp(`${name}\\(([\\d.]+)\\)`));
  if (!m) throw new Error(`no ${name}() in ${filter}`);
  return Number(m[1]);
}

/**
 * One backdrop channel after the filter's last two steps, contrast() then
 * brightness(). Browsers apply CSS filter functions to sRGB values, but the
 * spec's default for SVG filters is linear light, so the test checks both.
 */
function squeezed(v: number, k: number, b: number, linear: boolean): number {
  if (!linear) return clamp(clamp((v - 0.5) * k + 0.5) * b);
  return toSrgb(clamp(clamp((toLinear(v) - 0.5) * k + 0.5) * b));
}

/** The extreme backdrops: the eight corners of the color cube (black, white and the pure hues). */
const CORNERS = [0, 1].flatMap((r) => [0, 1].flatMap((g) => [0, 1].map((b) => [r, g, b])));

/** The warning and success tints from styles.css, per mode. */
function appTint(name: "warning" | "success", dark: boolean): string {
  const line = appCss.split("\n").find((l: string) => l.includes(`--qn-${name}:`) && l.includes('data-theme="dark"') === dark);
  const m = line?.match(new RegExp(`--qn-${name}: (#[0-9a-f]{6})`));
  if (!m) throw new Error(`no --qn-${name} for ${dark ? "dark" : "light"} in styles.css`);
  return m[1];
}

describe("glass on floating surfaces", () => {
  for (const dark of [false, true]) {
    const mode = dark ? "dark" : "light";
    const colors = colorTokens(dark);
    const glass = glassTokens(dark, colors);
    const c = (role: string) => colors[`--md-sys-color-${role}`];
    const k = filterArg(glass["--qn-glass-filter"], "contrast");
    const b = filterArg(glass["--qn-glass-filter"], "brightness");
    const alpha = Number(glass["--qn-glass-container"].match(/\/ ([\d.]+)\)/)![1]);

    /** What the eye sees: the surface at `alpha` over every extreme backdrop, in both filter models. */
    const seen = (surface: string) =>
      CORNERS.flatMap((corner) =>
        [false, true].map((linear) => toHex(unit(surface).map((s, i) => s * alpha + squeezed(corner[i], k, b, linear) * (1 - alpha)))),
      );

    it(`keeps text at 4.5:1 on dialogs and menus over any backdrop in ${mode} mode`, () => {
      for (const surface of ["surface-container", "surface-container-high"]) {
        for (const shown of seen(c(surface))) {
          for (const text of ["on-surface", "on-surface-variant", "primary", "error"]) {
            expect(contrast(c(text), shown), `${text} on ${surface} seen as ${shown}`).toBeGreaterThanOrEqual(4.5);
          }
        }
      }
    });

    it(`keeps notice text at 4.5:1 on a tinted snackbar over any backdrop in ${mode} mode`, () => {
      // color-mix(tint 12%, glass) over a backdrop is 12% tint plus 88% of the plain glass seen there.
      const tints = [c("primary"), c("error"), c("secondary"), appTint("warning", dark), appTint("success", dark)];
      for (const tint of tints) {
        for (const shown of seen(c("surface-container"))) {
          const tinted = toHex(unit(tint).map((t, i) => t * 0.12 + unit(shown)[i] * 0.88));
          for (const text of ["on-surface", "on-surface-variant"]) {
            expect(contrast(c(text), tinted), `${text} on ${tint} notice`).toBeGreaterThanOrEqual(4.5);
          }
        }
      }
    });

    it(`tints the glass with the solid surface colors in ${mode} mode`, () => {
      const rgb = (hex: string) => unit(hex).map((v) => Math.round(v * 255)).join(" ");
      expect(glass["--qn-glass-container"]).toBe(`rgb(${rgb(c("surface-container"))} / ${alpha})`);
      expect(glass["--qn-glass-container-high"]).toBe(`rgb(${rgb(c("surface-container-high"))} / ${alpha})`);
    });
  }

  it("falls back to solid surfaces when the system asks, after the glass rules", () => {
    const glassAt = css.indexOf("@supports (backdrop-filter: blur(1px))");
    const solidAt = css.indexOf("@media (prefers-reduced-transparency: reduce), (prefers-contrast: more), (forced-colors: active)");
    expect(glassAt).toBeGreaterThan(-1);
    expect(solidAt).toBeGreaterThan(glassAt);
    const solid = css.slice(solidAt, css.indexOf("\n}\n", solidAt));
    expect(solid).toContain("--qn-float: var(--md-sys-color-surface-container);");
    expect(solid).toContain("--qn-float-high: var(--md-sys-color-surface-container-high);");
    expect(solid).toContain("--qn-float-filter: none;");
    expect(solid).toContain("--qn-float-edge: none;");
  });

  it("puts only floating surfaces on glass", () => {
    // Comments out first, so each match's text before "{" is the selector alone.
    const bare = css.replace(/\/\*[\s\S]*?\*\//g, "");
    const users = [...bare.matchAll(/([^{}]+)\{[^}]*var\(--qn-float(?:-high|-filter|-edge)?\)/g)].map((m) =>
      m[1].trim().replace(/\s+/g, " "),
    );
    expect(users.sort()).toEqual(
      [
        "md-dialog[data-qn-glass]",
        "md-menu[data-qn-glass]",
        ".qn-popover",
        ".qn-floating-menu",
        ".qn-snackbar .qn-alert:not(.qn-alert-filled)",
      ].sort(),
    );
  });

  it("keeps dialogs and menus solid until glass.ts marks them", () => {
    expect(css).toContain("md-dialog { --md-dialog-container-color: var(--md-sys-color-surface-container-high); }");
    expect(css).toMatch(/md-menu \{ --md-menu-container-color: var\(--md-sys-color-surface-container\);/);
  });
});

describe("addGlass", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  /** A shadow root that accepts constructable sheets, as a real WebView's does. */
  function host() {
    const el = document.createElement("div");
    const root = el.attachShadow({ mode: "open" });
    Object.defineProperty(root, "adoptedStyleSheets", { value: [], writable: true, configurable: true });
    return { el, root: root as unknown as { adoptedStyleSheets: unknown[] } };
  }

  /** A stand-in for CSSStyleSheet that keeps the text it was given. */
  class FakeSheet {
    text = "";
    replaceSync(t: string) {
      this.text = t;
    }
  }

  it("adds the blur sheet to the shadow root once, shared by every element", async () => {
    vi.stubGlobal("CSSStyleSheet", FakeSheet);
    const { addGlass } = await import("./glass");
    const a = host();
    const b = host();
    addGlass(a.el);
    addGlass(a.el);
    addGlass(b.el);
    expect(a.root.adoptedStyleSheets).toHaveLength(1);
    expect(b.root.adoptedStyleSheets).toEqual(a.root.adoptedStyleSheets);
    const text = (a.root.adoptedStyleSheets[0] as unknown as FakeSheet).text;
    expect(text).toContain("backdrop-filter:var(--qn-float-filter,none)");
    expect(text).toContain(".container");
    expect(text).toContain(".items");
    expect(a.el.hasAttribute("data-qn-glass")).toBe(true);
    expect(b.el.hasAttribute("data-qn-glass")).toBe(true);
  });

  it("keeps the sheets the element already had", async () => {
    vi.stubGlobal("CSSStyleSheet", FakeSheet);
    const { addGlass } = await import("./glass");
    const a = host();
    const own = new FakeSheet();
    a.root.adoptedStyleSheets = [own];
    addGlass(a.el);
    expect(a.root.adoptedStyleSheets[0]).toBe(own);
    expect(a.root.adoptedStyleSheets).toHaveLength(2);
  });

  it("does nothing without a shadow root or constructable sheets", async () => {
    vi.stubGlobal(
      "CSSStyleSheet",
      class {
        constructor() {
          throw new TypeError("Illegal constructor");
        }
      },
    );
    const { addGlass } = await import("./glass");
    addGlass(null);
    addGlass(document.createElement("div"));
    const a = host();
    addGlass(a.el);
    expect(a.root.adoptedStyleSheets).toHaveLength(0);
    expect(a.el.hasAttribute("data-qn-glass")).toBe(false);
  });

  it("leaves the element unmarked when its shadow root cannot adopt sheets", async () => {
    vi.stubGlobal("CSSStyleSheet", FakeSheet);
    const { addGlass } = await import("./glass");
    const el = document.createElement("div");
    // A shadow root without adoptedStyleSheets, like an old WebView's.
    Object.defineProperty(el, "shadowRoot", { value: {} });
    addGlass(el);
    expect(el.hasAttribute("data-qn-glass")).toBe(false);
  });
});
