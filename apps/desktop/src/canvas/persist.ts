// Writes canvas changes to the vault in order, one batch per gesture, and
// coalesces bursts so a long drag never queues dozens of writes (see
// `lib/orderedWriter.ts`).
import type { CanvasElement, NoteSummary } from "../lib/types";
import type { CanvasChange } from "./wasm";
import { noteSaves } from "../lib/noteSaves";
import { OrderedWriter } from "../lib/orderedWriter";

export interface Batch {
  puts: CanvasElement[];
  removes: string[];
}

/** Merges changes, keeping only the last state of each element. */
export function toBatch(changes: CanvasChange[]): Batch {
  const last = new Map<string, CanvasChange>();
  for (const c of changes) {
    last.delete(c.id);
    last.set(c.id, c);
  }
  const puts: CanvasElement[] = [];
  const removes: string[] = [];
  for (const c of last.values()) {
    if (c.op === "put") puts.push({ id: c.id, json: JSON.stringify(c.element) });
    else removes.push(c.id);
  }
  return { puts, removes };
}

type Apply = (puts: CanvasElement[], removes: string[]) => Promise<NoteSummary>;

/** The board's writer: each batch keeps only the last state of each element.
 * It signs in at the note's save logbook (`noteSaves`), so what waits for the
 * note's saves waits for the drawing too. */
export class Persister extends OrderedWriter<CanvasChange> {
  constructor(
    private readonly noteId: string,
    apply: Apply,
    onSaved: (n: NoteSummary) => void,
    onError: (e: unknown) => void,
  ) {
    super(async (changes) => {
      const { puts, removes } = toBatch(changes);
      onSaved(await apply(puts, removes));
    }, (e) => {
      noteSaves.miss(noteId);
      onError(e);
    });
    noteSaves.join(noteId, this);
    noteSaves.reread(noteId);
  }

  override push(changes: CanvasChange[]) {
    if (changes.length > 0) noteSaves.pushed(this.noteId);
    super.push(changes);
  }

  /** The board is closing: it leaves the logbook once all is stored. */
  release() {
    noteSaves.leave(this.noteId, this);
  }
}
