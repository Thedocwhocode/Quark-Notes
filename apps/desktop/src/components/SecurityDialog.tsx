// "Segurança" (phase 20, deliverable 8): this device's protections of the
// vault: how long the vault may sit unused before it closes by itself
// (automatic logoff), kept at once on this device only (the vault's local
// part, not synced: each computer has its own risk), and the access diary
// of the sensitive notes (8c), "Seus dados": everything exported in
// open formats (8d), "Apagar a conta" (8d2b), and the app's version (v0.11.0).
import { useEffect, useState } from "react";
import { Alert, Button, Dialog, Select } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import { AccessLog } from "./AccessLog";
import { ExportEverything } from "./ExportEverything";
import { DeleteAccount } from "./DeleteAccount";
import { UpdatePanel, type Updates } from "./Updates";
import type { AccountDeleteReport } from "../lib/types";

/** The waits offered, in minutes; 0 is never. Rust takes up to 480. */
const IDLE_CHOICES = [0, 5, 10, 15, 30, 60, 120, 240, 480] as const;

/** The dialog of this device's protections, open while `open` is true;
 * `onDeleted` gets the report once "Apagar a conta" erased the vault. */
export function SecurityDialog({ open, onClose, onDeleted = () => undefined, updates }: { open: boolean; onClose: () => void; onDeleted?: (r: AccountDeleteReport) => void; updates?: Updates }) {
  const api = useApi();
  const { t } = useT();
  const [minutes, setMinutes] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  // One save at a time, so the field always shows what the vault kept.
  const [saving, setSaving] = useState(false);

  // Read again at each opening: a restore may have changed it.
  useEffect(() => {
    if (!open) return;
    let alive = true;
    setError(null);
    api.vaultIdleMinutes().then(
      (m) => alive && setMinutes(m),
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [api, open]);

  /** Keeps a new wait; the field shows it only once the vault took it. */
  const keep = (next: number) => {
    if (saving) return;
    setError(null);
    setSaving(true);
    api
      .vaultSetIdleMinutes(next)
      .then(
        () => setMinutes(next),
        (e) => setError(errorText(e)),
      )
      .finally(() => setSaving(false));
  };

  // A wait kept by an older choice list still shows, under its own number.
  const choices: number[] = minutes === null || (IDLE_CHOICES as readonly number[]).includes(minutes) ? [...IDLE_CHOICES] : [...IDLE_CHOICES, minutes].sort((a, b) => a - b);

  return (
    <Dialog open={open} onClose={onClose} title={t("security:title")} actions={<Button onClick={onClose}>{t("security:close")}</Button>}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <p className="qn-text" style={{ margin: 0 }}>
          {t("security:idle_intro")}
        </p>
        {minutes !== null && (
          <>
            <Select<string>
              label={t("security:idle_label")}
              value={String(minutes)}
              disabled={saving}
              style={{ maxWidth: 280 }}
              options={choices.map((m) => ({ value: String(m), label: m === 0 ? t("security:idle_never") : t("security:idle_minutes", { count: m }) }))}
              onChange={(m) => keep(Number(m))}
            />
            <p className="qn-caption qn-muted" style={{ margin: 0 }}>
              {t("security:idle_hint")}
            </p>
            {minutes === 0 && <Alert severity="warning">{t("security:idle_never_warning")}</Alert>}
          </>
        )}
        {error && <Alert severity="error">{error}</Alert>}
        {updates && <UpdatePanel updates={updates} />}
        <AccessLog open={open} />
        <ExportEverything open={open} />
        <DeleteAccount open={open} onDeleted={onDeleted} />
      </div>
    </Dialog>
  );
}
