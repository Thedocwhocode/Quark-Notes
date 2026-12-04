// "Adicionar PDF", from a folder's menu: an article's PDF goes into the
// vault sealed with a key of its own, on a reference note. Rust reads the
// DOI and the details from the file, makes the note (or finds the one the
// vault already has for that article) and never keeps the same file or the
// same article twice; the window only picks the file and says what happened.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { isAppMessage, messageText, useT, type Vars } from "../i18n";
import type { Folder, PdfAdded } from "../lib/types";

/** The largest PDF the vault takes, as Rust checks it again. */
export const MAX_PDF_BYTES = 100 * 1024 * 1024;

export const PDF_ACCEPT = ".pdf,application/pdf";

/** What adding a PDF did, in words. */
export function pdfOutcome(r: PdfAdded, t: (key: string, vars?: Vars) => string): string {
  const title = r.note.title.trim() || t("notes:untitled");
  if (r.outcome === "already_kept") {
    const where = r.same_file
      ? t("attachments:already_same_file", { title })
      : t("attachments:already_same_article", { title });
    // The note that holds it may be in the trash, where the usual lists do
    // not show it; saying so keeps "it is already there" from reading as a
    // note that cannot be found.
    return r.note.trashed ? `${where} ${t("attachments:already_in_trash")}` : where;
  }
  const main = r.new_note ? t("attachments:kept_new_note", { title }) : t("attachments:kept_on_note", { title });
  if (r.doi_from === "metadata") return `${main} ${t("attachments:doi_from_metadata")}`;
  if (r.printed_doi) return `${main} ${t("attachments:doi_printed", { doi: r.printed_doi })}`;
  return main;
}

/** "Adicionar PDF": picks an article's PDF for `folder`; Rust puts it on the note the
 * vault has for the article or on a new one, and the dialog says what happened. */
export function PdfDialog({
  folder,
  onClose,
  onAdded,
  onChanged,
  onOpenNote,
  onRecordChanged,
}: {
  /** The folder; the dialog is open while it is set. */
  folder: Folder | null;
  onClose: () => void;
  /** After a PDF was kept: the list shows a new note, an open note its PDF. */
  onAdded: (r: PdfAdded & { outcome: "kept" }) => void;
  /** After a failure that left a new note in the folder: the list shows it. */
  onChanged: () => void;
  /** Opens the note, in the trash when that is where it is. */
  onOpenNote: (id: string, trashed: boolean) => void;
  /** The printed DOI went on the note's record: its text and the list are read again. */
  onRecordChanged?: (noteId: string) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const open = !!folder;
  const file = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<PdfAdded | null>(null);
  // The note made for a PDF that could then be neither kept nor taken back
  // to the trash: it is named, with a way to open it and delete it.
  const [left, setLeft] = useState<{ id: string; title: string } | null>(null);
  // "Acrescentar à ficha" for the DOI the pages print, once pressed.
  const [doiText, setDoiText] = useState<string | null>(null);
  // What a file picked in an earlier opening reports after the dialog
  // closed is not shown in the next one.
  const opening = useRef(0);

  useEffect(() => {
    if (!open) return;
    opening.current += 1;
    setBusy(false);
    setError(null);
    setResult(null);
    setLeft(null);
    setDoiText(null);
  }, [open]);

  async function addFile(f: File | undefined) {
    if (!f || !folder) return;
    const mine = opening.current;
    setBusy(true);
    setError(null);
    setResult(null);
    setLeft(null);
    setDoiText(null);
    try {
      // Too big a file is refused before it is read into memory at all.
      if (f.size > MAX_PDF_BYTES) {
        setError(t("errors:attachment_too_large", { megabytes: MAX_PDF_BYTES / (1024 * 1024) }));
        return;
      }
      const bytes = new Uint8Array(await f.arrayBuffer());
      const r = await api.addPdf(folder.id, f.name, bytes);
      // The note is in the vault whether or not this opening is still on
      // screen, so the list hears of it either way.
      if (r.outcome === "kept") onAdded(r);
      if (mine === opening.current) setResult(r);
    } catch (e) {
      // The reference was made, the file could not be kept, and the note
      // could not go to the trash: it is in the folder whether or not this
      // opening is still on screen, so the list hears of it either way.
      const note = isAppMessage(e) && e.code === "import_left_notes" ? e.notes?.[0] : undefined;
      if (note) onChanged();
      if (mine !== opening.current) return;
      if (note && isAppMessage(e)) {
        setLeft(note);
        setError(
          t("attachments:left_note", {
            title: note.title.trim() || t("notes:untitled"),
            cause: e.cause ? messageText(e.cause) : "",
          }),
        );
      } else {
        setError(errorText(e));
      }
    } finally {
      if (mine === opening.current) setBusy(false);
      if (file.current) file.current.value = "";
    }
  }

  // The person checked that the printed DOI is this article's: it goes on
  // the record, unless the record already has one, which Rust keeps.
  async function addDoi(noteId: string, doi: string) {
    const mine = opening.current;
    setBusy(true);
    setError(null);
    try {
      const r = await api.referenceUseDoi(noteId, doi);
      if (r.set.length > 0) onRecordChanged?.(noteId);
      if (mine !== opening.current) return;
      setDoiText(
        r.set.length > 0
          ? t("reference:doi_added", { doi: r.reference.doi })
          : t("reference:doi_kept", { doi: r.reference.doi }),
      );
    } catch (e) {
      if (mine === opening.current) setError(errorText(e));
    } finally {
      if (mine === opening.current) setBusy(false);
    }
  }

  const printed = result?.outcome === "kept" && !result.note.trashed ? result.printed_doi : null;
  return (
    <Dialog
      open={open}
      onClose={busy ? undefined : onClose}
      title={t("attachments:add_title")}
      size="sm"
      actions={
        <>
          <Button variant="text" onClick={onClose} disabled={busy}>
            {result ? t("attachments:close") : t("attachments:cancel")}
          </Button>
          {result && (
            <Button variant="tonal" onClick={() => onOpenNote(result.note.id, result.note.trashed)} disabled={busy}>
              {t("attachments:open_note")}
            </Button>
          )}
          {left && (
            <Button variant="tonal" onClick={() => onOpenNote(left.id, false)} disabled={busy}>
              {t("attachments:open_note")}
            </Button>
          )}
          <Button variant="filled" onClick={() => file.current?.click()} disabled={busy}>
            {busy ? t("attachments:adding") : t("attachments:choose_pdf")}
          </Button>
        </>
      }
    >
      <p>{t("attachments:add_body", { folder: folder?.name ?? "" })}</p>
      <input
        ref={file}
        type="file"
        accept={PDF_ACCEPT}
        hidden
        data-testid="arquivo-pdf"
        onChange={(e) => void addFile(e.target.files?.[0])}
      />
      {result && (
        <Alert severity={result.outcome === "kept" ? "success" : "info"}>{pdfOutcome(result, t)}</Alert>
      )}
      {result && printed && !doiText && (
        <Button variant="outlined" onClick={() => void addDoi(result.note.id, printed)} disabled={busy}>
          {t("reference:use_doi")}
        </Button>
      )}
      {doiText && <Alert severity="success">{doiText}</Alert>}
      {error && <Alert severity="error">{error}</Alert>}
      <div role="status" aria-live="polite" className="qn-sr-only">
        {busy ? t("attachments:adding") : ""}
      </div>
    </Dialog>
  );
}
