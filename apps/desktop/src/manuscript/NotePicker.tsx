// The dialog that brings text notes already written into the manuscript
// (phase 17, deliverable 1): every text note outside the trash that the
// manuscript does not hold yet, filtered by the words typed, added as
// chapters in the order they were ticked.
//
// Analogy: going through the drawer of loose drafts and clipping the ones
// that belong to the thesis into the binder, in the order you pick them.
import { useMemo, useState } from "react";
import { useT } from "../i18n";
import { Alert, Button, Checkbox, Dialog, Progress, TextField } from "../ui";
import { fold } from "../components/LibraryView";
import { useApi } from "../lib/context";
import { stillToAdd, usePickerList, type PickerProps } from "../lib/pickerList";

/** The picker of text notes for a manuscript: `have` are the notes it
 * holds (not listed), and `onAdd` gets the ticked notes in the order they
 * were ticked. */
export function NotePicker({ open, have, room, onClose, onAdd }: PickerProps) {
  const { t } = useT();
  const api = useApi();
  // An array, not a set: its order is the order the chapters go in.
  const [picked, setPicked] = useState<string[]>([]);
  // Each opening reads every note afresh and starts with nothing ticked.
  const { items: notes, error, filter, setFilter } = usePickerList(open, () => api.notes(null), () => setPicked([]));

  // Only text notes can be sections (the vault refuses the rest), and the
  // filter narrows what is shown, not what was ticked.
  const listed = useMemo(() => {
    const words = fold(filter.trim());
    return (notes ?? [])
      .filter((n) => n.kind === "doc" && !n.trashed && !have.has(n.id))
      .filter((n) => !words || fold(`${n.title} ${n.excerpt}`).includes(words));
  }, [notes, have, filter]);

  // What is ticked and still to add: a note another device added
  // meanwhile drops out, and a selection the shrunken room can't take
  // waits until enough is unticked.
  const { add, over } = stillToAdd(picked, have, room);
  const full = add.length >= room;
  const toggle = (id: string, on: boolean) => setPicked((p) => (on ? [...p, id] : p.filter((x) => x !== id)));

  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="md"
      title={t("manuscript:pick_title")}
      actions={
        <>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button
            variant="filled"
            disabled={add.length === 0 || over > 0}
            onClick={() => {
              onAdd(add);
              onClose();
            }}
          >
            {t("manuscript:pick_add", { count: add.length })}
          </Button>
        </>
      }
    >
      <TextField autoFocus type="search" label={t("manuscript:pick_filter")} value={filter} onValue={setFilter} />
      {error && <Alert severity="error">{error}</Alert>}
      {over > 0 ? (
        <Alert severity="warning">{t("manuscript:pick_over", { count: over })}</Alert>
      ) : (
        full && <p className="qn-mx-dialog-note">{t("manuscript:pick_full")}</p>
      )}
      {notes === null && !error ? (
        <Progress kind="circular" size={24} aria-label={t("manuscript:pick_loading")} style={{ margin: "16px auto" }} />
      ) : listed.length === 0 && !error ? (
        <p className="qn-mx-dialog-note">{filter.trim() ? t("manuscript:pick_none_match") : t("manuscript:pick_empty")}</p>
      ) : (
        <ul className="qn-mx-pick" aria-label={t("manuscript:pick_title")}>
          {listed.map((n) => {
            const title = n.title || t("manuscript:untitled");
            const at = add.indexOf(n.id);
            return (
              <li key={n.id}>
                <Checkbox
                  checked={at >= 0}
                  disabled={full && at < 0}
                  onChange={(on) => toggle(n.id, on)}
                  label={
                    <span className="qn-mx-pick-text">
                      <span>{title}</span>
                      {at >= 0 && <span className="qn-mx-pick-meta">{t("manuscript:pick_order", { n: at + 1 })}</span>}
                    </span>
                  }
                  aria-label={title}
                />
              </li>
            );
          })}
        </ul>
      )}
    </Dialog>
  );
}
