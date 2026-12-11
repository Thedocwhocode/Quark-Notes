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
import { useEffect, useRef, type MutableRefObject } from "react";
import { Annotation, EditorState, Transaction } from "@codemirror/state";
import { EditorView, placeholder } from "@codemirror/view";
import { EditQueue, minimalChange } from "./edits";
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
export function showStored(view: EditorView, body: string) {
  view.dispatch({
    changes: { from: 0, to: view.state.doc.length, insert: body },
    annotations: fromStore.of(true),
  });
}

/**
 * The queue that sends the editor's edits to the store, each batch on the
 * version in `base` (updated with the version each save returns). A failed
 * save calls `onFail`, which should read the note again.
 */
export function textQueue(
  save: (base: string, edits: TextEdit[]) => Promise<{ note: NoteSummary; version: string }>,
  base: MutableRefObject<string>,
  onSaved: (note: NoteSummary) => void,
  onFail: (e: unknown) => void,
): EditQueue {
  return new EditQueue(async (edits) => {
    const r = await save(base.current, edits);
    base.current = r.version;
    onSaved(r.note);
  }, onFail);
}

/**
 * Another device changed the note: once our own edits are stored, read the
 * merged text and apply only the difference, so the cursor and the undo
 * history of untouched text survive. If the person typed meanwhile, try
 * again a moment later.
 */
export function useRemoteText(
  remoteVersion: number,
  read: () => Promise<StoredText>,
  view: MutableRefObject<EditorView | null>,
  queue: MutableRefObject<EditQueue | null>,
  base: MutableRefObject<string>,
  onError: (e: unknown) => void,
  key: string,
) {
  // The newest `read` and `onError`, so an attempt already waiting uses
  // them without starting the effect again on every render.
  const readRef = useRef(read);
  readRef.current = read;
  const errorRef = useRef(onError);
  errorRef.current = onError;
  useEffect(() => {
    if (remoteVersion === 0) return;
    let cancelled = false;
    let timer: number | undefined;
    let tries = 0;
    const later = () => {
      // Give up after about a minute; the next remote change tries again.
      if (++tries < 150) timer = window.setTimeout(() => void attempt(), REMOTE_RETRY);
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
      try {
        const content = await readRef.current();
        const now = view.current;
        if (cancelled || !now) return;
        if (!q.idle || now.composing || now.state.doc.toString() !== before) {
          later();
          return;
        }
        base.current = content.version;
        const change = minimalChange(before, content.body);
        if (change) {
          now.dispatch({
            changes: change,
            annotations: [fromStore.of(true), Transaction.addToHistory.of(false)],
          });
        }
      } catch (e) {
        if (!cancelled) errorRef.current(e);
      }
    };
    void attempt();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [key, remoteVersion, view, queue, base]);
}
