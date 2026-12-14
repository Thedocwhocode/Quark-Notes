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

/**
 * The edits that turn `before` into `after` (another device's change,
 * read back), keeping every stretch the two share. The common start and
 * end are cut first ([`minimalChange`]); what is left is compared word by
 * word (Myers' diff), so words standing in both, such as a comment's words
 * between two changes made around them, are kept rather than replaced,
 * and what is pinned to them (a draft comment, the cursor) stays put.
 * The edits are in `before`'s offsets, in order and apart: one CodeMirror
 * change set. A middle too different to compare cheaply (see
 * `MAX_DIFF_STEPS`) comes back as the one edit `minimalChange` gives.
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
  const hunks = changedRuns(a, b, MAX_DIFF_STEPS);
  if (!hunks || hunks.length < 2) return [whole];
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
 * The runs of `a` and `b` that differ, as `[aFrom, aTo, bFrom, bTo]`
 * token ranges in order, by Myers' shortest edit script: `null` when more
 * than `limit` tokens must be added or removed. Each step keeps the
 * furthest reach on every diagonal (a copy of at most `2 * limit + 3`
 * numbers), which is what walks the script back once both ends meet.
 */
function changedRuns(a: string[], b: string[], limit: number): [number, number, number, number][] | null {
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
  const runs: [number, number, number, number][] = [];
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
