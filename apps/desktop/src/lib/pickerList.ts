// What the pickers that add notes to a keyed note share (the matrix's
// article picker, the manuscript's note picker): the props they take, and
// the list they read afresh at each opening, with the words typed to
// filter it.
//
// Analogy: the clerk who fetches a fresh drawer of cards each time you sit
// down at the counter, and wipes the slip with your search words clean.
import { useCallback, useEffect, useRef, useState } from "react";
import { errorText } from "./api";
import { useAlive } from "./alive";

/** A picker of notes: open while `open`. `have` are the notes the keyed
 * note already holds, `room` how many more it takes; `onAdd` gets the
 * notes chosen. */
export type PickerProps = {
  open: boolean;
  have: Set<string>;
  room: number;
  onClose: () => void;
  onAdd: (notes: string[]) => void;
};

/** The list `load` gives, read again each time `open` turns true, with
 * the filter's words and the read's error; `reset` runs at each opening
 * too, for what the picker itself keeps (what is ticked). The picker stays
 * mounted between openings, so a read from an earlier opening that comes
 * back late is dropped. A change of `reloadOn` while open reads the list
 * again without starting over. */
export function usePickerList<T>(open: boolean, load: () => Promise<T[]>, reset: () => void, reloadOn?: unknown) {
  const alive = useAlive();
  const [items, setItems] = useState<T[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  // Read through a ref: callers pass new functions at every render, and
  // only an opening should read the list again.
  const latest = useRef({ load, reset });
  latest.current = { load, reset };

  // Each read takes the next number; only the newest one may set the list.
  // An opening, a reload and a closing all move the number on, so an older
  // read that comes back last (the closed-drawer list after the open one)
  // is dropped instead of overwriting the newer answer.
  const generation = useRef(0);

  // Reads the list as the newest read.
  const read = useCallback(() => {
    const mine = ++generation.current;
    const current = () => mine === generation.current && alive.current;
    return latest.current.load().then(
      (all) => {
        if (!current()) return;
        // A reload that works takes away the failure of the read before it.
        setItems(all);
        setError(null);
      },
      (e: unknown) => current() && setError(errorText(e)),
    );
  }, [alive]);

  useEffect(() => {
    if (!open) return;
    setItems(null);
    setError(null);
    setFilter("");
    latest.current.reset();
    void read();
    return () => {
      // Closed: whatever read is still out belongs to this opening.
      generation.current += 1;
    };
  }, [open, read]);

  // `reloadOn` changed while open (the drawer of sensitive notes, say):
  // the list is read again, keeping what is ticked and the words typed.
  const lastReload = useRef(reloadOn);
  useEffect(() => {
    if (lastReload.current === reloadOn) return;
    lastReload.current = reloadOn;
    if (open) void read();
  }, [open, read, reloadOn]);

  return { items, error, filter, setFilter };
}

/** The ticked notes still to add, in `ticked`'s order: those the keyed
 * note has come to hold meanwhile (another device added them) are left
 * out. `over` is how many must be unticked to fit `room`, which may have
 * shrunk too; the picker adds nothing while it is above 0, rather than
 * let the vault drop the last ones without a word. */
export function stillToAdd(ticked: Iterable<string>, have: Set<string>, room: number): { add: string[]; over: number } {
  const add = [...ticked].filter((id) => !have.has(id));
  return { add, over: Math.max(0, add.length - Math.max(0, room)) };
}
