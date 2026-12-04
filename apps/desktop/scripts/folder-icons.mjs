// Builds the folder icon catalogs from the four open icon sets the app
// carries (Tabler, Phosphor, Lucide and Healthicons), as virtual modules:
// only the icons named in scripts/folder-icons-list.mjs, not whole sets.
// `virtual:folder-icons/<set>` exports one set, so the window loads only
// the sets it needs, and only when it needs them.
//
// Each icon is kept as plain data: its name, the words it is found by and
// its shapes as `[tag, attributes, children]`, which the window turns into
// SVG elements itself (no HTML string is ever put on the page). Only plain
// shapes and their drawing attributes pass; an icon with anything else
// (styles, links, images, gradients, masks) is left out, and so is a name
// the vault would refuse (see `qn_core::folder_style::valid_icon`).
import { readFileSync, readdirSync, existsSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { COMMON, HEALTH } from "./folder-icons-list.mjs";

const require = createRequire(import.meta.url);

const STROKE = {
  fill: "none",
  stroke: "currentColor",
  strokeWidth: "2",
  strokeLinecap: "round",
  strokeLinejoin: "round",
};

/** The sets, with the attributes every icon of the set draws with. */
const SETS = {
  tabler: { viewBox: "0 0 24 24", root: STROKE },
  phosphor: { viewBox: "0 0 256 256", root: { fill: "currentColor" } },
  lucide: { viewBox: "0 0 24 24", root: STROKE },
  health: { viewBox: "0 0 48 48", root: { fill: "none" } },
};

/** The package each set comes from. */
const PACKAGES = { tabler: "@tabler/icons", phosphor: "@phosphor-icons/core", lucide: "lucide-static", health: "healthicons" };

/**
 * A set's license, as its package states it and in full: the icons travel
 * inside the app, so their notice travels with them (as data, which no
 * minifier drops).
 */
function license(set) {
  const dir = pkgDir(PACKAGES[set]);
  const pkg = JSON.parse(readFileSync(path.join(dir, "package.json"), "utf8"));
  return { spdx: pkg.license, version: pkg.version, text: readFileSync(path.join(dir, "LICENSE"), "utf8") };
}

const ELEMENTS = new Set(["path", "circle", "ellipse", "line", "polyline", "polygon", "rect", "g"]);
const ATTRIBUTES = new Map(
  [
    "d", "cx", "cy", "r", "rx", "ry", "x", "y", "x1", "y1", "x2", "y2", "width", "height",
    "points", "fill", "stroke", "opacity", "transform",
    "stroke-width", "stroke-linecap", "stroke-linejoin", "stroke-miterlimit",
    "fill-rule", "clip-rule", "fill-opacity", "stroke-opacity",
  ].map((a) => [a, a.replace(/-([a-z])/g, (_, c) => c.toUpperCase())]),
);
const PAINT = new Set(["none", "currentColor"]);
const NAME = /^[a-z0-9]+(-[a-z0-9]+)*$/;

/** The folder an installed package lives in, also for a package whose exports hide
 * its package.json. */
function pkgDir(name) {
  try {
    return path.dirname(require.resolve(`${name}/package.json`));
  } catch {
    // A package whose exports hide package.json: walk up from its entry.
    let dir = path.dirname(require.resolve(name));
    for (;;) {
      const pkg = path.join(dir, "package.json");
      if (existsSync(pkg) && JSON.parse(readFileSync(pkg, "utf8")).name === name) return dir;
      const up = path.dirname(dir);
      if (up === dir) throw new Error(`cannot find the package ${name}`);
      dir = up;
    }
  }
}

/**
 * The shapes inside one SVG file, or null when the file has anything that
 * is not a plain shape, or a viewBox other than the set's.
 */
export function shapes(svg, viewBox) {
  const text = svg.replace(/<!--[\s\S]*?-->/g, "").replace(/<\?xml[^>]*\?>/g, "");
  const tag = /<(\/?)([a-zA-Z][\w:-]*)((?:\s+[\w:-]+\s*=\s*"[^"]*")*)\s*(\/?)>/g;
  const root = { children: [] };
  const stack = [root];
  let sawSvg = false;
  let last = 0;
  for (let m; (m = tag.exec(text)); ) {
    if (text.slice(last, m.index).trim() !== "") return null;
    last = tag.lastIndex;
    const [, closing, name, rawAttrs, selfClosing] = m;
    if (name === "svg") {
      if (closing) {
        if (stack.length !== 1) return null;
        continue;
      }
      if (sawSvg) return null;
      sawSvg = true;
      const vb = /\sviewBox\s*=\s*"([^"]*)"/.exec(rawAttrs);
      if (!vb || vb[1].trim().split(/\s+/).join(" ") !== viewBox) return null;
      continue;
    }
    if (!sawSvg || !ELEMENTS.has(name)) return null;
    if (closing) {
      if (stack.length < 2 || stack[stack.length - 1].name !== name) return null;
      stack.pop();
      continue;
    }
    const attrs = {};
    for (const [, k, v] of rawAttrs.matchAll(/([\w:-]+)\s*=\s*"([^"]*)"/g)) {
      const key = ATTRIBUTES.get(k);
      if (!key) {
        if (k === "class" || k === "id" || k === "data-name") continue;
        return null;
      }
      if (/[<>&;\\]|url\s*\(|script/i.test(v)) return null;
      if ((k === "fill" || k === "stroke") && !PAINT.has(v)) return null;
      attrs[key] = v;
    }
    // Tabler's invisible frame, there only for editors.
    if (name === "path" && attrs.stroke === "none" && attrs.d === "M0 0h24v24H0z") continue;
    const node = { name, attrs, children: [] };
    stack[stack.length - 1].children.push(node);
    if (!selfClosing) stack.push(node);
  }
  if (!sawSvg || stack.length !== 1 || text.slice(last).trim() !== "") return null;
  const out = (n) =>
    n.children.length ? [n.name, n.attrs, n.children.map(out)] : [n.name, n.attrs];
  const list = root.children.map(out);
  return list.length ? list : null;
}

/** The words an icon is found by: the given parts in lower case, split on dashes and
 * other separators, each once, without the "*new*" marker. */
const words = (...parts) =>
  [...new Set(parts.flat().filter(Boolean).join(" ").toLowerCase().replace(/[-_/&,]+/g, " ").split(/\s+/))]
    .filter((w) => w && w !== "*new*")
    .join(" ");

/** The names one set keeps: the common list, and Healthicons' own. */
export function chosen(set) {
  return new Set(set === "health" ? [...COMMON, ...HEALTH] : COMMON);
}

/**
 * Every chosen icon of one set as `[name, words, shapes]`, and how many of
 * those were left out (a name the vault refuses, or anything but plain
 * shapes).
 */
export async function catalog(set) {
  const { viewBox } = SETS[set];
  const keep = chosen(set);
  const icons = [];
  let skipped = 0;
  const add = (name, file, terms) => {
    if (!keep.has(name)) return;
    if (!NAME.test(name) || `${set}:${name}`.length > 80 || !existsSync(file)) return void skipped++;
    const s = shapes(readFileSync(file, "utf8"), viewBox);
    if (!s) return void skipped++;
    icons.push([name, words(name, terms), s]);
  };
  if (set === "tabler") {
    const dir = pkgDir("@tabler/icons");
    const meta = JSON.parse(readFileSync(path.join(dir, "icons.json"), "utf8"));
    for (const [name, m] of Object.entries(meta)) {
      if (!m.styles?.outline) continue;
      add(name, path.join(dir, "icons", "outline", `${name}.svg`), [m.category, m.tags]);
    }
  } else if (set === "phosphor") {
    const dir = pkgDir("@phosphor-icons/core");
    const { icons: meta } = await import("@phosphor-icons/core");
    for (const m of meta) {
      add(m.name, path.join(dir, "assets", "regular", `${m.name}.svg`), [m.categories, m.tags]);
    }
  } else if (set === "lucide") {
    const dir = pkgDir("lucide-static");
    const tags = JSON.parse(readFileSync(path.join(dir, "tags.json"), "utf8"));
    for (const file of readdirSync(path.join(dir, "icons")).sort()) {
      if (!file.endsWith(".svg")) continue;
      const name = file.slice(0, -4);
      add(name, path.join(dir, "icons", file), [tags[name]]);
    }
  } else if (set === "health") {
    const dir = path.join(pkgDir("healthicons"), "public", "icons");
    const meta = JSON.parse(readFileSync(path.join(dir, "meta-data.json"), "utf8"));
    const seen = new Set();
    for (const m of meta) {
      // Healthicons ids mix "_" and "-"; the vault takes only "-".
      const name = m.id.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
      if (!keep.has(name)) continue;
      if (seen.has(name)) {
        skipped++;
        continue;
      }
      seen.add(name);
      add(name, path.join(dir, "svg", "outline", `${m.path}.svg`), [
        m.title,
        m.category,
        (m.tags ?? []).filter((t) => !t.includes(":")),
      ]);
    }
  } else {
    throw new Error(`unknown icon set ${set}`);
  }
  icons.sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
  return { icons, skipped };
}

const PREFIX = "virtual:folder-icons/";

/** The Vite plugin. */
export function folderIcons() {
  return {
    name: "quark-folder-icons",
    resolveId(id) {
      if (id.startsWith(PREFIX) && id.slice(PREFIX.length) in SETS) return "\0" + id;
      return null;
    },
    async load(id) {
      if (!id.startsWith("\0" + PREFIX)) return null;
      const set = id.slice(PREFIX.length + 1);
      const { icons } = await catalog(set);
      const { spdx, text } = license(set);
      const data = { set, ...SETS[set], spdx, license: text, icons };
      return `export default ${JSON.stringify(data)};`;
    },
  };
}
