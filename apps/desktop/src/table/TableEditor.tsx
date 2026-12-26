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
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Button, Icon, IconButton, Popover, Tooltip } from "../ui";
import { NoteLoading } from "../components/NoteLoading";
import { useApi } from "../lib/context";
import { newId } from "../lib/newId";
import { noteSaves } from "../lib/noteSaves";
import { useOrderedView, type KeyedEditorProps } from "../lib/useOrderedView";
import { getLocale, useT } from "../i18n";
import { NoteShareButtons } from "../components/ShareButton";
import { KeyedNotices } from "../components/KeyedNotices";
import type { CellValue, ColumnType, TableColumn, TableOp, TableRow, TableView } from "../lib/types";
import {
  MAX_COLUMNS,
  MAX_NAME,
  MAX_ROWS,
  MAX_TITLE,
  applyOp,
  cellDraft,
  cellText,
  filterRows,
  parseCell,
  parseOptions,
  sortRows,
  type SortBy,
} from "./model";
import { TitleField } from "../components/TitleField";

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

/** Whether a saved batch changed a column's type or options: the vault keeps
 * values that change hid from this view, so the table is read again. */
const typeOrOptionsChanged = (ops: TableOp[]) =>
  ops.some((o) => o.op === "setColumn" && (o.type !== undefined || o.options !== undefined));

/** The table of note `noteId`. Another device's change comes in when `remoteVersion`
 * goes up; `readOnly` shows it without letting anything change. */
export function TableEditor({
  noteId,
  onSummary,
  remoteVersion = 0,
  readOnly = false,
  onShare,
  onPlayground,
}: KeyedEditorProps) {
  const api = useApi();
  const { t } = useT();
  const locale = getLocale();
  const read = useCallback((id: string) => api.tableRead(id), [api]);
  const apply = useCallback((id: string, ops: TableOp[]) => api.tableApply(id, ops), [api]);
  const { view, error, setError, write, reload, stale } = useOrderedView<TableView, TableOp>({
    noteId,
    read,
    apply,
    applyOp,
    onSummary,
    remoteVersion,
    reloadAfter: typeOrOptionsChanged,
  });
  const [sort, setSort] = useState<SortBy | null>(null);
  const [query, setQuery] = useState("");
  const [shown, setShown] = useState(PAGE);
  const [editing, setEditing] = useState<{ row: string; col: string } | null>(null);
  const [menu, setMenu] = useState<{ col: string; el: HTMLElement } | null>(null);
  // The table and its write permission as of the last drawing: a cell field
  // taken off the screen reads them to tell whether its cell can still be
  // written (see `CellField`). Set while drawing, before the fields of a
  // vanished row or of a table turned read-only are taken off.
  const live = useRef<{ view: TableView | null; readOnly: boolean }>({ view: null, readOnly });
  live.current = { view, readOnly };
  // The row just added, scrolled into view once it is drawn, then forgotten.
  const reveal = useRef<string | null>(null);
  const tableRef = useRef<HTMLTableElement>(null);
  // The filled row whose delete button was pressed once: it goes on the second press.
  const [removing, setRemoving] = useState<string | null>(null);

  const rows = useMemo(() => {
    if (!view) return [];
    return sortRows(filterRows(view.rows, view.columns, query, locale), view.columns, sort, locale);
  }, [view, query, sort, locale]);

  // A cell to focus once it is drawn as a button or a check box again.
  const focusCell = useRef<{ row: string; col: string } | null>(null);
  const [focusAsked, setFocusAsked] = useState(0);
  useLayoutEffect(() => {
    const to = focusCell.current;
    focusCell.current = null;
    if (!to) return;
    const cells = tableRef.current?.querySelectorAll<HTMLElement>("td[data-col]") ?? [];
    const td = Array.from(cells).find((e) => e.dataset.col === to.col && e.closest("tr")?.dataset.row === to.row);
    td?.querySelector<HTMLElement>("button, input")?.focus();
  }, [focusAsked]);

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
    return <NoteLoading error={error} label={t("table:loading")} />;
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

  /** Moves the typing from cell (`row`, `col`) to the next one, or to the one
   * before when `back`: Tab goes along the row and on to the next row shown. A
   * check box takes the focus, since it is ticked and not typed in. Past the
   * first or the last cell shown, the focus rests on the cell just left. */
  const step = (row: string, col: string, back: boolean) => {
    const cells = rows.slice(0, shown).flatMap((r) => columns.map((c) => ({ row: r.id, col: c })));
    const at = cells.findIndex((c) => c.row === row && c.col.id === col);
    const next = at < 0 ? undefined : cells[at + (back ? -1 : 1)];
    if (next && next.col.type !== "check") {
      setEditing({ row: next.row, col: next.col.id });
      return;
    }
    setEditing(null);
    focusCell.current = next ? { row: next.row, col: next.col.id } : { row, col };
    setFocusAsked((n) => n + 1);
  };
  const removeRow = (r: TableRow) => {
    // An empty row goes at once; one with something in it asks again, as a
    // column does, because nothing brings its cells back.
    if (Object.keys(r.cells).length > 0 && removing !== r.id) {
      setRemoving(r.id);
      return;
    }
    setRemoving(null);
    write([{ op: "removeRow", id: r.id }]);
  };

  return (
    <div className="qn-table-editor">
      <div className="qn-table-bar">
        <TitleField
          className="qn-table-title"
          value={view.title}
          readOnly={readOnly}
          maxLength={MAX_TITLE}
          placeholder={t("table:title_placeholder")}
          label={t("table:title_label")}
          onCommit={(title) => write([{ op: "setTitle", title }])}
        />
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
        <NoteShareButtons onShare={onShare} onPlayground={onPlayground} />
      </div>
      <KeyedNotices error={error} onClose={() => setError(null)}  stale={stale} onReload={() => void reload()} />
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
                      onStep={(back) => step(r.id, c.id, back)}
                      onBad={(text) => {
                        noteSaves.lost(noteId);
                        setError(t("table:bad_value", { text, type: t(`table:type_${c.type}`) }));
                      }}
                      onCommit={(value) => write([{ op: "setCell", row: r.id, col: c.id, value }])}
                      writable={() => cellWritable(live.current, r.id, c.id)}
                    />
                  ))}
                  {!readOnly && (
                    <td className="qn-table-tools" onBlur={() => setRemoving(null)}>
                      {/* The same button both times, so the focus stays on it; the text
                          beside it asks, and is read aloud as it shows up. */}
                      <IconButton size="small" icon="delete" label={t("table:remove_row")} onClick={() => removeRow(r)} />
                      {removing === r.id && (
                        <span role="status" className="qn-table-confirm">
                          {t("table:remove_row_confirm")}
                        </span>
                      )}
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

/** One cell: its value as it reads, and, once clicked, a field fit for its column's
 * type. A check box toggles at once. */
function Cell({
  col,
  row,
  locale,
  readOnly,
  editing,
  onEdit,
  onStep,
  onBad,
  onCommit,
  writable,
}: {
  col: TableColumn;
  row: TableRow;
  locale: string;
  readOnly: boolean;
  editing: boolean;
  onEdit: (on: boolean) => void;
  /** Goes on to the next cell (Tab), or `back` to the one before (Shift+Tab). */
  onStep: (back: boolean) => void;
  /** Says that `text` does not fit the column. */
  onBad: (text: string) => void;
  onCommit: (value: CellValue | null) => void;
  /** Whether this cell can still be written, as the table now stands. */
  writable: () => boolean;
}) {
  const { t } = useT();
  const value = row.cells[col.id];
  const label = t("table:cell_label", { col: col.name || t("table:untitled_column") });
  if (col.type === "check") {
    return (
      <td className="qn-table-check" data-col={col.id}>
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
      <td className={col.type === "number" ? "qn-table-num" : undefined} data-col={col.id}>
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
        locale={locale}
        writable={writable}
        onStep={onStep}
        onDone={(text, stay, wroteIn) => {
          if (text === null) {
            onEdit(false);
            return true;
          }
          const parsed = parseCell(col, text, wroteIn);
          if (parsed === undefined) {
            onBad(text);
            // Enter and Tab keep the field open to try again; leaving it drops the edit.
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

/** Whether cell (`row`, `col`) can be written in `table` as last drawn: the
 * table is writable and still has that row and that column. */
function cellWritable(table: { view: TableView | null; readOnly: boolean }, row: string, col: string): boolean {
  const { view, readOnly } = table;
  return !readOnly && !!view && view.rows.some((r) => r.id === row) && view.columns.some((c) => c.id === col);
}

/** The field that edits one cell. `onDone` gets the typed text, or `null` when the
 * edit was dropped (Escape); `stay` asks to keep the field open if the text does not
 * fit. It returns whether the edit ended. `writable` says whether the cell can
 * still be written when the field is taken off the screen. */
function CellField({
  col,
  value,
  label,
  locale,
  writable,
  onStep,
  onDone,
}: {
  col: TableColumn;
  value: CellValue | undefined;
  label: string;
  locale: string;
  writable: () => boolean;
  onStep: (back: boolean) => void;
  /** `wroteIn` is the language the text was started in, which reads its numbers. */
  onDone: (text: string | null, stay: boolean, wroteIn: string) => boolean;
}) {
  const { t } = useT();
  // The app's language may change under an open field: "1.234" would then
  // read as another number, so the field keeps the one it opened in.
  const [wroteIn] = useState(locale);
  const [draft, setDraft] = useState(() => cellDraft(value, wroteIn));
  const done = useRef(false);
  /** Ends the edit once, whichever of Enter, Escape, a choice or leaving comes first. */
  const finish = (text: string | null, stay = false) => {
    if (!done.current) done.current = onDone(text, stay, wroteIn);
  };
  // A field taken off the screen while typing (the note closed, or its
  // sensitive drawer shut) gets no blur in every webview: what was typed is
  // kept as leaving it would. A layout cleanup runs before the table's
  // writer lets go, so the change still joins its queue. Unchanged text
  // sends nothing (React's dev check mounts the field twice). A field taken
  // off because its row or column went (another device's change) or the
  // note turned read-only drops the text: Rust would refuse the change, and
  // the refusal would stay on the table with nothing to clear it.
  const typed = useRef({ draft, finish, writable });
  typed.current = { draft, finish, writable };
  const initial = useRef(draft);
  useLayoutEffect(
    () => () => {
      const { draft: now, finish: end, writable: can } = typed.current;
      if (col.type !== "select" && now !== initial.current && can()) end(now);
    },
    [col.type],
  );
  const keys = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key === "Enter") {
      e.preventDefault();
      finish(draft, true);
    }
    if (e.key === "Escape") finish(null);
    // In a date, Tab goes from the day to the month and the year.
    if (e.key === "Tab" && col.type !== "date" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      // Typing goes on in the next cell, never on the row's delete button.
      e.preventDefault();
      // A list saves when a choice is made: here there is nothing to send.
      finish(col.type === "select" ? null : draft, true);
      if (done.current) onStep(e.shiftKey);
    }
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
      className={col.type === "date" && !draft ? "qn-native-empty" : undefined}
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
