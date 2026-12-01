// What the assistant remembers about the user: the list, and the means to
// add, rewrite and forget each item. Forgetting is for good (the memory is
// erased from the vault and, through sync, from the other devices), so it
// asks once, in place, before it happens.
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { Alert, Button, IconButton, List, ListItem, TextField } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { Fact } from "../lib/types";

/** The longest memory, as the vault takes it. */
export const MAX_FACT_CHARS = 500;

export function MemoryPanel({ onBack }: { onBack: () => void }) {
  const api = useApi();
  const [facts, setFacts] = useState<Fact[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [editing, setEditing] = useState<{ id: string; text: string } | null>(null);
  const [forgetting, setForgetting] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // Each read of the list takes a number, and so does each change; a
  // read that comes back under an older number would show a list from
  // before the change, so it is dropped.
  const reads = useRef(0);
  // Once the panel is closed, nothing that comes back is shown or read again.
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  const load = useCallback(async (keepError = false) => {
    const read = ++reads.current;
    try {
      const f = await api.memoryList();
      if (!alive.current || read !== reads.current) return;
      setFacts(f);
      if (!keepError) setError(null);
    } catch (e) {
      if (alive.current && read === reads.current) setError(errorText(e));
    }
  }, [api]);

  useEffect(() => {
    void load();
  }, [load]);

  const run = async (p: () => Promise<unknown>) => {
    setBusy(true);
    reads.current++;
    try {
      await p();
      // Closed meanwhile: the callers touch nothing more either.
      if (!alive.current) return false;
      setError(null);
      await load();
      return true;
    } catch (e) {
      if (!alive.current) return false;
      // The change failed, but it already dropped any read on its way,
      // so the list is read again; the error stays on screen.
      setError(errorText(e));
      await load(true);
      return false;
    } finally {
      if (alive.current) setBusy(false);
    }
  };

  const add = async (e: FormEvent) => {
    e.preventDefault();
    const text = draft.trim();
    if (!text || busy) return;
    if (await run(() => api.memoryAdd(text))) setDraft("");
  };

  const save = async (e: FormEvent) => {
    e.preventDefault();
    if (!editing || busy) return;
    const text = editing.text.trim();
    if (!text) return;
    if (await run(() => api.memoryEdit(editing.id, text))) setEditing(null);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
        O que você pediu para o assistente lembrar, como seu nome ou o jeito de responder. Ele segue
        estas lembranças, mas nunca as usa como fonte: as respostas vêm só das suas notas. Para
        acrescentar numa conversa, escreva “Lembre que …”.
      </p>
      <form onSubmit={add}>
        <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "flex-start" }}>
          <TextField
            label="Nova lembrança"
            placeholder="Prefiro respostas curtas"
            value={draft}
            onValue={setDraft}
            maxLength={MAX_FACT_CHARS}
            disabled={busy}
            style={{ flex: 1 }}
          />
          <Button type="submit" variant="filled" disabled={!draft.trim() || busy}>
            Lembrar
          </Button>
        </div>
      </form>
      {facts && facts.length === 0 && (
        <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
          Nenhuma lembrança ainda.
        </p>
      )}
      {facts && facts.length > 0 && (
        <List aria-label="Lembranças">
          {facts.map((f) =>
            editing?.id === f.id ? (
              <form key={f.id} onSubmit={save} style={{ padding: "8px 16px" }}>
                <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "flex-start" }}>
                  <TextField
                    autoFocus
                    label="Lembrança"
                    value={editing.text}
                    onValue={(text) => setEditing({ id: f.id, text })}
                    maxLength={MAX_FACT_CHARS}
                    disabled={busy}
                    style={{ flex: 1 }}
                  />
                  <Button onClick={() => setEditing(null)}>Cancelar</Button>
                  <Button type="submit" variant="filled" disabled={!editing.text.trim() || busy}>
                    Salvar
                  </Button>
                </div>
              </form>
            ) : forgetting === f.id ? (
              <ListItem
                key={f.id}
                headline={`Esquecer “${f.text}”?`}
                supporting="Some deste e dos seus outros aparelhos, para sempre."
                end={
                  <div style={{ display: "flex", gap: 4 }}>
                    <Button onClick={() => setForgetting(null)}>Cancelar</Button>
                    <Button
                      tone="error"
                      variant="filled"
                      disabled={busy}
                      onClick={() =>
                        void run(() => api.memoryDelete(f.id)).then((ok) => {
                          // A failure keeps the question open, to try again.
                          if (ok) setForgetting(null);
                        })
                      }
                    >
                      Esquecer
                    </Button>
                  </div>
                }
              />
            ) : (
              <ListItem
                key={f.id}
                headline={f.text}
                end={
                  <div style={{ display: "flex", gap: 0 }}>
                    <IconButton
                      icon="edit"
                      label={`Editar “${f.text}”`}
                      disabled={busy}
                      onClick={() => {
                        setForgetting(null);
                        setEditing({ id: f.id, text: f.text });
                      }}
                    />
                    <IconButton
                      icon="delete"
                      tone="error"
                      label={`Esquecer “${f.text}”`}
                      disabled={busy}
                      onClick={() => {
                        setEditing(null);
                        setForgetting(f.id);
                      }}
                    />
                  </div>
                }
              />
            ),
          )}
        </List>
      )}
      {error && <Alert severity="error">{error}</Alert>}
      <div>
        <Button onClick={onBack}>Voltar às perguntas</Button>
      </div>
    </div>
  );
}
