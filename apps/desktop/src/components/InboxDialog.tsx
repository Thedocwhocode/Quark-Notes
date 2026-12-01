// Notes other people offered to share. Nothing enters the vault until it
// is accepted here.
import { useState } from "react";
import { Alert, Button, Chip, Dialog } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { IncomingShare } from "../lib/types";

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
    <Dialog open={open} onClose={onClose} size="sm" title="Compartilhados com você" actions={<Button onClick={onClose}>Fechar</Button>}>
      <p className="qn-text" style={{ fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
        Antes de aceitar, confira com a pessoa se a impressão digital é a dela.
      </p>
      {shares.length === 0 ? (
        <p className="qn-text" style={{ fontSize: 14, paddingTop: 16, paddingBottom: 16 }}>Nenhum convite pendente.</p>
      ) : (
        <div role="list" className="qn-rows">
          {shares.map((s) => (
            <div role="listitem" className="qn-row" key={s.id} style={{ alignItems: "flex-start" }}>
              <div className="qn-row-main">
                <span>{`${s.title || "Sem título"}${s.kind === "canvas" ? " (quadro)" : ""}`}</span>
                <div className="qn-row-meta" style={{ flexDirection: "column", alignItems: "flex-start", gap: 4 }}>
                  <span>
                    De: {s.from_name ? <b>{s.from_name}</b> : "pessoa sem nome"}
                    {" · "}impressão digital {s.from_fingerprint}
                  </span>
                  <span style={{ display: "flex", gap: 4, flexWrap: "wrap" }}>
                    <Chip outlined label={s.role === "reader" ? "Só leitura" : "Pode editar"} />
                    {s.verified_sender ? (
                      <Chip tone="success" label="Pessoa verificada" />
                    ) : s.known_sender ? (
                      <Chip label="Já conhecida" />
                    ) : (
                      <Chip tone="warning" label="Pessoa nova: confira a impressão digital" />
                    )}
                  </span>
                </div>
              </div>
              <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
                <Button disabled={busy} onClick={() => answer(s, false)}>
                  Recusar
                </Button>
                <Button variant="filled" disabled={busy} onClick={() => answer(s, true)}>
                  Aceitar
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
