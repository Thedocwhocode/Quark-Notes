// Shares one note with other people by their share codes, and lists who
// already has it.
import { useEffect, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  List,
  ListItem,
  ListItemText,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import PersonRemoveOutlined from "@mui/icons-material/PersonRemoveOutlined";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { Member, NoteSummary } from "../lib/types";

export function ShareDialog({ note, online, onClose }: { note: NoteSummary | null; online: boolean; onClose: () => void }) {
  const api = useApi();
  const [code, setCode] = useState("");
  const [members, setMembers] = useState<Member[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!note) return;
    setCode("");
    setError(null);
    api.noteMembers(note.id).then(setMembers, (e) => setError(errorText(e)));
  }, [api, note]);

  const run = async (f: () => Promise<Member[]>) => {
    setBusy(true);
    setError(null);
    try {
      setMembers(await f());
      setCode("");
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={!!note} onClose={onClose} maxWidth="sm" fullWidth>
      <DialogTitle>Compartilhar “{note?.title || "Sem título"}”</DialogTitle>
      <DialogContent sx={{ display: "flex", flexDirection: "column", gap: 2 }}>
        <Typography sx={{ fontSize: 14, color: "text.secondary" }}>
          Cole o código de compartilhamento da pessoa (começa com qn1:). A chave da nota segue cifrada para ela; o servidor
          não consegue abri-la. Quem recebe pode ler e editar.
        </Typography>
        {!online && <Alert severity="info">Compartilhar precisa de conexão com o servidor de sincronização.</Alert>}
        <Box
          component="form"
          sx={{ display: "flex", gap: 1 }}
          onSubmit={(e) => {
            e.preventDefault();
            if (note && code.trim()) void run(() => api.noteShare(note.id, code.trim()));
          }}
        >
          <TextField
            label="Código da pessoa"
            placeholder="qn1:…"
            value={code}
            onChange={(e) => setCode(e.target.value)}
            size="small"
            fullWidth
            disabled={busy || !online}
          />
          <Button type="submit" variant="contained" disabled={busy || !online || !code.trim()}>
            Compartilhar
          </Button>
        </Box>
        <Box>
          <Typography sx={{ fontWeight: 650, fontSize: 14 }}>Com acesso</Typography>
          {members.length === 0 ? (
            <Typography sx={{ fontSize: 13, color: "text.secondary", mt: 0.5 }}>Só você.</Typography>
          ) : (
            <List dense>
              {members.map((m) => (
                <ListItem
                  key={m.code}
                  secondaryAction={
                    <Tooltip title="Parar de compartilhar">
                      <span>
                        <IconButton
                          edge="end"
                          aria-label="Parar de compartilhar"
                          disabled={busy || !online}
                          onClick={() => note && run(() => api.noteUnshare(note.id, m.code))}
                        >
                          <PersonRemoveOutlined fontSize="small" />
                        </IconButton>
                      </span>
                    </Tooltip>
                  }
                >
                  <ListItemText primary={`Impressão digital ${m.fingerprint}`} secondary={m.code} slotProps={{ secondary: { noWrap: true } }} />
                </ListItem>
              ))}
            </List>
          )}
          <Typography sx={{ fontSize: 12, color: "text.secondary" }}>
            Quem já recebeu a nota fica com a cópia que tinha; parar de compartilhar impede novas atualizações.
          </Typography>
        </Box>
        {error && <Alert severity="error">{error}</Alert>}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>Fechar</Button>
      </DialogActions>
    </Dialog>
  );
}
