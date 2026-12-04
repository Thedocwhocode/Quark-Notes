// Whether a component is still on screen, for the replies that come back
// after it may have closed.
import { useEffect, useRef, type MutableRefObject } from "react";

/** False once the component is gone, so a reply that comes after it was
 * closed changes nothing and reports nothing. */
export function useAlive(): MutableRefObject<boolean> {
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  return alive;
}
