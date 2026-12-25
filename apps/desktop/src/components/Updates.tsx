// New versions of the app (v0.11.0). Two places show them: a small card in
// the corner when the app found one by itself, and the "Versão do app" part
// of "Segurança", with the switch and the button to look now. Both follow
// the same two clicks: download, then restart. Rust does the work and
// checks the signature (`src-tauri/src/updates.rs`); here are only the words.
import { useCallback, useEffect, useState } from "react";
import { Alert, Button, Dialog, Progress, Switch } from "../ui";
import { useApi } from "../lib/context";
import { errorText, type Api } from "../lib/api";
import { vaultLocks } from "../lib/session";
import { useT } from "../i18n";
import type { UpdateView } from "../lib/types";

export interface Updates {
  view: UpdateView | null;
  /** The view as Rust just gave it. */
  setView: (v: UpdateView) => void;
  /** The percentage downloaded, or null when nothing is being downloaded. */
  progress: number | null;
  installing: boolean;
  error: string | null;
  download: () => void;
  install: () => void;
}

/** How often the window asks about a download that began before it was here
 * (the vault was locked and opened again meanwhile). */
const ASK_EVERY_MS = 2_000;

/** Where the new versions stand. On opening it lets Rust look by itself, which
 * happens only if the person allows it and it is time; a look that fails then
 * says nothing, because nobody asked for it. `onClosed` runs when the update
 * failed after closing the vault (Windows refused to open the installer). */
export function useUpdates(api: Api, onClosed: () => void): Updates {
  const [view, setView] = useState<UpdateView | null>(null);
  const [progress, setProgress] = useState<number | null>(null);
  const [installing, setInstalling] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    /** Shows what Rust answered, unless the screen is gone. */
    const show = (v: UpdateView) => alive && setView(v);
    api.updateLook(false).then(show, () => api.updateView().then(show, () => undefined));
    return () => {
      alive = false;
    };
  }, [api]);
  const underWay = progress === null && !!view?.downloading;
  useEffect(() => {
    if (!underWay) return;
    const timer = setInterval(() => api.updateView().then(setView, () => undefined), ASK_EVERY_MS);
    return () => clearInterval(timer);
  }, [api, underWay]);
  const download = useCallback(() => {
    setError(null);
    setProgress(0);
    api
      .updateDownload(setProgress)
      .then(() => api.updateView())
      .then(setView, (e) => setError(errorText(e)))
      .finally(() => setProgress(null));
  }, [api]);
  const install = useCallback(() => {
    setError(null);
    setInstalling(true);
    // On success the app closes and opens again: only a refusal comes back.
    api.updateInstall().catch(async (e) => {
      setError(errorText(e));
      setInstalling(false);
      const status = await api.vaultStatus().catch(() => "unlocked");
      if (status === "unlocked") return;
      vaultLocks.mark();
      onClosed();
    });
  }, [api, onClosed]);
  return { view, setView, progress, installing, error, download, install };
}

/** The version found and its next step: download it, wait, or restart. */
function UpdateSteps({ updates }: { updates: Updates }) {
  const { t } = useT();
  const { view, progress, installing, error, download, install } = updates;
  if (!view?.found) return null;
  return (
    <div className="qn-stack-sm" role="status">
      <p className="qn-text qn-strong" style={{ margin: 0 }}>
        {view.downloaded ? t("updates:downloaded", { version: view.found }) : t("updates:found", { version: view.found })}
      </p>
      <p className="qn-caption qn-muted" style={{ margin: 0 }}>
        {view.downloaded ? t("updates:restart_hint", { current: view.current }) : t("updates:download_hint", { current: view.current })}
      </p>
      {error && <Alert severity="error">{error}</Alert>}
      {progress !== null || view.downloading ? (
        <Progress kind="linear" value={progress === null ? undefined : progress / 100} aria-label={t("updates:downloading")} />
      ) : (
        <div>
          <Button variant="filled" disabled={installing} onClick={view.downloaded ? install : download}>
            {view.downloaded ? t("updates:restart") : t("updates:download")}
          </Button>
        </div>
      )}
    </div>
  );
}

/** The card in the corner, there while a new version waits; "Agora não"
 * puts it away until the vault opens again. While the new version is being
 * installed a dialog covers the window, so nothing is typed that the
 * restart would lose. */
export function UpdateCard({ updates }: { updates: Updates }) {
  const { t } = useT();
  const [away, setAway] = useState(false);
  return (
    <>
      {!away && updates.view?.found && (
        <section className="qn-paper qn-outline qn-update-card" aria-label={t("updates:title")}>
          <UpdateSteps updates={updates} />
          <Button onClick={() => setAway(true)}>{t("updates:not_now")}</Button>
        </section>
      )}
      <Dialog open={updates.installing} size="xs" title={t("updates:installing")}>
        <p className="qn-text" style={{ margin: 0 }}>
          {t("updates:installing_hint")}
        </p>
        <Progress kind="linear" aria-label={t("updates:installing")} />
      </Dialog>
    </>
  );
}

/** The part of "Segurança" about the app's version. A copy run from the
 * source code cannot update itself and shows only its number. */
export function UpdatePanel({ updates }: { updates: Updates }) {
  const api = useApi();
  const { t } = useT();
  const { view, setView } = updates;
  const [looking, setLooking] = useState(false);
  const [newest, setNewest] = useState(false);
  const [error, setError] = useState<{ text: string; severity: "error" | "info" } | null>(null);
  if (!view) return null;
  /** Runs one call to Rust and shows how things stand after it, or why it failed. */
  const run = (call: Promise<UpdateView>, after: (v: UpdateView) => void = () => undefined) => {
    setError(null);
    setNewest(false);
    setLooking(true);
    call
      .then(
        (v) => {
          setView(v);
          after(v);
        },
        // The site had nothing to give: news, not a failure of this computer.
        (e) => setError({ text: errorText(e), severity: /^update_none_/.test((e as { code?: string } | null)?.code ?? "") ? "info" : "error" }),
      )
      .finally(() => setLooking(false));
  };
  return (
    <section className="qn-stack-sm" aria-label={t("updates:title")}>
      <p className="qn-text qn-strong" style={{ margin: 0 }}>
        {t("updates:title")}
      </p>
      <p className="qn-small">
        {view.ready ? t("updates:current", { version: view.current }) : t("updates:current_source", { version: view.current })}
      </p>
      {view.ready && (
        <>
          <Switch
            checked={view.auto}
            disabled={looking}
            label={t("updates:auto")}
            onChange={(on) => run(api.updateSetAuto(on).then(() => api.updateView()))}
          />
          <p className="qn-caption qn-muted" style={{ margin: 0 }}>
            {t("updates:auto_hint")}
          </p>
          {!view.found && (
            <div>
              <Button variant="outlined" disabled={looking} onClick={() => run(api.updateLook(true), (v) => setNewest(!v.found))}>
                {t("updates:look")}
              </Button>
            </div>
          )}
          {newest && <Alert severity="success">{t("updates:newest")}</Alert>}
          {error && <Alert severity={error.severity}>{error.text}</Alert>}
          <UpdateSteps updates={updates} />
        </>
      )}
    </section>
  );
}
