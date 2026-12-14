// The dialog that brings text notes already written into the manuscript
// (phase 17, deliverable 1): every text note outside the trash that the
// manuscript does not hold yet, filtered by the words typed, added as
// chapters in the order they were ticked.
//
// Analogy: going through the drawer of loose drafts and clipping the ones
// that belong to the thesis into the binder, in the order you pick them.
import { useMemo } from "react";
import { useT } from "../i18n";
import { NoteTickPicker } from "../components/NoteTickPicker";
import type { PickerProps } from "../lib/pickerList";
import type { NoteSummary } from "../lib/types";

/** Only text notes can be sections (the vault refuses the rest). */
const textOnly = (n: NoteSummary) => n.kind === "doc";

/** The picker of text notes for a manuscript: `have` are the notes it
 * holds (not listed), and `onAdd` gets the ticked notes in the order they
 * were ticked. */
export function NotePicker(props: PickerProps) {
  const { t } = useT();
  const words = useMemo(
    () => ({
      title: t("manuscript:pick_title"),
      filter: t("manuscript:pick_filter"),
      add: (count: number) => t("manuscript:pick_add", { count }),
      over: (count: number) => t("manuscript:pick_over", { count }),
      full: t("manuscript:pick_full"),
      loading: t("manuscript:pick_loading"),
      noneMatch: t("manuscript:pick_none_match"),
      empty: t("manuscript:pick_empty"),
      order: (n: number) => t("manuscript:pick_order", { n }),
      untitled: t("manuscript:untitled"),
    }),
    [t],
  );
  return <NoteTickPicker {...props} accept={textOnly} words={words} />;
}
