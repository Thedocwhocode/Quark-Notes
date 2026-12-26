// Finding words in a PDF's pages: the text side of the reader's search.
//
// A page's text comes from the file in runs (a word, a line, sometimes one
// letter), in print shape: "glice-" ends one line and "mia" starts the next,
// "ﬁ" is a single letter, accents may or may not be there. The person types
// plain words. So both sides are folded the same way before they are
// compared, and each folded letter remembers the run and the place it came
// from, so a match can be shown on the page.
//
// Analogy: the index at the back of a book. It is written in one plain
// spelling, and beside each entry stands where to look.
import type { TextRun } from "./engine";

/** Stands where a word may have been cut: it is matched by a hyphen, or by
 * nothing at all. No text holds it, since control characters are dropped. */
const JOINT = "\u0001";

/** A page's text, folded, with the place each folded letter came from. */
export interface PageText {
  folded: string;
  /** The run of each folded letter, and where it starts and ends in it. */
  run: Uint32Array;
  from: Uint32Array;
  to: Uint32Array;
}

/** A match: its first folded letter, and the one after its last. */
export interface Match {
  start: number;
  end: number;
}

/** Part of one run of a page. */
export interface Piece {
  run: number;
  from: number;
  to: number;
}

/** One character in plain spelling: small letter, no accent, ligatures
 * opened, every dash a hyphen and every space the same. May be nothing. */
function plain(ch: string): string {
  if (ch > " " && ch <= "~") return ch.toLowerCase();
  if (ch === "\u00ad") return JOINT; // a hyphen meant only for the end of a line
  if (/\s/u.test(ch)) return " ";
  if (/[\p{Pd}\u2212]/u.test(ch)) return "-";
  if (/[\u2018\u2019]/u.test(ch)) return "'";
  if (/[\u201c\u201d]/u.test(ch)) return '"';
  // Accents printed as letters of their own (old LaTeX files), and marks
  // with no width.
  if (/[\p{M}\p{Sk}\p{Cf}\p{Cc}\u02c6]/u.test(ch)) return "";
  return ch.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();
}

/** The runs of a page, folded. The end of a line is a space, except after a
 * hyphen that cuts a word and in scripts written without spaces. */
export function foldRuns(runs: readonly TextRun[]): PageText {
  const out: string[] = [];
  const run: number[] = [];
  const from: number[] = [];
  const to: number[] = [];
  const put = (s: string, i: number, a: number, b: number) => {
    for (const unit of s.split("")) {
      if (unit === " " && (out.length === 0 || out[out.length - 1] === " ")) continue;
      out.push(unit);
      run.push(i);
      from.push(a);
      to.push(b);
    }
  };
  runs.forEach(({ text, ends }, i) => {
    let at = 0;
    for (const ch of text) {
      put(plain(ch), i, at, at + ch.length);
      at += ch.length;
    }
    if (!ends) return;
    const tail = out.slice(-3).join("");
    if (/[\p{L}\p{N}]-$/u.test(tail)) out[out.length - 1] = JOINT;
    else if (!tail.endsWith(JOINT) && !/[\p{sc=Han}\p{sc=Hiragana}\p{sc=Katakana}]$/u.test(tail)) put(" ", i, at, at);
  });
  return { folded: out.join(""), run: Uint32Array.from(run), from: Uint32Array.from(from), to: Uint32Array.from(to) };
}

/** What to look for, from the words typed; null when nothing is left of them. */
export function patternOf(query: string): RegExp | null {
  const words = Array.from(query, plain).join("").replaceAll(JOINT, "").replace(/ +/gu, " ").trim();
  if (!words) return null;
  let source = "";
  let last = "-";
  for (const ch of words) {
    // Between two letters the word may have been cut. Not beside a hyphen,
    // which matches the cut itself: with two ways to read each joint, a page
    // full of them would take ages.
    if (ch !== "-" && last !== "-") source += `${JOINT}?`;
    source += ch === "-" ? `[-${JOINT}]` : ch.replace(/[\\^$.*+?()[\]{}|/]/u, "\\$&");
    last = ch;
  }
  return new RegExp(source, "gu");
}

/** Every match on a page, from its first word to its last. */
export function matchesIn(text: PageText, pattern: RegExp): Match[] {
  return Array.from(text.folded.matchAll(pattern), (m) => ({ start: m.index, end: m.index + m[0].length }));
}

/** The parts of the page's runs a match covers. */
export function piecesOf(text: PageText, match: Match): Piece[] {
  const pieces: Piece[] = [];
  for (let k = match.start; k < match.end; k++) {
    if (text.to[k] === text.from[k]) continue; // the end of a line has no letter
    const last = pieces.at(-1);
    if (last?.run === text.run[k]) last.to = text.to[k];
    else pieces.push({ run: text.run[k], from: text.from[k], to: text.to[k] });
  }
  return pieces;
}

/** The boxes `pieces` take on the screen. `spans` are the elements the page's
 * text was laid out in, one for each run. */
export function boxesOf(spans: readonly HTMLElement[], pieces: readonly Piece[]): DOMRect[] {
  return pieces.flatMap(({ run, from, to }) => {
    const letters = spans[run]?.firstChild;
    if (!(letters instanceof Text) || letters.length < to) return [];
    const range = document.createRange();
    range.setStart(letters, from);
    range.setEnd(letters, to);
    return Array.from(range.getClientRects());
  });
}
