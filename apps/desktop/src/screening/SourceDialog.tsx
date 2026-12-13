// The dialog for one search of the screening (phase 16, deliverable 3): a
// new one brought in from the file a database exported (RIS, BibTeX or
// CSL-JSON), named after the database and dated the day it was run, as
// PRISMA asks; or one already in, to rename, re-date or remove.
//
// The file goes to Rust, which reads it, adds the new articles to the
// library, counts the repeats (within the file and against the searches
// already in) and keeps the counts the diagram rests on: the window only
// picks the file and says what happened.
//
// Analogy: the slip clipped to each database's printout. It says which
// database and which day; the printout itself goes straight to the
// filing room, which counts the pages and pulls the copies.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, TextField } from "../ui";
import { useT } from "../i18n";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { REFERENCE_ACCEPT, readReferenceFile } from "../lib/referenceFile";
import type { ScreeningImport, ScreeningSource } from "../lib/types";
import { MAX_SOURCE_NAME, validDay } from "./model";

/** A new search, or one already in. */
export type SourceTarget = { kind: "new" } | { kind: "edit"; source: ScreeningSource };

/** The dialog for `target` on screening `noteId` (none when `null`).
 * `flush` stores every change made so far before an import, `onImported`
 * gets what an import did; `onSave` and `onRemove` change a search
 * already in. */
export function SourceDialog({
  noteId,
  target,
  onClose,
  flush,
  onImported,
  onSave,
  onRemove,
}: {
  noteId: string;
  target: SourceTarget | null;
  onClose: () => void;
  flush: () => Promise<boolean>;
  onImported: (r: ScreeningImport) => void;
  onSave: (id: string, name: string, date: string) => void;
  onRemove: (id: string) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const file = useRef<HTMLInputElement>(null);
  const [name, setName] = useState("");
  const [date, setDate] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Asks before a removal, which takes the records only it found with it.
  const [confirming, setConfirming] = useState(false);
  // The draft starts from the search when the dialog opens on it, and only
  // then: another device's change must not wipe what is being typed.
  const latest = useRef(target);
  latest.current = target;
  const session = target ? (target.kind === "edit" ? `edit:${target.source.id}` : "new") : null;
  useEffect(() => {
    const opened = latest.current;
    if (!opened) return;
    setName(opened.kind === "edit" ? opened.source.name : "");
    setDate(opened.kind === "edit" ? opened.source.date : "");
    setError(null);
    setConfirming(false);
  }, [session]);
  if (!target) return <Dialog open={false} />;

  // A pasted line break or tab becomes a space: the vault refuses them.
  const clean = name.replace(/\p{Cc}/gu, " ").trim();
  const day = date.trim();
  const valid = clean !== "" && validDay(day);
  const edit = target.kind === "edit" ? target.source : null;

  /** Reads the picked file and brings it in as this search. */
  async function importFile(f: File | undefined) {
    if (!f || !valid) return;
    setBusy(true);
    setError(null);
    try {
      const read = await readReferenceFile(f, t);
      if ("error" in read) return setError(read.error);
      // The vault reads the screening as it stands, so what was changed
      // on screen goes first.
      if (!(await flush())) return setError(t("screening:import_refused"));
      onImported(await api.screeningImport(noteId, clean, day, read.text));
      onClose();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
      if (file.current) file.current.value = "";
    }
  }

  return (
    <Dialog
      open
      onClose={busy ? undefined : onClose}
      size="sm"
      title={edit ? t("screening:source_edit") : t("screening:source_new")}
      onSubmit={() => {
        if (!valid || busy) return;
        if (!edit) return file.current?.click();
        if (clean !== edit.name || day !== edit.date) onSave(edit.id, clean, day);
        onClose();
      }}
      actions={
        <>
          {edit && (
            <Button tone="error" onClick={() => (confirming ? onRemove(edit.id) : setConfirming(true))}>
              {confirming ? t("screening:source_remove_confirm") : t("screening:source_remove")}
            </Button>
          )}
          <Button onClick={onClose} disabled={busy}>
            {t("ui:cancel")}
          </Button>
          <Button type="submit" variant="filled" disabled={!valid || busy}>
            {edit ? t("matrix:save") : busy ? t("screening:importing") : t("screening:choose_file")}
          </Button>
        </>
      }
    >
      {confirming && <p className="qn-mx-dialog-note">{t("screening:source_remove_warning")}</p>}
      {!edit && <p className="qn-mx-dialog-note">{t("screening:source_new_body")}</p>}
      <div className="qn-mx-dialog-fields">
        <TextField
          autoFocus
          label={t("screening:source_name")}
          placeholder={t("screening:source_name_placeholder")}
          value={name}
          maxLength={MAX_SOURCE_NAME}
          onValue={setName}
        />
        <TextField
          label={t("screening:source_date")}
          placeholder={t("screening:source_date_placeholder")}
          helperText={t("screening:source_date_hint")}
          error={!validDay(day)}
          errorText={t("screening:source_date_invalid")}
          value={date}
          maxLength={10}
          onValue={setDate}
        />
      </div>
      {!edit && (
        <input
          ref={file}
          type="file"
          accept={REFERENCE_ACCEPT}
          hidden
          data-testid="arquivo-da-busca"
          onChange={(e) => void importFile(e.target.files?.[0])}
        />
      )}
      {error && <Alert severity="error">{error}</Alert>}
      <div role="status" aria-live="polite" className="qn-sr-only">
        {busy ? t("screening:importing") : ""}
      </div>
    </Dialog>
  );
}
