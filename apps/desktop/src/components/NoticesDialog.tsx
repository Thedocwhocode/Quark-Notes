// "Avisos do sistema" (phase 13, deliverable 3b; docs/PLANEJADOR.md,
// section 12): this device's choices for the system notices. Reminders of
// tasks and the end of a Pomodoro phase show as the system's own notices,
// even with the window minimized; here they are turned off, made to hide the
// task's text, or tried out. Each switch is kept at once, on this device
// only (the vault's local part, not synced).
import { useEffect, useState } from "react";
import { Alert, Button, Dialog, Switch } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import type { ReminderPrefs } from "../lib/types";

/** The dialog of this device's notice choices, open while `open` is true. */
export function NoticesDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const api = useApi();
  const { t } = useT();
  const [prefs, setPrefs] = useState<ReminderPrefs | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tested, setTested] = useState(false);
  // While a choice is being kept, the switches wait: each save sends the
  // whole record, so a second change built on the old one would undo the
  // first. Likewise one test at a time, so its answer is the one shown.
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);

  // Read again at each opening: another window or a restore may have changed them.
  useEffect(() => {
    if (!open) return;
    let alive = true;
    setError(null);
    setTested(false);
    api.noticesPrefs().then(
      (p) => alive && setPrefs(p),
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [api, open]);

  /** Keeps a change; the switch shows it only once the vault took it. */
  const keep = (next: ReminderPrefs) => {
    if (saving) return;
    setError(null);
    setSaving(true);
    api
      .noticesSetPrefs(next)
      .then(
        () => setPrefs(next),
        (e) => setError(errorText(e)),
      )
      .finally(() => setSaving(false));
  };
  /** Sends a sample notice; its answer is either "sent" or the refusal. */
  const test = () => {
    if (testing) return;
    setError(null);
    setTested(false);
    setTesting(true);
    api
      .noticesTest()
      .then(
        () => setTested(true),
        (e) => setError(errorText(e)),
      )
      .finally(() => setTesting(false));
  };

  return (
    <Dialog open={open} onClose={onClose} title={t("notices:title")} actions={<Button onClick={onClose}>{t("notices:close")}</Button>}>
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <p className="qn-text" style={{ margin: 0 }}>
          {t("notices:intro")}
        </p>
        {prefs && (
          <>
            <Switch checked={prefs.on} disabled={saving} label={t("notices:on")} onChange={(on) => keep({ ...prefs, on })} />
            <Switch checked={prefs.private} disabled={saving || !prefs.on} label={t("notices:private")} onChange={(p) => keep({ ...prefs, private: p })} />
            <p className="qn-caption qn-muted" style={{ margin: 0 }}>
              {t("notices:private_hint")}
            </p>
            <div>
              <Button icon="notifications" disabled={testing} onClick={test}>
                {t("notices:test")}
              </Button>
            </div>
          </>
        )}
        {tested && <Alert severity="info">{t("notices:tested")}</Alert>}
        {error && <Alert severity="error">{error}</Alert>}
      </div>
    </Dialog>
  );
}
