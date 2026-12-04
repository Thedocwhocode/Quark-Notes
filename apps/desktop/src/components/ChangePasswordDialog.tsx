// Changing the vault password. The current one is asked first, so a
// computer left unlocked cannot have its password swapped by whoever sits
// down at it (the same re-authentication MedGap and Vaga Zero ask for).
// The 24 words do not change: they still open the vault afterwards.
import { useEffect, useState } from "react";
import { Alert, Button, Dialog } from "../ui";
import { useApi } from "../lib/context";
import { useT } from "../i18n";
import { errorText } from "../lib/api";
import { NewPasswordField, PasswordField, usePasswordCheck } from "./PasswordFields";

/** Changes the vault's password after asking for the current one; the 24 words still
 * open the vault afterwards. */
export function ChangePasswordDialog({ open, onClose, onChanged }: { open: boolean; onClose: () => void; onChanged: () => void }) {
  const api = useApi();
  const { t } = useT();
  const [current, setCurrent] = useState("");
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const check = usePasswordCheck(pw);

  useEffect(() => {
    if (!open) {
      setCurrent("");
      setPw("");
      setPw2("");
      setError(null);
    }
  }, [open]);

  const mismatch = pw2.length > 0 && pw !== pw2;
  const valid = !!current && !!check?.ok && pw === pw2;

  async function submit() {
    if (!valid) return;
    setBusy(true);
    setError(null);
    try {
      await api.changePassword(current, pw);
      onChanged();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog
      open={open}
      onClose={busy ? undefined : onClose}
      size="xs"
      title={t("password:change_title")}
      onSubmit={submit}
      actions={
        <>
          <Button onClick={onClose} disabled={busy}>
            {t("ui:cancel")}
          </Button>
          <Button type="submit" variant="filled" disabled={!valid || busy}>
            {busy ? t("password:changing") : t("password:change")}
          </Button>
        </>
      }
    >
      <div className="qn-stack">
        <p className="qn-small qn-muted">{t("password:device_only")}</p>
        <PasswordField label={t("password:current")} autoComplete="current-password" autoFocus value={current} onValue={setCurrent} />
        <NewPasswordField label={t("password:new_password")} value={pw} onChange={setPw} check={check} />
        <PasswordField
          label={t("password:repeat_new")}
          autoComplete="new-password"
          value={pw2}
          onValue={setPw2}
          error={mismatch}
          helperText={mismatch ? t("password:mismatch") : " "}
        />
        {error && <Alert severity="error">{error}</Alert>}
      </div>
    </Dialog>
  );
}
