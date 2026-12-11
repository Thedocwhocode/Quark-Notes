// What an editor of a note kept as a keyed element map (the table, the mind
// map) needs to show the note and change it: the note as the vault keeps
// it, each change shown at once and written to the vault in order through
// an ordered writer, and the note read again when the vault refuses a
// change or another device changed it.
//
// Analogy: a whiteboard copied from a ledger. You draw on the board at once
// and a clerk copies each stroke into the ledger in order; when the ledger
// refuses a stroke, or someone else wrote in it, the board is redrawn from
// the ledger.
import { useCallback, useEffect, useRef, useState } from "react";
import { errorText } from "./api";
import { OrderedWriter } from "./orderedWriter";
import type { NoteSummary } from "./types";

/** `read` and `apply` must keep their identity between renders (wrap them in
 * `useCallback`), or the note is read again on every render. */
export interface OrderedViewOptions<V, Op> {
  noteId: string;
  /** Reads the note from the vault. */
  read: (noteId: string) => Promise<V>;
  /** Stores a batch of changes in the vault, oldest first. */
  apply: (noteId: string, ops: Op[]) => Promise<NoteSummary>;
  /** The note after one change, as the vault will keep it. */
  applyOp: (view: V, op: Op) => V;
  onSummary: (n: NoteSummary) => void;
  /** Goes up when another device changed the note. */
  remoteVersion: number;
  /** Whether a stored batch must be read back, as when the vault keeps
   * more than the screen can work out alone. */
  reloadAfter?: (ops: Op[]) => boolean;
}

/** The note as shown, the last error, and `write`, which shows changes at
 * once and queues them for the vault. */
export function useOrderedView<V, Op>({
  noteId,
  read,
  apply,
  applyOp,
  onSummary,
  remoteVersion,
  reloadAfter,
}: OrderedViewOptions<V, Op>) {
  const [view, setView] = useState<V | null>(null);
  const [error, setError] = useState<string | null>(null);
  const writer = useRef<OrderedWriter<Op> | null>(null);
  const alive = useRef(true);
  // Counts loads started, so only the newest may show what it read: reads
  // can come back out of order.
  const loads = useRef(0);
  // Set when the vault refuses a save, and cleared only once a read of the
  // note is shown (the screen then holds exactly what the vault keeps), so
  // `flush` refuses an export from the refusal until that recovery read
  // lands, whether the refusal came before or during the wait.
  const failed = useRef(false);
  // Read through a ref, so a new function each render starts no new writer.
  const reloadRef = useRef(reloadAfter);
  reloadRef.current = reloadAfter;

  // Reads the note from the vault once every change made here is stored;
  // a change made while it was read sends it back for another read, so an
  // older note is never shown over a newer one.
  const load = useCallback(async () => {
    const mine = ++loads.current;
    try {
      // Repeats until a read lands with no change made during it; each pass
      // first waits for the queued changes, so it ends once typing pauses.
      for (;;) {
        const w = writer.current;
        await w?.flush();
        const before = w?.version;
        const fresh = await read(noteId);
        if (!alive.current || mine !== loads.current) return;
        if (!w || (!w.pending && w.version === before)) {
          failed.current = false;
          setView(fresh);
          return;
        }
      }
    } catch (e) {
      if (alive.current && mine === loads.current) setError(errorText(e));
    }
  }, [read, noteId]);

  useEffect(() => {
    alive.current = true;
    writer.current = new OrderedWriter<Op>(
      async (ops) => {
        onSummary(await apply(noteId, ops));
        if (reloadRef.current?.(ops)) void load();
      },
      (e) => {
        failed.current = true;
        setError(errorText(e));
        void load();
      },
    );
    void load();
    return () => {
      alive.current = false;
    };
  }, [apply, noteId, onSummary, load]);

  useEffect(() => {
    if (remoteVersion > 0) void load();
  }, [remoteVersion, load]);

  /** Shows `ops` at once and queues them for the vault, in order. */
  const write = useCallback(
    (ops: Op[]) => {
      if (ops.length === 0) return;
      setError(null);
      setView((v) => (v ? ops.reduce(applyOp, v) : v));
      writer.current?.push(ops);
    },
    [applyOp],
  );

  /** Resolves once every change made so far is stored: `true`, or `false`
   * when the vault refused one and the note has not been read back since
   * (its error is already shown), so an export never goes out with content
   * other than what the screen showed. */
  const flush = useCallback(async () => {
    await writer.current?.flush();
    return !failed.current;
  }, []);

  return { view, error, setError, write, flush };
}
