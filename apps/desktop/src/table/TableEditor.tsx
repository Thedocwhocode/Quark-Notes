// The table note's editor (phase 11, deliverable 1): a title, typed
// columns (text, number, date, select, check box) and rows, saved cell by
// cell in the vault (crates/qn-core/src/table.rs).
//
// Each change shows at once and goes to the vault in order through an
// ordered writer; a change the vault refuses brings the table back as the
// vault has it. Sorting and filtering only change what is shown, never what
// is stored, so they never reach another device. Long tables show 200 rows
// at a time, so a table of thousands of rows still opens quickly.
//
// Analogy: a spreadsheet on paper index cards. Editing a cell rewrites one
// card; sorting or filtering only shuffles the cards in your hands, not in
// the drawer.
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Alert, Button, Icon, IconButton, Popover, Progress, Tooltip } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { OrderedWriter } from "../lib/orderedWriter";
import { getLocale, useT } from "../i18n";
import { PlaygroundButton, ShareButton } from "../components/ShareButton";
import type { CellValue, ColumnType, NoteSummary, TableColumn, TableOp, TableRow, TableView } from "../lib/types";
import {
  MAX_COLUMNS,
  MAX_NAME,
  MAX_ROWS,
  MAX_TITLE,
  applyOp,
  cellText,
  filterRows,
  newId,
  parseCell,
  parseOptions,
  sortRows,
  type SortBy,
} from "./model";

/** Rows shown at a time; "show more" adds as many again. */
const PAGE = 200;

const TYPES: ColumnType[] = ["text", "number", "date", "select", "check"];

/** The icon that marks each column type in its header. */
const TYPE_ICON = {
  text: "text_fields",
  number: "function",
  date: "today",
  select: "format_list_bulleted",
  check: "check_circle",
} as const;

/** The table of note `noteId`. Another device's change comes in when `remoteVersion`
 * goes up; `readOnly` shows it without letting anything change. */
export function TableEditor({
  noteId,
  onSummary,
  remoteVersion = 0,
  readOnly = false,
  onShare,
  onPlayground,
}: {
  noteId: string;
  onSummary: (n: NoteSummary) => void;
  remoteVersion?: number;
  readOnly?: boolean;
  onShare?: () => void;
  onPlayground?: () => void;
}) {
  const api = useApi();
  const { t } = useT();
  const locale = getLocale();
  const [view, setView] = useState<TableView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [sort, setSort] = useState<SortBy | null>(null);
  const [query, setQuery] = useState("");
  const [shown, setShown] = useState(PAGE);
  const [editing, setEditing] = useState<{ row: string; col: string } | null>(null);
  const [menu, setMenu] = useState<{ col: string; el: HTMLElement } | null>(null);
  const writer = useRef<OrderedWriter<TableOp> | null>(null);
  const alive = useRef(true);
  // The row just added, scrolled into view once it is drawn, then forgotten.
  const reveal = useRef<string | null>(null);
  const tableRef = useRef<HTMLTableElement>(null);

  // Reads the table from the vault once every change made here is stored;
  // a change made while it was read sends it back for another read, so an
  // older table is never shown over a newer one.
  const load = useCallback(async () => {
    try {
      // Repeats until a read lands with no change made during it; each pass
      // first waits for the queued changes, so it ends once typing pauses.
      for (;;) {
        const w = writer.current;
        await w?.flush();
        const before = w?.version;
        const table = await api.tableRead(noteId);
        if (!alive.current) return;
        if (!w || (!w.pending && w.version === before)) {
          setView(table);
          return;
        }
      }
    } catch (e) {
      if (alive.current) setError(errorText(e));
    }
  }, [api, noteId]);

  useEffect(() => {
    alive.current = true;
    writer.current = new OrderedWriter<TableOp>(
      async (ops) => {
        onSummary(await api.tableApply(noteId, ops));
        // The vault keeps values a type or options change hid from this view.
        if (ops.some((o) => o.op === "setColumn" && (o.type !== undefined || o.options !== undefined))) void load();
      },
      (e) => {
        setError(errorText(e));
        void load();
      },
    );
    void load();
    return () => {
      alive.current = false;
    };
  }, [api, noteId, onSummary, load]);

  useEffect(() => {
    if (remoteVersion > 0) void load();
  }, [remoteVersion, load]);

  /** Shows `ops` at once and queues them for the vault, in order. */
  const write = useCallback((ops: TableOp[]) => {
    if (ops.length === 0) return;
    setError(null);
    setView((v) => (v ? ops.reduce(applyOp, v) : v));
    writer.current?.push(ops);
  }, []);

  const rows = useMemo(() => {
    if (!view) return [];
    return sortRows(filterRows(view.rows, view.columns, query, locale), view.columns, sort, locale);
  }, [view, query, sort, locale]);

  useEffect(() => {
    // Once the new row is drawn, bring it into sight, even at the end of a long table.
    const id = reveal.current;
    if (!id) return;
    const drawn = tableRef.current?.querySelectorAll<HTMLElement>("tr[data-row]") ?? [];
    const tr = Array.from(drawn).find((e) => e.dataset.row === id);
    if (!tr) return;
    reveal.current = null;
    tr.scrollIntoView?.({ block: "nearest" });
  }, [view, shown]);

  if (!view) {
    return error ? (
      <Alert severity="error" style={{ margin: 16 }}>
        {error}
      </Alert>
    ) : (
      <Progress kind="circular" size={24} aria-label={t("table:loading")} style={{ margin: "auto" }} />
    );
  }

  const { columns } = view;
  const lastColumn = columns.at(-1)?.id;
  const lastRow = view.rows.at(-1)?.id;
  const menuColumn = menu ? columns.find((c) => c.id === menu.col) : undefined;

  const addColumn = () =>
    write([{ op: "addColumn", id: newId(), name: t("table:new_column"), type: "text", after: lastColumn }]);
  const addRow = () => {
    // A new row at the table's end, clear of any filter, so it can be filled in.
    // It is also brought into the shown page, which may have been cut short.
    setQuery("");
    setShown((s) => Math.max(s, view.rows.length + 1));
    const id = newId();
    reveal.current = id;
    write([{ op: "addRow", id, after: lastRow }]);
  };

  return (
    <div className="qn-table-editor">
      <div className="qn-table-bar">
        <TitleField title={view.title} readOnly={readOnly} onCommit={(title) => write([{ op: "setTitle", title }])} />
        <label className="qn-table-filter">
          <Icon name="search" size={18} />
          <input
            type="search"
            value={query}
            placeholder={t("table:filter")}
            aria-label={t("table:filter")}
            onChange={(e) => {
              setQuery(e.target.value);
              setShown(PAGE);
            }}
          />
        </label>
        {onPlayground && <PlaygroundButton onClick={onPlayground} />}
        {onShare && <ShareButton onClick={onShare} />}
      </div>
      {error && (
        <Alert severity="error" onClose={() => setError(null)}>
          {error}
        </Alert>
      )}
      {columns.length === 0 ? (
        <div className="qn-table-empty">
          <p className="qn-text">{t("table:empty")}</p>
          {!readOnly && (
            <Button onClick={addColumn} icon="add">
              {t("table:add_column")}
            </Button>
          )}
        </div>
      ) : (
        <div className="qn-table-scroll">
          <table ref={tableRef} className="qn-table" aria-label={view.title || t("table:untitled")}>
            <thead>
              <tr>
                {columns.map((c) => (
                  <th key={c.id} scope="col" aria-sort={sort?.col === c.id ? (sort.down ? "descending" : "ascending") : undefined}>
                    <button
                      type="button"
                      className="qn-table-head"
                      aria-label={t("table:column_menu", { name: c.name || t("table:untitled_column") })}
                      onClick={(e) => setMenu({ col: c.id, el: e.currentTarget })}
                    >
                      <Icon name={TYPE_ICON[c.type]} size={16} />
                      <span>{c.name || t("table:untitled_column")}</span>
                      {sort?.col === c.id && <Icon name={sort.down ? "arrow_downward" : "arrow_upward"} size={14} />}
                    </button>
                  </th>
                ))}
                {!readOnly && (
                  <th className="qn-table-tools">
                    <Tooltip title={t("table:add_column")}>
                      <IconButton
                        size="small"
                        icon="add"
                        label={t("table:add_column")}
                        disabled={columns.length >= MAX_COLUMNS}
                        onClick={addColumn}
                      />
                    </Tooltip>
                  </th>
                )}
              </tr>
            </thead>
            <tbody>
              {rows.slice(0, shown).map((r) => (
                <tr key={r.id} data-row={r.id}>
                  {columns.map((c) => (
                    <Cell
                      key={c.id}
                      col={c}
                      row={r}
                      locale={locale}
                      readOnly={readOnly}
                      editing={editing?.row === r.id && editing.col === c.id}
                      onEdit={(on) => setEditing(on ? { row: r.id, col: c.id } : null)}
                      onBad={() => setError(t("table:bad_value", { type: t(`table:type_${c.type}`) }))}
                      onCommit={(value) => write([{ op: "setCell", row: r.id, col: c.id, value }])}
                    />
                  ))}
                  {!readOnly && (
                    <td className="qn-table-tools">
                      <IconButton
                        size="small"
                        icon="delete"
                        label={t("table:remove_row")}
                        onClick={() => write([{ op: "removeRow", id: r.id }])}
                      />
                    </td>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
          {rows.length === 0 && view.rows.length > 0 && <p className="qn-table-note">{t("table:no_match")}</p>}
          {rows.length > shown && (
            <Button variant="text" onClick={() => setShown((s) => s + PAGE)}>
              {t("table:show_more", { count: Math.min(PAGE, rows.length - shown) })}
            </Button>
          )}
          <div className="qn-table-foot">
            {!readOnly && (
              <Button variant="text" icon="add" onClick={addRow} disabled={view.rows.length >= MAX_ROWS}>
                {t("table:add_row")}
              </Button>
            )}
            <span className="qn-table-note">{t("table:count", { count: view.rows.length })}</span>
          </div>
        </div>
      )}
      {menu && menuColumn && (
        <ColumnMenu
          anchor={menu.el}
          column={menuColumn}
          columns={columns}
          sort={sort}
          readOnly={readOnly}
          onSort={(down) => setSort(down === null ? null : { col: menuColumn.id, down })}
          onWrite={write}
          onClose={() => setMenu(null)}
        />
      )}
    </div>
  );
}

/** The table's title, saved when the field loses focus or Enter is pressed. */
function TitleField({ title, readOnly, onCommit }: { title: string; readOnly: boolean; onCommit: (title: string) => void }) {
  const { t } = useT();
  const [draft, setDraft] = useState(title);
  const focused = useRef(false);
  // Set by Escape just before the field loses focus, so that blur keeps
  // nothing of what was typed.
  const cancelled = useRef(false);
  // Another device's new title shows unless the person is typing one.
  useEffect(() => {
    if (!focused.current) setDraft(title);
  }, [title]);
  const commit = () => {
    focused.current = false;
    if (cancelled.current) {
      cancelled.current = false;
      return;
    }
    if (draft !== title) onCommit(draft);
  };
  return (
    <input
      className="qn-table-title"
      value={draft}
      readOnly={readOnly}
      maxLength={MAX_TITLE}
      placeholder={t("table:title_placeholder")}
      aria-label={t("table:title_label")}
      onFocus={() => (focused.current = true)}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
        if (e.key === "Escape") {
          setDraft(title);
          cancelled.current = true;
          e.currentTarget.blur();
        }
      }}
    />
  );
}

/** One cell: its value as it reads, and, once clicked, a field fit for its column's
 * type. A check box toggles at once. */
function Cell({
  col,
  row,
  locale,
  readOnly,
  editing,
  onEdit,
  onBad,
  onCommit,
}: {
  col: TableColumn;
  row: TableRow;
  locale: string;
  readOnly: boolean;
  editing: boolean;
  onEdit: (on: boolean) => void;
  onBad: () => void;
  onCommit: (value: CellValue | null) => void;
}) {
  const { t } = useT();
  const value = row.cells[col.id];
  const label = t("table:cell_label", { col: col.name || t("table:untitled_column") });
  if (col.type === "check") {
    return (
      <td className="qn-table-check">
        <input
          type="checkbox"
          checked={value === true}
          disabled={readOnly}
          aria-label={label}
          onChange={(e) => onCommit(e.target.checked)}
        />
      </td>
    );
  }
  if (!editing || readOnly) {
    const text = cellText(col, value, locale);
    return (
      <td className={col.type === "number" ? "qn-table-num" : undefined}>
        {readOnly ? (
          text
        ) : (
          <button type="button" className="qn-table-cell" aria-label={`${label}: ${text}`} onClick={() => onEdit(true)}>
            {text}
          </button>
        )}
      </td>
    );
  }
  return (
    <td className="qn-table-editing">
      <CellField
        col={col}
        value={value}
        label={label}
        onDone={(text, stay) => {
          if (text === null) {
            onEdit(false);
            return true;
          }
          const parsed = parseCell(col, text);
          if (parsed === undefined) {
            onBad();
            // Enter keeps the field open to try again; leaving it drops the edit.
            if (!stay) onEdit(false);
            return !stay;
          }
          onEdit(false);
          if (parsed !== (value ?? null)) onCommit(parsed);
          return true;
        }}
      />
    </td>
  );
}

/** The field that edits one cell. `onDone` gets the typed text, or `null` when the
 * edit was dropped (Escape); `stay` asks to keep the field open if the text does not
 * fit. It returns whether the edit ended. */
function CellField({
  col,
  value,
  label,
  onDone,
}: {
  col: TableColumn;
  value: CellValue | undefined;
  label: string;
  onDone: (text: string | null, stay: boolean) => boolean;
}) {
  const { t } = useT();
  const [draft, setDraft] = useState(value === undefined ? "" : String(value));
  const done = useRef(false);
  /** Ends the edit once, whichever of Enter, Escape, a choice or leaving comes first. */
  const finish = (text: string | null, stay = false) => {
    if (!done.current) done.current = onDone(text, stay);
  };
  const keys = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key === "Enter") {
      e.preventDefault();
      finish(draft, true);
    }
    if (e.key === "Escape") finish(null);
  };
  if (col.type === "select") {
    return (
      <select
        autoFocus
        aria-label={label}
        value={draft}
        onChange={(e) => finish(e.target.value)}
        onBlur={() => finish(null)}
        onKeyDown={keys}
      >
        <option value="">{t("table:none")}</option>
        {col.options.map((o) => (
          <option key={o} value={o}>
            {o}
          </option>
        ))}
      </select>
    );
  }
  return (
    <input
      autoFocus
      aria-label={label}
      type={col.type === "date" ? "date" : "text"}
      inputMode={col.type === "number" ? "decimal" : undefined}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => finish(draft)}
      onKeyDown={keys}
    />
  );
}

/** A column's menu: its name, type and options, sorting by it, moving it, and
 * removing it for good (after a second click). */
function ColumnMenu({
  anchor,
  column,
  columns,
  sort,
  readOnly,
  onSort,
  onWrite,
  onClose,
}: {
  anchor: HTMLElement;
  column: TableColumn;
  columns: TableColumn[];
  sort: SortBy | null;
  readOnly: boolean;
  onSort: (down: boolean | null) => void;
  onWrite: (ops: TableOp[]) => void;
  onClose: () => void;
}) {
  const { t } = useT();
  const [name, setName] = useState(column.name);
  const [options, setOptions] = useState(column.options.join("\n"));
  // Only fields the person typed in are saved: another device may rename
  // the column or change its options while the menu is open, and an
  // untouched field must not write the old value back over that.
  const [touched, setTouched] = useState({ name: false, options: false });
  // An untouched field shows the column as it is now, so a change from another
  // device appears in the open menu instead of an old copy the person could edit.
  const nameShown = touched.name ? name : column.name;
  const optionsShown = touched.options ? options : column.options.join("\n");
  const [confirm, setConfirm] = useState(false);
  const at = columns.findIndex((c) => c.id === column.id);
  const sorted = sort?.col === column.id;

  /** Saves the name and options as typed, if they changed, then closes. */
  const close = () => {
    const ops: TableOp[] = [];
    if (!readOnly && touched.name && name !== column.name) ops.push({ op: "setColumn", id: column.id, name });
    const opts = parseOptions(options);
    if (!readOnly && touched.options && column.type === "select" && opts.join("\n") !== column.options.join("\n")) {
      ops.push({ op: "setColumn", id: column.id, options: opts });
    }
    onWrite(ops);
    onClose();
  };
  const move = (after: string | undefined) => {
    onWrite([{ op: "moveColumn", id: column.id, after }]);
  };

  return (
    <Popover anchor={anchor} open onClose={close} aria-label={t("table:column_menu", { name: column.name })} width={300}>
      <div className="qn-table-menu">
        {!readOnly && (
          <>
            <label>
              {t("table:name")}
              <input value={nameShown} maxLength={MAX_NAME} onChange={(e) => {
                  setName(e.target.value);
                  setTouched((t0) => ({ ...t0, name: true }));
                }}
                data-autofocus />
            </label>
            <label>
              {t("table:type")}
              <select
                value={column.type}
                onChange={(e) => onWrite([{ op: "setColumn", id: column.id, type: e.target.value as ColumnType }])}
              >
                {TYPES.map((ty) => (
                  <option key={ty} value={ty}>
                    {t(`table:type_${ty}`)}
                  </option>
                ))}
              </select>
            </label>
            {column.type === "select" && (
              <label>
                {t("table:options")}
                <textarea
                  rows={4}
                  value={optionsShown}
                  onChange={(e) => {
                    setOptions(e.target.value);
                    setTouched((t0) => ({ ...t0, options: true }));
                  }}
                />
              </label>
            )}
          </>
        )}
        <div className="qn-table-menu-row">
          <Button variant="text" icon="arrow_upward" onClick={() => onSort(sorted && !sort.down ? null : false)}>
            {sorted && !sort.down ? t("table:unsort") : t("table:sort_up")}
          </Button>
          <Button variant="text" icon="arrow_downward" onClick={() => onSort(sorted && sort.down ? null : true)}>
            {sorted && sort.down ? t("table:unsort") : t("table:sort_down")}
          </Button>
        </div>
        {!readOnly && (
          <div className="qn-table-menu-row">
            <IconButton
              size="small"
              icon="chevron_left"
              label={t("table:move_left")}
              disabled={at <= 0}
              onClick={() => move(at >= 2 ? columns[at - 2].id : undefined)}
            />
            <IconButton
              size="small"
              icon="chevron_right"
              label={t("table:move_right")}
              disabled={at >= columns.length - 1}
              onClick={() => move(columns[at + 1]?.id)}
            />
            <span style={{ flex: 1 }} />
            <Button
              variant="text"
              tone="error"
              icon="delete"
              onClick={() => {
                if (!confirm) {
                  setConfirm(true);
                  return;
                }
                onWrite([{ op: "removeColumn", id: column.id }]);
                onClose();
              }}
            >
              {confirm ? t("table:remove_column_confirm") : t("table:remove_column")}
            </Button>
          </div>
        )}
      </div>
    </Popover>
  );
}
