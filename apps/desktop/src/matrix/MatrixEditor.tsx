// The extraction matrix's editor (phase 16, deliverable 2): one row per
// article of the library, one column per variable, each cell with what the
// article says and the page and words that back it up. Saved field by
// field in the vault (crates/qn-core/src/matrix.rs), so two devices that
// fill different cells keep both, and exported to CSV or a spreadsheet
// with the headings in the window's language.
//
// A cell the person filled shows as theirs; a cell only a reading filled
// (deliverable 2b, the model) is marked so, and the person can always
// correct it or go back to it. "Não consta" is an answer too: the article
// was read and does not say it. "Preencher pelo modelo", for every
// article or one row, has the model fill the empty cells, each answer
// checked on its page (./useMatrixFill.ts).
//
// Analogy: the reading table of a systematic review. Each article is a row
// of pigeonholes; each slip holds the answer with the photocopied line and
// its page clipped on, so the committee can check any answer at its
// source.
import { useCallback, useEffect, useMemo, useState } from "react";
import { Alert, Button, Dialog, Icon, IconButton, Menu, MenuItem, Progress, Tooltip } from "../ui";
import { NoteLoading } from "../components/NoteLoading";
import { KeyedNotices } from "../components/KeyedNotices";
import { KeyedBar } from "../components/KeyedBar";
import { ExportNotice, exportStored, useOneExport, type ExportResult } from "../components/ExportNotice";
import { useApi } from "../lib/context";
import { newId } from "../lib/newId";
import { type KeyedEditorProps } from "../lib/useOrderedView";
import { useGuardedView } from "../lib/useGuardedView";
import { useT } from "../i18n";
import type { MatrixFormat, MatrixOp, MatrixRow, MatrixView } from "../lib/types";
import { ArticlePicker } from "./ArticlePicker";
import { CellDialog, type OpenCell } from "./CellDialog";
import { ColumnDialog, type ColumnTarget } from "./ColumnDialog";
import { MAX_COLUMNS, MAX_ROWS, MAX_TITLE, addRows, applyOp, heldView, needsReload, shiftColumn, shiftRow } from "./model";
import { fillable, useMatrixFill } from "./useMatrixFill";


/** The matrix of note `noteId`. Another device's change comes in when
 * `remoteVersion` goes up; `readOnly` shows it without letting anything
 * change, though it still exports. `onOpenNote` opens an article's note. */
export function MatrixEditor({
  noteId,
  onSummary,
  remoteVersion = 0,
  readOnly = false,
  onShare,
  onPlayground,
  onOpenNote,
  models = 0,
}: KeyedEditorProps & {
  onOpenNote?: (id: string) => void;
  /** Bumped when a model may have been chosen or removed, so whether one can answer is read again. */
  models?: number;
}) {
  const api = useApi();
  const { t } = useT();
  // With the drawer of sensitive notes closed, the matrix is read as a
  // closed drawer shows it: each sensitive article's row keeps its place,
  // named by its note's title, without its record or cells (phase 20,
  // 8b2b).
  const read = useCallback((id: string, shut: boolean) => api.matrixRead(id, shut), [api]);
  const apply = useCallback((id: string, ops: MatrixOp[]) => api.matrixApply(id, ops), [api]);
  const { view, error, setError, write, flush, refused, discard, reload, stale, drawer } = useGuardedView<MatrixView, MatrixOp>({
    noteId,
    read,
    held: heldView,
    apply,
    applyOp,
    onSummary,
    remoteVersion,
    reloadAfter: needsReload,
  });
  // The variable whose dialog is open ("" for a new one), the cell open,
  // the picker, the export menu and the last export's outcome.
  const [column, setColumn] = useState<string | null>(null);
  // A cell is held by its row and by the article it belongs to, so that it
  // stays open when another device's twin row for the same article takes
  // its row's place (the matrix shows one row per article).
  const [cell, setCell] = useState<{ row: string; note: string; col: string } | null>(null);
  const [picking, setPicking] = useState(false);
  const [exporting, setExporting] = useState<HTMLElement | null>(null);
  const [saved, setSaved] = useState<ExportResult | null>(null);
  // The format of the last export, for writing it again with the sensitive
  // articles once the person says so.
  const [lastFormat, setLastFormat] = useState<MatrixFormat | null>(null);
  const [oneExport, savingNow] = useOneExport();
  // The row whose removal waits for a yes: it has answers, which go with it.
  const [removing, setRemoving] = useState<string | null>(null);

  const have = useMemo(() => new Set(view?.rows.map((r) => r.note)), [view]);
  const articleName = (r: MatrixRow) =>
    r.article.title || (r.article.held ? t("matrix:article_sensitive") : t("matrix:article_untitled"));
  const model = useMatrixFill({ noteId, readOnly, models, flush, reload, onSummary, name: articleName });
  // With the drawer closed, what the fill names of an article guarded then
  // or now stays hidden: a mark set after the fill began (on the note or
  // its folder) counts as soon as the matrix's rows show it. An article
  // no longer in the matrix counts as guarded, since its mark can't be read.
  const guardedNow = (note: string) => {
    const row = view?.rows.find((r) => r.note === note);
    return !row || row.article.guarded || row.article.held;
  };
  const readingHidden = !drawer && (model.readingGuarded || (model.readingNote !== null && guardedNow(model.readingNote)));
  const reportHidden = !drawer && !!model.report && (model.report.guarded || model.report.notes.some(guardedNow));

  // A cell whose row a closed drawer holds back is forgotten, so opening
  // the drawer again does not bring its dialog back.
  const heldOpen = !!cell && !!view?.rows.some((r) => (r.id === cell.row || r.note === cell.note) && r.article.held);
  useEffect(() => {
    if (heldOpen) setCell(null);
  }, [heldOpen]);

  if (!view) return <NoteLoading error={error} label={t("matrix:loading")} />;

  // The model may fill when it can answer, nothing else is being filled,
  // and the row (or, for the bar's button, some row) has an empty cell.
  const canFill = (rows: MatrixRow[]) => !model.noModel && !model.running && rows.some((r) => fillable(r, view.columns));
  const fillHint = model.noModel ? t("tools:no_model") : model.cloud ? t("matrix:fill_hint_cloud") : t("matrix:fill_hint");

  // The dialogs read the matrix as it now stands, so a move or another
  // device's change shows in them at once; a variable or row removed
  // meanwhile closes them.
  const at = column ? view.columns.findIndex((c) => c.id === column) : -1;
  const columnTarget: ColumnTarget | null =
    column === "" ? { kind: "new" } : at >= 0 ? { kind: "edit", column: view.columns[at], first: at === 0, last: at === view.columns.length - 1 } : null;
  const openRow = cell && (view.rows.find((r) => r.id === cell.row) ?? view.rows.find((r) => r.note === cell.note));
  const openCol = cell && view.columns.find((c) => c.id === cell.col);
  // A row held back by a closed drawer closes its cell: the answer is not on screen.
  const openCell: OpenCell | null =
    openRow && openCol && !openRow.article.held
      ? { row: openRow.id, note: openRow.note, column: openCol, article: articleName(openRow), cell: openRow.cells[openCol.id] }
      : null;

  const addVariable = () => {
    if (view.columns.length >= MAX_COLUMNS) return setError(t("matrix:columns_full", { max: MAX_COLUMNS }));
    setColumn("");
  };
  const saveVariable = (name: string, ask: string) => {
    if (columnTarget?.kind === "edit") {
      const c = columnTarget.column;
      if (name !== c.name || ask !== c.ask) write([{ op: "setColumn", id: c.id, name, ask }]);
    } else {
      write([{ op: "addColumn", id: newId(), name, ask, after: view.columns.at(-1)?.id }]);
    }
  };
  const run = (op: MatrixOp | null) => op && write([op]);

  /** Writes the matrix to the Downloads folder once every change is
   * stored; a refused change not yet discarded stops it, since the file
   * would miss what the person believes kept. The rows of sensitive
   * articles go in only with `guarded`, the person's yes after the
   * notice said they were left out. */
  const exportAs = async (format: MatrixFormat, guarded = false) => {
    setExporting(null);
    setSaved(null);
    setLastFormat(format);
    const labels = {
      article: t("matrix:col_article"),
      key: t("matrix:col_key"),
      year: t("matrix:col_year"),
      doi: t("matrix:col_doi"),
      page: t("matrix:col_page"),
      quote: t("matrix:col_quote"),
      none: t("matrix:not_found"),
    };
    setSaved(await exportStored(flush, t("matrix:export_refused"), () => api.matrixSave(noteId, format, labels, guarded)));
  };

  return (
    <div className="qn-mx-editor">
      <KeyedBar
        title={view.title}
        readOnly={readOnly}
        maxLength={MAX_TITLE}
        placeholder={t("matrix:title_placeholder")}
        label={t("matrix:title_label")}
        onTitle={(title) => write([{ op: "setTitle", title }])}
        onShare={onShare}
        onPlayground={onPlayground}
      >
        {!readOnly && (
          <>
            <Tooltip title={t("matrix:add_variable_hint")}>
              <Button variant="tonal" icon="view_column" onClick={addVariable}>
                {t("matrix:add_variable")}
              </Button>
            </Tooltip>
            <Tooltip title={t("matrix:add_articles_hint")}>
              <Button variant="tonal" icon="library_add" disabled={view.rows.length >= MAX_ROWS} onClick={() => setPicking(true)}>
                {t("matrix:add_articles")}
              </Button>
            </Tooltip>
            <Tooltip title={fillHint}>
              <Button
                variant="tonal"
                icon="wand_stars"
                disabled={!canFill(view.rows.filter((r) => !r.article.held))}
                onClick={() => void model.fill(view.rows.filter((r) => !r.article.held), view.columns)}
              >
                {t("matrix:fill_all")}
              </Button>
            </Tooltip>
          </>
        )}
        <Button variant="text" icon="download" onClick={(e) => setExporting(e.currentTarget)}>
          {t("matrix:export")}
        </Button>
      </KeyedBar>
      <Menu anchor={exporting} open={!!exporting} onClose={() => setExporting(null)} aria-label={t("matrix:export")}>
        <MenuItem icon="description" supporting={t("matrix:export_csv_hint")} onClick={() => void oneExport(() => exportAs("csv"))}>
          {t("matrix:export_csv")}
        </MenuItem>
        <MenuItem icon="table" supporting={t("matrix:export_xlsx_hint")} onClick={() => void oneExport(() => exportAs("xlsx"))}>
          {t("matrix:export_xlsx")}
        </MenuItem>
      </Menu>
      <KeyedNotices
        error={error}
        onClose={() => setError(null)}
        refused={refused}
        refusedText={t("matrix:refused")}
        onDiscard={() => void discard()}
       stale={stale} onReload={() => void reload()} />
      {model.reading !== null && (
        <div className="qn-mx-filling" role="status">
          <Progress kind="circular" size={18} aria-label={t("matrix:fill_running")} />
          <span>
            {model.loading
              ? t("reference:loading_model")
              : t("matrix:fill_reading", { article: readingHidden ? t("matrix:article_sensitive") : model.reading })}
          </span>
          <Button variant="text" onClick={model.stop}>
            {t("reference:stop")}
          </Button>
        </div>
      )}
      {/* A report naming a sensitive article waits while the drawer is closed. */}
      {model.report && !reportHidden && (
        <Alert severity={model.report.kind} onClose={model.clearReport}>
          {model.report.lines.map((line) => (
            <p key={line} className="qn-mx-fill-line">
              {line}
            </p>
          ))}
        </Alert>
      )}
      <ExportNotice
        result={saved}
        onClose={() => setSaved(null)}
        leftOutText={(count) => t("matrix:left_out_guarded", { count })}
        onInclude={lastFormat ? () => void oneExport(() => exportAs(lastFormat, true)) : undefined}
        busy={savingNow}
      />
      <div className="qn-mx-scroll">
        {view.columns.length === 0 && view.rows.length === 0 ? (
          <p className="qn-mx-empty">{readOnly ? t("matrix:empty_read_only") : t("matrix:empty")}</p>
        ) : (
          <table className="qn-mx-grid" aria-label={view.title || t("matrix:title_placeholder")}>
            <thead>
              <tr>
                <th scope="col" className="qn-mx-corner">
                  {t("matrix:col_article")}
                </th>
                {view.columns.map((c) => (
                  <th key={c.id} scope="col" title={c.ask || undefined}>
                    {readOnly ? (
                      <span className="qn-mx-colname">{c.name || t("matrix:variable_untitled")}</span>
                    ) : (
                      <button
                        type="button"
                        className="qn-mx-colname"
                        aria-label={t("matrix:variable_open", { name: c.name || t("matrix:variable_untitled") })}
                        onClick={() => setColumn(c.id)}
                      >
                        {c.name || t("matrix:variable_untitled")}
                      </button>
                    )}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {view.rows.map((r, i) => (
                <tr key={r.id}>
                  <th scope="row" className="qn-mx-article">
                    <ArticleHead
                      row={r}
                      name={articleName(r)}
                      readOnly={readOnly}
                      first={i === 0}
                      last={i === view.rows.length - 1}
                      onOpen={onOpenNote && !r.article.missing ? () => onOpenNote(r.note) : undefined}
                      onShift={(by) => run(shiftRow(view, r.id, by))}
                      onFill={!r.article.held && canFill([r]) ? () => void model.fill([r], view.columns) : undefined}
                      fillHint={fillHint}
                      onRemove={() =>
                        // A held row's answers are not on screen, so it may have some: ask.
                        r.article.held || Object.keys(r.cells).length > 0
                          ? setRemoving(r.id)
                          : write([{ op: "removeRow", id: r.id }])
                      }
                    />
                  </th>
                  {view.columns.map((c) => (
                    <td key={c.id}>
                      <CellBody
                        row={r}
                        col={c.id}
                        label={t("matrix:cell_label", { variable: c.name || t("matrix:variable_untitled"), article: articleName(r) })}
                        readOnly={readOnly || r.article.held}
                        onOpen={() => setCell({ row: r.id, note: r.note, col: c.id })}
                      />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {view.rows.length === 0 && view.columns.length > 0 && !readOnly && (
          <p className="qn-mx-empty">{t("matrix:no_articles")}</p>
        )}
      </div>
      <p className="qn-mx-count">
        {t("matrix:count_articles", { count: view.rows.length })} · {t("matrix:count_variables", { count: view.columns.length })}
      </p>
      <ColumnDialog
        target={readOnly ? null : columnTarget}
        onClose={() => setColumn(null)}
        onSave={saveVariable}
        onShift={(by) => columnTarget?.kind === "edit" && run(shiftColumn(view, columnTarget.column.id, by))}
        onRemove={() => {
          if (columnTarget?.kind === "edit") write([{ op: "removeColumn", id: columnTarget.column.id }]);
          setColumn(null);
        }}
      />
      <RemoveRowDialog
        row={readOnly ? undefined : view.rows.find((r) => r.id === removing)}
        name={articleName}
        onClose={() => setRemoving(null)}
        onRemove={(id) => {
          write([{ op: "removeRow", id }]);
          setRemoving(null);
        }}
      />
      <CellDialog open={readOnly ? null : openCell} onClose={() => setCell(null)} onSave={(op) => write([op])} />
      <ArticlePicker
        open={picking && !readOnly}
        have={have}
        room={MAX_ROWS - view.rows.length}
        onClose={() => setPicking(false)}
        onAdd={(notes) => write(addRows(view, notes, newId))}
      />
    </div>
  );
}

/** Asks before taking `row` out of the matrix, since its answers go with
 * it and adding the article again starts an empty row. A row removed
 * meanwhile (by another device) closes it. */
function RemoveRowDialog({
  row,
  name,
  onClose,
  onRemove,
}: {
  row?: MatrixRow;
  name: (r: MatrixRow) => string;
  onClose: () => void;
  onRemove: (id: string) => void;
}) {
  const { t } = useT();
  if (!row) return <Dialog open={false} />;
  return (
    <Dialog
      open
      onClose={onClose}
      size="sm"
      title={t("matrix:remove_row", { title: name(row) })}
      actions={
        <>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button variant="filled" tone="error" onClick={() => onRemove(row.id)}>
            {t("matrix:remove_row_confirm")}
          </Button>
        </>
      }
    >
      <p className="qn-mx-dialog-note">{t("matrix:remove_row_warning")}</p>
    </Dialog>
  );
}

/** The article cell of a row: its title (a link to its note when it can
 * open), key and year, a mark when the note is gone, and the row's tools
 * (move, fill by the model, remove). */
function ArticleHead({
  row: r,
  name,
  readOnly,
  first,
  last,
  onOpen,
  onShift,
  onRemove,
  onFill,
  fillHint,
}: {
  row: MatrixRow;
  name: string;
  readOnly: boolean;
  first: boolean;
  last: boolean;
  onOpen?: () => void;
  onShift: (by: -1 | 1) => void;
  onRemove: () => void;
  /** Has the model fill the row's empty cells; disabled without it. */
  onFill?: () => void;
  fillHint: string;
}) {
  const { t } = useT();
  const meta = [r.article.key && `@${r.article.key}`, r.article.year].filter(Boolean).join(" · ");
  return (
    <div className="qn-mx-article-box">
      {onOpen ? (
        <button type="button" className="qn-mx-article-title" aria-label={t("matrix:open_article", { title: name })} onClick={onOpen}>
          {name}
        </button>
      ) : (
        <span className="qn-mx-article-title">{name}</span>
      )}
      {(meta || r.article.missing || r.article.held) && (
        <span className="qn-mx-article-meta">
          {r.article.held && (
            <span className="qn-mx-missing">
              <Icon name="lock" size={14} />
              {t("matrix:article_held")}
            </span>
          )}
          {r.article.missing && (
            <span className="qn-mx-missing">
              <Icon name="warning" size={14} />
              {t("matrix:article_missing")}
            </span>
          )}
          {meta}
        </span>
      )}
      {!readOnly && (
        <span className="qn-mx-row-tools">
          <IconButton size="small" icon="keyboard_arrow_up" label={t("matrix:move_up", { title: name })} disabled={first} onClick={() => onShift(-1)} />
          <IconButton size="small" icon="keyboard_arrow_down" label={t("matrix:move_down", { title: name })} disabled={last} onClick={() => onShift(1)} />
          <Tooltip title={fillHint}>
            <IconButton size="small" icon="wand_stars" label={t("matrix:fill_row", { title: name })} disabled={!onFill} onClick={onFill} />
          </Tooltip>
          <IconButton size="small" icon="delete" label={t("matrix:remove_row", { title: name })} onClick={onRemove} />
        </span>
      )}
    </div>
  );
}

/** One cell: the answer with its page, "não consta" when the person found
 * the article silent, a mark when only a reading filled it, and nothing
 * when empty. It opens the cell's dialog unless the matrix is read-only. */
function CellBody({
  row,
  col,
  label,
  readOnly,
  onOpen,
}: {
  row: MatrixRow;
  col: string;
  label: string;
  readOnly: boolean;
  onOpen: () => void;
}) {
  const { t } = useT();
  const c = row.cells[col];
  const body = !c ? null : c.text === "" ? (
    <em className="qn-mx-silent">{t("matrix:not_found")}</em>
  ) : (
    <>
      <span className="qn-mx-text">{c.text}</span>
      <span className="qn-mx-cell-meta">
        {c.page !== null && <span className="qn-mx-page">{t("matrix:page_short", { page: c.page })}</span>}
        {!c.by_person && <span className="qn-mx-reading">{t("matrix:from_reading")}</span>}
      </span>
    </>
  );
  const title = c?.quote ? `“${c.quote}”` : undefined;
  // The button's name says where the cell is and what it holds, since a
  // name set on a button replaces what is written in it.
  const value = !c
    ? t("matrix:cell_empty")
    : c.text === ""
      ? t("matrix:not_found")
      : c.page !== null
        ? `${c.text} (${t("matrix:page_short", { page: c.page })})`
        : c.text;
  if (readOnly) {
    return (
      <div className="qn-mx-cell" title={title}>
        {body}
      </div>
    );
  }
  return (
    <button type="button" className="qn-mx-cell" title={title} aria-label={`${label}: ${value}`} onClick={onOpen}>
      {body}
    </button>
  );
}
