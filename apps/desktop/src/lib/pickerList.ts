// What the pickers that add notes to a keyed note share (the matrix's
// article picker, the manuscript's note picker): the props they take, and
// the list they read afresh at each opening, with the words typed to
// filter it.
//
// Analogy: the clerk who fetches a fresh drawer of cards each time you sit
// down at the counter, and wipes the slip with your search words clean.
import { useEffect, useRef, useState } from "react";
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
 * back late is dropped. */
export function usePickerList<T>(open: boolean, load: () => Promise<T[]>, reset: () => void) {
  const alive = useAlive();
  const [items, setItems] = useState<T[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  // Read through a ref: callers pass new functions at every render, and
  // only an opening should read the list again.
  const latest = useRef({ load, reset });
  latest.current = { load, reset };

  useEffect(() => {
    if (!open) return;
    let current = true;
    setItems(null);
    setError(null);
    setFilter("");
    latest.current.reset();
    latest.current.load().then(
      (all) => current && alive.current && setItems(all),
      (e: unknown) => current && alive.current && setError(errorText(e)),
    );
    return () => {
      current = false;
    };
  }, [open, alive]);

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
