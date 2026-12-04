// The state of a model on this computer (the assistant's, the voice's), as
// the windows that manage it show it: read again every second while the
// window is open, and after each button that changes it (download, use,
// remove). A failed button press stays until a later press works; a failed
// status read clears as soon as one works.
import { useCallback, useEffect, useRef, useState } from "react";
import { errorText } from "./api";

/** What [`usePolledStatus`] keeps (see there). */
export interface PolledStatus<S> {
  status: S | null;
  /** Why the last status read failed, until one works. */
  statusError: string | null;
  /** Why the last button press failed, until one works. */
  actionError: string | null;
  /** Sets or clears why a button press failed (the same function on every render). */
  setActionError: (error: string | null) => void;
  /** Reads the status again now. */
  refresh: () => void;
  /** Runs a button's call, then reads the status again (or keeps why it failed). */
  act: (p: Promise<void>) => Promise<void>;
}

/**
 * Reads a status with `read` every second while `open`. Only the newest
 * read may update it; an older one that answers late would show a state
 * that has already passed.
 */
export function usePolledStatus<S>(open: boolean, read: () => Promise<S>): PolledStatus<S> {
  const [status, setStatus] = useState<S | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const reader = useRef(read);
  reader.current = read;

  const latest = useRef(0);
  const refresh = useCallback(() => {
    const request = ++latest.current;
    reader.current().then(
      (st) => {
        if (request !== latest.current) return;
        setStatus(st);
        setStatusError(null);
      },
      (e) => {
        if (request === latest.current) setStatusError(errorText(e));
      },
    );
  }, []);

  useEffect(() => {
    if (!open) return;
    refresh();
    const timer = setInterval(refresh, 1000);
    return () => clearInterval(timer);
  }, [open, refresh]);

  const act = (p: Promise<void>) =>
    p.then(
      () => {
        setActionError(null);
        refresh();
      },
      (e) => setActionError(errorText(e)),
    );

  return { status, statusError, actionError, setActionError, refresh, act };
}
