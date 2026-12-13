// The dialog that adds articles of the library to the extraction matrix:
// it lists the notes that hold an article record, filtered by the words
// typed, and adds the ticked ones as new rows, sorted by title. An
// article the matrix already has shows ticked and cannot be added twice.
//
// Analogy: pulling cards from the reference drawer. You flip through,
// pick the ones you will read, and each gets its own row on the table.
import { useEffect, useMemo, useState } from "react";
import { Alert, Button, Checkbox, Dialog, Progress, TextField } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useAlive } from "../lib/alive";
import { useT } from "../i18n";
import { fold } from "../components/LibraryView";
import type { LibraryRow } from "../lib/types";
import { MAX_ROWS } from "./model";

/** The picker, open while `open`. `have` are the article notes the matrix
 * already has, `room` how many more it takes. `onAdd` gets the notes
 * ticked, sorted by title, the ones the filter hides included. */
export function ArticlePicker({
  open,
  have,
  room,
  onClose,
  onAdd,
}: {
  open: boolean;
  have: Set<string>;
  room: number;
  onClose: () => void;
  onAdd: (notes: string[]) => void;
}) {
  const { t } = useT();
  const api = useApi();
  const alive = useAlive();
  const [rows, setRows] = useState<LibraryRow[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [picked, setPicked] = useState<Set<string>>(new Set());

  // Each opening reads the library afresh and starts with nothing ticked.
  // The picker stays mounted between openings, so a read from an earlier
  // opening that comes back late is dropped (`current` turns false when
  // the picker closes or opens again).
  useEffect(() => {
    if (!open) return;
    let current = true;
    setRows(null);
    setError(null);
    setFilter("");
    setPicked(new Set());
    api.libraryList(null).then(
      (r) => current && alive.current && setRows(r),
      (e: unknown) => current && alive.current && setError(errorText(e)),
    );
    return () => {
      current = false;
    };
  }, [open, api, alive]);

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

  const full = picked.size >= room;
  const toggle = (id: string, on: boolean) =>
    setPicked((p) => {
      const next = new Set(p);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });

  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="md"
      title={t("matrix:pick_title")}
      actions={
        <>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button
            variant="filled"
            disabled={picked.size === 0}
            onClick={() => {
              onAdd(articles.filter((r) => picked.has(r.id)).map((r) => r.id));
              onClose();
            }}
          >
            {t("matrix:pick_add", { count: picked.size })}
          </Button>
        </>
      }
    >
      <TextField autoFocus type="search" label={t("matrix:pick_filter")} value={filter} onValue={setFilter} />
      {error && <Alert severity="error">{error}</Alert>}
      {full && <p className="qn-mx-dialog-note">{t("matrix:pick_full", { max: MAX_ROWS })}</p>}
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
    </Dialog>
  );
}
