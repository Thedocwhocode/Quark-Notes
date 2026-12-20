// The dialog that adds articles of the library to the extraction matrix:
// it lists the notes that hold an article record, filtered by the words
// typed, and adds the ticked ones as new rows, sorted by title. An
// article the matrix already has shows ticked and cannot be added twice.
//
// Analogy: pulling cards from the reference drawer. You flip through,
// pick the ones you will read, and each gets its own row on the table.
import { useMemo, useState } from "react";
import { Checkbox, Progress } from "../ui";
import { PickerShell } from "../components/PickerShell";
import { useApi } from "../lib/context";
import { stillToAdd, usePickerList, type PickerProps } from "../lib/pickerList";
import { useT } from "../i18n";
import { useSensitiveOpen } from "../lib/sensitive";
import { fold, heldRows } from "../components/LibraryView";
import { MAX_ROWS } from "./model";

/** The picker of articles for a matrix: `have` are the article notes it
 * already has (shown ticked), and `onAdd` gets the notes ticked, sorted
 * by title, the ones the filter hides included. */
export function ArticlePicker({ open, have, room, onClose, onAdd }: PickerProps) {
  const { t } = useT();
  const api = useApi();
  const [picked, setPicked] = useState<Set<string>>(new Set());
  // A sensitive article is listed by its note's title alone while the
  // drawer is closed (phase 20, 8b2b).
  const drawer = useSensitiveOpen();
  // Each opening reads the library afresh and starts with nothing ticked.
  const { items: read, error, filter, setFilter } = usePickerList(
    open,
    () => api.libraryList(null, !drawer),
    () => setPicked(new Set()),
    drawer,
  );
  // A drawer that closes while the picker is open hides the records at once.
  const rows = read && !drawer ? heldRows(read) : read;

  // Every article that can be picked (title, authors and year), sorted by
  // title; the filter only narrows what is shown, so a ticked article the
  // filter hides is still added.
  const articles = useMemo(
    () =>
      (rows ?? [])
        .filter((r) => !r.note.trashed)
        .map((r) => ({
          id: r.note.id,
          title: r.reference.title || r.note.title || t("matrix:article_untitled"),
          meta: [r.reference.authors.join(", "), r.reference.year]
            .filter(Boolean)
            .join(" · "),
        }))
        .sort((a, z) => a.title.localeCompare(z.title)),
    [rows, t],
  );
  const listed = useMemo(() => {
    const words = fold(filter.trim());
    return articles.filter((r) => !words || fold(`${r.title} ${r.meta}`).includes(words));
  }, [articles, filter]);

  // What is ticked and still to add, sorted by title: an article another
  // device added meanwhile drops out, and a selection the shrunken room
  // can't take waits until enough is unticked.
  const { add, over } = stillToAdd(
    articles.filter((r) => picked.has(r.id)).map((r) => r.id),
    have,
    room,
  );
  const full = add.length >= room;
  const toggle = (id: string, on: boolean) =>
    setPicked((p) => {
      const next = new Set(p);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });

  return (
    <PickerShell
      open={open}
      onClose={onClose}
      words={{
        title: t("matrix:pick_title"),
        filter: t("matrix:pick_filter"),
        add: t("matrix:pick_add", { count: add.length }),
        over: t("matrix:pick_over", { count: over }),
        full: t("matrix:pick_full", { max: MAX_ROWS }),
      }}
      add={add}
      over={over}
      full={full}
      filter={filter}
      onFilter={setFilter}
      error={error}
      onAdd={onAdd}
    >
      {rows === null && !error ? (
        <Progress kind="circular" size={24} aria-label={t("matrix:pick_loading")} style={{ margin: "16px auto" }} />
      ) : listed.length === 0 && !error ? (
        <p className="qn-mx-dialog-note">{rows?.length ? t("matrix:pick_none_match") : t("matrix:pick_empty")}</p>
      ) : (
        <ul className="qn-mx-pick" aria-label={t("matrix:pick_title")}>
          {listed.map((r) => {
            const already = have.has(r.id);
            return (
              <li key={r.id}>
                <Checkbox
                  checked={already || picked.has(r.id)}
                  disabled={already || (full && !picked.has(r.id))}
                  onChange={(on) => toggle(r.id, on)}
                  label={
                    <span className="qn-mx-pick-text">
                      <span>{r.title}</span>
                      {(r.meta || already) && (
                        <span className="qn-mx-pick-meta">{already ? t("matrix:pick_already") : r.meta}</span>
                      )}
                    </span>
                  }
                  aria-label={r.title}
                />
              </li>
            );
          })}
        </ul>
      )}
    </PickerShell>
  );
}
