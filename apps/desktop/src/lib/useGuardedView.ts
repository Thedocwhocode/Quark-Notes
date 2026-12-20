// An ordered view of a note that names sensitive articles (the matrix, the
// screening; phase 20, deliverable 8b2b): read as the drawer of sensitive
// notes stands, held back on screen the moment the drawer closes, and read
// again from the vault each time the drawer opens or closes.
//
// Analogy: a clerk who turns the private files face down the moment the
// door opens, then fetches a fresh copy of the register.
import { useCallback, useEffect, useRef } from "react";
import { useSensitiveOpen } from "./sensitive";
import { useOrderedView, type OrderedViewOptions } from "./useOrderedView";

export interface GuardedViewOptions<V, Op> extends Omit<OrderedViewOptions<V, Op>, "read"> {
  /** Reads the note; `shut` asks for the view a closed drawer shows. */
  read: (noteId: string, shut: boolean) => Promise<V>;
  /** The view a closed drawer shows, made from one read open. */
  held: (view: V) => V;
}

/** [`useOrderedView`] for a note with sensitive articles in it, and whether
 * the drawer is open. The drawer is read at the moment of asking, so a
 * read that leaves after a close asks for the closed view. */
export function useGuardedView<V, Op>({ read, held, ...rest }: GuardedViewOptions<V, Op>) {
  const drawer = useSensitiveOpen();
  const drawerForReads = useRef(drawer);
  drawerForReads.current = drawer;
  const readNow = useCallback((id: string) => read(id, !drawerForReads.current), [read]);
  const ordered = useOrderedView<V, Op>({ ...rest, read: readNow });
  const { view: stored, reload } = ordered;
  // The vault's closed answer comes with the read the change starts.
  const drawerWas = useRef(drawer);
  useEffect(() => {
    if (drawerWas.current === drawer) return;
    drawerWas.current = drawer;
    void reload();
  }, [drawer, reload]);
  return { ...ordered, view: stored && !drawer ? held(stored) : stored, drawer };
}
