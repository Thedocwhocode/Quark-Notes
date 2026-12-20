// The drawer of sensitive notes (phase 20, deliverable 8b). Rust keeps the
// drawer: it opens with the vault password, stays open for a few minutes
// of use and refuses the text of a guarded note while closed. This hook
// only mirrors whether it is open, so the window can show the password
// box in place of a guarded note instead of a refusal.
import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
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

/** Whether the drawer is open, for the panels deep in the window that keep
 * words of guarded notes read while it was open (the review cards, the
 * passages that link to a note): they drop them when it closes. */
export const SensitiveOpenContext = createContext(false);

/** The drawer's state as the window last learned it. */
export function useSensitiveOpen(): boolean {
  return useContext(SensitiveOpenContext);
}

/** Opens the drawer with the vault password, for a panel deep in the
 * window that asks for it in place (an export that would leave sensitive
 * articles out, phase 20, 8b2b); null where no drawer is set up. */
export const SensitiveUnlockContext = createContext<((password: string) => Promise<void>) | null>(null);

/** The drawer's password check, or null where there is none. */
export function useSensitiveUnlock(): ((password: string) => Promise<void>) | null {
  return useContext(SensitiveUnlockContext);
}

/** Follows the drawer of sensitive notes: asks Rust once on mount, listens
 * for Rust's notice that it closed by itself, and tracks unlocks and locks
 * made here. */
export function useSensitiveGate(api: Api): SensitiveGate {
  const [open, setOpen] = useState(false);
  // Numbers each fact learned (an answer from Rust, an unlock, a lock, a
  // notice): an answer that left before a newer fact changes nothing.
  const facts = useRef(0);
  // The window may close the drawer's screen while Rust still checks the
  // password; nothing is set once it is gone.
  const alive = useAlive();

  useEffect(() => {
    let gone = false;
    let off: (() => void) | null = null;
    /** Asks Rust whether the drawer is open; the answer counts only if
     * nothing newer was learned while it was on its way. A failed question
     * leaves it as it is (`failed`) or shows it closed. */
    const ask = (failed: () => void) => {
      const mine = facts.current;
      api.sensitiveStatus().then(
        (now) => {
          if (!gone && mine === facts.current) setOpen(now);
        },
        () => {
          if (!gone && mine === facts.current) failed();
        },
      );
    };
    // Not knowing at the start keeps it closed: the password box asks.
    ask(() => {});
    api
      .onSensitiveClosed(() => {
        // The notice may be late: a password typed just after the drawer ran
        // out opened it again. So Rust is asked first and has the last word,
        // and the drawer is shown closed only once Rust says so (or cannot
        // say): closing on the notice alone would shut the PDF reader and
        // the other views of a drawer the person has just opened. A newer
        // fact here still wins over Rust's answer.
        facts.current += 1;
        ask(() => setOpen(false));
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
      facts.current += 1;
      if (alive.current) setOpen(true);
    },
    [api, alive],
  );

  const lock = useCallback(async () => {
    // Rust closes first, the window right after: what reacts to the close
    // (a search sent again, a conversation read again) then finds Rust
    // closed, and gets nothing a guarded note gave. Like locking the door
    // before turning to leave, not after. A lock that failed on its way may
    // have closed nothing: the window then shows what Rust says (closed when
    // it cannot say), so it never looks closed while Rust is still open,
    // which would send a search again that gets what a guarded note gave.
    // A newer fact (the password typed again meanwhile) is not undone by
    // this one.
    facts.current += 1;
    const mine = facts.current;
    try {
      await api.sensitiveLock();
    } catch (e) {
      const now = await api.sensitiveStatus().catch(() => false);
      if (alive.current && mine === facts.current) setOpen(now);
      throw e;
    }
    if (alive.current && mine === facts.current) setOpen(false);
  }, [api, alive]);

  const refused = useCallback(() => {
    facts.current += 1;
    setOpen(false);
  }, []);

  return { open, unlock, lock, refused };
}
