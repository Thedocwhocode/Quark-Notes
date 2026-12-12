// Where an item lands when it is placed after another in an ordered list,
// the way the vault orders the items of a keyed note (a table's columns and
// rows, a dashboard's blocks): right after `after`, or first without it.
//
// Analogy: slipping a card into a deck right behind the one you name.

/** `list` with `item` taken out and put back right after `after` (first
 * when absent, or when `after` is not in the list). */
export function placed<T extends { id: string }>(list: T[], item: T, after?: string): T[] {
  const rest = list.filter((x) => x.id !== item.id);
  const at = after === undefined ? 0 : rest.findIndex((x) => x.id === after) + 1;
  return [...rest.slice(0, at), item, ...rest.slice(at)];
}

/** Where item `id` goes to move one place earlier (`by` -1) or later
 * (`by` 1): the `after` to send with its move (undefined for first), or
 * `null` when it is already at that end or not in the list. */
export function shifted<T extends { id: string }>(list: T[], id: string, by: -1 | 1): { after?: string } | null {
  const at = list.findIndex((x) => x.id === id);
  const to = at + by;
  if (at < 0 || to < 0 || to >= list.length) return null;
  const rest = list.filter((x) => x.id !== id);
  return { after: rest[to - 1]?.id };
}

/** `list` with item `id` moved right after `after` (first without it), as
 * a keyed note's move op does; `list` itself when `id` is not in it. */
export function moved<T extends { id: string }>(list: T[], id: string, after?: string): T[] {
  const item = list.find((x) => x.id === id);
  return item ? placed(list, item, after) : list;
}

/** `list` without item `id`, as a keyed note's remove op does. */
export function dropped<T extends { id: string }>(list: T[], id: string): T[] {
  return list.filter((x) => x.id !== id);
}
