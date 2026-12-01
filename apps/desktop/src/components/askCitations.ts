// Finds the "[1]", "[1, 3]" and "[2-4]" marks in an answer, the same way
// the Rust side counts them (qn-ask's cite module), so a number becomes a
// link to the passage it names.

export type Piece = { text: string } | { raw: string; numbers: number[] };

// Not followed by "(": "[1](https://…)" is a Markdown link.
const MARK = /\[(\d+(?:\s*[,;\-–]\s*\d+)*)\](?!\()/g;
/** A range wider than this is not a citation. */
const MAX_RANGE = 10;

/** Longest text inside a mark, as on the Rust side. */
const MAX_INNER = 40;

// A mark with any part that names no passage (a 0, a backwards range, a
// range wider than MAX_RANGE) is not a citation at all, exactly as
// parse_inner in qn-ask's cite module reads it, so the window never links
// what the answer's citation list left out. Only numbers past the last
// passage are dropped one by one.
function numbersOf(inner: string, count: number): number[] {
  if (inner.length > MAX_INNER) return [];
  const all: number[] = [];
  for (const part of inner.split(/[,;]/)) {
    const range = part.split(/[-–]/).map((x) => Number(x.trim()));
    // Safe integers only: past 2^53 a number no longer counts one by one.
    if (!range.every((n) => Number.isSafeInteger(n) && n >= 1)) return [];
    if (range.length === 1) {
      all.push(range[0]);
    } else if (range.length === 2) {
      const [a, b] = range;
      if (b < a || b - a > MAX_RANGE) return [];
      // Counted by offset, so the loop runs at most MAX_RANGE + 1 times.
      for (let i = 0; i <= b - a; i++) all.push(a + i);
    } else {
      return [];
    }
  }
  const out: number[] = [];
  for (const n of all) {
    if (n <= count && !out.includes(n)) out.push(n);
  }
  return out;
}

/** The answer split into plain text and citation marks. A mark that names
 *  no passage (0, past the last one) stays plain text. */
export function splitCitations(text: string, count: number): Piece[] {
  const out: Piece[] = [];
  let last = 0;
  for (const m of text.matchAll(MARK)) {
    const numbers = numbersOf(m[1], count);
    if (numbers.length === 0) continue;
    const start = m.index ?? 0;
    if (start > last) out.push({ text: text.slice(last, start) });
    out.push({ raw: m[0], numbers });
    last = start + m[0].length;
  }
  if (last < text.length) out.push({ text: text.slice(last) });
  return out;
}
