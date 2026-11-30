// CodeMirror reports a transaction's changes in the coordinates of the
// document *before* the transaction. The Rust side applies edits one after
// another, so each edit is shifted by what the earlier ones added/removed.
import type { ChangeSet } from "@codemirror/state";
import type { TextEdit } from "../lib/types";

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
