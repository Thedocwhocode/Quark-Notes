// A reading of the vault that only shows its newest answer: when a filter,
// a note or the vault changes, a new reading starts, and an older one that
// arrives late is dropped instead of covering the newer answer.
//
// Analogy: the latest edition of a newspaper. A copy of yesterday's paper
// delivered late goes in the bin, not on top of today's.
import { useCallback, useRef } from "react";
import { errorText } from "./api";

/** Gives `track`, which starts a reading: it hands the answer of `reading`
 * to `done`, or its error as text to `failed`, only if no newer reading
 * started meanwhile. `track` keeps its identity between renders. */
export function useLatestRead() {
  const reads = useRef(0);
  return useCallback(<T,>(reading: Promise<T>, done: (value: T) => void, failed: (error: string) => void) => {
    const read = ++reads.current;
    return reading.then(
      (value) => {
        if (read === reads.current) done(value);
      },
      (e: unknown) => {
        if (read === reads.current) failed(errorText(e));
      },
    );
  }, []);
}
