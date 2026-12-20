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
  /** The view a closed drawer shows, made from one read open. `all`: the
   * view was read with the drawer open, so a mark made since (which only
   * the vault knows) may be missing from it; everything that could be
   * sensitive is held then, until the vault's own closed answer lands. */
  held: (view: V, all: boolean) => V;
}

/** Marks a view read while the drawer was closed: the vault held its
 * sensitive parts back itself, as they stood. Object spreads keep it, so a
 * change applied on screen to such a view keeps it too. */
const READ_SHUT = Symbol("readShut");

/** Whether `view` came from a read made with the drawer closed. */
function readShut(view: unknown): boolean {
  return typeof view === "object" && view !== null && (view as Record<symbol, unknown>)[READ_SHUT] === true;
}

/** [`useOrderedView`] for a note with sensitive articles in it, and whether
 * the drawer is open. The drawer is read at the moment of asking, so a
 * read that leaves after a close asks for the closed view. */
export function useGuardedView<V, Op>({ read, held, ...rest }: GuardedViewOptions<V, Op>) {
  const drawer = useSensitiveOpen();
  const drawerForReads = useRef(drawer);
  drawerForReads.current = drawer;
  const readNow = useCallback(
    async (id: string) => {
      const shut = !drawerForReads.current;
      const view = await read(id, shut);
      // A shallow copy, so a view object the read hands out twice is never
      // marked in place under the screen's feet.
      return typeof view === "object" && view !== null ? { ...view, [READ_SHUT]: shut } : view;
    },
    [read],
  );
  const ordered = useOrderedView<V, Op>({ ...rest, read: readNow });
  const { view: stored, reload } = ordered;
  // The vault's closed answer comes with the read the change starts.
  const drawerWas = useRef(drawer);
  useEffect(() => {
    if (drawerWas.current === drawer) return;
    drawerWas.current = drawer;
    void reload();
  }, [drawer, reload]);
  // A view read open may miss a mark made since, here or on another device
  // (it does not change the note, so nothing reads it again): while the
  // drawer is closed it is held whole until the closed read replaces it.
  return { ...ordered, view: stored && !drawer ? held(stored, !readShut(stored)) : stored, drawer };
}
