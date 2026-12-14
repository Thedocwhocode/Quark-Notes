// The dialog that ticks notes of the vault to add somewhere, in the order
// they were ticked: the manuscript's chapters (phase 17) and the board's
// cards (phase 18, deliverable 4a) both use it. Each opening reads every
// note afresh; `accept` says which ones may be listed, and the filter
// narrows them by the words typed.
//
// Analogy: going through the drawer of loose pages and clipping the ones
// you want, in the order you pick them; only where they go changes.
import { useMemo, useState } from "react";
import { Checkbox, Progress } from "../ui";
import { PickerShell } from "./PickerShell";
import { fold } from "./LibraryView";
import { useApi } from "../lib/context";
import { stillToAdd, usePickerList, type PickerProps } from "../lib/pickerList";
import type { NoteSummary } from "../lib/types";

/** The words of one use of the picker, already translated. */
export type NoteTickWords = {
  title: string;
  filter: string;
  add: (count: number) => string;
  over: (count: number) => string;
  full: string;
  loading: string;
  noneMatch: string;
  empty: string;
  /** The ticked note's place in the order ("1º"). */
  order: (n: number) => string;
  untitled: string;
};

/** Ticks notes that `accept` lets through and that are not in `have`;
 * `onAdd` gets them in the order they were ticked. */
export function NoteTickPicker({ open, have, room, onClose, onAdd, accept, words }: PickerProps & { accept: (n: NoteSummary) => boolean; words: NoteTickWords }) {
  const api = useApi();
  // An array, not a set: its order is the order the notes go in.
  const [picked, setPicked] = useState<string[]>([]);
  // Each opening reads every note afresh and starts with nothing ticked.
  const { items: notes, error, filter, setFilter } = usePickerList(open, () => api.notes(null), () => setPicked([]));

  // The filter narrows what is shown, not what was ticked.
  const listed = useMemo(() => {
    const typed = fold(filter.trim());
    return (notes ?? [])
      .filter((n) => !n.trashed && !have.has(n.id) && accept(n))
      .filter((n) => !typed || fold(`${n.title} ${n.excerpt}`).includes(typed));
  }, [notes, have, filter, accept]);

  // What is ticked and still to add: a note another device added
  // meanwhile drops out, and a selection the shrunken room can't take
  // waits until enough is unticked.
  const { add, over } = stillToAdd(picked, have, room);
  const full = add.length >= room;
  const toggle = (id: string, on: boolean) => setPicked((p) => (on ? [...p, id] : p.filter((x) => x !== id)));

  return (
    <PickerShell
      open={open}
      onClose={onClose}
      words={{ title: words.title, filter: words.filter, add: words.add(add.length), over: words.over(over), full: words.full }}
      add={add}
      over={over}
      full={full}
      filter={filter}
      onFilter={setFilter}
      error={error}
      onAdd={onAdd}
    >
      {notes === null && !error ? (
        <Progress kind="circular" size={24} aria-label={words.loading} style={{ margin: "16px auto" }} />
      ) : listed.length === 0 && !error ? (
        <p className="qn-mx-dialog-note">{filter.trim() ? words.noneMatch : words.empty}</p>
      ) : (
        <ul className="qn-mx-pick" aria-label={words.title}>
          {listed.map((n) => {
            const title = n.title || words.untitled;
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
                      {at >= 0 && <span className="qn-mx-pick-meta">{words.order(at + 1)}</span>}
                    </span>
                  }
                  aria-label={title}
                />
              </li>
            );
          })}
        </ul>
      )}
    </PickerShell>
  );
}
