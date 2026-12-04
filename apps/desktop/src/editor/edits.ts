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
  private pending: TextEdit[] = [];
  private running: Promise<void> | null = null;

  constructor(
    private readonly send: (edits: TextEdit[]) => Promise<unknown>,
    private readonly onError: (e: unknown) => void,
  ) {}

  push(edits: TextEdit[]): void {
    if (edits.length === 0) return;
    this.pending.push(...edits);
    if (!this.running) this.running = this.drain();
  }

  /** Resolves once everything queued so far has been sent. */
  async flush(): Promise<void> {
    while (this.running) await this.running;
  }

  get size(): number {
    return this.pending.length;
  }

  /** Nothing queued and nothing on its way to the store. */
  get idle(): boolean {
    return this.pending.length === 0 && this.running === null;
  }

  private async drain(): Promise<void> {
    try {
      while (this.pending.length > 0) {
        const batch = this.pending;
        this.pending = [];
        try {
          await this.send(batch);
        } catch (e) {
          // Later edits are relative to a text the store never reached.
          this.pending = [];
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

/** Whether a UTF-16 code unit is the first half of a surrogate pair. */
function isHigh(c: number) {
  return c >= 0xd800 && c <= 0xdbff;
}
/** Whether a UTF-16 code unit is the second half of a surrogate pair. */
function isLow(c: number) {
  return c >= 0xdc00 && c <= 0xdfff;
}
