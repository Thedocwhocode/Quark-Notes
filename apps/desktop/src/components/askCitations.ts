// Finds the "[1]", "[1, 3]" and "[2-4]" marks in an answer, the same way
// the Rust side counts them (qn-ask's cite module), so a number becomes a
// link to the passage it names.

export type Piece = { text: string } | { raw: string; numbers: number[] };

// Not followed by "(": "[1](https://…)" is a Markdown link.
const MARK = /\[(\d+(?:\s*[,;\-–]\s*\d+)*)\](?!\()/g;
/** A range wider than this is not a citation. */
const MAX_RANGE = 10;

function numbersOf(inner: string, count: number): number[] {
  const out: number[] = [];
  for (const part of inner.split(/[,;]/)) {
    const range = part.split(/[-–]/).map((x) => Number(x.trim()));
    let items: number[] = range;
    if (range.length === 2) {
      const [a, b] = range;
      items = b >= a && b - a <= MAX_RANGE ? Array.from({ length: b - a + 1 }, (_, i) => a + i) : [];
    } else if (range.length > 2) {
      items = [];
    }
    for (const n of items) {
      if (Number.isInteger(n) && n >= 1 && n <= count && !out.includes(n)) out.push(n);
    }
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
