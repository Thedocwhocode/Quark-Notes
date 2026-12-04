// A stamp for work that finishes later: take one before an await, and ask
// it afterwards whether anything it watches changed in between. The work's
// result is applied only when nothing did, so an older result never undoes
// what the person chose since.
import { useCallback, useEffect, useRef } from "react";

/** `stamp()` now; `stamp()()` later is `true` while none of `watched` changed. */
export function useStamp(...watched: unknown[]): () => () => boolean {
  const changes = useRef(0);
  const first = useRef(true);
  useEffect(() => {
    if (first.current) first.current = false;
    else changes.current += 1;
    // The values watched are the dependencies, whatever they are.
  // oxlint-disable-next-line react-hooks/exhaustive-deps -- the values watched are the dependencies, whatever they are
  }, watched);
  return useCallback(() => {
    const at = changes.current;
    return () => changes.current === at;
  }, []);
}
