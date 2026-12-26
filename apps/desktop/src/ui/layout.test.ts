// Keeps every screen on the same ruler. A class written on an element but
// missing from the stylesheets fails in silence: the list of a dialog that
// should have one checkbox to a line had them glued side by side. The same
// goes for a rule the browser drops because it cannot read it.
import { afterEach, describe, expect, it } from "vitest";
import css from "./ui.css?raw";
import appCss from "../styles.css?raw";
import brandCss from "../brand/brand.css?raw";
import pdfCss from "../pdf/reader.css?raw";
import { DOC_CSS } from "../preview/docStyles";
import { contrast } from "../lib/folderStyle";
import { colorTokens } from "./tokens";
import textLook from "../editor/quarkdown.ts?raw";
import codeLook from "../code/theme.ts?raw";

const sheets = css + appCss + brandCss + pdfCss;

/** The source of every component, by path. */
const sources = import.meta.glob<string>(["../**/*.tsx", "!../**/*.test.tsx", "!../test/**"], { query: "?raw", import: "default", eager: true });

/** Classes that only name a part, for a test or a script: no look of their own. */
const NAMES_ONLY = new Set([
  "qn-color-none",
  "qn-cover-thumb",
  "qn-folder-icon",
  "qn-ms-added", // <ins> and <del> inside carry the look
  "qn-ms-changed",
  "qn-ms-removed",
  "qn-mx-article",
  "qn-mx-page",
  "qn-sc-box-side",
]);

/** The classes written in `source` as plain text, with the ones a rule defines left out. */
function withoutRule(source: string): string[] {
  const written = [...source.matchAll(/className=(?:"([^"]*)"|\{`([^`]*)`)/g)].flatMap((m) => (m[1] ?? m[2]).replace(/\S*\$\{[^}]*\}\S*/g, " ").split(/\s+/));
  return written.filter((c) => /^qn-[\w-]+$/.test(c) && !new RegExp(`\\.${c}(?![\\w-])`).test(sheets) && !NAMES_ONLY.has(c));
}

afterEach(() => {
  document.head.innerHTML = "";
  document.body.innerHTML = "";
});

/** The computed look of `selector` in `html`, under the app's stylesheets. */
function look(html: string, selector: string): CSSStyleDeclaration {
  const style = document.head.appendChild(document.createElement("style"));
  style.textContent = sheets;
  document.body.innerHTML = html;
  return getComputedStyle(document.querySelector(selector)!);
}

describe("the look of the screens", () => {
  it("has a rule for every class a screen uses", () => {
    expect(Object.keys(sources).length).toBeGreaterThan(100);
    const missing = Object.entries(sources).flatMap(([path, source]) => withoutRule(source).map((c) => `${path}: ${c}`));
    expect(missing).toEqual([]);
  });

  it("names a font the browser can read in every short form", () => {
    // `inherit` inside `font: 600 14px/1.3 …` makes the browser drop it all.
    expect(sheets.match(/font:[^;}]*\d(?:px|em)[^;},]*\sinherit\b/g) ?? []).toEqual([]);
  });

  it("puts one checkbox to a line in the lists of notes to pick", () => {
    for (const list of ["qn-site-notes", "qn-zotero"]) {
      const s = look(`<div class="${list}"></div>`, `.${list}`);
      expect([s.display, s.flexDirection], list).toEqual(["flex", "column"]);
    }
  });

  it("puts an open card under the board's tools, however many lines they take", () => {
    const layer = '<div class="qn-cv-top"><div class="qn-cv-bar"></div><div class="qn-cv-body"><div class="qn-cv-style"></div><section class="qn-cv-card"></section></div></div>';
    const card = look(layer, ".qn-cv-card");
    const body = getComputedStyle(document.querySelector(".qn-cv-body")!);
    // The card starts where the body does, and the body comes after the bar in the column.
    expect([card.position, card.top, body.position, body.flexGrow]).toEqual(["absolute", "0px", "relative", "1"]);
    // Over the style panel, whose slider would show through it.
    expect(card.zIndex).toBe("1");
  });

  it("gives a date and a reminder a whole line where half the width is too little", () => {
    // 208px is the room of the task editor in a card of the board; 722px, in the list.
    const least = css.match(/\.qn-pairs \{[^}]*auto-fit, minmax\(min\(100%, max\((\d+)px, calc\(50% - (\d+)px\)\)\), 1fr\)\)/)!;
    const gap = 12;
    const perLine = (room: number) => Math.floor((room + gap) / (Math.min(room, Math.max(Number(least[1]), room / 2 - Number(least[2]))) + gap));
    expect([208, 722, 2000].map(perLine)).toEqual([1, 2, 2]);
    // The choice keeps 140px, enough for "7 dias antes", and the time goes under it.
    const select = look('<div class="qn-captioned"><div class="qn-remind"><md-outlined-select class="qn-select-dense"></md-outlined-select></div></div>', "md-outlined-select");
    expect([getComputedStyle(document.querySelector(".qn-remind")!).flexWrap, select.flexBasis]).toEqual(["wrap", "140px"]);
  });

  it("centres what stands beside a text field on the field's box, not on its help", () => {
    const BOX = 56;
    const beside = (tag: string, name: string, height: number) => {
      const s = look(`<div class="qn-field-row"><${tag} class="${name}"></${tag}></div>`, ".qn-field-row > *");
      expect(parseFloat(s.marginTop) * 2 + height, tag + name).toBe(BOX);
      expect(getComputedStyle(document.querySelector(".qn-field-row")!).alignItems).toBe("flex-start");
    };
    for (const button of ["md-filled-button", "md-filled-tonal-button", "md-outlined-button", "md-text-button"]) beside(button, "", 36);
    beside("div", "qn-segmented", 40);
    beside("md-icon-button", "qn-icon-small", 32);
  });

  /** The value of `prop` in the rule of `source` written for exactly `selector`. */
  function rule(source: string, selector: string, prop: string): string | undefined {
    for (const [, heads, body] of source.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
      if (!heads.split(",").some((h) => h.trim() === selector)) continue;
      const found = body.split(";").find((d) => d.trim().startsWith(`${prop}:`));
      if (found) return found.slice(found.indexOf(":") + 1).trim();
    }
  }

  for (const dark of [false, true]) {
    it(`writes the hints of empty fields in a color that reads well, ${dark ? "dark" : "light"}`, () => {
      const tokens = colorTokens(dark);
      const [light, night] = appCss.split(':root[data-theme="dark"]');
      const own = [...(dark ? night : light).matchAll(/(--qn-[\w-]+): (#[0-9a-f]{6});/g)].map(([, k, v]) => [k, v]);
      const all: Record<string, string> = { ...tokens, ...Object.fromEntries(own) };
      /** The color `value` stands for. */
      const color = (value: string | undefined) => all[/var\((--[\w-]+)\)/.exec(value ?? "")?.[1] ?? ""] ?? `unknown: ${value}`;
      const role = (name: string) => all[`--md-sys-color-${name}`];
      const hint = color(rule(css, "input::placeholder", "color"));
      expect(rule(css, "input::placeholder", "opacity")).toBe("1");
      // A note's title, the table's filter.
      for (const under of ["surface-container-low", "surface-container-high"]) expect(contrast(hint, role(under)), under).toBeGreaterThanOrEqual(4.5);
      // The central idea's hint takes the color of its own paint, shown and typed over.
      for (const s of [".qn-mindmap-root .qn-mindmap-empty", ".qn-mindmap-input::placeholder"]) expect(rule(appCss, s, "color"), s).toBe("inherit");
      expect(contrast(color(rule(appCss, ".qn-mindmap-root", "color")), color(rule(appCss, ".qn-mindmap-root", "background")))).toBeGreaterThanOrEqual(4.5);
      // The task box of the page is drawn by the app, not by the browser.
      expect(rule(DOC_CSS, "li.qd-task input", "appearance")).toBe("none");
      const box = color(rule(DOC_CSS, "li.qd-task input", "border"));
      for (const under of [role("surface-container-low"), all["--qn-page"]]) expect(contrast(box, under), under).toBeGreaterThanOrEqual(3);
    });
  }

  it("writes a filled notice in a color that reads well in both themes", () => {
    for (const dark of [false, true]) {
      const all = { ...colorTokens(dark), ...Object.fromEntries([...appCss.matchAll(/^(:root[^{]*)\{([^}]*)\}/gm)].filter(([, head]) => head.includes("dark") === dark).flatMap(([, , body]) => [...body.matchAll(/(--qn-[\w-]+): (#[0-9a-f]{6});/g)].map(([, k, v]) => [k, v]))) } as Record<string, string>;
      const color = (value = "") => all[/var\((--[\w-]+)/.exec(value)?.[1] ?? ""] ?? `unknown: ${value}`;
      for (const kind of ["warning", "success"]) {
        const under = color(rule(css, `.qn-alert-${kind}`, "--qn-alert-color"));
        expect(contrast(color(rule(css, `.qn-alert-filled.qn-alert-${kind}`, "color")), under), `${kind} ${dark}`).toBeGreaterThanOrEqual(4.4);
      }
    }
  });

  it("keeps one dark color from the window before the page to the brand's opening", () => {
    const conf = import.meta.glob("../../src-tauri/tauri.conf.json", { import: "default", eager: true }) as Record<string, { app: { windows: { backgroundColor?: string }[] } }>;
    const [{ app }] = Object.values(conf);
    const window = app.windows[0].backgroundColor;
    expect(window).toBe("#07060f");
    expect(rule(appCss, ".qn-starting", "background")).toBe(window);
    // Before the theme is known, whatever the theme then is.
    expect(rule(appCss, ":root:not([data-theme]) body", "background")).toBe(window);
    expect(brandCss).toContain(`${window} 75%`);
  });

  it("keeps the brand's red, which means an error, off the field in use", () => {
    for (const field of ["text-field", "select-text-field"])
      for (const part of ["outline-color", "label-text-color"])
        expect(rule(css, "md-outlined-select", `--md-outlined-${field}-focus-${part}`), field + part).toBe("var(--md-sys-color-on-surface)");
  });

  it("writes the hints of the text and code editors in the same color as the others", () => {
    for (const look of [textLook, codeLook]) expect(look).toMatch(/"\.cm-placeholder": \{ color: "var\(--md-sys-color-on-surface-variant\)" \}/);
  });
});
