// The other door: answers from a model in the cloud, paid with the user's
// own Anthropic key. Off until they paste a key and switch it on; the key
// goes into the vault and never comes back to the window.
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { Alert, Button, Switch, TextField } from "../ui";
import { useApi } from "../lib/context";
import { useAlive } from "../lib/alive";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import type { CloudStatus } from "../lib/types";

/** The cloud model's settings: paste or forget the user's Anthropic key and switch the
 * cloud on or off. The key goes into the vault and never comes back to the window. */
export function CloudPanel({ onChanged, disabled }: { onChanged: () => void; disabled?: boolean }) {
  const api = useApi();
  const { t } = useT();
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [key, setKey] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // Each read of the status takes a number, and so does each change; a
  // read that comes back under an older number would show the panel as it
  // was before the change (the key field back after the key was kept), so
  // it is dropped.
  const reads = useRef(0);
  // Once the panel is closed, nothing that comes back is shown.
  const alive = useAlive();

  const load = useCallback(() => {
    const read = ++reads.current;
    api.cloudStatus().then(
      (s) => {
        if (alive.current && read === reads.current) setStatus(s);
      },
      (e) => {
        if (alive.current && read === reads.current) setError(errorText(e));
      },
    );
  }, [api, alive]);
  useEffect(load, [load]);

  /** Runs one change; says whether it went through and the panel is still open. */
  const act = async (p: () => Promise<void>): Promise<boolean> => {
    setBusy(true);
    reads.current++;
    let ok = false;
    try {
      await p();
      ok = true;
      if (alive.current) setError(null);
    } catch (e) {
      if (alive.current) setError(errorText(e));
    }
    // Closed meanwhile: the vault has the change, and nothing here is touched.
    if (!alive.current) return false;
    setBusy(false);
    load();
    onChanged();
    return ok;
  };

  const save = (e: FormEvent) => {
    e.preventDefault();
    if (!key.trim()) return;
    void act(() => api.cloudSetKey(key)).then((ok) => {
      // Out of the window as soon as the vault has it.
      if (ok) setKey("");
    });
  };

  return (
    <section
      aria-label={t("cloud:title")}
      style={{ border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: 24, padding: 16, display: "flex", flexDirection: "column", gap: 8 }}
    >
      <p className="qn-text" style={{ fontWeight: 650 }}>{t("cloud:title")}</p>
      <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
        {t("cloud:intro", { model: status?.model ?? "" })}
      </p>
      <p className="qn-text qn-muted" style={{ fontSize: 13 }}>{t("cloud:what_leaves")}</p>
      <p className="qn-text qn-muted" style={{ fontSize: 13 }}>{t("cloud:key_stays")}</p>
      {status && !status.has_key && (
        <form onSubmit={save} style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "flex-start" }}>
          <TextField
            type="password"
            label={t("cloud:key_label")}
            helperText={t("cloud:key_hint")}
            autoComplete="off"
            spellCheck={false}
            mono
            value={key}
            onValue={setKey}
            maxLength={300}
            disabled={busy || disabled}
            style={{ flex: 1 }}
          />
          <Button type="submit" variant="outlined" disabled={!key.trim() || busy || disabled}>
            {t("cloud:save_key")}
          </Button>
        </form>
      )}
      {status?.has_key && (
        <>
          <p className="qn-text" style={{ fontSize: 13 }}>{t("cloud:key_kept")}</p>
          <Switch
            checked={status.on}
            disabled={busy || disabled}
            onChange={(on) => void act(() => api.cloudUse(on))}
            label={t("cloud:use")}
          />
          <div>
            <Button tone="error" disabled={busy || disabled} onClick={() => void act(() => api.cloudForgetKey())}>
              {t("cloud:forget")}
            </Button>
          </div>
        </>
      )}
      {error && <Alert severity="error">{error}</Alert>}
    </section>
  );
}
