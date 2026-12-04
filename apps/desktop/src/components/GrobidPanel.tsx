// Where the person's own GROBID server runs, when they want one. The
// address is checked in Rust (plain http only for this computer; nothing
// rides along in it) and kept in the vault on this device alone, never
// synced. Nothing is sent from here: the record panel's button does that.
import { useState, type FormEvent } from "react";
import { Alert, Button, TextField } from "../ui";
import { useApi } from "../lib/context";
import { useAlive } from "../lib/alive";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import type { GrobidView } from "../lib/types";

/** Sets or forgets this device's GROBID server; Rust checks the address and keeps it
 * in the vault on this device only. */
export function GrobidPanel({
  server,
  onChanged,
  disabled,
}: {
  /** The server set now, or null. */
  server: GrobidView | null;
  /** The server kept (or forgotten), as Rust checked it. */
  onChanged: (server: GrobidView | null) => void;
  disabled?: boolean;
}) {
  const api = useApi();
  const { t } = useT();
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // These settings close with the record panel, which can happen while the
  // vault is still keeping the address.
  const alive = useAlive();

  const act = async (value: string | null) => {
    setBusy(true);
    setError(null);
    try {
      const kept = await api.grobidSet(value);
      // The record panel outlives these settings and its button needs the
      // server the vault now holds, so it hears of it even once they close.
      onChanged(kept);
      if (alive.current) setUrl("");
    } catch (e) {
      if (alive.current) setError(errorText(e));
    } finally {
      if (alive.current) setBusy(false);
    }
  };

  const save = (e: FormEvent) => {
    e.preventDefault();
    if (!url.trim()) return;
    void act(url);
  };

  return (
    <section
      aria-label={t("reference:grobid_settings")}
      style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 6 }}
    >
      <span className="qn-text" style={{ fontSize: 13, fontWeight: 500 }}>
        {t("reference:grobid_settings")}
      </span>
      <span className="qn-text qn-muted" style={{ fontSize: 12 }}>
        {t("reference:grobid_settings_intro")}
      </span>
      {server ? (
        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          <span className="qn-text" style={{ fontSize: 13, overflowWrap: "anywhere" }}>
            {server.local
              ? t("reference:grobid_current_local", { url: server.url })
              : t("reference:grobid_current_remote", { url: server.url })}
          </span>
          <Button tone="error" variant="text" disabled={busy || disabled} onClick={() => void act(null)}>
            {t("reference:grobid_forget")}
          </Button>
        </div>
      ) : (
        <form onSubmit={save} style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "flex-start" }}>
          <TextField
            label={t("reference:grobid_url_label")}
            helperText={t("reference:grobid_url_hint")}
            autoComplete="off"
            spellCheck={false}
            mono
            value={url}
            onValue={setUrl}
            maxLength={200}
            disabled={busy || disabled}
            style={{ flex: 1 }}
          />
          <Button type="submit" variant="outlined" disabled={!url.trim() || busy || disabled}>
            {t("reference:grobid_save")}
          </Button>
        </form>
      )}
      {error && <Alert severity="error">{error}</Alert>}
    </section>
  );
}
