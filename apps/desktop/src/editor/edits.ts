// CodeMirror reports a transaction's changes in the coordinates of the
// document *before* the transaction. The Rust side applies edits one after
// another, so each edit is shifted by what the earlier ones added/removed.
import type { ChangeSet } from "@codemirror/state";
import type { TextEdit } from "../lib/types";

/** A CodeMirror change set as the edits Rust applies, in order, each with positions
 * in the text as it stands after the edits before it. */
export function changesToEdits(changes: ChangeSet): TextEdit[] {
  const edits: TextEdit[] = [];
  let delta = 0;
  changes.iterChanges((fromA, toA, _fromB, _toB, inserted) => {
    const insert = inserted.toString();
    edits.push({ from: fromA + delta, to: toA + delta, insert });
    delta += insert.length - (toA - fromA);
  });
  return edits;
}

/** Applies sequential edits to a string (the same rule the Rust side uses). */
export function applyEdits(text: string, edits: TextEdit[]): string {
  let out = text;
  for (const e of edits) out = out.slice(0, e.from) + e.insert + out.slice(e.to);
  return out;
}

/**
 * Sends edits to the store one batch at a time, in order. Edits made while
 * a batch is in flight are merged into the next batch, so fast typing turns
 * into few round trips and order is never lost.
 */
export class EditQueue {
  private waiting: TextEdit[] = [];
  private running: Promise<void> | null = null;
  /** How many batches the store refused so far (see `flush`). */
  private refusals = 0;

  constructor(
    private readonly send: (edits: TextEdit[]) => Promise<unknown>,
    private readonly onError: (e: unknown) => void,
  ) {}

  push(edits: TextEdit[]): void {
    if (edits.length === 0) return;
    this.waiting.push(...edits);
    if (!this.running) this.running = this.drain();
  }

  /** Resolves once everything queued so far has been sent, to whether the
   * store took all of it: false when it refused a batch meanwhile, so the
   * text on the screen is ahead of the stored one until it is read again
   * (a step that reads offsets in that text must not go on). */
  async flush(): Promise<boolean> {
    const before = this.refusals;
    while (this.running) await this.running;
    return this.refusals === before;
  }

  get size(): number {
    return this.waiting.length;
  }

  /** Nothing queued and nothing on its way to the store. */
  get idle(): boolean {
    return this.waiting.length === 0 && this.running === null;
  }

  private async drain(): Promise<void> {
    try {
      while (this.waiting.length > 0) {
        const batch = this.waiting;
        this.waiting = [];
        try {
          await this.send(batch);
        } catch (e) {
          // Later edits are relative to a text the store never reached.
          this.waiting = [];
          this.refusals++;
          this.onError(e);
        }
      }
    } finally {
      this.running = null;
    }
  }
}

/**
 * The smallest single edit that turns `before` into `after`: the common
 * start and end are kept, so the cursor and the undo history of untouched
 * text survive a change that arrived from another device.
 */
export function minimalChange(before: string, after: string): TextEdit | null {
  if (before === after) return null;
  let start = 0;
  const max = Math.min(before.length, after.length);
  while (start < max && before.charCodeAt(start) === after.charCodeAt(start)) start++;
  let endB = before.length;
  let endA = after.length;
  while (endB > start && endA > start && before.charCodeAt(endB - 1) === after.charCodeAt(endA - 1)) {
    endB--;
    endA--;
  }
  // Never split a surrogate pair.
  if (start > 0 && isHigh(before.charCodeAt(start - 1))) start--;
  if (endB < before.length && isLow(before.charCodeAt(endB))) {
    endB++;
    endA++;
  }
  return { from: start, to: endB, insert: after.slice(start, endA) };
}

/** Words (letters, marks, digits and `_`), runs of white space, and any
 * other character alone: what a remote change is compared by. The `u`
 * flag keeps a surrogate pair in one piece. */
const TOKEN = /[\p{L}\p{M}\p{N}_]+|\s+|[\s\S]/gu;

/** How far the word-by-word comparison goes (the number of words added or
 * removed it looks through) before the middle is taken as one change: it
 * costs about that many passes over the middle, never more. */
const MAX_DIFF_STEPS = 256;

/** How many times a piece too different to compare is cut again at its
 * unique words: each cut leaves smaller pieces, so a few are plenty. */
const MAX_PATIENCE_DEPTH = 6;

/** How many times a word may stand in each piece and still pin the two
 * pieces together, when no word stands just once ([`rareAnchors`]). */
const MAX_REPEAT = 8;

/** A run of tokens that differ: `[aFrom, aTo, bFrom, bTo]`. */
type Run = [number, number, number, number];

/**
 * The edits that turn `before` into `after` (another device's change,
 * read back), keeping every stretch the two share. The common start and
 * end are cut first ([`minimalChange`]); what is left is compared word by
 * word (Myers' diff), so words standing in both, such as a comment's words
 * between two changes made around them, are kept rather than replaced,
 * and what is pinned to them (a draft comment, the cursor) stays put.
 * The edits are in `before`'s offsets, in order and apart: one CodeMirror
 * change set. A middle too different to compare cheaply (see
 * `MAX_DIFF_STEPS`) is first cut at the words that stand once in each
 * text, in the same order (patience diff), and each piece is compared
 * again; only a piece with no such word comes back as one replacement.
 *
 * Analogy: proof marks on a page. Instead of striking out the whole
 * paragraph between the first and the last correction and writing it
 * again, each change is marked where it is, and the words in between are
 * left as printed.
 */
export function remoteChanges(before: string, after: string): TextEdit[] {
  const whole = minimalChange(before, after);
  if (!whole) return [];
  const a = before.slice(whole.from, whole.to).match(TOKEN) ?? [];
  const b = whole.insert.match(TOKEN) ?? [];
  const hunks: Run[] = [];
  diffPiece(a, [0, a.length], b, [0, b.length], hunks, MAX_PATIENCE_DEPTH);
  if (hunks.length < 2) return [whole];
  // Where each token of `a` starts, and the text of each run of `b`.
  const starts = [whole.from];
  for (const t of a) starts.push(starts[starts.length - 1] + t.length);
  const edits: TextEdit[] = [];
  for (const [aFrom, aTo, bFrom, bTo] of hunks) {
    const from = starts[aFrom];
    const to = starts[aTo];
    // Within a run, the letters both share stay too ("gato" to "gatos").
    const inner = minimalChange(before.slice(from, to), b.slice(bFrom, bTo).join(""));
    if (inner) edits.push({ from: from + inner.from, to: from + inner.to, insert: inner.insert });
  }
  return edits;
}

/**
 * Adds to `out`, in order, the runs that differ between `a[ra]` and
 * `b[rb]` (each a `[from, to)` token range). The shared start and end are
 * skipped; the rest goes to Myers' diff and, when that is too costly, is
 * cut at the words found once in each piece and in the same order, or else
 * a few times ([`rareAnchors`]), each piece between them compared the
 * same way.
 * A piece with no such word, or once `depth` cuts are spent, is one run.
 *
 * Analogy: two drafts of a long chapter. When too much changed to compare
 * line by line, first pin the headings each draft has exactly once, then
 * compare section by section.
 */
function diffPiece(a: string[], ra: [number, number], b: string[], rb: [number, number], out: Run[], depth: number) {
  let [aLo, aHi] = ra;
  let [bLo, bHi] = rb;
  while (aLo < aHi && bLo < bHi && a[aLo] === b[bLo]) {
    aLo++;
    bLo++;
  }
  while (aHi > aLo && bHi > bLo && a[aHi - 1] === b[bHi - 1]) {
    aHi--;
    bHi--;
  }
  if (aLo === aHi && bLo === bHi) return;
  const runs = aLo === aHi || bLo === bHi ? null : changedRuns(a.slice(aLo, aHi), b.slice(bLo, bHi), MAX_DIFF_STEPS);
  if (runs) {
    for (const [x0, x1, y0, y1] of runs) pushRun(out, [aLo + x0, aLo + x1, bLo + y0, bLo + y1]);
    return;
  }
  const anchors = depth > 0 && aLo < aHi && bLo < bHi ? rareAnchors(a, aLo, aHi, b, bLo, bHi) : [];
  if (anchors.length === 0) {
    pushRun(out, [aLo, aHi, bLo, bHi]);
    return;
  }
  let pa = aLo;
  let pb = bLo;
  for (const [i, j] of anchors) {
    diffPiece(a, [pa, i], b, [pb, j], out, depth - 1);
    pa = i + 1;
    pb = j + 1;
  }
  diffPiece(a, [pa, aHi], b, [pb, bHi], out, depth - 1);
}

/** Appends `run` to `out`, joined to the last run when the two touch. */
function pushRun(out: Run[], run: Run) {
  const last = out[out.length - 1];
  if (last && last[1] === run[0] && last[3] === run[2]) {
    last[1] = run[1];
    last[3] = run[3];
  } else {
    out.push(run);
  }
}

/**
 * Where to cut two pieces too different to compare at once, as `[i, j]`
 * index pairs in order: the tokens found exactly once in `a[aLo, aHi)`
 * and once in `b[bLo, bHi)` (patience diff). When no token is, the tokens
 * found the same small number of times in each (up to [`MAX_REPEAT`]),
 * the k-th in one paired with the k-th in the other: a word repeated next
 * to a comment ("target target") still pins the pieces, where a single
 * replacement would sweep the comment's words away. Of those pairs, the
 * longest chain in the same order in both is kept (patience sorting,
 * `O(k log k)`), so none crosses another.
 *
 * Analogy: lining up two drafts by their headings. A heading used once
 * in each is the surest pin; failing that, "Methods" used twice in each
 * still lines up first with first and second with second.
 */
function rareAnchors(a: string[], aLo: number, aHi: number, b: string[], bLo: number, bHi: number): [number, number][] {
  /** Where each token stands in `t[lo, hi)`, kept only up to `MAX_REPEAT + 1`. */
  const places = (t: string[], lo: number, hi: number) => {
    const at = new Map<string, number[]>();
    for (let i = lo; i < hi; i++) {
      const list = at.get(t[i]);
      if (!list) at.set(t[i], [i]);
      else if (list.length <= MAX_REPEAT) list.push(i);
    }
    return at;
  };
  const inA = places(a, aLo, aHi);
  const inB = places(b, bLo, bHi);
  /** Pairs of the tokens found `most` times or fewer, equally often in both. */
  const paired = (most: number) => {
    const pairs: [number, number][] = [];
    for (const [t, is] of inA) {
      const js = inB.get(t);
      if (js && js.length === is.length && is.length <= most) is.forEach((i, k) => pairs.push([i, js[k]]));
    }
    return pairs;
  };
  let pairs = paired(1);
  if (pairs.length === 0) pairs = paired(MAX_REPEAT);
  pairs.sort((p, q) => p[0] - q[0]);
  // Patience sorting on `j`: `tops[h]` ends the best chain of length h + 1.
  const tops: number[] = [];
  const back = new Int32Array(pairs.length).fill(-1);
  for (let p = 0; p < pairs.length; p++) {
    let lo = 0;
    let hi = tops.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (pairs[tops[mid]][1] < pairs[p][1]) lo = mid + 1;
      else hi = mid;
    }
    if (lo > 0) back[p] = tops[lo - 1];
    tops[lo] = p;
  }
  const chain: [number, number][] = [];
  for (let p = tops.length ? tops[tops.length - 1] : -1; p >= 0; p = back[p]) chain.push(pairs[p]);
  return chain.reverse();
}

/**
 * The runs of `a` and `b` that differ, as `[aFrom, aTo, bFrom, bTo]`
 * token ranges in order, by Myers' shortest edit script: `null` when more
 * than `limit` tokens must be added or removed. Each step keeps the
 * furthest reach on every diagonal (a copy of at most `2 * limit + 3`
 * numbers), which is what walks the script back once both ends meet.
 */
function changedRuns(a: string[], b: string[], limit: number): Run[] | null {
  const n = a.length;
  const m = b.length;
  const most = Math.min(limit, n + m);
  const off = most + 1;
  const reach = new Int32Array(2 * most + 3);
  const steps: Int32Array[] = [];
  let found = -1;
  for (let d = 0; d <= most && found < 0; d++) {
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && reach[off + k - 1] < reach[off + k + 1]) ? reach[off + k + 1] : reach[off + k - 1] + 1;
      let y = x - k;
      while (x < n && y < m && a[x] === b[y]) {
        x++;
        y++;
      }
      reach[off + k] = x;
      if (x >= n && y >= m) {
        found = d;
        break;
      }
    }
    steps.push(reach.slice());
  }
  if (found < 0) return null;
  // Walk back from the end: each step is one token added or removed; the
  // diagonal before it is text both share.
  const runs: Run[] = [];
  let x = n;
  let y = m;
  for (let d = found; d > 0; d--) {
    const prev = steps[d - 1];
    const k = x - y;
    const down = k === -d || (k !== d && prev[off + k - 1] < prev[off + k + 1]);
    const prevK = down ? k + 1 : k - 1;
    const px = prev[off + prevK];
    const py = px - prevK;
    while (x > px && y > py) {
      x--;
      y--;
    }
    // The step itself: from (px, py) to (x, y), joined to the run after
    // it when they touch.
    const last = runs[runs.length - 1];
    if (last && last[0] === x && last[2] === y) {
      last[0] = px;
      last[2] = py;
    } else {
      runs.push([px, x, py, y]);
    }
    x = px;
    y = py;
  }
  return runs.reverse();
}

/** Whether a UTF-16 code unit is the first half of a surrogate pair. */
function isHigh(c: number) {
  return c >= 0xd800 && c <= 0xdbff;
}
/** Whether a UTF-16 code unit is the second half of a surrogate pair. */
function isLow(c: number) {
  return c >= 0xdc00 && c <= 0xdfff;
}
