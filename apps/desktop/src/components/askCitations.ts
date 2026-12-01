// Finds the "[1]", "[1, 3]" and "[2-4]" marks in an answer, the same way
// the Rust side counts them (qn-ask's cite module), so a number becomes a
// link to the passage it names.

export type Piece = { text: string } | { raw: string; numbers: number[] };

// Not followed by "(": "[1](https://…)" is a Markdown link. Spaces just
// inside the brackets ("[ 1 ]") are allowed and kept in the captured text,
// because the Rust side trims them and counts them in its length limit.
// Only plain digits count: a sign ("[+1]") makes it plain text on both sides.
const MARK = /\[(\s*\d+(?:\s*[,;\-–]\s*\d+)*\s*)\](?!\()/g;
/** A range wider than this is not a citation. */
const MAX_RANGE = 10;

/** Longest text inside a mark, in UTF-8 bytes as the Rust side counts it. */
const MAX_INNER = 40;
const utf8 = new TextEncoder();

/** Largest number the Rust side reads (usize on a 64-bit build). */
const USIZE_MAX = 2n ** 64n - 1n;

// A mark with any part that names no passage (a 0, a backwards range, a
// range wider than MAX_RANGE, a number too big for usize) is not a citation
// at all, exactly as parse_inner in qn-ask's cite module reads it, so the
// window never links what the answer's citation list left out. Numbers are
// read as BigInt for that check, because past 2^53 a JS number rounds.
// Numbers past the last passage are then dropped one by one, as the
// backend does, however big they are.
function numbersOf(inner: string, count: number): number[] {
  if (utf8.encode(inner).length > MAX_INNER) return [];
  const all: bigint[] = [];
  for (const part of inner.split(/[,;]/)) {
    const range = part.split(/[-–]/).map((x) => x.trim());
    if (!range.every((x) => /^\d+$/.test(x))) return [];
    const nums = range.map((x) => BigInt(x));
    if (!nums.every((n) => n >= 1n && n <= USIZE_MAX)) return [];
    if (nums.length === 1) {
      all.push(nums[0]);
    } else if (nums.length === 2) {
      const [a, b] = nums;
      if (b < a || b - a > BigInt(MAX_RANGE)) return [];
      // Counted by offset, so the loop runs at most MAX_RANGE + 1 times.
      const width = Number(b - a);
      for (let i = 0; i <= width; i++) all.push(a + BigInt(i));
    } else {
      return [];
    }
  }
  const out: number[] = [];
  for (const n of all) {
    // count is a small, safe integer, so the conversion below is exact.
    if (n <= BigInt(count) && !out.includes(Number(n))) out.push(Number(n));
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
