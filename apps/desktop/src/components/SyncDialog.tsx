// Turns sync on or off and shows this vault's share code: the address
// other people use to share a note with you.
import { useEffect, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import ContentCopy from "@mui/icons-material/ContentCopy";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { SyncInfo } from "../lib/types";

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
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth>
      <DialogTitle>Sincronização e compartilhamento</DialogTitle>
      <DialogContent sx={{ display: "flex", flexDirection: "column", gap: 2 }}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
          <Typography sx={{ fontSize: 14 }}>Estado:</Typography>
          <Chip size="small" color={label.color} label={label.text} />
        </Box>
        {info?.state === "offline" && info.error && (
          <Alert severity="warning">{info.error}</Alert>
        )}
        <Typography sx={{ fontSize: 14, color: "text.secondary" }}>
          O servidor só recebe pacotes que já saem cifrados deste computador:
          ele não lê suas notas nem os títulos. Sem servidor, tudo continua
          funcionando offline.
        </Typography>
        <TextField
          label="Endereço do servidor"
          placeholder="wss://sync.exemplo.com/v1/sync"
          value={server}
          onChange={(e) => setServer(e.target.value)}
          size="small"
          fullWidth
          disabled={busy}
        />
        <Box>
          <Typography sx={{ fontWeight: 650, fontSize: 14, mb: 0.5 }}>
            Meu código de compartilhamento
          </Typography>
          <Typography sx={{ fontSize: 13, color: "text.secondary", mb: 1 }}>
            Envie este código a quem vai compartilhar uma nota com você. Confira
            a impressão digital por um canal confiável (em pessoa ou por
            telefone).
          </Typography>
          <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
            <Box
              component="code"
              data-testid="share-code"
              sx={{
                flex: 1,
                fontSize: 12,
                p: 1,
                borderRadius: 1,
                bgcolor: "action.hover",
                overflowWrap: "anywhere",
              }}
            >
              {info?.share_code ?? "…"}
            </Box>
            <Tooltip title={copied ? "Copiado" : "Copiar"}>
              <IconButton onClick={copy} aria-label="Copiar código">
                <ContentCopy fontSize="small" />
              </IconButton>
            </Tooltip>
          </Box>
          <Typography sx={{ fontSize: 13, mt: 1 }}>
            Impressão digital: <b>{info?.fingerprint ?? "…"}</b>
          </Typography>
        </Box>
        {error && <Alert severity="error">{error}</Alert>}
      </DialogContent>
      <DialogActions>
        {info?.enabled && (
          <Button
            color="inherit"
            disabled={busy}
            onClick={() => run(() => api.syncDisable())}
          >
            Desligar
          </Button>
        )}
        {onTrust && (
          <Button color="inherit" onClick={onTrust}>
            Contatos e aparelhos
          </Button>
        )}
        <Box sx={{ flex: 1 }} />
        <Button onClick={onClose}>Fechar</Button>
        <Button
          variant="contained"
          disabled={
            busy ||
            !server.trim() ||
            (info?.enabled && server.trim() === info.server)
          }
          onClick={() => run(() => api.syncEnable(server.trim()))}
        >
          {info?.enabled ? "Trocar servidor" : "Ligar sincronização"}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
