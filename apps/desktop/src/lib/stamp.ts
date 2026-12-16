// A stamp for work that finishes later: take one before an await, and ask
// it afterwards whether anything it watches changed in between. The work's
// result is applied only when nothing did, so an older result never undoes
// what the person chose since. A change of state reaches the stamp only
// once React has drawn it, so whoever sets a watched value also calls
// `moved()` at that moment: work that finishes before the drawing then
// already sees the stamp as old, like a ticket torn the moment the line
// moves rather than when the board is repainted.
import { useCallback, useEffect, useRef } from "react";

/**
 * `[stamp, moved]`: `stamp()` now; `stamp()()` later is `true` while none
 * of `watched` changed and `moved()` was not called.
 */
export function useStamp(...watched: unknown[]): [() => () => boolean, () => void] {
  const changes = useRef(0);
  const first = useRef(true);
  useEffect(() => {
    if (first.current) first.current = false;
    else changes.current += 1;
    // The values watched are the dependencies, whatever they are.
  // oxlint-disable-next-line react-hooks/exhaustive-deps -- the values watched are the dependencies, whatever they are
  }, watched);
  const stamp = useCallback(() => {
    const at = changes.current;
    return () => changes.current === at;
  }, []);
  const moved = useCallback(() => {
    changes.current += 1;
  }, []);
  return [stamp, moved];
}
