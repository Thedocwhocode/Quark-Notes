// "Exportar como site" (phase 19, deliverable 2), from a folder's menu:
// the text notes the person ticks become a small static site in a new
// folder in Downloads, to open in a browser or put on any host. Nothing is
// ticked at first, because publishing is a choice made note by note; the
// warning says what the copy is (out of the vault, without encryption) and
// what deleting it does not do (take a hosted copy down).
//
// Rust renders the pages and writes the files; this dialog lists the
// notes, has the pages cleaned and built (site/build.ts) and shows where
// the site went.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Checkbox, Dialog } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import type { Folder, NoteSummary } from "../lib/types";
import { buildSite } from "../site/build";

/** "Exportar como site" for `folder`; open while `folder` is set. */
export function SiteDialog({ folder, onClose }: { folder: Folder | null; onClose: () => void }) {
  const api = useApi();
  const { t, locale } = useT();
  const open = !!folder;
  const [notes, setNotes] = useState<NoteSummary[] | null>(null);
  const [chosen, setChosen] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  // What a load or an export started in an earlier opening reports after
  // the dialog closed is not shown in the next one.
  const opening = useRef(0);

  useEffect(() => {
    if (!folder) return;
    const mine = ++opening.current;
    setNotes(null);
    setChosen(new Set());
    setBusy(false);
    setError(null);
    setSaved(null);
    api
      .notes(folder.id)
      .then((all) => {
        if (mine === opening.current) setNotes(all.filter((n) => n.kind === "doc" && !n.trashed));
      })
      .catch((e) => {
        if (mine === opening.current) setError(errorText(e));
      });
  }, [folder, api]);

  // Ticks or unticks one note; a new choice hides the last "saved" line.
  function toggle(id: string, on: boolean) {
    setSaved(null);
    setChosen((old) => {
      const next = new Set(old);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });
  }

  // Rust renders the pages, the window cleans and builds them, Rust writes
  // the folder; a failure at any step is shown, and nothing half made stays.
  async function exportSite() {
    if (!notes || chosen.size === 0) return;
    const mine = opening.current;
    // In the order the list shows them.
    const ids = notes.filter((n) => chosen.has(n.id)).map((n) => n.id);
    setBusy(true);
    setError(null);
    setSaved(null);
    const outcome = await api
      .sitePages(ids, t("site:unpublished"), t("site:untitled"))
      .then((pages) => api.saveSite(buildSite(pages, { lang: locale, index: t("site:index_title"), home: t("site:home") })))
      .then(
        (path) => ({ path }),
        (e: unknown) => ({ error: errorText(e) }),
      );
    if (mine !== opening.current) return;
    setBusy(false);
    if ("path" in outcome) setSaved(outcome.path);
    else setError(outcome.error);
  }

  const all = notes !== null && notes.length > 0 && chosen.size === notes.length;
  return (
    <Dialog
      open={open}
      onClose={busy ? undefined : onClose}
      title={t("site:title")}
      size="sm"
      actions={
        <>
          <Button variant="text" onClick={onClose} disabled={busy}>
            {t("site:close")}
          </Button>
          <Button variant="filled" onClick={() => void exportSite()} disabled={busy || chosen.size === 0}>
            {busy ? t("site:exporting") : t("site:export", { count: chosen.size })}
          </Button>
        </>
      }
    >
      <p>{t("site:body", { folder: folder?.name ?? "" })}</p>
      <Alert severity="warning">{t("site:warning")}</Alert>
      {notes === null && !error && <p>{t("site:loading")}</p>}
      {notes !== null && notes.length === 0 && <p>{t("site:no_notes")}</p>}
      {notes !== null && notes.length > 0 && (
        <>
          <Checkbox
            checked={all}
            disabled={busy}
            onChange={(on) => {
              setSaved(null);
              setChosen(on ? new Set(notes.map((n) => n.id)) : new Set());
            }}
            label={t("site:all")}
          />
          <div role="group" aria-label={t("site:notes")} className="qn-site-notes">
            {notes.map((n) => (
              <Checkbox
                key={n.id}
                checked={chosen.has(n.id)}
                disabled={busy}
                onChange={(on) => toggle(n.id, on)}
                label={n.title || t("site:untitled")}
              />
            ))}
          </div>
        </>
      )}
      {saved && <Alert severity="success">{t("site:saved", { path: saved })}</Alert>}
      {error && <Alert severity="error">{error}</Alert>}
      <div role="status" aria-live="polite" className="qn-sr-only">
        {busy ? t("site:exporting") : ""}
      </div>
    </Dialog>
  );
}
