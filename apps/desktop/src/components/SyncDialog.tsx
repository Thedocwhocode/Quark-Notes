// Turns sync on or off and shows this vault's share code: the address
// other people use to share a note with you.
import { useEffect, useState } from "react";
import { Alert, Button, Chip, Dialog, IconButton, TextField, Tooltip } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { SyncInfo } from "../lib/types";
import { t as translate, useT, type I18n, messageText } from "../i18n";

/** The chip tone for each state color of `syncLabel`. */
const SYNC_TONE = { default: undefined, success: "success", warning: "warning", info: "primary" } as const;

/** Pass the `t` of `useT()` from a component, so the label follows a language change. */
export function syncLabel(info: SyncInfo | null, t: I18n["t"] = translate): {
  text: string;
  color: "default" | "success" | "warning" | "info";
} {
  if (!info || !info.enabled) return { text: t("sync:off"), color: "default" };
  if (info.account_closed) return { text: t("sync:account_closed"), color: "warning" };
  switch (info.state) {
    case "online":
      return { text: t("sync:online"), color: "success" };
    case "offline":
      return {
        text: info.retry_in_secs
          ? t("sync:offline_retry", { secs: info.retry_in_secs })
          : t("sync:offline"),
        color: "warning",
      };
    default:
      return { text: t("sync:connecting"), color: "info" };
  }
}

export interface SyncDialogProps {
  open: boolean;
  info: SyncInfo | null;
  onClose: () => void;
  /** The new state after turning sync on or off. */
  onChange?: (info: SyncInfo) => void;
  /** Opens contacts and devices. */
  onTrust?: () => void;
  /** Opens joining the new account after another device changed the keys. */
  onRelink?: () => void;
}

/** Turns sync on or off with a server address and shows this vault's share code. */
export function SyncDialog({
  open,
  info,
  onClose,
  onChange,
  onTrust,
  onRelink,
}: SyncDialogProps) {
  const api = useApi();
  const { t, tr, locale } = useT();
  const [server, setServer] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (open) {
      setServer(info?.server ?? "");
      setError(null);
      setCopied(false);
    }
  }, [open, info?.server]);

  const label = syncLabel(info, t);

  const run = async (f: () => Promise<SyncInfo>) => {
    setBusy(true);
    setError(null);
    try {
      onChange?.(await f());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const copy = async () => {
    if (!info) return;
    try {
      await navigator.clipboard.writeText(info.share_code);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="sm"
      title={t("sync:title")}
      contentStyle={{ gap: 16 }}
      actions={
        <>
          {info?.enabled && (
            <Button disabled={busy} onClick={() => run(() => api.syncDisable())}>
              {t("sync:disable")}
            </Button>
          )}
          {onTrust && <Button onClick={onTrust}>{t("sync:trust")}</Button>}
          <div style={{ flex: 1 }}/>
          <Button onClick={onClose}>{t("sync:close")}</Button>
          <Button
            variant="filled"
            disabled={busy || !server.trim() || (info?.enabled && server.trim() === info.server)}
            onClick={() => run(() => api.syncEnable(server.trim()))}
          >
            {info?.enabled ? t("sync:change_server") : t("sync:enable")}
          </Button>
        </>
      }
    >
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <p className="qn-text" style={{ fontSize: 14 }}>{t("sync:state")}</p>
          <Chip tone={SYNC_TONE[label.color]} label={label.text} />
        </div>
        {info?.account_closed && (
          <Alert severity="warning">
            <span style={{ display: "flex", flexDirection: "column", gap: 8, alignItems: "flex-start" }}>
              {t("sync:account_closed_detail")}
              {onRelink && (
                <Button variant="filled" onClick={onRelink}>
                  {t("sync:relink")}
                </Button>
              )}
            </span>
          </Alert>
        )}
        {info?.state === "offline" && info.error && !info.account_closed && (
          <Alert severity="warning">{messageText(info.error, locale)}</Alert>
        )}
        {info?.old_account_notice && (
          // Stays after the connection comes back, until dismissed: the other
          // devices still on the old account need the new 24 words.
          <Alert severity="warning">
            <span style={{ display: "flex", flexDirection: "column", gap: 8, alignItems: "flex-start" }}>
              {t(`sync:old_account_${info.old_account_notice}`)}
              <Button disabled={busy} onClick={() => run(() => api.syncDismissOldAccountNotice())}>
                {t("sync:old_account_dismiss")}
              </Button>
            </span>
          </Alert>
        )}
        <p className="qn-text" style={{ fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
          {t("sync:intro")}
        </p>
        <TextField
          label={t("sync:server_label")}
          placeholder={t("sync:server_placeholder")}
          value={server}
          onValue={setServer}
          disabled={busy}
        />
        <div>
          <p className="qn-text" style={{ fontWeight: 650, fontSize: 14, marginBottom: 4 }}>
            {t("sync:my_code")}
          </p>
          <p className="qn-text" style={{ fontSize: 13, color: "var(--md-sys-color-on-surface-variant)", marginBottom: 8 }}>
            {t("sync:my_code_hint")}
          </p>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <code style={{ flex: 1, fontSize: 12, padding: 8, borderRadius: 8, background: "color-mix(in srgb, var(--md-sys-color-on-surface) 6%, transparent)", overflowWrap: "anywhere" }}

              data-testid="share-code">
              {info?.share_code ?? "…"}
            </code>
            <Tooltip title={copied ? t("sync:copied") : t("sync:copy")}>
              <IconButton onClick={copy} label={t("sync:copy_code")} icon="content_copy" />
            </Tooltip>
          </div>
          <p className="qn-text" style={{ fontSize: 13, marginTop: 8 }}>
            {tr("sync:fingerprint", { fingerprint: <b>{info?.fingerprint ?? "…"}</b> })}
          </p>
        </div>
        {info?.enabled && !info.account_closed && onRelink && (
          // A device whose account was left open never hears "account
          // closed": joining the new keys stays one click away here.
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <p className="qn-text" style={{ fontSize: 13, flex: 1, color: "var(--md-sys-color-on-surface-variant)" }}>
              {t("sync:relink_elsewhere")}
            </p>
            <Button onClick={onRelink}>{t("sync:relink")}</Button>
          </div>
        )}
        {error && <Alert severity="error">{error}</Alert>}
    </Dialog>
  );
}
