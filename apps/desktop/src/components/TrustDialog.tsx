// The people this vault deals with (trust on first use, with a "verified"
// mark after comparing fingerprints) and this account's devices, where a
// lost one can be revoked.
import { useCallback, useEffect, useState } from "react";
import { Alert, Button, Chip, Dialog, Switch, Tabs } from "../ui";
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
  // Follow a new saved name during render, not in an effect: an effect also runs
  // on mount and could wipe what was typed before it ran.
  const [saved, setSaved] = useState(contact.name);
  if (saved !== contact.name) {
    setSaved(contact.name);
    setValue(contact.name);
  }
  const save = () => {
    if (value.trim() !== contact.name) onSave(value);
  };
  return (
    <input
      className="qn-inline-input"
      placeholder="Dar um nome"
      value={value}
      disabled={disabled}
      maxLength={60}
      aria-label={`Nome de ${contact.fingerprint}`}
      onChange={(e) => setValue(e.target.value)}
      onBlur={save}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
      }}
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
    <Dialog
      open={open}
      onClose={onClose}
      size="sm"
      title="Contatos e aparelhos"
      contentStyle={{ minHeight: 300 }}
      actions={
        <>
          {tab === "devices" && (
            <Button disabled={!online} onClick={refreshDevices}>
              Atualizar
            </Button>
          )}
          <div style={{ flex: 1 }}/>
          <Button onClick={onClose}>Fechar</Button>
        </>
      }
    >
        <Tabs value={tab === "contacts" ? 0 : 1} onChange={(i) => setTab(i === 0 ? "contacts" : "devices")} tabs={["Contatos", "Aparelhos"]} />
        {tab === "contacts" ? (
          <>
            <p className="qn-text" style={{ fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
              Quem já compartilhou com você ou recebeu algo seu. Compare a
              impressão digital com a pessoa (em pessoa ou por telefone) e
              marque como verificada: convites de quem não está verificado
              aparecem com um aviso.
            </p>
            {contacts.length === 0 ? (
              <p className="qn-text" style={{ fontSize: 14, paddingTop: 16, paddingBottom: 16 }}>
                Nenhum contato ainda.
              </p>
            ) : (
              <div role="list" className="qn-rows">
                {contacts.map((c) => (
                  <div role="listitem" className="qn-row" key={c.code}>
                    <div className="qn-row-main">
                      <ContactName
                        contact={c}
                        disabled={busy}
                        onSave={(name) => act(async () => setContacts(await api.contactName(c.code, name)))}
                      />
                      <div className="qn-row-meta">
                        <span>{c.fingerprint}</span>
                        {c.verified ? <Chip tone="success" label="Verificada" /> : <Chip label="Não verificada" />}
                        <span>desde {when(c.first_seen)}</span>
                      </div>
                    </div>
                    <Switch
                      checked={c.verified}
                      disabled={busy}
                      aria-label={`Verificada: ${c.fingerprint}`}
                      onChange={(on) => act(async () => setContacts(await api.contactVerify(c.code, on)))}
                    />
                  </div>
                ))}
              </div>
            )}
          </>
        ) : (
          <>
            <p className="qn-text" style={{ fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
              Cada computador ligado à sua conta tem a própria chave. Perdeu um?
              Revogue aqui: o servidor encerra as sessões dele e recusa novos
              logins. A revogação é assinada com a chave da sua identidade.
            </p>
            {!online && (
              <Alert severity="info">
                Conecte-se ao servidor de sincronização para ver seus aparelhos.
              </Alert>
            )}
            {online && !devices && (
              <p className="qn-text" style={{ fontSize: 14, paddingTop: 16, paddingBottom: 16 }}>Carregando…</p>
            )}
            {devices && (
              <div role="list" className="qn-rows">
                {devices.map((d) => (
                  <div role="listitem" className="qn-row" key={d.id}>
                    <div className="qn-row-main" style={{ opacity: d.revoked ? 0.6 : 1 }}>
                      <code>{d.id.slice(0, 16)}…</code>
                      <div className="qn-row-meta">{`Ligado em ${when(d.created_at)} · visto ${when(d.last_seen)}`}</div>
                    </div>
                    {d.this_device ? (
                      <Chip tone="primary" label="Este computador" />
                    ) : d.revoked ? (
                      <Chip label="Revogado" />
                    ) : (
                      <Button tone="error" disabled={busy || !online} onClick={() => act(() => api.deviceRevoke(d.id))}>
                        Revogar
                      </Button>
                    )}
                  </div>
                ))}
              </div>
            )}
          </>
        )}
        {error && <Alert severity="error">{error}</Alert>}
    </Dialog>
  );
}
