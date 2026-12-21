// "Apagar a conta" in "Segurança" (phase 20, deliverable 8d2b): the account
// deleted on the sync server and this computer's vault erased, notes,
// files, meetings and access diary together, with a receipt saved in
// Downloads. It cannot be undone, so it asks three times over: a press to
// open it (with the advice to export first), the vault password, and a
// word typed by hand. Nothing is deleted when any step fails: the server
// must say the account is gone before this computer erases anything.
import { useEffect, useState } from "react";
import { Alert, Button, TextField } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { AccountDeleteReport } from "../lib/types";
import { useT } from "../i18n";
import { PasswordField, usePasswordSubmit } from "./PasswordFields";

/** The "Apagar a conta" section, closed again each time `open` turns true;
 * `onDeleted` gets the report once the vault is gone. */
export function DeleteAccount({ open, onDeleted }: { open: boolean; onDeleted: (r: AccountDeleteReport) => void }) {
  const api = useApi();
  const { t } = useT();
  const [asking, setAsking] = useState(false);
  const [word, setWord] = useState("");
  const { pw, setPw, busy, error, submit } = usePasswordSubmit(async (password) => {
    onDeleted(await api.accountDelete(password));
  });

  // Each opening starts closed and empty: a password typed before stays out.
  useEffect(() => {
    if (!open) return;
    setAsking(false);
    setWord("");
    setPw("");
  }, [open, setPw]);

  // The word is compared as typed, apart from spaces and case.
  const wordOk = word.trim().toLocaleUpperCase() === t("security:delete_word").toLocaleUpperCase();

  return (
    <section aria-labelledby="qn-delete-title" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <h3 id="qn-delete-title" className="qn-text" style={{ margin: 0, fontWeight: 700 }}>
        {t("security:delete_title")}
      </h3>
      <p className="qn-caption qn-muted" style={{ margin: 0 }}>
        {t("security:delete_intro")}
      </p>
      {!asking ? (
        <Button tone="error" onClick={() => setAsking(true)} style={{ alignSelf: "flex-start" }}>
          {t("security:delete_start")}
        </Button>
      ) : (
        <form onSubmit={submit} style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <Alert severity="warning">{t("security:delete_warning")}</Alert>
          <PasswordField label={t("password:label")} autoComplete="current-password" autoFocus value={pw} onValue={setPw} />
          <TextField label={t("security:delete_word_label", { word: t("security:delete_word") })} value={word} onValue={setWord} disabled={busy} autoComplete="off" />
          {busy && <p className="qn-caption qn-muted" style={{ margin: 0 }}>{t("security:delete_waiting")}</p>}
          {error != null && <Alert severity="error">{errorText(error)}</Alert>}
          <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
            <Button disabled={busy} onClick={() => setAsking(false)}>
              {t("security:delete_cancel")}
            </Button>
            <Button type="submit" variant="filled" tone="error" disabled={busy || !pw || !wordOk}>
              {busy ? t("security:delete_busy") : t("security:delete_confirm")}
            </Button>
          </div>
        </form>
      )}
    </section>
  );
}
