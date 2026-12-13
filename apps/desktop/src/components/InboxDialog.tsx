// Notes other people offered to share, and people on your shared notes
// who say they changed keys. Nothing enters the vault, and nobody new
// reaches your notes, until it is accepted here.
import { useState } from "react";
import { Alert, Button, Chip, Dialog } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { IncomingHandover, IncomingShare } from "../lib/types";
import { useT } from "../i18n";

/** Note kinds whose name in the inbox says what they are, as "Title (board)". */
const TAGGED_KINDS = new Set(["canvas", "table", "mindmap", "dashboard", "code", "matrix", "screening", "manuscript"]);

export interface InboxDialogProps {
  open: boolean;
  shares: IncomingShare[];
  /** Members of your shared notes who changed keys. */
  handovers?: IncomingHandover[];
  /** Accepting a change of keys needs the sync server. */
  online?: boolean;
  onClose: () => void;
  /** Called after an answer, with the accepted note's id (if accepted). */
  onAnswered: (acceptedNote: string | null) => void;
}

/** Shares offered by other people and notices of changed keys from people on our notes,
 * each to accept or turn down. Nothing changes until one is accepted here. */
export function InboxDialog({
  open,
  shares,
  handovers = [],
  online = false,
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

  const answerHandover = async (h: IncomingHandover, accept: boolean) => {
    setBusy(true);
    setError(null);
    try {
      if (accept) await api.handoverAccept(h.id);
      else await api.handoverDecline(h.id);
      onAnswered(null);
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
      {handovers.length > 0 && (
        <div role="list" aria-label={t("inbox:moved_title")} className="qn-rows">
          {handovers.map((h) => (
            <div role="listitem" className="qn-row" key={`h${h.id}`} style={{ alignItems: "flex-start" }}>
              <div className="qn-row-main">
                <span>{tr("inbox:moved", { name: h.moved_from_name ? <b>{h.moved_from_name}</b> : t("inbox:unnamed") })}</span>
                <div className="qn-row-meta" style={{ flexDirection: "column", alignItems: "flex-start", gap: 4 }}>
                  <span>{t("inbox:moved_fingerprint", { fingerprint: h.from_fingerprint })}</span>
                  <span>{t("inbox:moved_notes", { count: h.notes.length, notes: h.notes.map((n) => n || t("inbox:untitled")).join(", ") })}</span>
                  {h.disputed && <Alert severity="warning">{t("inbox:moved_disputed")}</Alert>}
                  {!online && !h.disputed && <span>{t("inbox:moved_offline")}</span>}
                </div>
              </div>
              <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
                <Button disabled={busy} onClick={() => answerHandover(h, false)}>
                  {t("inbox:decline")}
                </Button>
                <Button variant="filled" disabled={busy || !online || h.disputed} onClick={() => answerHandover(h, true)}>
                  {t("inbox:accept")}
                </Button>
              </div>
            </div>
          ))}
        </div>
      )}
      {shares.length === 0 && handovers.length === 0 ? (
        <p className="qn-text" style={{ fontSize: 14, paddingTop: 16, paddingBottom: 16 }}>{t("inbox:none")}</p>
      ) : (
        <div role="list" className="qn-rows">
          {shares.map((s) => (
            <div role="listitem" className="qn-row" key={s.id} style={{ alignItems: "flex-start" }}>
              <div className="qn-row-main">
                <span>{TAGGED_KINDS.has(s.kind) ? t(`inbox:${s.kind}_title`, { title: s.title || t("inbox:untitled") }) : s.title || t("inbox:untitled")}</span>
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
