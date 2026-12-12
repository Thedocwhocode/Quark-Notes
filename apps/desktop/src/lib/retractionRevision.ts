// Which retraction database is in use, as a number that changes whenever it
// changes (a download placed, the file deleted or replaced by another
// window). A reference's card watches it, so its warning appears or goes
// away without reopening the card: like a notice board that rings a bell
// when the recall list is replaced, instead of each shelf checking its own
// copy.
import { useEffect, useRef, useState } from "react";

/** In-memory only: tells the cards in this window at once. */
const bus = new EventTarget();

/** Tells the cards in this window that the database changed. */
export function announceRetractionRevision(revision: number): void {
  bus.dispatchEvent(new CustomEvent<number>("revision", { detail: revision }));
}

/**
 * The database's revision: read with `read` now and every `everyMs` (for a
 * change made by another window), and at once when this window announces
 * one. `null` until the first answer; a failed read keeps the last value.
 */
export function useRetractionRevision(read: () => Promise<{ revision: number }>, everyMs = 5000): number | null {
  const [revision, setRevision] = useState<number | null>(null);
  const reader = useRef(read);
  reader.current = read;
  useEffect(() => {
    let alive = true;
    const look = () => {
      // Through a promise, so a read that throws at once is caught too.
      Promise.resolve()
        .then(() => reader.current())
        .then(
          (st) => alive && setRevision(st.revision),
          () => undefined,
        );
    };
    const heard = (e: Event) => setRevision((e as CustomEvent<number>).detail);
    look();
    const timer = setInterval(look, everyMs);
    bus.addEventListener("revision", heard);
    return () => {
      alive = false;
      clearInterval(timer);
      bus.removeEventListener("revision", heard);
    };
  }, [everyMs]);
  return revision;
}
