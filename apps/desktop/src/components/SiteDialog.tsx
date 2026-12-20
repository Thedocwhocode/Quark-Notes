// "Exportar como site" (phase 19, deliverable 2), from a folder's menu:
// the text notes the person ticks become a small static site in a new
// folder in Downloads, to open in a browser or put on any host. Nothing is
// ticked at first, because publishing is a choice made note by note; the
// warning says what the copy is (out of the vault, without encryption) and
// what deleting it does not do (take a hosted copy down).
//
// Rust renders the pages and writes the files; this dialog lists the
// notes, has the pages cleaned and built (site/build.ts) and shows where
// the site went. A sensitive note (phase 20, 8b2b) stays out of the site
// unless the person says so after the export, in the notice that counts
// what was left out ("Incluir mesmo assim", which asks for the drawer).
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Checkbox, Dialog } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import type { Folder, NoteSummary } from "../lib/types";
import { buildSite } from "../site/build";
import { noteSaves } from "../lib/noteSaves";
import { GuardedLeftOut } from "./GuardedLeftOut";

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
  // How many sensitive notes the last export left out.
  const [leftOut, setLeftOut] = useState(0);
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
    setLeftOut(0);
    api
      .notes(folder.id)
      .then((all) => {
        if (mine === opening.current) setNotes(all.filter((n) => n.kind === "doc" && !n.trashed));
      })
      .catch((e) => {
        if (mine === opening.current) setError(errorText(e));
      });
  }, [folder, api]);

  // Ticks or unticks one note; a new choice hides the last export's lines.
  function toggle(id: string, on: boolean) {
    setSaved(null);
    setLeftOut(0);
    setChosen((old) => {
      const next = new Set(old);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });
  }

  // Closes the dialog, also mid-export: an export still on its way is
  // dropped (see `exportSite`), so closing never waits on the engine.
  function close() {
    opening.current++;
    onClose();
  }

  // Every change already typed in the chosen notes is stored first, so the
  // pages hold it; a change the vault refused and the person has not yet
  // discarded stops the export (only the person clears that mark). Then
  // Rust renders the pages, the window cleans and builds them, and Rust
  // writes the folder; a failure at any step is shown, nothing half made
  // stays, and an export whose dialog was closed meanwhile saves nothing.
  // `guarded`: the sensitive notes go in too, the person's yes. Without it
  // they are left out and counted; with only sensitive notes chosen, no
  // site is written.
  async function exportSite(guarded = false) {
    if (!notes || chosen.size === 0) return;
    const mine = opening.current;
    // In the order the list shows them.
    const ids = notes.filter((n) => chosen.has(n.id)).map((n) => n.id);
    setBusy(true);
    setError(null);
    setSaved(null);
    // A try with the sensitive notes keeps the count until it succeeds,
    // so a failed one still offers to include them.
    if (!guarded) setLeftOut(0);
    await Promise.all(ids.map((id) => noteSaves.settle(id)));
    if (mine !== opening.current) return;
    const refused = ids.filter((id) => noteSaves.refused(id)).length;
    if (refused > 0) {
      setBusy(false);
      setError(t("site:refused_block", { count: refused }));
      return;
    }
    const outcome = await api
      .sitePages(ids, t("site:unpublished"), t("site:untitled"), guarded)
      .then(async ({ pages, leftOut }) => {
        if (mine !== opening.current || pages.length === 0) return { path: null, leftOut: leftOut.length };
        const path = await api.saveSite(buildSite(pages, { lang: locale, index: t("site:index_title"), home: t("site:home") }));
        return { path, leftOut: leftOut.length };
      })
      .catch((e: unknown) => ({ error: errorText(e) }));
    if (mine !== opening.current) return;
    setBusy(false);
    if ("error" in outcome) {
      setError(outcome.error);
      return;
    }
    setLeftOut(outcome.leftOut);
    if (outcome.path !== null) setSaved(outcome.path);
  }

  const all = notes !== null && notes.length > 0 && chosen.size === notes.length;
  // Sensitive notes listed, said up front: the export leaves them out.
  const sensitive = notes?.filter((n) => n.guarded).length ?? 0;
  return (
    <Dialog
      open={open}
      onClose={close}
      title={t("site:title")}
      size="sm"
      actions={
        <>
          <Button variant="text" onClick={close}>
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
              setLeftOut(0);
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
      {sensitive > 0 && <p>{t("site:sensitive_hint", { count: sensitive })}</p>}
      {saved && <Alert severity="success">{t("site:saved", { path: saved })}</Alert>}
      {open && leftOut > 0 && (
        <GuardedLeftOut text={t("site:left_out_guarded", { count: leftOut })} onInclude={() => void exportSite(true)} busy={busy} />
      )}
      {error && <Alert severity="error">{error}</Alert>}
      <div role="status" aria-live="polite" className="qn-sr-only">
        {busy ? t("site:exporting") : ""}
      </div>
    </Dialog>
  );
}
