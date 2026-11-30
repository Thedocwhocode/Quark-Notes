// The people this vault deals with (trust on first use, with a "verified"
// mark after comparing fingerprints) and this account's devices, where a
// lost one can be revoked.
import { useCallback, useEffect, useState } from "react";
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
  Switch,
  Tab,
  Tabs,
  TextField,
  Typography,
} from "@mui/material";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { Contact, DeviceView } from "../lib/types";

export interface TrustDialogProps {
  open: boolean;
  online: boolean;
  /** The latest device list the server sent (through a sync event). */
  devices: DeviceView[] | null;
  onClose: () => void;
}

/** Saves when the field loses focus or on Enter, only if it changed. */
function ContactName({
  contact,
  disabled,
  onSave,
}: {
  contact: Contact;
  disabled: boolean;
  onSave: (name: string) => void;
}) {
  const [value, setValue] = useState(contact.name);
  useEffect(() => setValue(contact.name), [contact.name]);
  const save = () => {
    if (value.trim() !== contact.name) onSave(value);
  };
  return (
    <TextField
      variant="standard"
      size="small"
      placeholder="Dar um nome"
      value={value}
      disabled={disabled}
      onChange={(e) => setValue(e.target.value)}
      onBlur={save}
      onKeyDown={(e) => {
        if (e.key === "Enter") (e.target as HTMLInputElement).blur();
      }}
      slotProps={{
        htmlInput: {
          maxLength: 60,
          "aria-label": `Nome de ${contact.fingerprint}`,
        },
      }}
      sx={{ "& input": { fontWeight: 650, fontSize: 15 } }}
    />
  );
}

function when(ms: number): string {
  return ms > 0
    ? new Date(ms).toLocaleString("pt-BR", {
        dateStyle: "short",
        timeStyle: "short",
      })
    : "nunca";
}

export function TrustDialog({
  open,
  online,
  devices,
  onClose,
}: TrustDialogProps) {
  const api = useApi();
  const [tab, setTab] = useState<"contacts" | "devices">("contacts");
  const [contacts, setContacts] = useState<Contact[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refreshDevices = useCallback(() => {
    if (online) api.devicesList().catch((e) => setError(errorText(e)));
  }, [api, online]);

  useEffect(() => {
    if (!open) return;
    setError(null);
    api.contacts().then(setContacts, (e) => setError(errorText(e)));
    refreshDevices();
  }, [api, open, refreshDevices]);

  const act = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth>
      <DialogTitle>Contatos e aparelhos</DialogTitle>
      <Tabs value={tab} onChange={(_, v) => setTab(v)} sx={{ px: 3 }}>
        <Tab value="contacts" label="Contatos" />
        <Tab value="devices" label="Aparelhos" />
      </Tabs>
      <DialogContent
        sx={{
          display: "flex",
          flexDirection: "column",
          gap: 1.5,
          minHeight: 260,
        }}
      >
        {tab === "contacts" ? (
          <>
            <Typography sx={{ fontSize: 14, color: "text.secondary" }}>
              Quem já compartilhou com você ou recebeu algo seu. Compare a
              impressão digital com a pessoa (em pessoa ou por telefone) e
              marque como verificada: convites de quem não está verificado
              aparecem com um aviso.
            </Typography>
            {contacts.length === 0 ? (
              <Typography sx={{ fontSize: 14, py: 2 }}>
                Nenhum contato ainda.
              </Typography>
            ) : (
              <List dense>
                {contacts.map((c) => (
                  <ListItem
                    key={c.code}
                    divider
                    secondaryAction={
                      <Switch
                        edge="end"
                        checked={c.verified}
                        disabled={busy}
                        slotProps={{
                          input: {
                            "aria-label": `Verificada: ${c.fingerprint}`,
                          },
                        }}
                        onChange={(e) =>
                          act(async () =>
                            setContacts(
                              await api.contactVerify(c.code, e.target.checked),
                            ),
                          )
                        }
                      />
                    }
                  >
                    <ListItemText
                      sx={{ pr: 6 }}
                      slotProps={{
                        primary: { component: "div" },
                        secondary: { component: "div" },
                      }}
                      primary={
                        <ContactName
                          contact={c}
                          disabled={busy}
                          onSave={(name) =>
                            act(async () =>
                              setContacts(await api.contactName(c.code, name)),
                            )
                          }
                        />
                      }
                      secondary={
                        <Box
                          component="span"
                          sx={{
                            display: "flex",
                            gap: 1,
                            alignItems: "center",
                            flexWrap: "wrap",
                            mt: 0.5,
                          }}
                        >
                          <span>{c.fingerprint}</span>
                          {c.verified ? (
                            <Chip
                              size="small"
                              color="success"
                              label="Verificada"
                            />
                          ) : (
                            <Chip size="small" label="Não verificada" />
                          )}
                          <span>desde {when(c.first_seen)}</span>
                        </Box>
                      }
                    />
                  </ListItem>
                ))}
              </List>
            )}
          </>
        ) : (
          <>
            <Typography sx={{ fontSize: 14, color: "text.secondary" }}>
              Cada computador ligado à sua conta tem a própria chave. Perdeu um?
              Revogue aqui: o servidor encerra as sessões dele e recusa novos
              logins. A revogação é assinada com a chave da sua identidade.
            </Typography>
            {!online && (
              <Alert severity="info">
                Conecte-se ao servidor de sincronização para ver seus aparelhos.
              </Alert>
            )}
            {online && !devices && (
              <Typography sx={{ fontSize: 14, py: 2 }}>Carregando…</Typography>
            )}
            {devices && (
              <List dense>
                {devices.map((d) => (
                  <ListItem
                    key={d.id}
                    divider
                    secondaryAction={
                      d.this_device ? (
                        <Chip
                          size="small"
                          color="primary"
                          label="Este computador"
                        />
                      ) : d.revoked ? (
                        <Chip size="small" label="Revogado" />
                      ) : (
                        <Button
                          size="small"
                          color="error"
                          disabled={busy || !online}
                          onClick={() => act(() => api.deviceRevoke(d.id))}
                        >
                          Revogar
                        </Button>
                      )
                    }
                  >
                    <ListItemText
                      primary={<code>{d.id.slice(0, 16)}…</code>}
                      secondary={`Ligado em ${when(d.created_at)} · visto ${when(d.last_seen)}`}
                      sx={{ pr: 16, opacity: d.revoked ? 0.6 : 1 }}
                    />
                  </ListItem>
                ))}
              </List>
            )}
          </>
        )}
        {error && <Alert severity="error">{error}</Alert>}
      </DialogContent>
      <DialogActions>
        {tab === "devices" && (
          <Button color="inherit" disabled={!online} onClick={refreshDevices}>
            Atualizar
          </Button>
        )}
        <Box sx={{ flex: 1 }} />
        <Button onClick={onClose}>Fechar</Button>
      </DialogActions>
    </Dialog>
  );
}
