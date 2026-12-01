// Turns sync on or off and shows this vault's share code: the address
// other people use to share a note with you.
import { useEffect, useState } from "react";
import { Alert, Button, Chip, Dialog, IconButton, TextField, Tooltip } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { SyncInfo } from "../lib/types";

/** The chip tone for each state color of `syncLabel`. */
export const SYNC_TONE = { default: undefined, success: "success", warning: "warning", info: "primary" } as const;

export function syncLabel(info: SyncInfo | null): {
  text: string;
  color: "default" | "success" | "warning" | "info";
} {
  if (!info || !info.enabled) return { text: "Desligada", color: "default" };
  switch (info.state) {
    case "online":
      return { text: "Sincronizado", color: "success" };
    case "offline":
      return {
        text: info.retry_in_secs
          ? `Sem conexão (nova tentativa em ${info.retry_in_secs} s)`
          : "Sem conexão",
        color: "warning",
      };
    default:
      return { text: "Conectando…", color: "info" };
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
}

export function SyncDialog({
  open,
  info,
  onClose,
  onChange,
  onTrust,
}: SyncDialogProps) {
  const api = useApi();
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

  const label = syncLabel(info);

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
      title="Sincronização e compartilhamento"
      contentStyle={{ gap: 16 }}
      actions={
        <>
          {info?.enabled && (
            <Button disabled={busy} onClick={() => run(() => api.syncDisable())}>
              Desligar
            </Button>
          )}
          {onTrust && <Button onClick={onTrust}>Contatos e aparelhos</Button>}
          <div style={{ flex: 1 }}/>
          <Button onClick={onClose}>Fechar</Button>
          <Button
            variant="filled"
            disabled={busy || !server.trim() || (info?.enabled && server.trim() === info.server)}
            onClick={() => run(() => api.syncEnable(server.trim()))}
          >
            {info?.enabled ? "Trocar servidor" : "Ligar sincronização"}
          </Button>
        </>
      }
    >
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <p className="qn-text" style={{ fontSize: 14 }}>Estado:</p>
          <Chip tone={SYNC_TONE[label.color]} label={label.text} />
        </div>
        {info?.state === "offline" && info.error && (
          <Alert severity="warning">{info.error}</Alert>
        )}
        <p className="qn-text" style={{ fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
          O servidor só recebe pacotes que já saem cifrados deste computador:
          ele não lê suas notas nem os títulos. Sem servidor, tudo continua
          funcionando offline.
        </p>
        <TextField
          label="Endereço do servidor"
          placeholder="wss://sync.exemplo.com/v1/sync"
          value={server}
          onValue={setServer}
          disabled={busy}
        />
        <div>
          <p className="qn-text" style={{ fontWeight: 650, fontSize: 14, marginBottom: 4 }}>
            Meu código de compartilhamento
          </p>
          <p className="qn-text" style={{ fontSize: 13, color: "var(--md-sys-color-on-surface-variant)", marginBottom: 8 }}>
            Envie este código a quem vai compartilhar uma nota com você. Confira
            a impressão digital por um canal confiável (em pessoa ou por
            telefone).
          </p>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <code style={{ flex: 1, fontSize: 12, padding: 8, borderRadius: 8, background: "color-mix(in srgb, var(--md-sys-color-on-surface) 6%, transparent)", overflowWrap: "anywhere" }}

              data-testid="share-code">
              {info?.share_code ?? "…"}
            </code>
            <Tooltip title={copied ? "Copiado" : "Copiar"}>
              <IconButton onClick={copy} label="Copiar código" icon="content_copy" />
            </Tooltip>
          </div>
          <p className="qn-text" style={{ fontSize: 13, marginTop: 8 }}>
            Impressão digital: <b>{info?.fingerprint ?? "…"}</b>
          </p>
        </div>
        {error && <Alert severity="error">{error}</Alert>}
    </Dialog>
  );
}
