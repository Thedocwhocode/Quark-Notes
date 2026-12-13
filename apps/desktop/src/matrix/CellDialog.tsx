// The dialog that fills one cell of the extraction matrix: what the
// article says for the variable, and the page and words that back it up,
// so anyone can check the answer against the article itself.
//
// "Não consta no artigo" saves an empty answer: the person looked and the
// article does not say it, which differs from a cell nobody filled. "Voltar
// à leitura" drops the person's entry, so what a reading found shows again.
//
// Analogy: the slip of a pigeonhole. You write the answer, clip on the
// photocopied line and note its page; or you write "not stated" so the next
// reader knows the hole was checked.
import { useEffect, useRef, useState } from "react";
import { Button, Dialog, TextField } from "../ui";
import { useT } from "../i18n";
import type { MatrixCell, MatrixColumn, MatrixOp } from "../lib/types";
import { MAX_CELL, MAX_PAGE, MAX_QUOTE, clip, readPage } from "./model";

/** Which cell is open: its row, the article's note, the variable, the
 * article's name and the cell as shown (undefined when empty). */
export interface OpenCell {
  row: string;
  note: string;
  column: MatrixColumn;
  article: string;
  cell?: MatrixCell;
}

/** The dialog for `open` (none when `null`); `onSave` gets the one change
 * to store. */
export function CellDialog({
  open,
  onClose,
  onSave,
}: {
  open: OpenCell | null;
  onClose: () => void;
  onSave: (op: MatrixOp) => void;
}) {
  const { t } = useT();
  const [text, setText] = useState("");
  const [page, setPage] = useState("");
  const [quote, setQuote] = useState("");
  // Each opening starts from the cell as shown, and only the opening: the
  // matrix hands a new `open` at each change (a save elsewhere, another
  // device's edit), which must not wipe what is being typed. The opening
  // is the article's, not the row's: when another device's twin row takes
  // the row's place, the save goes to the new row and the draft stays.
  const latest = useRef(open);
  latest.current = open;
  const session = open ? `${open.note}:${open.column.id}` : null;
  useEffect(() => {
    const opened = latest.current;
    if (!opened) return;
    setText(opened.cell?.text ?? "");
    setPage(opened.cell?.page ? String(opened.cell.page) : "");
    setQuote(opened.cell?.quote ?? "");
  }, [session]);
  if (!open) return <Dialog open={false} />;

  const where = { row: open.row, col: open.column.id };
  const words = clip(text, MAX_CELL);
  const n = readPage(page);
  const excerpt = clip(quote, MAX_QUOTE);
  const pageError = n === null ? t("matrix:page_invalid", { max: MAX_PAGE }) : undefined;
  // The vault refuses words with no page to find them on.
  const quoteError = excerpt && n === undefined ? t("matrix:quote_needs_page") : undefined;
  const valid = words !== "" && !pageError && !quoteError;
  const save = () => {
    if (!valid) return;
    onSave(n ? { op: "setCell", ...where, text: words, page: n, quote: excerpt } : { op: "setCell", ...where, text: words });
    onClose();
  };
  const byPerson = open.cell?.by_person ?? false;

  return (
    <Dialog
      open
      onClose={onClose}
      size="sm"
      title={open.column.name || t("matrix:variable_untitled")}
      onSubmit={save}
      actions={
        <>
          {byPerson && open.cell?.has_reading && (
            <Button
              onClick={() => {
                onSave({ op: "resetCell", ...where });
                onClose();
              }}
            >
              {t("matrix:back_to_reading")}
            </Button>
          )}
          {byPerson && !open.cell?.has_reading && (
            <Button
              onClick={() => {
                onSave({ op: "resetCell", ...where });
                onClose();
              }}
            >
              {t("matrix:clear")}
            </Button>
          )}
          <Button
            onClick={() => {
              onSave({ op: "setCell", ...where, text: "" });
              onClose();
            }}
          >
            {t("matrix:not_found_set")}
          </Button>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button type="submit" variant="filled" disabled={!valid}>
            {t("matrix:save")}
          </Button>
        </>
      }
    >
      <p className="qn-mx-dialog-article">{open.article}</p>
      {open.column.ask && <p className="qn-mx-dialog-ask">{open.column.ask}</p>}
      {open.cell && !byPerson && <p className="qn-mx-dialog-note">{t("matrix:from_reading_note")}</p>}
      <div className="qn-mx-dialog-fields">
        <TextField
          autoFocus
          multiline
          rows={3}
          label={t("matrix:answer")}
          value={text}
          maxLength={MAX_CELL}
          onValue={setText}
        />
        <TextField
          label={t("matrix:page")}
          value={page}
          error={!!pageError}
          errorText={pageError}
          onValue={setPage}
        />
        <TextField
          multiline
          rows={2}
          label={t("matrix:quote")}
          helperText={t("matrix:quote_hint")}
          value={quote}
          maxLength={MAX_QUOTE}
          error={!!quoteError}
          errorText={quoteError}
          onValue={setQuote}
        />
      </div>
    </Dialog>
  );
}
