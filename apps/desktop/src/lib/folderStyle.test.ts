import { describe, expect, it } from "vitest";
import { colorTokens } from "../ui/tokens";
import {
  contrast,
  findIcon,
  folderColor,
  ICON_SETS,
  loadSet,
  PALETTE,
  PALETTE_NAMES,
  parseIcon,
  searchIcons,
  SIDEBAR,
  THEME_NAMES,
  type IconCatalog,
  type IconShape,
} from "./folderStyle";
import { shapes } from "../../scripts/folder-icons.mjs";

const all = () => Promise.all(ICON_SETS.map((s) => loadSet(s)));

describe("colors that are only names on Object", () => {
  it("are not taken for palette colors", () => {
    for (const name of ["constructor", "toString", "__proto__", "hasOwnProperty"]) {
      expect(folderColor(name, false)).toBeNull();
      expect(folderColor(name, true)).toBeNull();
    }
  });
});

describe("folder icon values", () => {
  it("takes set:name as Rust does and refuses anything else", () => {
    expect(parseIcon("tabler:heart")).toEqual({ set: "tabler", name: "heart" });
    expect(parseIcon("health:blood-bag")).toEqual({ set: "health", name: "blood-bag" });
    for (const bad of [null, "", "heart", "material:heart", "tabler:Heart", "tabler:heart_", "tabler:-heart", "tabler:", `tabler:${"a".repeat(80)}`]) {
      expect(parseIcon(bad), String(bad)).toBeNull();
    }
  });

  it("draws a palette color in the shade of the theme and keeps a free color as it is", () => {
    expect(folderColor("blue", false)).toBe(PALETTE.blue.light);
    expect(folderColor("blue", true)).toBe(PALETTE.blue.dark);
    expect(folderColor("#12AB9F", true)).toBe("#12ab9f");
    expect(folderColor(null, false)).toBeNull();
    expect(folderColor("ultraviolet", false)).toBeNull();
    expect(folderColor("#12ab9", false)).toBeNull();
  });

  // WCAG 1.4.11: an icon needs 3:1 against what is behind it.
  for (const dark of [false, true]) {
    it(`every palette color stands out in the ${dark ? "dark" : "light"} theme`, () => {
      const t = colorTokens(dark);
      const behind = [SIDEBAR[dark ? "dark" : "light"], t["--md-sys-color-surface"], t["--md-sys-color-surface-container-high"]];
      for (const name of PALETTE_NAMES) {
        for (const bg of behind) {
          const fg = folderColor(name, dark)!;
          expect(contrast(fg, bg), `${name} ${fg} on ${bg}`).toBeGreaterThanOrEqual(3);
        }
      }
    });
  }
});

const ELEMENTS = new Set(["path", "circle", "ellipse", "line", "polyline", "polygon", "rect", "g"]);
const ATTRS = new Set([
  "d", "cx", "cy", "r", "rx", "ry", "x", "y", "x1", "y1", "x2", "y2", "width", "height", "points", "fill", "stroke",
  "opacity", "transform", "strokeWidth", "strokeLinecap", "strokeLinejoin", "strokeMiterlimit", "fillRule", "clipRule",
  "fillOpacity", "strokeOpacity",
]);

function plain(list: IconShape[]): boolean {
  return list.every(([tag, attrs, children]) => {
    if (!ELEMENTS.has(tag)) return false;
    for (const [k, v] of Object.entries(attrs)) {
      if (!ATTRS.has(k) || /[<>&;\\]|url\s*\(|script/i.test(v)) return false;
      if ((k === "fill" || k === "stroke") && v !== "none" && v !== "currentColor") return false;
    }
    return !children || plain(children);
  });
}

describe("folder icon catalogs", () => {
  it("carries the four sets, each sorted, named as the vault takes them and made of plain shapes only", async () => {
    const sets: IconCatalog[] = await all();
    const counts = Object.fromEntries(sets.map((c) => [c.set, c.icons.length]));
    // The short list chosen in scripts/folder-icons-list.mjs, never whole sets.
    for (const set of ["tabler", "phosphor", "lucide", "health"]) {
      expect(counts[set], set).toBeGreaterThan(100);
      expect(counts[set], set).toBeLessThanOrEqual(300);
    }
    for (const c of sets) {
      expect(Object.keys(c.root).every((k) => ATTRS.has(k))).toBe(true);
      // The notice travels with the icons.
      expect(["MIT", "ISC", "CC0-1.0"]).toContain(c.spdx);
      expect(c.license).toMatch(c.spdx === "CC0-1.0" ? /CC0 1\.0/ : /Copyright \(c\)/);
      let last = "";
      for (const [name, , s] of c.icons) {
        expect(name > last, `${c.set}:${name} sorted`).toBe(true);
        last = name;
        expect(parseIcon(`${c.set}:${name}`), `${c.set}:${name}`).not.toBeNull();
        expect(plain(s), `${c.set}:${name}`).toBe(true);
      }
      const [first] = c.icons;
      expect(findIcon(c, first[0])).toBe(first[2]);
    }
    expect(findIcon(sets[0], "no-such-icon")).toBeNull();
  });

  it("finds an icon by name across the sets, names before tags", async () => {
    const { icons } = searchIcons(await all(), "heart", null);
    const sets = new Set(icons.map((i) => i.set));
    expect(sets.size).toBeGreaterThanOrEqual(3);
    expect(icons[0].name.split("-")).toContain("heart");
    const firstByTag = icons.findIndex((i) => !i.name.split("-").some((w) => w.startsWith("heart")));
    if (firstByTag >= 0) expect(icons.slice(firstByTag).every((i) => !i.name.split("-").some((w) => w.startsWith("heart")))).toBe(true);
  });

  it("finds icons by theme alone, and every theme finds some in every set", async () => {
    const sets = await all();
    for (const theme of THEME_NAMES) {
      for (const c of sets) {
        const { icons } = searchIcons([c], "", theme);
        expect(icons.length, `${theme} in ${c.set}`).toBeGreaterThan(0);
      }
    }
    const health = searchIcons(sets, "", "health", 1000).icons.map((i) => i.value);
    expect(health).toContain("tabler:stethoscope");
  });

  it("never draws more than the limit and says when there is more", async () => {
    const r = searchIcons(await all(), "", null, 50);
    expect(r.icons).toHaveLength(50);
    expect(r.more).toBe(true);
    expect(searchIcons(await all(), "zzqqxx", null).icons).toHaveLength(0);
  });
});

describe("folder icon build filter", () => {
  const vb = "0 0 24 24";
  it("keeps plain shapes and drops the editors' invisible frame", () => {
    expect(shapes('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path stroke="none" d="M0 0h24v24H0z" fill="none"/><path d="M1 1h2" /><g><circle cx="3" cy="3" r="1"/></g></svg>', vb)).toEqual([
      ["path", { d: "M1 1h2" }],
      ["g", {}, [["circle", { cx: "3", cy: "3", r: "1" }]]],
    ]);
  });

  it("refuses an icon with anything that is not a plain shape", () => {
    for (const svg of [
      '<svg viewBox="0 0 24 24"><script>alert(1)</script></svg>',
      '<svg viewBox="0 0 24 24"><path d="M1 1" onload="alert(1)"/></svg>',
      '<svg viewBox="0 0 24 24"><path d="M1 1" fill="url(#a)"/></svg>',
      '<svg viewBox="0 0 24 24"><path d="M1 1" style="fill:red"/></svg>',
      '<svg viewBox="0 0 24 24"><image href="x.png"/></svg>',
      '<svg viewBox="0 0 24 24"><use href="#a"/></svg>',
      '<svg viewBox="0 0 24 24"><foreignObject><div/></foreignObject></svg>',
      '<svg viewBox="0 0 24 24">texto<path d="M1 1"/></svg>',
      '<svg viewBox="0 0 24 24"><path d="M1 1" fill="#ff0000"/></svg>',
      '<svg viewBox="0 0 48 48"><path d="M1 1"/></svg>',
      '<svg viewBox="0 0 24 24"><g><path d="M1 1"/></svg>',
      '<svg viewBox="0 0 24 24"></svg>',
    ]) {
      expect(shapes(svg, vb), svg).toBeNull();
    }
  });
});
