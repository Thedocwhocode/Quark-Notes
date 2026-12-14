// What every editor of a note's text shares (the text note and the code
// note): each keystroke goes to the vault as a CRDT edit made on the version
// the editor shows, a refused edit makes the editor read the note again,
// and another device's change comes in as the smallest edit that turns the
// screen's text into the merged one.
//
// Analogy: two people correcting one printed page. Each correction is
// written against the page as that person last saw it; the clerk merges
// them, and when a new print comes back only the lines that changed are
// pasted over, so nobody loses their place on the page.
import { useCallback, useEffect, useRef, useState, type MutableRefObject } from "react";
import { Annotation, Compartment, EditorState, Transaction } from "@codemirror/state";
import { EditorView, placeholder } from "@codemirror/view";
import { EditQueue, remoteChanges } from "./edits";
import { noteSaves } from "../lib/noteSaves";
import type { NoteSummary, TextEdit } from "../lib/types";

/** Marks transactions that come from the store, so they are not sent back to it. */
export const fromStore = Annotation.define<boolean>();

/** The extensions that make an editor read-only (or editable again), swapped in a compartment. */
export const lockable = (ro: boolean) => [EditorState.readOnly.of(ro), EditorView.editable.of(!ro)];

/** The editor's name for screen readers and the hint shown while it is
 * empty, swapped in a compartment when the language changes. */
export const phrases = (label: string, hint: string) => [
  EditorView.contentAttributes.of({ "aria-label": label }),
  placeholder(hint),
];

/** A note's text and the version it was read at. */
export interface StoredText {
  body: string;
  version: string;
}

/** How long to wait before trying again to bring in another device's change. */
const REMOTE_RETRY = 400;

/** Replaces the whole text of `view` with `body` as read from the store. */
function showStored(view: EditorView, body: string) {
  view.dispatch({
    changes: { from: 0, to: view.state.doc.length, insert: body },
    annotations: fromStore.of(true),
  });
}

/**
 * An edit queue that signs in at the note's save logbook (`noteSaves`):
 * every push moves the note's version on, and the queue counts as one of
 * the note's writers until it has stored everything, so a read of the note
 * (reopening it, an export) waits for the text still on its way.
 */
export class NoteTextQueue extends EditQueue {
  constructor(
    private readonly noteId: string,
    send: (edits: TextEdit[]) => Promise<unknown>,
    onError: (e: unknown) => void,
  ) {
    super(send, onError);
    noteSaves.join(noteId, this);
  }

  override push(edits: TextEdit[]): void {
    if (edits.length === 0) return;
    noteSaves.pushed(this.noteId);
    super.push(edits);
  }

  /** Something is queued or on its way to the store (the logbook's word). */
  get pending(): boolean {
    return !this.idle;
  }

  /** The editor is closing: what was typed last still goes out, and the
   * queue leaves the logbook once it is stored or refused. */
  release(): void {
    noteSaves.leave(this.noteId, this);
  }
}

/**
 * The queue that sends the editor's edits to note `noteId`, each batch on
 * the version in `base` (updated with the version each save returns). A
 * failed save is marked in the note's logbook (`noteSaves.refuse`), so a
 * manuscript keeping a version of this chapter waits until the person
 * acknowledges it, even once this editor is closed; then it calls
 * `onFail`, which should read the note again.
 */
export function textQueue(
  noteId: string,
  save: (base: string, edits: TextEdit[]) => Promise<{ note: NoteSummary; version: string }>,
  base: MutableRefObject<string>,
  onSaved: (note: NoteSummary) => void,
  onFail: (e: unknown) => void,
): NoteTextQueue {
  return new NoteTextQueue(
    noteId,
    async (edits) => {
      const r = await save(base.current, edits);
      base.current = r.version;
      onSaved(r.note);
    },
    (e) => {
      noteSaves.refuse(noteId);
      onFail(e);
    },
  );
}

/**
 * After a refused save: the editor locks at once, the note is read again
 * and shown as the vault keeps it, and only then does the editor unlock.
 * While locked nothing typed can go out on a text the vault never reached,
 * and no newer typing can be replaced by this older read. A read that
 * fails keeps the editor locked (`stuck`) until `recover` is tried again.
 *
 * Analogy: a cashier whose till came up short closes the lane, recounts,
 * and reopens only once the count matches; if the recount fails, the lane
 * stays closed with a sign saying "count again".
 *
 * `onShown` runs once the stored text is on screen (what was drawn on the
 * old one, such as the comments' highlights, is to be placed again).
 * `recovering()` says, at once and without waiting for a render, whether
 * the screen's text is still waiting to be replaced: offsets read in it
 * then name words the vault never saw.
 */
export function useTextRecovery(
  read: () => Promise<StoredText>,
  view: MutableRefObject<EditorView | null>,
  base: MutableRefObject<string>,
  lock: MutableRefObject<Compartment>,
  onError: (e: unknown) => void,
  onShown?: () => void,
) {
  const [state, setState] = useState<"reading" | "stuck" | null>(null);
  const pending = useRef(false);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  // The newest `read`, `onError` and `onShown`, so the queue built once
  // per note uses them.
  const latest = useRef({ read, onError, onShown });
  latest.current = { read, onError, onShown };
  const recover = useCallback(() => {
    view.current?.dispatch({ effects: lock.current.reconfigure(lockable(true)) });
    pending.current = true;
    setState("reading");
    latest.current.read().then(
      (content) => {
        const v = view.current;
        if (!alive.current || !v) return;
        base.current = content.version;
        showStored(v, content.body);
        pending.current = false;
        setState(null);
        latest.current.onShown?.();
      },
      (e) => {
        if (!alive.current) return;
        latest.current.onError(e);
        setState("stuck");
      },
    );
  }, [view, base, lock]);
  const recovering = useCallback(() => pending.current, []);
  return { locked: state !== null, stuck: state === "stuck", recover, recovering };
}

/**
 * Another device changed the note: once our own edits are stored, read the
 * merged text and apply only the difference, so the cursor and the undo
 * history of untouched text survive. If the person typed meanwhile, try
 * again a moment later. Gives `behind`, true while the newest read failed
 * (the text on screen may be older than the vault's), and `retry`, which
 * reads once more the same way, as when the person asks to read the note
 * again. `onRead` runs after a read that shows what it read, so the editor
 * can take off the error a failed read put on screen.
 */
export function useRemoteText(
  remoteVersion: number,
  read: () => Promise<StoredText>,
  view: MutableRefObject<EditorView | null>,
  queue: MutableRefObject<EditQueue | null>,
  base: MutableRefObject<string>,
  onError: (e: unknown) => void,
  key: string,
  onRead?: () => void,
) {
  // The newest `read`, `onError` and `onRead`, so an attempt already
  // waiting uses them without starting the effect again on every render.
  const readRef = useRef(read);
  readRef.current = read;
  const errorRef = useRef(onError);
  errorRef.current = onError;
  const readDoneRef = useRef(onRead);
  readDoneRef.current = onRead;
  // How many times the person asked to read again, and whether the newest
  // read failed. A retry runs the same queue-aware read as a sync does.
  const [retries, setRetries] = useState(0);
  const [behind, setBehind] = useState(false);
  useEffect(() => {
    if (remoteVersion === 0 && retries === 0) return;
    let cancelled = false;
    let timer: number | undefined;
    // Tries again for as long as the person types or composes; the
    // cleanup below stops it when the note changes or the editor closes.
    const later = () => {
      timer = window.setTimeout(() => void attempt(), REMOTE_RETRY);
    };
    const attempt = async () => {
      if (cancelled) return;
      const v = view.current;
      const q = queue.current;
      // Still opening, typing, or composing an accented letter: wait.
      if (!v || !q || !q.idle || v.composing) {
        later();
        return;
      }
      const before = v.state.doc.toString();
      // A save stored while the read was on its way moved the base on: the
      // read's version is then older, and edits sent on it would fork from
      // text already replaced, even when the text came back the same.
      const baseBefore = base.current;
      try {
        const content = await readRef.current();
        const now = view.current;
        if (cancelled || !now) return;
        if (!q.idle || now.composing || base.current !== baseBefore || now.state.doc.toString() !== before) {
          later();
          return;
        }
        base.current = content.version;
        // Each change where it is, the words in between kept, so what is
        // pinned to them (a comment being written) stays on them.
        const changes = remoteChanges(before, content.body);
        if (changes.length > 0) {
          now.dispatch({
            changes,
            annotations: [fromStore.of(true), Transaction.addToHistory.of(false)],
          });
        }
        setBehind(false);
        readDoneRef.current?.();
      } catch (e) {
        if (cancelled) return;
        setBehind(true);
        errorRef.current(e);
      }
    };
    void attempt();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [key, remoteVersion, view, queue, base, retries]);
  const retry = useCallback(() => setRetries((n) => n + 1), []);
  return { behind, retry };
}
