// Notes other people offered to share. Nothing enters the vault until it
// is accepted here.
import { useState } from "react";
import { Alert, Button, Chip, Dialog } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { IncomingShare } from "../lib/types";
import { useT } from "../i18n";

export interface InboxDialogProps {
  open: boolean;
  shares: IncomingShare[];
  onClose: () => void;
  /** Called after an answer, with the accepted note's id (if accepted). */
  onAnswered: (acceptedNote: string | null) => void;
}

export function InboxDialog({
  open,
  shares,
  onClose,
  onAnswered,
}: InboxDialogProps) {
  const api = useApi();
  const { t, tr } = useT();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const answer = async (s: IncomingShare, accept: boolean) => {
    setBusy(true);
    setError(null);
    try {
      if (accept) onAnswered(await api.shareAccept(s.id));
      else {
        await api.shareDecline(s.id);
        onAnswered(null);
      }
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} size="sm" title={t("inbox:title")} actions={<Button onClick={onClose}>{t("ui:close")}</Button>}>
      <p className="qn-text" style={{ fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
        {t("inbox:check_fingerprint")}
      </p>
      {shares.length === 0 ? (
        <p className="qn-text" style={{ fontSize: 14, paddingTop: 16, paddingBottom: 16 }}>{t("inbox:none")}</p>
      ) : (
        <div role="list" className="qn-rows">
          {shares.map((s) => (
            <div role="listitem" className="qn-row" key={s.id} style={{ alignItems: "flex-start" }}>
              <div className="qn-row-main">
                <span>{s.kind === "canvas" ? t("inbox:canvas_title", { title: s.title || t("inbox:untitled") }) : s.title || t("inbox:untitled")}</span>
                <div className="qn-row-meta" style={{ flexDirection: "column", alignItems: "flex-start", gap: 4 }}>
                  <span>
                    {tr("inbox:from", {
                      name: s.from_name ? <b>{s.from_name}</b> : t("inbox:unnamed"),
                      fingerprint: s.from_fingerprint,
                    })}
                  </span>
                  <span style={{ display: "flex", gap: 4, flexWrap: "wrap" }}>
                    <Chip outlined label={s.role === "reader" ? t("inbox:reader") : t("inbox:editor")} />
                    {s.verified_sender ? (
                      <Chip tone="success" label={t("inbox:verified")} />
                    ) : s.known_sender ? (
                      <Chip label={t("inbox:known")} />
                    ) : (
                      <Chip tone="warning" label={t("inbox:new_person")} />
                    )}
                  </span>
                </div>
              </div>
              <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
                <Button disabled={busy} onClick={() => answer(s, false)}>
                  {t("inbox:decline")}
                </Button>
                <Button variant="filled" disabled={busy} onClick={() => answer(s, true)}>
                  {t("inbox:accept")}
                </Button>
              </div>
            </div>
          ))}
        </div>
      )}
      {error && <Alert severity="error">{error}</Alert>}
    </Dialog>
  );
}
