// Closing the vault when it sits unused (phase 20, deliverable 8). The
// count lives in Rust, beside the keys: this only tells it, now and then,
// that the person is doing something here, and follows Rust to the unlock
// screen when Rust closed the vault. A window that stops telling only
// makes the vault close sooner.
import { useEffect, useRef } from "react";
import type { Api } from "./api";
import { vaultLocks } from "./session";

/** The shortest gap between two reports to Rust. The vault may close this
 * much sooner than the wait chosen, never later. */
export const TOUCH_EVERY_MS = 15_000;

/** What counts as using the window: typing, clicking, moving the pointer,
 * scrolling, touching the screen. */
const ACTIVITY = ["keydown", "pointerdown", "pointermove", "wheel", "touchstart"] as const;

/** Reports the person's activity in this window to Rust, at most every
 * {@link TOUCH_EVERY_MS}, and calls `onClosed` once Rust closed the vault
 * for being unused. */
export function useIdleLock(api: Api, onClosed: () => void): void {
  const closed = useRef(onClosed);
  useEffect(() => {
    closed.current = onClosed;
  }, [onClosed]);

  useEffect(() => {
    let last = -Infinity;
    const touch = () => {
      const now = Date.now();
      if (now - last < TOUCH_EVERY_MS) return;
      last = now;
      // A report that fails only lets the vault close sooner.
      api.vaultTouch().catch(() => {});
    };
    for (const name of ACTIVITY) window.addEventListener(name, touch, { capture: true, passive: true });
    let off: (() => void) | null = null;
    let gone = false;
    api
      .onVaultClosed(() => {
        // Work started before the close drops its result, as after a lock by hand.
        vaultLocks.mark();
        closed.current();
      })
      .then(
        (unsubscribe) => {
          if (gone) unsubscribe();
          else off = unsubscribe;
        },
        () => {},
      );
    return () => {
      gone = true;
      for (const name of ACTIVITY) window.removeEventListener(name, touch, { capture: true });
      off?.();
    };
  }, [api]);
}
