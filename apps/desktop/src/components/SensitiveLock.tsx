// The password box shown in place of a sensitive note while the drawer of
// sensitive notes is closed (phase 20, deliverable 8b). Like the second
// lock on a filing cabinet: the vault is already open, and this drawer
// asks for the key once more before it shows what it holds.
import { useState } from "react";
import { Alert, Button, Icon } from "../ui";
import { useT } from "../i18n";
import { errorText } from "../lib/api";
import { isTyping } from "../lib/typing";
import { PasswordField, usePasswordSubmit } from "./PasswordFields";

/** Asks for the vault password to open the sensitive notes; `unlock`
 * rejects with Rust's error, shown under the box. `intro` says why it is
 * asked when it is not a note being opened. */
export function SensitiveLock({ title, unlock, intro }: { title: string; unlock: (password: string) => Promise<void>; intro?: string }) {
  const { t } = useT();
  const { pw, setPw, busy, error, submit } = usePasswordSubmit(unlock);
  // The box also shows beside a search being typed, whose next letters
  // would land in the password.
  const [takesCursor] = useState(() => !isTyping());

  return (
    <div style={{ height: "100%", display: "grid", placeItems: "center", padding: 16, overflow: "auto" }}>
      <form onSubmit={submit} style={{ width: "100%", maxWidth: 400 }} aria-label={t("sensitive:lock_title")}>
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <div style={{ display: "flex", gap: 12, alignItems: "center" }}>
            <Icon name="lock" />
            <p className="qn-title" style={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>
              {title || t("sensitive:untitled")}
            </p>
          </div>
          <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
            {intro ?? t("sensitive:lock_intro")}
          </p>
          <PasswordField label={t("password:label")} autoComplete="current-password" autoFocus={takesCursor} value={pw} onValue={setPw} />
          {error != null && <Alert severity="error">{errorText(error)}</Alert>}
          <Button type="submit" variant="filled" disabled={!pw || busy}>
            {busy ? t("sensitive:opening") : t("sensitive:open")}
          </Button>
        </div>
      </form>
    </div>
  );
}
