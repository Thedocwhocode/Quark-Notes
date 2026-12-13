// The frame the two note pickers share (the manuscript's note picker, the
// matrix's article picker): the dialog with its Cancel and Add buttons,
// the filter box, the read's error, and the line that says the room is
// full or that the selection no longer fits. Each picker fills in only
// its own list and its own words.
//
// Analogy: the same counter and the same order slip at two shop windows;
// only what is on the shelves behind them changes.
import type { ReactNode } from "react";
import { useT } from "../i18n";
import { Alert, Button, Dialog, TextField } from "../ui";

/** The words a picker puts in the shared frame, already translated. */
export type PickerWords = {
  title: string;
  filter: string;
  add: string;
  /** Shown when the selection is larger than the room left. */
  over: string;
  /** Shown when the selection fills the room exactly. */
  full: string;
};

type Props = {
  open: boolean;
  onClose: () => void;
  words: PickerWords;
  /** The notes ticked and still to add, in the order they go in. */
  add: string[];
  /** How many must be unticked to fit; Add stays off while above 0. */
  over: number;
  full: boolean;
  filter: string;
  onFilter: (v: string) => void;
  error: string | null;
  onAdd: (notes: string[]) => void;
  /** The picker's own list (or its loading and empty states). */
  children: ReactNode;
};

/** The dialog frame of a note picker: Add hands `add` to `onAdd` and
 * closes; it is off while nothing is ticked or the selection is too big. */
export function PickerShell({ open, onClose, words, add, over, full, filter, onFilter, error, onAdd, children }: Props) {
  const { t } = useT();
  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="md"
      title={words.title}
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
            {words.add}
          </Button>
        </>
      }
    >
      <TextField autoFocus type="search" label={words.filter} value={filter} onValue={onFilter} />
      {error && <Alert severity="error">{error}</Alert>}
      {over > 0 ? <Alert severity="warning">{words.over}</Alert> : full && <p className="qn-mx-dialog-note">{words.full}</p>}
      {children}
    </Dialog>
  );
}
