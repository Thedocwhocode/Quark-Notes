// "Importar referências" and "Exportar referências", from a folder's menu:
// a library exported by Zotero, Mendeley or EndNote (BibTeX, RIS or
// CSL-JSON) becomes one note per article in the folder, and the folder's
// references go back out in any of the three formats. Rust reads and
// writes the formats and skips what the vault already has; the window only
// picks the file and shows what happened.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, Segmented } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { isAppMessage, useT } from "../i18n";
import type { Folder, ImportReport, ReferenceFormat } from "../lib/types";
import { REFERENCE_ACCEPT, readReferenceFile } from "../lib/referenceFile";
import { ZoteroImport } from "./ZoteroImport";
import { LeftNotes, type LeftNote } from "./LeftNotes";
import { GuardedLeftOut } from "./GuardedLeftOut";


const EXTENSION: Record<ReferenceFormat, string> = { bibtex: "bib", ris: "ris", "csl-json": "json" };

/** A file name for the export: the folder's name, made safe for any system. */
export function exportName(folder: string, format: ReferenceFormat): string {
  const base = folder
    .normalize("NFC")
    .replace(/[\\/:*?"<>|\u0000-\u001f]/g, "")
    .trim()
    .replace(/[. ]+$/, "");
  return `${base || "referencias"}.${EXTENSION[format]}`;
}

/** How many broken entries an import names; the rest are counted. */
const BROKEN_NAMED = 5;

/** "Importar referências" or "Exportar referências" for `folder`: reads a BibTeX, RIS
 * or CSL-JSON library into notes, or saves the folder's references in one of them. */
export function ReferencesDialog({
  mode,
  folder,
  onClose,
  onImported,
  onOpenNote,
  onChanged,
  left = [],
  onLeft,
}: {
  mode: "import" | "export";
  /** The folder; the dialog is open while it is set. */
  folder: Folder | null;
  onClose: () => void;
  /** After an import that added notes, so the list can show them. */
  onImported: (report: ImportReport) => void;
  /** Opens a note the dialog names (one an import could not trash). */
  onOpenNote?: (id: string) => void;
  /**
   * After an import that changed the folder without adding notes to show:
   * one that failed but left notes, or a Zotero import. `updated` names the
   * notes whose text changed, so their open editors reread them; it is left
   * out when that is not known (after a failure).
   */
  onChanged?: (updated?: string[]) => void;
  /**
   * The notes failed imports left in this folder and nobody has trashed
   * yet. The workspace keeps them, so they are still listed after the
   * dialog closes (to open one of them) and opens again.
   */
  left?: LeftNote[];
  /** Notes a failed import into `folderId` could not trash. */
  onLeft?: (folderId: string, notes: LeftNote[]) => void;
}) {
  const api = useApi();
  const { t, fmt } = useT();
  const open = !!folder;
  const file = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  // True while the Zotero part reads Zotero or imports from it.
  const [zoteroBusy, setZoteroBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<ImportReport | null>(null);
  const [format, setFormat] = useState<ReferenceFormat>("bibtex");
  const [copied, setCopied] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  // How many sensitive notes' records the last export left out, and how to
  // export again with them, once the person says so (phase 20, 8b2b).
  const [leftOut, setLeftOut] = useState<{ count: number; again: () => void } | null>(null);
  // What an import or export started in an earlier opening reports after
  // the dialog closed is not shown in the next one.
  const opening = useRef(0);

  useEffect(() => {
    if (!open) return;
    opening.current += 1;
    setBusy(false);
    setZoteroBusy(false);
    setError(null);
    setReport(null);
    setCopied(false);
    setSaved(null);
    setLeftOut(null);
  }, [open, mode]);

  /** The first broken entries by line and key, and how many more there are. */
  const brokenList = (broken: ImportReport["broken"]) => {
    const named = broken.slice(0, BROKEN_NAMED).map((b) => (b.key ? t("references:broken_entry", { line: b.line, key: b.key }) : t("references:broken_line", { line: b.line })));
    const more = broken.length - named.length;
    return fmt.list(more > 0 ? [...named, t("references:broken_more", { count: more })] : named);
  };

  async function importFile(f: File | undefined) {
    if (!f || !folder) return;
    const mine = opening.current;
    setBusy(true);
    setError(null);
    setReport(null);
    try {
      const read = await readReferenceFile(f, t);
      if ("error" in read) {
        if (mine === opening.current) setError(read.error);
        return;
      }
      const r = await api.importReferences(folder.id, read.text);
      if (mine !== opening.current) return;
      setReport(r);
      if (r.added.length > 0) onImported(r);
    } catch (e) {
      // The notes are in the folder whether or not this opening is still
      // on screen, so they are handed on either way.
      const notes = isAppMessage(e) ? (e.notes ?? []) : [];
      if (notes.length > 0) {
        onLeft?.(folder.id, notes);
        onChanged?.();
      }
      if (mine === opening.current) setError(errorText(e));
    } finally {
      if (mine === opening.current) setBusy(false);
      if (file.current) file.current.value = "";
    }
  }

  // One export at a time, a copy or a save: `get` asks Rust for it, `handOn`
  // hands it on (says whether that worked), and `again` repeats it with the
  // sensitive notes' records in, once the person says yes. A copy holds
  // the dialog busy until the text reaches the clipboard, so a save or
  // another format cannot start in between.
  async function exportOnce<T extends { leftOut: number }>(
    get: (f: Folder) => Promise<T>,
    handOn: (out: T, current: () => boolean) => Promise<boolean>,
    again: () => void,
  ) {
    if (!folder) return;
    const mine = opening.current;
    const current = () => mine === opening.current;
    setBusy(true);
    setError(null);
    setCopied(false);
    setSaved(null);
    setLeftOut(null);
    try {
      const out = await get(folder);
      if (!current()) return;
      if ((await handOn(out, current)) && current() && out.leftOut > 0) setLeftOut({ count: out.leftOut, again });
    } catch (e) {
      if (current()) setError(errorText(e));
    } finally {
      if (current()) setBusy(false);
    }
  }

  // Copies the export; `guarded` puts in the sensitive notes' records.
  const copy = (guarded = false): Promise<void> =>
    exportOnce(
      (f) => api.exportReferences(f.id, format, guarded),
      async (out, current) => {
        try {
          await navigator.clipboard.writeText(out.text);
        } catch {
          if (current()) setError(t("references:copy_failed"));
          return false;
        }
        if (current()) setCopied(true);
        return true;
      },
      () => void copy(true),
    );

  // The window cannot save a file on its own in every system, so Rust
  // writes it to the Downloads folder, under a name not taken there.
  const save = (guarded = false): Promise<void> =>
    exportOnce(
      (f) => api.saveReferences(f.id, format, exportName(f.name, format), guarded),
      async (out) => {
        setSaved(out.path);
        return true;
      },
      () => void save(true),
    );

  const title = mode === "import" ? t("references:import_title") : t("references:export_title");
  return (
    <Dialog
      open={open}
      onClose={busy || zoteroBusy ? undefined : onClose}
      title={title}
      size="sm"
      actions={
        mode === "import" ? (
          <>
            <Button variant="text" onClick={onClose} disabled={busy || zoteroBusy}>
              {report ? t("references:close") : t("references:cancel")}
            </Button>
            <Button variant="filled" onClick={() => file.current?.click()} disabled={busy || zoteroBusy}>
              {busy ? t("references:importing") : t("references:choose_file")}
            </Button>
          </>
        ) : (
          <>
            <Button variant="text" onClick={onClose} disabled={busy}>
              {t("references:close")}
            </Button>
            <Button variant="tonal" onClick={() => void copy()} disabled={busy}>
              {t("references:copy")}
            </Button>
            <Button variant="filled" onClick={() => void save()} disabled={busy}>
              {t("references:save")}
            </Button>
          </>
        )
      }
    >
      {mode === "import" ? (
        <>
          <p>{t("references:import_body", { folder: folder?.name ?? "" })}</p>
          <input
            ref={file}
            type="file"
            accept={REFERENCE_ACCEPT}
            hidden
            data-testid="arquivo-de-referencias"
            onChange={(e) => void importFile(e.target.files?.[0])}
          />
          {report && (
            <Alert severity={report.broken.length > 0 ? "warning" : report.added.length > 0 ? "success" : "info"}>
              {report.added.length > 0
                ? t("references:imported", { count: report.added.length })
                : t("references:nothing_new")}
              {report.duplicates > 0 && " " + t("references:duplicates", { count: report.duplicates })}
              {report.broken.length > 0 && " " + t("references:broken", { count: report.broken.length, list: brokenList(report.broken) })}
            </Alert>
          )}
          {folder && (
            <ZoteroImport
              folder={folder}
              disabled={busy}
              onBusy={setZoteroBusy}
              onChanged={(updated) => onChanged?.(updated)}
              onLeft={(notes) => onLeft?.(folder.id, notes)}
            />
          )}
        </>
      ) : (
        <>
          <p>{t("references:export_body", { folder: folder?.name ?? "" })}</p>
          <Segmented<ReferenceFormat>
            aria-label={t("references:format")}
            value={format}
            onChange={(f) => {
              if (busy) return;
              setFormat(f);
              setCopied(false);
              setSaved(null);
              setLeftOut(null);
            }}
            options={[
              // i18n-ignore: the formats' own names
              { value: "bibtex", text: "BibTeX", disabled: busy },
              // i18n-ignore
              { value: "ris", text: "RIS", disabled: busy },
              // i18n-ignore
              { value: "csl-json", text: "CSL-JSON", disabled: busy },
            ]}
          />
          {copied && <Alert severity="success">{t("references:copied")}</Alert>}
          {saved && <Alert severity="success">{t("references:saved", { path: saved })}</Alert>}
          {/* Gone the moment the dialog is asked to close, not at the end of
              its closing animation: a password checked meanwhile then puts
              nothing on the clipboard. */}
          {open && leftOut && (
            <GuardedLeftOut
              text={t("references:left_out_guarded", { count: leftOut.count })}
              onInclude={leftOut.again}
              busy={busy}
            />
          )}
        </>
      )}
      {error && <Alert severity="error">{error}</Alert>}
      {mode === "import" && left.length > 0 && !error && (
        <Alert severity="info">{t("references:left_hint", { count: left.length })}</Alert>
      )}
      {mode === "import" && <LeftNotes notes={left} disabled={busy || zoteroBusy} onOpenNote={onOpenNote} />}
      <div role="status" aria-live="polite" className="qn-sr-only">
        {busy ? (mode === "import" ? t("references:importing") : t("references:exporting")) : ""}
      </div>
    </Dialog>
  );
}
