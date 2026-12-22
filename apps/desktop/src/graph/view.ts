// The arithmetic of the note graph's drawing (phase 18, deliverable 3), kept
// apart from React and from the canvas so it can be tested on its own:
// where the camera looks and how close it is, which dot is under the
// pointer, which titles fit on screen and what color each dot gets.
//
// The vault already placed every note (qn-core's graph layout); the screen
// only moves a camera over that fixed drawing, the way a map app pans and
// zooms over a map that does not change.
import { PALETTE, PALETTE_NAMES, folderColor } from "../lib/folderStyle";
import type { Folder, Graph, GraphNode } from "../lib/types";

/** The camera: the drawing point at the middle of the screen and how many
 * screen pixels one drawing unit takes. */
export interface View {
  x: number;
  y: number;
  scale: number;
}

/** The closest and farthest the camera goes. */
export const MIN_SCALE = 0.02;
export const MAX_SCALE = 8;

/** A dot's radius in drawing units: grows with the root of its links, so a
 * hub stands out without covering its neighbours. */
export function radius(links: number): number {
  return 4 + 2 * Math.sqrt(links);
}

/** `s` kept between the closest and the farthest zoom. */
const clampScale = (s: number) => Math.min(MAX_SCALE, Math.max(MIN_SCALE, s));

/** The view that shows every dot of `nodes` on a `width` × `height` screen,
 * with `pad` pixels around. An empty graph is shown at scale 1. */
export function fit(nodes: readonly GraphNode[], width: number, height: number, pad = 24): View {
  if (nodes.length === 0 || width <= 0 || height <= 0) return { x: 0, y: 0, scale: 1 };
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const n of nodes) {
    const r = radius(n.links);
    x0 = Math.min(x0, n.x - r);
    y0 = Math.min(y0, n.y - r);
    x1 = Math.max(x1, n.x + r);
    y1 = Math.max(y1, n.y + r);
  }
  const room = (side: number) => Math.max(1, side - 2 * pad);
  const scale = clampScale(Math.min(room(width) / (x1 - x0), room(height) / (y1 - y0), 2));
  return { x: (x0 + x1) / 2, y: (y0 + y1) / 2, scale };
}

/** Where drawing point (`x`, `y`) falls on a `width` × `height` screen. */
export function toScreen(v: View, width: number, height: number, x: number, y: number): [number, number] {
  return [(x - v.x) * v.scale + width / 2, (y - v.y) * v.scale + height / 2];
}

/** The drawing point under screen point (`sx`, `sy`). */
export function toWorld(v: View, width: number, height: number, sx: number, sy: number): [number, number] {
  return [(sx - width / 2) / v.scale + v.x, (sy - height / 2) / v.scale + v.y];
}

/** The view zoomed by `factor`, keeping the drawing point under screen
 * point (`sx`, `sy`) where it is, as a map zooms toward the pointer. */
export function zoomAt(v: View, factor: number, width: number, height: number, sx: number, sy: number): View {
  const [wx, wy] = toWorld(v, width, height, sx, sy);
  const scale = clampScale(v.scale * factor);
  return { x: wx - (sx - width / 2) / scale, y: wy - (sy - height / 2) / scale, scale };
}

/** The view moved by (`dx`, `dy`) screen pixels, as a drag moves a map. */
export function panBy(v: View, dx: number, dy: number): View {
  return { ...v, x: v.x - dx / v.scale, y: v.y - dy / v.scale };
}

/** A grid over the drawing that finds the dot under a point without
 * looking at every dot: each square lists the dots whose centre is in it. */
export class Grid {
  private readonly cells = new Map<string, number[]>();
  private readonly size: number;
  private readonly reach: number;

  constructor(private readonly nodes: readonly GraphNode[], size = 40) {
    this.size = size;
    let biggest = 0;
    nodes.forEach((n, i) => {
      biggest = Math.max(biggest, radius(n.links));
      const key = this.key(Math.floor(n.x / size), Math.floor(n.y / size));
      const list = this.cells.get(key);
      if (list) list.push(i);
      else this.cells.set(key, [i]);
    });
    // How many squares away a dot that still touches the point can be.
    this.reach = Math.ceil(biggest / size) + 1;
  }

  private key(cx: number, cy: number) {
    return `${cx},${cy}`;
  }

  /** The dot whose disc (widened by `slack` drawing units, so small dots
   * are easy to hit) holds (`x`, `y`), the nearest when several do. */
  at(x: number, y: number, slack: number): number | null {
    const cx = Math.floor(x / this.size);
    const cy = Math.floor(y / this.size);
    const reach = this.reach + Math.ceil(slack / this.size);
    let best: number | null = null;
    let bestD = Infinity;
    for (let gx = cx - reach; gx <= cx + reach; gx++) {
      for (let gy = cy - reach; gy <= cy + reach; gy++) {
        for (const i of this.cells.get(this.key(gx, gy)) ?? []) {
          const n = this.nodes[i];
          const d = Math.hypot(n.x - x, n.y - y);
          if (d <= radius(n.links) + slack && d < bestD) {
            best = i;
            bestD = d;
          }
        }
      }
    }
    return best;
  }
}

/** A stable palette color for a folder without one of its own, so the same
 * folder keeps its color from one opening to the next. */
function paletteFor(id: string, dark: boolean): string {
  let h = 0;
  for (let i = 0; i < id.length; i++) h = (h * 31 + id.charCodeAt(i)) | 0;
  const name = PALETTE_NAMES[Math.abs(h) % PALETTE_NAMES.length];
  return PALETTE[name][dark ? "dark" : "light"];
}

/** The dot color of each folder id: the folder's own color when it has
 * one, a palette color picked from its id otherwise. Notes outside any
 * folder take `rootColor`. */
export function folderColors(folders: readonly Folder[], dark: boolean): (folderId: string | null, rootColor: string) => string {
  const own = new Map(folders.map((f) => [f.id, folderColor(f.color, dark)]));
  return (folderId, rootColor) => {
    if (folderId === null) return rootColor;
    return own.get(folderId) ?? paletteFor(folderId, dark);
  };
}

/** The indexes of the dots whose titles are drawn: those on screen whose
 * dot is at least `minRadius` pixels wide, most linked first, at most
 * `max` of them, so the titles stay readable at any zoom. */
export function labelled(
  nodes: readonly GraphNode[],
  v: View,
  width: number,
  height: number,
  max = 150,
  minRadius = 7,
): number[] {
  const out: number[] = [];
  nodes.forEach((n, i) => {
    const r = radius(n.links) * v.scale;
    if (r < minRadius) return;
    const [sx, sy] = toScreen(v, width, height, n.x, n.y);
    if (sx < -r || sy < -r || sx > width + r || sy > height + r) return;
    out.push(i);
  });
  return mostLinked(nodes, out, max);
}

/** The dots `picked` (their indexes), most linked first and in index
 * order on a tie, at most `max` of them. Sorts `picked` in place. */
function mostLinked(nodes: readonly GraphNode[], picked: number[], max: number): number[] {
  picked.sort((a, b) => nodes[b].links - nodes[a].links || a - b);
  return picked.slice(0, max);
}

/** Splits text into what a reader sees as one character each: a joined
 * emoji ("👩‍🔬"), a letter with its accent written apart, a flag. */
const graphemes = new Intl.Segmenter(undefined, { granularity: "grapheme" });

/** `text` cut to fit `max` pixels as `measure` counts them, ending in
 * "…" when something was cut. A canvas asked to fit a longer title would
 * squeeze its letters instead, until a long title could not be read. Cuts
 * between whole characters as a reader sees them, so a joined emoji or an
 * accent is never split. */
export function fitLabel(text: string, max: number, measure: (s: string) => number): string {
  if (measure(text) <= max) return text;
  const chars = Array.from(graphemes.segment(text), (g) => g.segment);
  const cut = (n: number) => chars.slice(0, n).join("").trimEnd() + "…";
  // The longest start that still fits with its "…": a binary search, so a
  // long title costs a few measures, not one per letter.
  let lo = 0;
  let hi = chars.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (measure(cut(mid)) <= max) lo = mid;
    else hi = mid - 1;
  }
  return cut(lo);
}

/** Text folded for a search: lower case, accents off. */
const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** The indexes of the dots whose titles hold `query` (case and accents
 * aside), most linked first, at most `max`. */
export function findNodes(nodes: readonly GraphNode[], query: string, max = 8): number[] {
  const q = fold(query.trim());
  if (!q) return [];
  const out: number[] = [];
  nodes.forEach((n, i) => {
    if (fold(n.title).includes(q)) out.push(i);
  });
  return mostLinked(nodes, out, max);
}

/** What a graph shows, in words: "12 notas · 1 ligação", each count with
 * its own plural. When the vault kept back notes past its limit, says how
 * many of how many, and which were kept: the most linked (`kept` "linked",
 * the whole-vault graph) or the nearest (`kept` "near", a note's graph,
 * which keeps the closest notes first). */
export function graphSummary(t: (key: string, vars?: Record<string, string | number>) => string, graph: Graph, kept: "linked" | "near"): string {
  const notes =
    graph.total > graph.nodes.length
      ? kept === "linked"
        ? t("graph:notes_capped", { shown: graph.nodes.length, total: graph.total })
        : t("graph:notes_capped_near", { shown: graph.nodes.length, total: graph.total })
      : t("graph:notes", { count: graph.nodes.length });
  return `${notes} · ${t("graph:links", { count: graph.edges.length })}`;
}
