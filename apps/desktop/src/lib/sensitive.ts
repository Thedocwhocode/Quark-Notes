// The drawer of sensitive notes (phase 20, deliverable 8b). Rust keeps the
// drawer: it opens with the vault password, stays open for a few minutes
// of use and refuses the text of a guarded note while closed. This hook
// only mirrors whether it is open, so the window can show the password
// box in place of a guarded note instead of a refusal.
import { useCallback, useEffect, useRef, useState } from "react";
import type { Api } from "./api";
import { useAlive } from "./alive";
import { isAppMessage } from "../i18n";
import type { Folder } from "./types";

/** The message Rust answers with when a guarded note is asked for while
 * the drawer is closed. */
const SENSITIVE_LOCKED = "sensitive_locked";

/** Whether an error from Rust is the closed drawer's refusal. */
export function isSensitiveLocked(e: unknown): boolean {
  return isAppMessage(e) && e.code === SENSITIVE_LOCKED;
}

/** The folders whose notes ask for the password: the ones marked, and
 * every folder below one, at any depth. Read from the folder list as it
 * stands now, so a note shown from an older list is still covered by a
 * mark made since. A folder whose parent is missing from the list (or a
 * loop of parents) counts only by its own mark. */
export function guardedFolderIds(folders: Folder[]): Set<string> {
  const byId = new Map(folders.map((f) => [f.id, f]));
  const known = new Map<string, boolean>();
  const guarded = (start: Folder): boolean => {
    // Climbs to the first answer already known, a mark, or the top, then
    // writes the answer down for every folder it passed.
    const path = new Set<string>();
    let f: Folder | undefined = start;
    let answer = false;
    while (f) {
      const seen = known.get(f.id);
      if (seen !== undefined) {
        answer = seen;
        break;
      }
      if (f.sensitive) {
        answer = true;
        break;
      }
      if (path.has(f.id)) break;
      path.add(f.id);
      f = f.parent_id ? byId.get(f.parent_id) : undefined;
    }
    for (const id of path) known.set(id, answer);
    return answer;
  };
  const out = new Set<string>();
  for (const f of folders) if (guarded(f)) out.add(f.id);
  return out;
}

export interface SensitiveGate {
  /** Whether the guarded notes may be shown now, as last learned. */
  open: boolean;
  /** Opens the drawer with the vault password; rejects with Rust's error. */
  unlock: (password: string) => Promise<void>;
  /** Closes the drawer now. */
  lock: () => Promise<void>;
  /** Marks the drawer closed after Rust refused a guarded note, so the
   * window catches up with a close it missed. */
  refused: () => void;
}

/** Follows the drawer of sensitive notes: asks Rust once on mount, listens
 * for Rust's notice that it closed by itself, and tracks unlocks and locks
 * made here. */
export function useSensitiveGate(api: Api): SensitiveGate {
  const [open, setOpen] = useState(false);
  // The answer to the first question may come after an unlock or a close
  // made here; a later fact wins over it.
  const learned = useRef(false);
  // The window may close the drawer's screen while Rust still checks the
  // password; nothing is set once it is gone.
  const alive = useAlive();

  useEffect(() => {
    let gone = false;
    let off: (() => void) | null = null;
    api.sensitiveStatus().then(
      (now) => {
        if (!gone && !learned.current) setOpen(now);
      },
      // Not knowing keeps it closed: the password box asks again.
      () => {},
    );
    api
      .onSensitiveClosed(() => {
        learned.current = true;
        setOpen(false);
      })
      .then(
        (unsubscribe) => {
          if (gone) unsubscribe();
          else off = unsubscribe;
        },
        // Without the notice a close is still learned from the next refusal.
        () => {},
      );
    return () => {
      gone = true;
      off?.();
    };
  }, [api]);

  const unlock = useCallback(
    async (password: string) => {
      await api.sensitiveUnlock(password);
      learned.current = true;
      if (alive.current) setOpen(true);
    },
    [api, alive],
  );

  const lock = useCallback(async () => {
    // Shown closed at once: a lock that fails in Rust closes nothing there,
    // and the next guarded read still asks for the password.
    learned.current = true;
    setOpen(false);
    await api.sensitiveLock();
  }, [api]);

  const refused = useCallback(() => {
    learned.current = true;
    setOpen(false);
  }, []);

  return { open, unlock, lock, refused };
}
