// Shares one note with other people by their share codes, lists who already
// has it and what each may do, and folds the server's copy of its history.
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
  MenuItem,
  Select,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from "@mui/material";
import PersonRemoveOutlined from "@mui/icons-material/PersonRemoveOutlined";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { Member, NoteSummary, Role } from "../lib/types";

export const ROLE_LABEL: Record<Role, string> = {
  editor: "Pode editar",
  reader: "Só leitura",
};

export function ShareDialog({
  note,
  online,
  onClose,
}: {
  note: NoteSummary | null;
  online: boolean;
  onClose: () => void;
}) {
  const api = useApi();
  const [code, setCode] = useState("");
  const [name, setName] = useState("");
  const [role, setRole] = useState<Role>("editor");
  const [members, setMembers] = useState<Member[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    if (!note) return;
    setCode("");
    setName("");
    setRole("editor");
    setError(null);
    setNotice(null);
    api.noteMembers(note.id).then(setMembers, (e) => setError(errorText(e)));
  }, [api, note]);

  const run = async (f: () => Promise<Member[]>, after?: string) => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      setMembers(await f());
      setCode("");
      setName("");
      if (after) setNotice(after);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const compact = async () => {
    if (!note) return;
    setBusy(true);
    setError(null);
    try {
      await api.noteCompact(note.id);
      setNotice(
        "Histórico compactado: o servidor guarda agora um só retrato cifrado da nota.",
      );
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
          Cole o código de compartilhamento da pessoa (começa com qn1:). A chave
          da nota segue cifrada para ela; o servidor não consegue abri-la.
        </Typography>
        {!online && (
          <Alert severity="info">
            Compartilhar precisa de conexão com o servidor de sincronização.
          </Alert>
        )}
        <Box
          component="form"
          sx={{ display: "flex", flexDirection: "column", gap: 1 }}
          onSubmit={(e) => {
            e.preventDefault();
            if (!note || !code.trim()) return;
            const c = code.trim();
            void run(async () => {
              const shared = await api.noteShare(note.id, c, role);
              if (!name.trim()) return shared;
              await api.contactName(c, name);
              return api.noteMembers(note.id);
            });
          }}
        >
          <Box sx={{ display: "flex", gap: 1 }}>
            <TextField
              label="Código da pessoa"
              placeholder="qn1:…"
              value={code}
              onChange={(e) => setCode(e.target.value)}
              size="small"
              fullWidth
              disabled={busy || !online}
            />
            <Button
              type="submit"
              variant="contained"
              disabled={busy || !online || !code.trim()}
            >
              Compartilhar
            </Button>
          </Box>
          <Box sx={{ display: "flex", gap: 1, alignItems: "center" }}>
          <TextField
            label="Nome (só para você)"
            placeholder="Bia"
            value={name}
            onChange={(e) => setName(e.target.value)}
            size="small"
            sx={{ flex: 1 }}
            slotProps={{ htmlInput: { maxLength: 60 } }}
            disabled={busy || !online}
          />
          <ToggleButtonGroup
            exclusive
            size="small"
            value={role}
            onChange={(_, v: Role | null) => v && setRole(v)}
            aria-label="Papel de quem recebe"
            disabled={busy || !online}
          >
            <ToggleButton value="editor">{ROLE_LABEL.editor}</ToggleButton>
            <ToggleButton value="reader">{ROLE_LABEL.reader}</ToggleButton>
          </ToggleButtonGroup>
          </Box>
        </Box>
        <Box>
          <Typography sx={{ fontWeight: 650, fontSize: 14 }}>
            Com acesso
          </Typography>
          {members.length === 0 ? (
            <Typography sx={{ fontSize: 13, color: "text.secondary", mt: 0.5 }}>
              Só você.
            </Typography>
          ) : (
            <List dense>
              {members.map((m) => (
                <ListItem
                  key={m.code}
                  secondaryAction={
                    <Box
                      sx={{ display: "flex", alignItems: "center", gap: 0.5 }}
                    >
                      <Select
                        size="small"
                        value={m.role}
                        disabled={busy || !online}
                        inputProps={{
                          "aria-label": `Papel de ${m.name || m.fingerprint}`,
                        }}
                        onChange={(e) =>
                          note &&
                          run(() =>
                            api.noteSetRole(
                              note.id,
                              m.code,
                              e.target.value as Role,
                            ),
                          )
                        }
                        sx={{ fontSize: 13 }}
                      >
                        <MenuItem value="editor">{ROLE_LABEL.editor}</MenuItem>
                        <MenuItem value="reader">{ROLE_LABEL.reader}</MenuItem>
                      </Select>
                      <Tooltip title="Remover e trocar a chave da nota">
                        <span>
                          <IconButton
                            edge="end"
                            aria-label="Parar de compartilhar"
                            disabled={busy || !online}
                            onClick={() =>
                              note &&
                              run(
                                () => api.noteUnshare(note.id, m.code),
                                "Pessoa removida. A nota ganhou uma chave nova, entregue só a quem continua com acesso.",
                              )
                            }
                          >
                            <PersonRemoveOutlined fontSize="small" />
                          </IconButton>
                        </span>
                      </Tooltip>
                    </Box>
                  }
                >
                  <ListItemText
                    primary={m.name || "Sem nome"}
                    secondary={`Impressão digital ${m.fingerprint}`}
                    slotProps={{ secondary: { noWrap: true } }}
                    sx={{ pr: 22 }}
                  />
                </ListItem>
              ))}
            </List>
          )}
          <Typography sx={{ fontSize: 12, color: "text.secondary" }}>
            Ao remover alguém, a nota troca de chave: a pessoa fica com a cópia
            que já tinha, mas não lê nada escrito depois.
          </Typography>
        </Box>
        {notice && <Alert severity="success">{notice}</Alert>}
        {error && <Alert severity="error">{error}</Alert>}
      </DialogContent>
      <DialogActions>
        <Tooltip title="Junta todo o histórico da nota no servidor em um só retrato cifrado. As alterações continuam iguais.">
          <span>
            <Button
              color="inherit"
              disabled={busy || !online}
              onClick={compact}
            >
              Compactar histórico
            </Button>
          </span>
        </Tooltip>
        <Box sx={{ flex: 1 }} />
        <Button onClick={onClose}>Fechar</Button>
      </DialogActions>
    </Dialog>
  );
}
