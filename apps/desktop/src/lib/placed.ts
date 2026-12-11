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
