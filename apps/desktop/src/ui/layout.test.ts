// Keeps every screen on the same ruler. A class written on an element but
// missing from the stylesheets fails in silence: the list of a dialog that
// should have one checkbox to a line had them glued side by side. The same
// goes for a rule the browser drops because it cannot read it.
import { afterEach, describe, expect, it } from "vitest";
import css from "./ui.css?raw";
import appCss from "../styles.css?raw";
import brandCss from "../brand/brand.css?raw";
import pdfCss from "../pdf/reader.css?raw";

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
});
