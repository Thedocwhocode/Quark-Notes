// Writes an editor's changes to the vault one save at a time, in the order
// they were made. Changes that arrive while a save runs wait and go
// together in the next one, so a burst of typing or a long drag never
// queues dozens of saves. Used by the board and the table note.
//
// Analogy: one clerk at the counter. People who arrive while the clerk is
// busy queue up, and the clerk takes the whole queue in the next trip.

export class OrderedWriter<C> {
  private queued: C[] = [];
  private running: Promise<void> | null = null;
  private pushes = 0;

  /** `save` stores one batch (everything queued, oldest first); its failure
   * goes to `onError` and the next batch is still tried. */
  constructor(
    private readonly save: (changes: C[]) => Promise<void>,
    private readonly onError: (e: unknown) => void,
  ) {}

  /** Queues changes, starting a save unless one is running. */
  push(changes: C[]) {
    if (changes.length === 0) return;
    this.pushes++;
    this.queued.push(...changes);
    this.running ??= this.drain();
  }

  /** Resolves once everything pushed so far is stored. */
  async flush(): Promise<void> {
    while (this.running) await this.running;
  }

  /** Whether a save is running or waiting. */
  get pending(): boolean {
    return this.running !== null;
  }

  /** Changes every time something is pushed, so a reader can tell whether
   * what it read from the vault might already be out of date. */
  get version(): number {
    return this.pushes;
  }

  /** Saves batches until nothing is queued. */
  private async drain() {
    try {
      while (this.queued.length > 0) {
        try {
          await this.save(this.queued.splice(0));
        } catch (e) {
          this.onError(e);
        }
      }
    } finally {
      this.running = null;
    }
  }
}
