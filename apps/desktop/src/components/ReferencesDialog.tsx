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
import { ZoteroImport } from "./ZoteroImport";

/** What the file picker offers; Rust tells the format from the text. */
const REFERENCE_ACCEPT = ".bib,.bibtex,.ris,.json,.txt";

/** The largest file the import takes, as Rust checks it again. */
export const MAX_IMPORT_BYTES = 20 * 1024 * 1024;

/** A note a failed import could not move to the trash. */
export type LeftNote = { id: string; title: string };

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
  const { t } = useT();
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
  }, [open, mode]);

  async function importFile(f: File | undefined) {
    if (!f || !folder) return;
    const mine = opening.current;
    setBusy(true);
    setError(null);
    setReport(null);
    try {
      // Too big a file is refused before it is read into memory at all.
      if (f.size > MAX_IMPORT_BYTES) {
        setError(t("errors:import_too_large", { megabytes: MAX_IMPORT_BYTES / (1024 * 1024) }));
        return;
      }
      let text: string;
      try {
        // A file in another encoding (Latin-1, Windows-1252) would come in
        // with its accents turned into replacement marks; it is refused.
        text = new TextDecoder("utf-8", { fatal: true }).decode(await f.arrayBuffer());
      } catch {
        if (mine === opening.current) setError(t("references:not_utf8"));
        return;
      }
      const r = await api.importReferences(folder.id, text);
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

  // The copy holds the dialog busy until the text reaches the clipboard,
  // so a save or another format cannot start in between.
  async function copy() {
    if (!folder) return;
    const mine = opening.current;
    setBusy(true);
    setError(null);
    setCopied(false);
    setSaved(null);
    try {
      const text = await api.exportReferences(folder.id, format);
      if (mine !== opening.current) return;
      try {
        await navigator.clipboard.writeText(text);
        if (mine === opening.current) setCopied(true);
      } catch {
        if (mine === opening.current) setError(t("references:copy_failed"));
      }
    } catch (e) {
      if (mine === opening.current) setError(errorText(e));
    } finally {
      if (mine === opening.current) setBusy(false);
    }
  }

  // The window cannot save a file on its own in every system, so Rust
  // writes it to the Downloads folder, under a name not taken there.
  async function save() {
    if (!folder) return;
    const mine = opening.current;
    setBusy(true);
    setError(null);
    setCopied(false);
    setSaved(null);
    try {
      const path = await api.saveReferences(folder.id, format, exportName(folder.name, format));
      if (mine === opening.current) setSaved(path);
    } catch (e) {
      if (mine === opening.current) setError(errorText(e));
    } finally {
      if (mine === opening.current) setBusy(false);
    }
  }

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
            <Alert severity={report.added.length > 0 ? "success" : "info"}>
              {report.added.length > 0
                ? t("references:imported", { count: report.added.length })
                : t("references:nothing_new")}
              {report.duplicates > 0 && " " + t("references:duplicates", { count: report.duplicates })}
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
        </>
      )}
      {error && <Alert severity="error">{error}</Alert>}
      {mode === "import" && left.length > 0 && !error && (
        <Alert severity="info">{t("references:left_hint", { count: left.length })}</Alert>
      )}
      {mode === "import" && left.length > 0 && (
        <details className="qn-left-notes">
          <summary>{t("references:left_notes", { count: left.length })}</summary>
          <ul>
            {left.map((n) => {
              const title = n.title.trim() || t("notes:untitled");
              return (
                <li key={n.id}>
                  <span>{title}</span>
                  {onOpenNote && (
                    <Button
                      variant="text"
                      aria-label={t("references:open_note_label", { title })}
                      onClick={() => onOpenNote(n.id)}
                    >
                      {t("references:open_note")}
                    </Button>
                  )}
                </li>
              );
            })}
          </ul>
        </details>
      )}
      <div role="status" aria-live="polite" className="qn-sr-only">
        {busy ? (mode === "import" ? t("references:importing") : t("references:exporting")) : ""}
      </div>
    </Dialog>
  );
}
