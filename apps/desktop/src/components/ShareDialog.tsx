// Shares one note with other people by their share codes, lists who already
// has it and what each may do, and folds the server's copy of its history.
import { useEffect, useState } from "react";
import { Alert, Button, Dialog, IconButton, Segmented, Select, TextField, Tooltip } from "../ui";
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
    <Dialog
      open={!!note}
      onClose={onClose}
      size="sm"
      title={`Compartilhar “${note?.title || "Sem título"}”`}
      contentStyle={{ gap: 16 }}
      actions={
        <>
          <Tooltip title="Junta todo o histórico da nota no servidor em um só retrato cifrado. As alterações continuam iguais.">
            <span>
              <Button disabled={busy || !online} onClick={compact}>
                Compactar histórico
              </Button>
            </span>
          </Tooltip>
          <div style={{ flex: 1 }}/>
          <Button onClick={onClose}>Fechar</Button>
        </>
      }
    >
        <p className="qn-text" style={{ fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
          Cole o código de compartilhamento da pessoa (começa com qn1:). A chave
          da nota segue cifrada para ela; o servidor não consegue abri-la.
        </p>
        {!online && (
          <Alert severity="info">
            Compartilhar precisa de conexão com o servidor de sincronização.
          </Alert>
        )}
        <form style={{ display: "flex", flexDirection: "column", gap: 8 }}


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
          }}>
          <div style={{ display: "flex", gap: 8 }}>
            <TextField
              label="Código da pessoa"
              placeholder="qn1:…"
              value={code}
              onValue={setCode}
              disabled={busy || !online}
            />
            <Button
              type="submit"
              variant="filled"
              disabled={busy || !online || !code.trim()}
              style={{ alignSelf: "center" }}
            >
              Compartilhar
            </Button>
          </div>
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <TextField
            label="Nome (só para você)"
            placeholder="Bia"
            value={name}
            onValue={setName}
            maxLength={60}
            style={{ flex: 1 }}
            disabled={busy || !online}
          />
          <Segmented<Role>
            value={role}
            onChange={setRole}
            aria-label="Papel de quem recebe"
            options={(["editor", "reader"] as Role[]).map((r) => ({ value: r, text: ROLE_LABEL[r], disabled: busy || !online }))}
          />
          </div>
        </form>
        <div>
          <p className="qn-text" style={{ fontWeight: 650, fontSize: 14 }}>
            Com acesso
          </p>
          {members.length === 0 ? (
            <p className="qn-text" style={{ fontSize: 13, color: "var(--md-sys-color-on-surface-variant)", marginTop: 4 }}>
              Só você.
            </p>
          ) : (
            <div role="list" className="qn-rows">
              {members.map((m) => (
                <div role="listitem" className="qn-row" key={m.code}>
                  <div className="qn-row-main">
                    <span>{m.name || "Sem nome"}</span>
                    <span className="qn-row-meta">{`Impressão digital ${m.fingerprint}`}</span>
                  </div>
                  <Select<Role>
                    dense
                    value={m.role}
                    disabled={busy || !online}
                    aria-label={`Papel de ${m.name || m.fingerprint}`}
                    options={(["editor", "reader"] as Role[]).map((r) => ({ value: r, label: ROLE_LABEL[r] }))}
                    onChange={(r) => note && run(() => api.noteSetRole(note.id, m.code, r))}
                  />
                  <Tooltip title="Remover e trocar a chave da nota">
                    <span>
                      <IconButton
                        label="Parar de compartilhar"
                        icon="person_remove"
                        disabled={busy || !online}
                        onClick={() =>
                          note &&
                          run(
                            () => api.noteUnshare(note.id, m.code),
                            "Pessoa removida. A nota ganhou uma chave nova, entregue só a quem continua com acesso.",
                          )
                        }
                      />
                    </span>
                  </Tooltip>
                </div>
              ))}
            </div>
          )}
          <p className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
            Ao remover alguém, a nota troca de chave: a pessoa fica com a cópia
            que já tinha, mas não lê nada escrito depois.
          </p>
        </div>
        {notice && <Alert severity="success">{notice}</Alert>}
        {error && <Alert severity="error">{error}</Alert>}
    </Dialog>
  );
}
