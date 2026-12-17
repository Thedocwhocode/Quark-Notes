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

/** How often the window asks Rust whether the vault is still open, while it
 * cannot listen for Rust's notice of the close. */
export const RETRY_MS = 10_000;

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
      // The steady clock: a change of the wall clock neither holds back
      // nor speeds up the next report.
      const now = performance.now();
      if (now - last < TOUCH_EVERY_MS) return;
      last = now;
      // A report that fails only lets the vault close sooner.
      api.vaultTouch().catch(() => {});
    };
    for (const name of ACTIVITY) window.addEventListener(name, touch, { capture: true, passive: true });
    let off: (() => void) | null = null;
    let gone = false;
    let followed = false;
    let retry: ReturnType<typeof setInterval> | null = null;
    // Follows Rust to the unlock screen once, whichever way the close is learned.
    const follow = () => {
      if (gone || followed) return;
      followed = true;
      // Work started before the close drops its result, as after a lock by hand.
      vaultLocks.mark();
      closed.current();
    };
    const stopRetry = () => {
      if (retry !== null) clearInterval(retry);
      retry = null;
    };
    // Listens for Rust's notice of the close; true once listening.
    // A second listener that comes through (a retry overlapping a slow one)
    // is dropped at once, so one close is followed once.
    let asking = false;
    const listen = () => {
      asking = true;
      return api.onVaultClosed(follow).then(
        (unsubscribe) => {
          asking = false;
          if (gone || off) unsubscribe();
          else off = unsubscribe;
          return true;
        },
        () => {
          asking = false;
          return false;
        },
      );
    };
    void listen().then((ok) => {
      if (ok || gone) return;
      // Without the notice the window would stay on the open vault after Rust
      // closed it. Until listening works, ask Rust now and then whether the
      // vault is still open, and try listening again.
      retry = setInterval(() => {
        if (followed) return stopRetry();
        api.vaultStatus().then(
          (status) => {
            if (status !== "unlocked") follow();
          },
          () => {},
        );
        if (asking) return;
        void listen().then((now) => {
          if (now) stopRetry();
        });
      }, RETRY_MS);
    });
    return () => {
      gone = true;
      stopRetry();
      for (const name of ACTIVITY) window.removeEventListener(name, touch, { capture: true });
      off?.();
    };
  }, [api]);
}
