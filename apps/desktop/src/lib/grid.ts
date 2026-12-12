// The changes a grid of keyed columns and rows shares, whatever its cells
// hold: the table note and the extraction matrix move and remove their
// columns and rows the same way, so the screen shows them the same way.
//
// Analogy: a spreadsheet's column and row handles. What sits in the cells
// differs from sheet to sheet; dragging or deleting a column works alike.
import { dropped, moved } from "./placed";

/** A grid whose rows keep one cell per column id. */
interface Grid<C extends { id: string }, R extends { id: string; cells: Record<string, unknown> }> {
  columns: C[];
  rows: R[];
}

/** The four changes every grid shares. */
export type GridShapeOp =
  | { op: "moveColumn" | "moveRow"; id: string; after?: string }
  | { op: "removeColumn" | "removeRow"; id: string };

/** Grid `v` after a move or removal, as the vault keeps it: removing a
 * column also takes its cell out of every row. */
export function reshaped<C extends { id: string }, R extends { id: string; cells: Record<string, unknown> }, V extends Grid<C, R>>(
  v: V,
  op: GridShapeOp,
): V {
  switch (op.op) {
    case "moveColumn":
      return { ...v, columns: moved(v.columns, op.id, op.after) };
    case "moveRow":
      return { ...v, rows: moved(v.rows, op.id, op.after) };
    case "removeRow":
      return { ...v, rows: dropped(v.rows, op.id) };
    case "removeColumn":
      return {
        ...v,
        columns: dropped(v.columns, op.id),
        rows: v.rows.map((r) => {
          if (!(op.id in r.cells)) return r;
          const cells = { ...r.cells };
          delete cells[op.id];
          return { ...r, cells };
        }),
      };
  }
}
