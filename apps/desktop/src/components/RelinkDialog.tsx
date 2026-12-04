// Another device changed the vault's master key, and the sync server closed
// this device's account. It is like coming home after the locks were
// changed: your things are still inside, and with the new key (the new 24
// words, from whoever changed them) you get back in and carry along what
// you wrote here while away.
import { useEffect, useState } from "react";
import { Alert, Button, Dialog, TextField } from "../ui";
import { useApi } from "../lib/context";
import { useAlive } from "../lib/alive";
import { useT } from "../i18n";
import { errorText } from "../lib/api";
import type { CarryLeft } from "../lib/types";
import { PasswordField } from "./PasswordFields";

/** Brings this device back after another device changed the vault's master key: the new
 * 24 words and this device's password join the new account, and `onDone` hears what is left
 * to carry over. */
export function RelinkDialog({ open, onClose, onDone }: { open: boolean; onClose: () => void; onDone: (left: CarryLeft | null) => void }) {
  const api = useApi();
  const { t } = useT();
  const [phrase, setPhrase] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The window can close (the vault locked) while the server answers.
  const alive = useAlive();

  useEffect(() => {
    if (!open) {
      setPhrase("");
      setPassword("");
      setError(null);
    }
  }, [open]);

  const count = phrase.trim().split(/\s+/).filter(Boolean).length;
  const valid = count === 24 && !!password;

  async function submit() {
    if (!valid) return;
    setBusy(true);
    setError(null);
    try {
      await api.vaultRelink(phrase.trim().toLowerCase(), password);
      const left = await api.carryLeft().catch(() => null);
      if (alive.current) onDone(left);
    } catch (e) {
      if (alive.current) setError(errorText(e));
    } finally {
      if (alive.current) setBusy(false);
    }
  }

  return (
    <Dialog
      open={open}
      onClose={busy ? undefined : onClose}
      size="sm"
      title={t("keys:relink_title")}
      onSubmit={submit}
      actions={
        <>
          <Button onClick={onClose} disabled={busy}>
            {t("keys:later")}
          </Button>
          <Button type="submit" variant="filled" disabled={!valid || busy}>
            {busy ? t("keys:relinking") : t("keys:relink")}
          </Button>
        </>
      }
    >
      <div className="qn-stack">
        <p className="qn-small">{t("keys:relink_intro")}</p>
        <p className="qn-small qn-muted">{t("keys:relink_kept")}</p>
        <TextField
          label={t("keys:relink_words")}
          multiline
          rows={3}
          autoFocus
          mono
          value={phrase}
          onValue={setPhrase}
          helperText={t("vault:words_typed", { n: count })}
          spellCheck={false}
          autoComplete="off"
        />
        <PasswordField label={t("keys:relink_password")} autoComplete="current-password" value={password} onValue={setPassword} />
        {error && <Alert severity="error">{error}</Alert>}
      </div>
    </Dialog>
  );
}

/** What to tell the person once this device joined the new keys. */
export function carryNotice(left: CarryLeft | null, t: (key: string, vars?: Record<string, string | number>) => string): string {
  if (!left || (left.notes === 0 && left.files === 0)) return t("keys:relinked");
  if (left.waiting_for_owners > 0)
    return t("keys:relinked_waiting", { count: left.waiting_for_owners });
  return t("keys:relinked_carrying", { count: left.notes + left.files });
}
