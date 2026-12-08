// The table note's rules on the screen side (phase 11, deliverable 1):
// fresh ids, a change shown at once the way the vault will keep it, what a
// typed value means in each column type, how a cell reads, and the sort
// and filter, which only change what is shown, never what is stored.
//
// The vault checks every change again (crates/qn-core/src/table.rs); these
// rules only spare a round trip and keep what is shown in step with it.
import type { CellValue, ColumnType, TableColumn, TableOp, TableRow, TableView } from "../lib/types";

/** Limits the vault keeps (same values as in table.rs). */
export const MAX_COLUMNS = 50;
export const MAX_ROWS = 10_000;
export const MAX_TITLE = 200;
export const MAX_NAME = 80;
const MAX_TEXT = 5_000;
const MAX_OPTIONS = 50;

const ID_CHARS = "abcdefghijklmnopqrstuvwxyz0123456789";

/** A fresh id for a column or row: 12 lowercase letters and digits, the
 * only characters the vault takes in an id. */
export function newId(): string {
  const bytes = new Uint8Array(12);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) => ID_CHARS[b % ID_CHARS.length]).join("");
}

/** `list` with `item` placed after the entry whose id is `after` (first when absent). */
function placed<T extends { id: string }>(list: T[], item: T, after?: string): T[] {
  const rest = list.filter((x) => x.id !== item.id);
  const at = after === undefined ? 0 : rest.findIndex((x) => x.id === after) + 1;
  return [...rest.slice(0, at), item, ...rest.slice(at)];
}

/** A value read as a column of type `type` with `options`, the way the vault
 * reads a cell after a type or options change; `undefined` when it does not
 * fit, as a select value that is not one of the options. */
export function coerce(type: ColumnType, options: string[], v: CellValue): CellValue | undefined {
  switch (type) {
    case "text":
      return typeof v === "number" ? String(v) : typeof v === "string" && v !== "" ? v : undefined;
    case "select":
      return typeof v === "string" && options.includes(v) ? v : undefined;
    case "number": {
      const n = typeof v === "number" ? v : typeof v === "string" ? Number(v.trim()) : NaN;
      return typeof v !== "boolean" && v !== "" && Number.isFinite(n) ? n : undefined;
    }
    case "date":
      return typeof v === "string" && isIsoDate(v.trim()) ? v.trim() : undefined;
    case "check":
      return v === true ? true : undefined;
  }
}

/** Each row with `f` applied to its cells. */
function withCells(rows: TableRow[], f: (cells: Record<string, CellValue>) => void): TableRow[] {
  return rows.map((r) => {
    const cells = { ...r.cells };
    f(cells);
    return { ...r, cells };
  });
}

/** The table after `op`, as the vault will keep it. A type or options change
 * reads the cells already shown as the new column; the editor reloads
 * afterwards, since the vault keeps values this view no longer has. */
export function applyOp(v: TableView, op: TableOp): TableView {
  switch (op.op) {
    case "setTitle":
      return { ...v, title: op.title };
    case "addColumn":
      return { ...v, columns: placed(v.columns, { id: op.id, name: op.name, type: op.type, options: [] }, op.after) };
    case "setColumn": {
      const columns = v.columns.map((c) =>
        c.id !== op.id
          ? c
          : { ...c, name: op.name ?? c.name, type: op.type ?? c.type, options: op.options ?? c.options },
      );
      const col = columns.find((c) => c.id === op.id);
      const rows =
        !col || (op.type === undefined && op.options === undefined)
          ? v.rows
          : withCells(v.rows, (cells) => {
              const old = cells[op.id];
              if (old === undefined) return;
              const now = coerce(col.type, col.options, old);
              if (now === undefined) delete cells[op.id];
              else cells[op.id] = now;
            });
      return { ...v, columns, rows };
    }
    case "moveColumn": {
      const c = v.columns.find((x) => x.id === op.id);
      return c ? { ...v, columns: placed(v.columns, c, op.after) } : v;
    }
    case "removeColumn":
      return {
        ...v,
        columns: v.columns.filter((c) => c.id !== op.id),
        rows: withCells(v.rows, (cells) => delete cells[op.id]),
      };
    case "addRow":
      return { ...v, rows: placed(v.rows, { id: op.id, cells: {} }, op.after) };
    case "moveRow": {
      const r = v.rows.find((x) => x.id === op.id);
      return r ? { ...v, rows: placed(v.rows, r, op.after) } : v;
    }
    case "removeRow":
      return { ...v, rows: v.rows.filter((r) => r.id !== op.id) };
    case "setCell":
      return {
        ...v,
        rows: v.rows.map((r) => {
          if (r.id !== op.row) return r;
          const cells = { ...r.cells };
          // An unticked box is no value, as the vault keeps it.
          if (op.value === null || op.value === false) delete cells[op.col];
          else cells[op.col] = op.value;
          return { ...r, cells };
        }),
      };
  }
}

/** Whether `s` is a real calendar day written `YYYY-MM-DD`. */
export function isIsoDate(s: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(s)) return false;
  const d = new Date(`${s}T00:00:00Z`);
  return !Number.isNaN(d.getTime()) && d.toISOString().slice(0, 10) === s;
}

/** What a typed text means in a column of type `type`: the value to store
 * (`null` clears the cell), or `undefined` when it does not fit. A number
 * may use a decimal comma ("3,5"). Check columns take no typing. */
export function parseCell(col: TableColumn, text: string): CellValue | null | undefined {
  const s = col.type === "text" ? text : text.trim();
  if (s === "") return null;
  switch (col.type) {
    case "text":
      // Counted by character, as the vault counts.
      return Array.from(s).length <= MAX_TEXT ? s : undefined;
    case "number": {
      const n = Number(/^-?\d+,\d+$/.test(s) ? s.replace(",", ".") : s);
      return Number.isFinite(n) ? n : undefined;
    }
    case "date":
      return isIsoDate(s) ? s : undefined;
    case "select":
      return col.options.includes(s) ? s : undefined;
    case "check":
      return undefined;
  }
}

/** How many significant digits the shortest form that reads back as `n` has (1 to 21). */
function significantDigits(n: number): number {
  if (!Number.isFinite(n)) return 1;
  // `toExponential()` with no argument gives just enough digits to read back as `n`.
  const digits = Math.abs(n).toExponential().split("e")[0].replace(".", "").length;
  return Math.min(21, Math.max(1, digits));
}

/** How a cell reads, in the person's language. Ticked boxes are drawn, not written. */
export function cellText(col: TableColumn, v: CellValue | undefined, locale: string): string {
  if (v === undefined || typeof v === "boolean") return "";
  // As many significant digits as the shortest exact form of the number has (up to
  // 17 for a double), so 0.1234567 is not cut to 0.123 and 0.1 does not grow tails.
  if (col.type === "number" && typeof v === "number") {
    return new Intl.NumberFormat(locale, { maximumSignificantDigits: significantDigits(v) }).format(v);
  }
  if (col.type === "date" && typeof v === "string" && isIsoDate(v)) {
    return new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeZone: "UTC" }).format(new Date(`${v}T00:00:00Z`));
  }
  return String(v);
}

/** How to sort: by one column, up or down. */
export interface SortBy {
  col: string;
  down: boolean;
}

/** Rows sorted by a column, empty cells always last. Text sorts the way the
 * person's language does ("a10" after "a9"), dates and numbers by value, and
 * ticked boxes before empty ones. The sort is stable, so equal rows keep
 * their order in the table. */
export function sortRows(rows: TableRow[], columns: TableColumn[], by: SortBy | null, locale: string): TableRow[] {
  const col = by && columns.find((c) => c.id === by.col);
  if (!by || !col) return rows;
  const collator = new Intl.Collator(locale, { numeric: true, sensitivity: "base" });
  const compare = (a: CellValue, b: CellValue): number =>
    typeof a === "number" && typeof b === "number" ? a - b : collator.compare(String(a), String(b));
  return [...rows].sort((ra, rb) => {
    const a = ra.cells[col.id];
    const b = rb.cells[col.id];
    if (a === undefined || b === undefined) return a === b ? 0 : a === undefined ? 1 : -1;
    const c = compare(a, b);
    return by.down ? -c : c;
  });
}

/** Lowercase and without accents, so "acao" finds "Ação". */
function folded(s: string): string {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** The rows with a cell that holds `query`, as the cell reads (accents and
 * case aside). An empty query keeps every row. */
export function filterRows(rows: TableRow[], columns: TableColumn[], query: string, locale: string): TableRow[] {
  const q = folded(query.trim());
  if (q === "") return rows;
  return rows.filter((r) =>
    columns.some((c) => {
      const v = r.cells[c.id];
      return v !== undefined && folded(cellText(c, v, locale) || String(v)).includes(q);
    }),
  );
}

/** The options of a select column from what the person typed, one per line
 * or separated by commas: trimmed, blanks and repeats dropped, each cut to
 * the longest the vault takes, at most `MAX_OPTIONS`. */
export function parseOptions(text: string): string[] {
  const out: string[] = [];
  for (const raw of text.split(/[\n,]/)) {
    // Cut by character, as the vault counts, so no emoji is split in half.
    const o = Array.from(raw.trim()).slice(0, MAX_NAME).join("");
    if (o !== "" && !out.includes(o)) out.push(o);
  }
  return out.slice(0, MAX_OPTIONS);
}
