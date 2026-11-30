// Writes canvas changes to the vault in order, one batch per gesture, and
// coalesces bursts so a long drag never queues dozens of writes.
import type { CanvasElement, NoteSummary } from "../lib/types";
import type { CanvasChange } from "./wasm";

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

export class Persister {
  private queued: CanvasChange[] = [];
  private running: Promise<void> | null = null;
  private pushes = 0;

  constructor(
    private readonly apply: Apply,
    private readonly onSaved: (n: NoteSummary) => void,
    private readonly onError: (e: unknown) => void,
  ) {}

  push(changes: CanvasChange[]) {
    if (changes.length === 0) return;
    this.pushes++;
    this.queued.push(...changes);
    this.running ??= this.drain();
  }

  /** Resolves once everything pushed so far is stored. */
  async flush(): Promise<void> {
    while (this.running) await this.running;
  }

  get pending(): boolean {
    return this.running !== null;
  }

  /** Changes every time something is pushed, so a reader can tell whether
   * what it read from the vault might already be out of date. */
  get version(): number {
    return this.pushes;
  }

  private async drain() {
    try {
      while (this.queued.length > 0) {
        const { puts, removes } = toBatch(this.queued.splice(0));
        try {
          this.onSaved(await this.apply(puts, removes));
        } catch (e) {
          this.onError(e);
        }
      }
    } finally {
      this.running = null;
    }
  }
}
