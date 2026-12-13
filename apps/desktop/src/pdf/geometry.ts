// Where a marked passage sits on its page, in a form that survives a change
// of zoom or of screen (phase 16, deliverable 1). The browser gives the
// selection as a heap of small boxes in screen pixels, one per run of text
// and often overlapping; this module joins the boxes of each line, cuts them
// to the page, and writes them as fractions of the page's width and height,
// so the same mark lands on the same words on a phone or a wide monitor.
//
// The limits mirror the core's (crates/qn-core/src/highlight.rs), so a mark
// the reader accepts is one the vault keeps; the core checks them again.
//
// Analogy: tracing a highlighter stroke onto tracing paper the size of the
// page, then writing down where it sits as "a third of the way down, from
// a tenth to nine tenths across": the note fits any photocopy of that page.
import type { HighlightRect } from "../lib/types";

/** The longest passage one mark may hold, in characters (the core's limit). */
export const MAX_HIGHLIGHT_CHARS = 4000;

/** The most boxes one mark may have (the core's limit). */
export const MAX_HIGHLIGHT_RECTS = 256;

/** A box on the screen, in CSS pixels. */
export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Boxes narrower or shorter than this (line breaks, empty runs) are dropped. */
const MIN_PX = 1;

/** Two boxes share a line when they overlap by at least this part of the
 * shorter one's height. */
const SAME_LINE = 0.5;

/** Two boxes on a line are joined when the gap between them is at most this
 * part of the line's height: a word space joins, a column gutter doesn't. */
const JOIN_GAP = 0.6;

/** Fractions are kept to this many decimals, enough for any page at any zoom. */
const PLACES = 1e5;

/** The selection's boxes `boxes`, joined line by line, cut to `page` and
 * written as fractions of it. Empty when nothing of the selection is on the page. */
export function toFractions(boxes: readonly Box[], page: Box): HighlightRect[] {
  if (page.width < MIN_PX || page.height < MIN_PX) return [];
  const right = page.left + page.width;
  const bottom = page.top + page.height;
  // Cut each box to the page and drop what is left too small to see.
  const cut: Box[] = [];
  for (const b of boxes) {
    const l = Math.max(b.left, page.left);
    const t = Math.max(b.top, page.top);
    const r = Math.min(b.left + b.width, right);
    const d = Math.min(b.top + b.height, bottom);
    if (r - l >= MIN_PX && d - t >= MIN_PX) cut.push({ left: l, top: t, width: r - l, height: d - t });
  }
  cut.sort((a, b) => a.top - b.top || a.left - b.left);
  // Gather the boxes into lines by how much they overlap up and down. The
  // boxes come top to bottom, so a box's line is almost always the last one
  // begun: look there first, and further back only for a box that rides
  // higher (a superscript), so a long selection stays quick.
  const lines: Box[][] = [];
  for (const b of cut) {
    let line: Box[] | undefined;
    for (let i = lines.length - 1; i >= 0 && !line; i--) {
      const first = lines[i][0];
      if (overlap(first, b) >= SAME_LINE * Math.min(first.height, b.height)) line = lines[i];
      else if (first.top + first.height < b.top) break; // lines further up end above this box
    }
    if (line) line.push(b);
    else lines.push([b]);
  }
  // Join neighbours along each line, left to right.
  const joined: Box[] = [];
  for (const line of lines) {
    line.sort((a, b) => a.left - b.left);
    let cur = { ...line[0] };
    for (const b of line.slice(1)) {
      const gap = b.left - (cur.left + cur.width);
      if (gap <= JOIN_GAP * Math.max(cur.height, b.height)) cur = union(cur, b);
      else {
        joined.push(cur);
        cur = { ...b };
      }
    }
    joined.push(cur);
  }
  // Every box is given back, even past the vault's limit: the reader
  // refuses such a passage whole rather than keep part of the mark.
  return joined.map((b) => ({
    x: frac((b.left - page.left) / page.width),
    y: frac((b.top - page.top) / page.height),
    w: frac(b.width / page.width),
    h: frac(b.height / page.height),
  }));
}

/** How far boxes `a` and `b` overlap up and down, in pixels (0 when they don't). */
function overlap(a: Box, b: Box): number {
  return Math.max(0, Math.min(a.top + a.height, b.top + b.height) - Math.max(a.top, b.top));
}

/** The smallest box around both `a` and `b`. */
function union(a: Box, b: Box): Box {
  const left = Math.min(a.left, b.left);
  const top = Math.min(a.top, b.top);
  return {
    left,
    top,
    width: Math.max(a.left + a.width, b.left + b.width) - left,
    height: Math.max(a.top + a.height, b.top + b.height) - top,
  };
}

/** `n` kept within 0..1 and rounded to `PLACES`. */
function frac(n: number): number {
  return Math.round(Math.min(1, Math.max(0, n)) * PLACES) / PLACES;
}

/** The text of `range` as the page shows it. The text layer ends each line
 * with a `<br>`, which `Range.toString()` skips, so the last word of a line
 * and the first of the next would run together ("glicemiaem"); here each
 * `<br>` inside the range becomes a line break, for `passageOf` to turn into
 * a space (or to join a word cut by a hyphen). */
export function rangeText(range: Range): string {
  const root = range.commonAncestorContainer;
  if (root.nodeType === Node.TEXT_NODE) return range.toString();
  const walker = (root.ownerDocument ?? document).createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
  let out = "";
  for (let n: Node | null = walker.currentNode; n; n = walker.nextNode()) {
    if (!range.intersectsNode(n)) continue;
    if (n instanceof Text) {
      const from = n === range.startContainer ? range.startOffset : 0;
      const to = n === range.endContainer ? range.endOffset : n.data.length;
      out += n.data.slice(from, to);
    } else if (n instanceof HTMLBRElement) out += "\n";
  }
  return out;
}

/** The selected text as one line: runs of spaces and line breaks become one
 * space, and a word cut by a hyphen at the end of a line is joined again. */
export function passageOf(text: string): string {
  return text
    .replace(/(\p{L})-\s*\n\s*(\p{Ll})/gu, "$1$2")
    .replace(/\s+/gu, " ")
    .trim();
}

/** Whether `text` is longer than a mark may hold, counting characters as
 * the core does (code points, so an emoji counts once). */
export function tooLong(text: string): boolean {
  // Each code point is one or two UTF-16 units: a quick answer either way
  // before counting, so a selection of a whole book is not walked letter by letter.
  if (text.length <= MAX_HIGHLIGHT_CHARS) return false;
  if (text.length > 2 * MAX_HIGHLIGHT_CHARS) return true;
  return Array.from(text).length > MAX_HIGHLIGHT_CHARS;
}
