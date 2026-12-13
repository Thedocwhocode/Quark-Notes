// The dialog for one variable of the extraction matrix: its name and what
// it asks of each article (said to whoever fills the cell, the person or,
// later, the model), its place among the others, and its removal.
//
// Analogy: the label over a column of pigeonholes, with a note under it
// that says exactly what goes in each hole.
import { useEffect, useRef, useState } from "react";
import { Button, Dialog, IconButton, TextField } from "../ui";
import { useT } from "../i18n";
import type { MatrixColumn } from "../lib/types";
import { MAX_ASK, MAX_NAME } from "./model";

/** What the dialog changes: a new variable, or one already in the matrix
 * (with whether it is first or last, for the move buttons). */
export type ColumnTarget = { kind: "new" } | { kind: "edit"; column: MatrixColumn; first: boolean; last: boolean };

/** The dialog for `target` (none when `null`). `onSave` gets the name and
 * ask, cleaned of line breaks; the other callbacks act at once. */
export function ColumnDialog({
  target,
  onClose,
  onSave,
  onShift,
  onRemove,
}: {
  target: ColumnTarget | null;
  onClose: () => void;
  onSave: (name: string, ask: string) => void;
  onShift: (by: -1 | 1) => void;
  onRemove: () => void;
}) {
  const { t } = useT();
  const [name, setName] = useState("");
  const [ask, setAsk] = useState("");
  // Asks before a removal, which takes every cell of the variable with it.
  const [confirming, setConfirming] = useState(false);
  // The draft starts from the variable when the dialog opens on it, and
  // only then: the matrix hands a new `target` at each change (a move,
  // another device's edit), which must not wipe what is being typed.
  const latest = useRef(target);
  latest.current = target;
  const session = target ? (target.kind === "edit" ? `edit:${target.column.id}` : "new") : null;
  useEffect(() => {
    const opened = latest.current;
    if (!opened) return;
    setName(opened.kind === "edit" ? opened.column.name : "");
    setAsk(opened.kind === "edit" ? opened.column.ask : "");
    setConfirming(false);
  }, [session]);
  if (!target) return <Dialog open={false} />;

  // A pasted line break or tab becomes a space: the vault refuses them in
  // a name and would drop the whole change.
  const oneLine = (s: string) => s.replace(/\p{Cc}/gu, " ").trim();
  const valid = oneLine(name) !== "";
  const edit = target.kind === "edit" ? target : null;
  return (
    <Dialog
      open
      onClose={onClose}
      size="sm"
      title={edit ? t("matrix:variable_edit") : t("matrix:variable_new")}
      onSubmit={() => {
        if (!valid) return;
        onSave(oneLine(name), oneLine(ask));
        onClose();
      }}
      actions={
        <>
          {edit && (
            <Button tone="error" onClick={() => (confirming ? onRemove() : setConfirming(true))}>
              {confirming ? t("matrix:variable_remove_confirm") : t("matrix:variable_remove")}
            </Button>
          )}
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button type="submit" variant="filled" disabled={!valid}>
            {edit ? t("matrix:save") : t("matrix:variable_add")}
          </Button>
        </>
      }
    >
      {confirming && <p className="qn-mx-dialog-note">{t("matrix:variable_remove_warning")}</p>}
      <div className="qn-mx-dialog-fields">
        <TextField
          autoFocus
          label={t("matrix:variable_name")}
          placeholder={t("matrix:variable_name_placeholder")}
          value={name}
          maxLength={MAX_NAME}
          onValue={setName}
        />
        <TextField
          multiline
          rows={2}
          label={t("matrix:variable_ask")}
          helperText={t("matrix:variable_ask_hint")}
          value={ask}
          maxLength={MAX_ASK}
          onValue={setAsk}
        />
      </div>
      {edit && (
        <div className="qn-mx-dialog-tools">
          <IconButton
            size="small"
            icon="chevron_left"
            label={t("matrix:move_left")}
            disabled={edit.first}
            onClick={() => onShift(-1)}
          />
          <IconButton
            size="small"
            icon="chevron_right"
            label={t("matrix:move_right")}
            disabled={edit.last}
            onClick={() => onShift(1)}
          />
        </div>
      )}
    </Dialog>
  );
}
