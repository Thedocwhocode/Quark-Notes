// Notes other people offered to share. Nothing enters the vault until it
// is accepted here.
import { useState } from "react";
import {
  Alert,
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  List,
  ListItem,
  ListItemText,
  Typography,
} from "@mui/material";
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
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth>
      <DialogTitle>Compartilhados com você</DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 14, color: "text.secondary", mb: 1 }}>
          Antes de aceitar, confira com a pessoa se a impressão digital é a
          dela.
        </Typography>
        {shares.length === 0 ? (
          <Typography sx={{ fontSize: 14, py: 2 }}>
            Nenhum convite pendente.
          </Typography>
        ) : (
          <List>
            {shares.map((s) => (
              <ListItem
                key={s.id}
                divider
                sx={{ gap: 1, alignItems: "flex-start" }}
              >
                <ListItemText
                  primary={`${s.title || "Sem título"}${s.kind === "canvas" ? " (quadro)" : ""}`}
                  secondary={
                    <Box
                      component="span"
                      sx={{
                        display: "flex",
                        flexDirection: "column",
                        gap: 0.5,
                        mt: 0.5,
                      }}
                    >
                      <span>
                        De: {s.from_name ? <b>{s.from_name}</b> : "pessoa sem nome"}
                        {" · "}impressão digital {s.from_fingerprint}
                      </span>
                      <Box
                        component="span"
                        sx={{ display: "flex", gap: 0.5, flexWrap: "wrap" }}
                      >
                        <Chip
                          size="small"
                          variant="outlined"
                          label={
                            s.role === "reader" ? "Só leitura" : "Pode editar"
                          }
                        />
                        {s.verified_sender ? (
                          <Chip
                            size="small"
                            color="success"
                            label="Pessoa verificada"
                          />
                        ) : s.known_sender ? (
                          <Chip size="small" label="Já conhecida" />
                        ) : (
                          <Chip
                            size="small"
                            color="warning"
                            label="Pessoa nova: confira a impressão digital"
                          />
                        )}
                      </Box>
                    </Box>
                  }
                  slotProps={{ secondary: { component: "div" } }}
                />
                <Box sx={{ display: "flex", gap: 1, flexShrink: 0 }}>
                  <Button
                    size="small"
                    color="inherit"
                    disabled={busy}
                    onClick={() => answer(s, false)}
                  >
                    Recusar
                  </Button>
                  <Button
                    size="small"
                    variant="contained"
                    disabled={busy}
                    onClick={() => answer(s, true)}
                  >
                    Aceitar
                  </Button>
                </Box>
              </ListItem>
            ))}
          </List>
        )}
        {error && <Alert severity="error">{error}</Alert>}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>Fechar</Button>
      </DialogActions>
    </Dialog>
  );
}
