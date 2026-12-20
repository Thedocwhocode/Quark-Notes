// The extraction matrix's rules on the screen side (phase 16, deliverable
// 2): a change shown at once the way the vault will keep it, the moves of
// variables and rows, and the cleaning the vault does to a cell's words, so
// what the screen shows is what the vault stores.
//
// The vault checks every change again (crates/qn-core/src/matrix.rs);
// these rules only spare a round trip. What the vault alone knows (an
// article's title and year, the page a reading found under the person's
// entry) comes back by reading the matrix again after the changes that
// need it (`needsReload`).
//
// Analogy: the reading table of a systematic review. These functions are
// the assistant who slides cards into the pigeonholes in order; the
// committee (the vault) checks each card again before filing it.
import type { MatrixCell, MatrixColumn, MatrixOp, MatrixRow, MatrixView } from "../lib/types";
import { placed, shifted } from "../lib/placed";
import { reshaped } from "../lib/grid";

/** Limits the vault keeps (same values as in matrix.rs and summary.rs). */
export const MAX_COLUMNS = 40;
export const MAX_ROWS = 2000;
export const MAX_TITLE = 200;
export const MAX_NAME = 80;
export const MAX_ASK = 300;
export const MAX_CELL = 2000;
export const MAX_QUOTE = 400;
export const MAX_PAGE = 10_000;

/** `s` as the vault keeps it: each line's runs of spaces made one, blank
 * lines dropped, the lines kept, and the whole cut at `max` characters
 * (counted as the vault counts them, by code point). */
export function clip(s: string, max: number): string {
  const lines = s
    .split(/\r\n|\r|\n/)
    .map((l) => l.split(/\s+/u).filter(Boolean).join(" "))
    .filter((l) => l.length > 0);
  return Array.from(lines.join("\n")).slice(0, max).join("");
}

/** A page as typed, or `null` when it is not a whole number from 1 to
 * {@link MAX_PAGE}. An empty field is `undefined`: no page. */
export function readPage(s: string): number | null | undefined {
  const t = s.trim();
  if (t === "") return undefined;
  if (!/^\d{1,5}$/.test(t)) return null;
  const n = Number(t);
  return n >= 1 && n <= MAX_PAGE ? n : null;
}

/** A row for article note `note` before the vault has named the article. */
function newRow(id: string, note: string): MatrixRow {
  return { id, note, article: { title: "", key: "", year: null, doi: "", missing: false, guarded: false, held: false }, cells: {} };
}

/** Row `r` with the cell of variable `col` set to `cell` (removed when `null`). */
function withCell(r: MatrixRow, col: string, cell: MatrixCell | null): MatrixRow {
  const cells = { ...r.cells };
  if (cell) cells[col] = cell;
  else delete cells[col];
  return { ...r, cells };
}

/** The matrix after one change, as the vault will keep it. */
export function applyOp(v: MatrixView, op: MatrixOp): MatrixView {
  const editRow = (id: string, change: (r: MatrixRow) => MatrixRow) => ({
    ...v,
    rows: v.rows.map((r) => (r.id === id ? change(r) : r)),
  });
  switch (op.op) {
    case "setTitle":
      return { ...v, title: op.title };
    case "addColumn": {
      const col: MatrixColumn = { id: op.id, name: op.name, ask: op.ask ?? "" };
      return { ...v, columns: placed(v.columns, col, op.after) };
    }
    case "setColumn":
      return {
        ...v,
        columns: v.columns.map((c) =>
          c.id === op.id ? { ...c, name: op.name ?? c.name, ask: op.ask ?? c.ask } : c,
        ),
      };
    case "addRow":
      return { ...v, rows: placed(v.rows, newRow(op.id, op.note), op.after) };
    case "moveColumn":
    case "removeColumn":
    case "moveRow":
    case "removeRow":
      return reshaped(v, op);
    case "setCell":
      return editRow(op.row, (r) => {
        const had = r.cells[op.col]?.has_reading ?? false;
        const page = op.text && op.page ? op.page : null;
        const cell: MatrixCell = {
          text: op.text,
          page,
          quote: page ? (op.quote ?? "") : "",
          by_person: true,
          has_reading: had,
        };
        return withCell(r, op.col, cell);
      });
    case "resetCell":
      return editRow(op.row, (r) => withCell(r, op.col, null));
  }
}

/** Whether the vault must be read again after `ops`: a new row's article
 * is named there, and a reading under the person's entry (its page, or
 * the reading itself once the entry goes) only shows from there. */
export function needsReload(ops: MatrixOp[]): boolean {
  return ops.some(
    (op) => op.op === "addRow" || op.op === "resetCell" || (op.op === "setCell" && op.text !== "" && !op.page),
  );
}

/** The change that moves variable `id` one place left (`by` -1) or right
 * (`by` 1); `null` at either end. */
export function shiftColumn(v: MatrixView, id: string, by: -1 | 1): MatrixOp | null {
  const to = shifted(v.columns, id, by);
  return to && { op: "moveColumn", id, after: to.after };
}

/** The change that moves row `id` one place up (`by` -1) or down (`by`
 * 1); `null` at either end. */
export function shiftRow(v: MatrixView, id: string, by: -1 | 1): MatrixOp | null {
  const to = shifted(v.rows, id, by);
  return to && { op: "moveRow", id, after: to.after };
}

/** One row per article note in `notes`, in that order, after the last
 * row; each gets a fresh id from `newId`. Articles the matrix already has
 * are skipped, and no more are added than {@link MAX_ROWS} allows. */
export function addRows(v: MatrixView, notes: string[], newId: () => string): MatrixOp[] {
  const have = new Set(v.rows.map((r) => r.note));
  let after = v.rows.at(-1)?.id;
  const ops: MatrixOp[] = [];
  for (const note of notes) {
    if (have.has(note) || v.rows.length + ops.length >= MAX_ROWS) continue;
    have.add(note);
    const id = newId();
    ops.push(after === undefined ? { op: "addRow", id, note } : { op: "addRow", id, note, after });
    after = id;
  }
  return ops;
}

/** The matrix as a closed drawer shows it (phase 20, 8b2b): each row of a
 * sensitive article keeps its place but none of its record or cells, and
 * reads as held. For the moment between the drawer closing and the vault's
 * own answer for a closed drawer, which then names the row by its note's
 * title: what the screen showed of the record goes at once. `all`: every
 * row is held, for a view read open, which may miss a mark made since. */
export function heldView(v: MatrixView, all = false): MatrixView {
  const hold = (r: MatrixView["rows"][number]) => (all || r.article.guarded) && !r.article.held;
  if (!v.rows.some(hold)) return v;
  return {
    ...v,
    rows: v.rows.map((r) =>
      hold(r)
        ? { ...r, cells: {}, article: { ...r.article, title: "", key: "", year: null, doi: "", held: true } }
        : r,
    ),
  };
}
