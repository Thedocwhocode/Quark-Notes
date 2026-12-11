// "Importar do Zotero", inside "Importar referências": reads the
// collections of the Zotero installed on this computer (its local API,
// which the person turns on in Zotero), lets the person tick the ones to
// bring, and imports them into the folder. Importing the same collections
// again brings the notes up to date; the ticks are remembered per folder
// on this device, inside the vault (Rust keeps them, never the web view),
// so "keep up to date" is one click. Rust reads Zotero and
// writes the vault; the window only lists and reports.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Checkbox } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { isAppMessage, useT } from "../i18n";
import type { Folder, ZoteroCollection, ZoteroReport } from "../lib/types";
import type { LeftNote } from "./ReferencesDialog";

/** A collection with how deep it sits, for the indented list. */
export type Placed = { collection: ZoteroCollection; depth: number };

/** The collections in tree order: each one followed by those inside it,
 * in Zotero's order. A collection whose parent is not listed goes at the
 * top, and a cycle (a damaged library) never loops. */
export function treeOrder(list: ZoteroCollection[]): Placed[] {
  const keys = new Set(list.map((c) => c.key));
  const children = new Map<string | null, ZoteroCollection[]>();
  for (const c of list) {
    const parent = c.parent && keys.has(c.parent) && c.parent !== c.key ? c.parent : null;
    children.set(parent, [...(children.get(parent) ?? []), c]);
  }
  const out: Placed[] = [];
  const seen = new Set<string>();
  // An explicit stack, so a very deep library cannot overflow the call stack.
  const stack: Placed[] = (children.get(null) ?? []).map((c) => ({ collection: c, depth: 0 })).reverse();
  while (stack.length > 0) {
    const top = stack.pop()!;
    if (seen.has(top.collection.key)) continue;
    seen.add(top.collection.key);
    out.push(top);
    const inner = children.get(top.collection.key) ?? [];
    for (let i = inner.length - 1; i >= 0; i--) stack.push({ collection: inner[i], depth: top.depth + 1 });
  }
  // What a cycle cut off from the top still gets listed, at the top.
  for (const c of list) if (!seen.has(c.key)) out.push({ collection: c, depth: 0 });
  return out;
}

/** The Zotero part of the import dialog for `folder`. */
export function ZoteroImport({
  folder,
  disabled,
  onBusy,
  onChanged,
  onLeft,
}: {
  folder: Folder;
  /** True while the dialog's own file import runs. */
  disabled: boolean;
  /** Tells the dialog when Zotero is being read, so it is not closed meanwhile. */
  onBusy: (busy: boolean) => void;
  /**
   * After an import that added or changed notes, or that failed (it may have
   * written some notes before it stopped). `updated` names the notes whose
   * text changed, so their open editors reread them; it is left out after a
   * failure, when which notes changed is not known.
   */
  onChanged: (updated?: string[]) => void;
  /** Notes a failed import could not trash, as the file import hands them on. */
  onLeft?: (notes: LeftNote[]) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const [list, setList] = useState<Placed[] | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState<"list" | "import" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<ZoteroReport | null>(null);
  // A reading started for another folder (the dialog reopened) is dropped.
  const opening = useRef(0);

  useEffect(() => {
    opening.current += 1;
    setList(null);
    setPicked(new Set());
    setBusy(null);
    setError(null);
    setReport(null);
  }, [folder.id]);

  useEffect(() => onBusy(busy !== null), [busy, onBusy]);
  // Gone from the dialog, it holds nothing busy.
  useEffect(() => () => onBusy(false), [onBusy]);

  async function load() {
    const mine = opening.current;
    setBusy("list");
    setError(null);
    setReport(null);
    try {
      const library = await api.zoteroCollections(folder.id);
      if (mine !== opening.current) return;
      setList(treeOrder(library.collections));
      setPicked(new Set(library.picked));
    } catch (e) {
      if (mine === opening.current) setError(errorText(e));
    } finally {
      if (mine === opening.current) setBusy(null);
    }
  }

  async function importPicked() {
    if (!list) return;
    const mine = opening.current;
    // In the list's order, so the notes come in the order the person sees.
    const keys = list.map((p) => p.collection.key).filter((k) => picked.has(k));
    if (keys.length === 0) return;
    setBusy("import");
    setError(null);
    setReport(null);
    try {
      const r = await api.zoteroImport(folder.id, keys);
      if (r.added.length > 0 || r.updated.length > 0) onChanged(r.updated);
      if (mine === opening.current) setReport(r);
    } catch (e) {
      // A failed import may have written notes before it stopped, so the
      // folder is reloaded whatever the error. Notes it could not trash are
      // named by the error and handed on.
      const notes = isAppMessage(e) ? (e.notes ?? []) : [];
      if (notes.length > 0) onLeft?.(notes);
      onChanged();
      if (mine === opening.current) setError(errorText(e));
    } finally {
      if (mine === opening.current) setBusy(null);
    }
  }

  const off = disabled || busy !== null;
  return (
    <section className="qn-zotero" aria-label={t("references:zotero_title")}>
      <h3>{t("references:zotero_title")}</h3>
      <p>{t("references:zotero_body", { folder: folder.name })}</p>
      {list === null ? (
        <Button variant="tonal" onClick={() => void load()} disabled={off}>
          {busy === "list" ? t("references:zotero_reading") : t("references:zotero_read")}
        </Button>
      ) : list.length === 0 ? (
        <Alert severity="info">{t("references:zotero_empty")}</Alert>
      ) : (
        <>
          <ul className="qn-zotero-list">
            {list.map(({ collection: c, depth }) => (
              <li key={c.key} style={{ paddingInlineStart: `${depth * 1.25}rem` }}>
                <Checkbox
                  checked={picked.has(c.key)}
                  disabled={off}
                  label={t("references:zotero_collection", { name: c.name || t("references:zotero_unnamed"), count: c.items })}
                  onChange={(on) =>
                    setPicked((s) => {
                      const next = new Set(s);
                      if (on) next.add(c.key);
                      else next.delete(c.key);
                      return next;
                    })
                  }
                />
              </li>
            ))}
          </ul>
          <Button variant="filled" onClick={() => void importPicked()} disabled={off || picked.size === 0}>
            {busy === "import" ? t("references:importing") : t("references:zotero_import", { count: picked.size })}
          </Button>
        </>
      )}
      {report && (
        <Alert severity={report.added.length > 0 || report.updated.length > 0 ? "success" : "info"}>
          {zoteroSummary(report, t)}
        </Alert>
      )}
      {error && <Alert severity="error">{error}</Alert>}
    </section>
  );
}

/** One sentence per thing that happened, in a fixed order. */
export function zoteroSummary(r: ZoteroReport, t: ReturnType<typeof useT>["t"]): string {
  const parts: string[] = [];
  if (r.added.length > 0) parts.push(t("references:imported", { count: r.added.length }));
  if (r.updated.length > 0) parts.push(t("references:zotero_updated", { count: r.updated.length }));
  if (r.unchanged > 0) parts.push(t("references:zotero_unchanged", { count: r.unchanged }));
  if (r.duplicates > 0) parts.push(t("references:duplicates", { count: r.duplicates }));
  if (r.read_only > 0) parts.push(t("references:zotero_read_only", { count: r.read_only }));
  return parts.length > 0 ? parts.join(" ") : t("references:zotero_nothing");
}
