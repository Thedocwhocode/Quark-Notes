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
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { errorText } from "./api";
import { noteSaves } from "./noteSaves";
import { OrderedWriter } from "./orderedWriter";
import type { NoteSummary } from "./types";

/** What every editor of a keyed note (table, mind map, dashboard, code)
 * takes from the workspace. */
export interface KeyedEditorProps {
  noteId: string;
  onSummary: (n: NoteSummary) => void;
  /** Goes up when another device changed the note. */
  remoteVersion?: number;
  /** A shared note you may only read. */
  readOnly?: boolean;
  /** Opens the share dialog; no button without it. */
  onShare?: () => void;
  /** Opens "O que o servidor vê"; no button without it. */
  onPlayground?: () => void;
}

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
  // Whether the newest read failed: the note on screen may then be behind
  // the vault (a chapter made, another device's change), so the editor
  // offers to read it again. A read that shows what it read clears it.
  const [stale, setStale] = useState(false);
  // Which read put the error on screen ("view" for this hook's own, or a
  // name an editor gives its other reads), while nothing else has replaced
  // it: a later success of that same read takes the error off, but never a
  // save's error, a refusal, an editor's own message or another read's
  // failure shown since.
  const readFailure = useRef<string | null>(null);
  /** Shows `text` (or clears the notice), as anyone but a read. */
  const showError = useCallback((text: string | null) => {
    readFailure.current = null;
    setError(text);
  }, []);
  /** Read `owner` failed: shows `text` as that read's error. */
  const readFailed = useCallback((owner: string, text: string) => {
    setError(text);
    readFailure.current = owner;
  }, []);
  /** Read `owner` succeeded: its error, if still shown, goes. */
  const readRecovered = useCallback(
    (owner: string) => {
      if (readFailure.current === owner) showError(null);
    },
    [showError],
  );
  const writer = useRef<OrderedWriter<Op> | null>(null);
  const alive = useRef(true);
  // Counts loads started, so only the newest may show what it read: reads
  // can come back out of order.
  const loads = useRef(0);
  // Whether the vault refused a change of this note. The refused change is
  // gone (the recovery read puts the vault's note back on screen) and no
  // later save brings it back, so only the person clears it, by discarding
  // it on purpose: until then `flush` refuses every export. The mark lives
  // in `noteSaves`, outside this editor, so picking another note and
  // coming back keeps it.
  const refused = useSyncExternalStore(noteSaves.subscribe, () => noteSaves.refused(noteId));
  // Read through a ref, so a new function each render starts no new writer.
  const reloadRef = useRef(reloadAfter);
  reloadRef.current = reloadAfter;

  // Reads the note from the vault once every change made here is stored;
  // a change made while it was read sends it back for another read, so an
  // older note is never shown over a newer one. True once it shows what it
  // read; false when the read failed (the error is shown) or a newer read
  // or another note took over.
  const load = useCallback(async (): Promise<boolean> => {
    const mine = ++loads.current;
    try {
      // Repeats until a read lands with no change made during it; each pass
      // first waits for the queued changes, those an editor closed on this
      // note left running included, so it ends once typing pauses.
      for (;;) {
        await noteSaves.settle(noteId);
        const before = noteSaves.version(noteId);
        const fresh = await read(noteId);
        if (!alive.current || mine !== loads.current) return false;
        if (!noteSaves.busy(noteId) && noteSaves.version(noteId) === before) {
          setView(fresh);
          setStale(false);
          readRecovered("view");
          return true;
        }
      }
    } catch (e) {
      if (alive.current && mine === loads.current) {
        readFailed("view", errorText(e));
        setStale(true);
      }
      return false;
    }
  }, [read, noteId, readFailed, readRecovered]);

  useEffect(() => {
    alive.current = true;
    const w: OrderedWriter<Op> = new OrderedWriter<Op>(
      async (ops) => {
        onSummary(await apply(noteId, ops));
        if (reloadRef.current?.(ops)) void load();
      },
      (e) => {
        // The refusal belongs to the note this writer saves, even when the
        // editor has since closed or moved to another note.
        noteSaves.refuse(noteId);
        // A writer left behind by another note shows nothing on this one.
        if (writer.current !== w) return;
        showError(errorText(e));
        void load();
      },
    );
    writer.current = w;
    noteSaves.join(noteId, w);
    void load();
    return () => {
      alive.current = false;
      // Its queued changes still go out; it leaves the note's list once done.
      noteSaves.leave(noteId, w);
    };
  }, [apply, noteId, onSummary, load, showError]);

  useEffect(() => {
    if (remoteVersion > 0) void load();
  }, [remoteVersion, load]);

  /** Shows `ops` at once and queues them for the vault, in order. */
  const write = useCallback(
    (ops: Op[]) => {
      if (ops.length === 0) return;
      showError(null);
      setView((v) => (v ? ops.reduce(applyOp, v) : v));
      noteSaves.pushed(noteId);
      writer.current?.push(ops);
    },
    [applyOp, noteId, showError],
  );

  /** Resolves once every change made so far is stored, by this editor or
   * one closed on the same note: `true`, or `false` while a refused change
   * has not been discarded (the screen shows that it was refused), so an
   * export never goes out without an edit the person made and believes
   * kept. */
  const flush = useCallback(async () => {
    await noteSaves.settle(noteId);
    return !noteSaves.refused(noteId);
  }, [noteId]);

  /** The person accepts that the refused change is gone: the note is read
   * from the vault again, so the screen no longer shows the refused change
   * (the recovery read may have failed), and only once that read is shown
   * do exports go out again. A failed read keeps the refusal, with its
   * error on screen, so the person can try again. */
  const discard = useCallback(async () => {
    if (await load()) noteSaves.discard(noteId);
  }, [load, noteId]);

  // `reload` reads the note from the vault again, as when the vault
  // changed it outside this editor (a reading the model wrote); `true`
  // once shown, and the failed read's error, if still shown, goes with
  // it. `stale` is true while the newest read failed.
  return {
    view,
    error,
    setError: showError,
    readFailed,
    readRecovered,
    write,
    flush,
    refused,
    discard,
    reload: load,
    stale,
  };
}
