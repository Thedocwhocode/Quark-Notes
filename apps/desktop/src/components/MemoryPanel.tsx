// What the assistant remembers about the user: the list, and the means to
// add, rewrite and forget each item. Forgetting is for good (the memory is
// erased from the vault and, through sync, from the other devices), so it
// asks once, in place, before it happens.
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { Alert, Button, IconButton, List, ListItem, TextField } from "../ui";
import { useApi } from "../lib/context";
import { useAlive } from "../lib/alive";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import type { Fact } from "../lib/types";

/** The longest memory, as the vault takes it. */
const MAX_FACT_CHARS = 500;

/** What the assistant remembers: the list, and the means to add, rewrite and forget each
 * item. Forgetting asks once, in place, since it is for good on every device. */
export function MemoryPanel({ onBack }: { onBack: () => void }) {
  const api = useApi();
  const { t } = useT();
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
  const alive = useAlive();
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
  }, [api, alive]);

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
        {t("memory:intro")}
      </p>
      <form onSubmit={add}>
        <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "flex-start" }}>
          <TextField
            label={t("memory:new_label")}
            placeholder={t("memory:new_placeholder")}
            value={draft}
            onValue={setDraft}
            maxLength={MAX_FACT_CHARS}
            disabled={busy}
            style={{ flex: 1 }}
          />
          <Button type="submit" variant="filled" disabled={!draft.trim() || busy}>
            {t("memory:remember")}
          </Button>
        </div>
      </form>
      {facts && facts.length === 0 && (
        <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
          {t("memory:empty")}
        </p>
      )}
      {facts && facts.length > 0 && (
        <List aria-label={t("memory:list_label")}>
          {facts.map((f) =>
            editing?.id === f.id ? (
              <form key={f.id} onSubmit={save} style={{ padding: "8px 16px" }}>
                <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "flex-start" }}>
                  <TextField
                    autoFocus
                    label={t("memory:item_label")}
                    value={editing.text}
                    onValue={(text) => setEditing({ id: f.id, text })}
                    maxLength={MAX_FACT_CHARS}
                    disabled={busy}
                    style={{ flex: 1 }}
                  />
                  <Button onClick={() => setEditing(null)}>{t("memory:cancel")}</Button>
                  <Button type="submit" variant="filled" disabled={!editing.text.trim() || busy}>
                    {t("memory:save")}
                  </Button>
                </div>
              </form>
            ) : forgetting === f.id ? (
              <ListItem
                key={f.id}
                headline={t("memory:forget_confirm", { text: f.text })}
                supporting={t("memory:forget_hint")}
                end={
                  <div style={{ display: "flex", gap: 4 }}>
                    <Button onClick={() => setForgetting(null)}>{t("memory:cancel")}</Button>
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
                      {t("memory:forget")}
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
                      label={t("memory:edit_label", { text: f.text })}
                      disabled={busy}
                      onClick={() => {
                        setForgetting(null);
                        setEditing({ id: f.id, text: f.text });
                      }}
                    />
                    <IconButton
                      icon="delete"
                      tone="error"
                      label={t("memory:forget_label", { text: f.text })}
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
        <Button onClick={onBack}>{t("memory:back")}</Button>
      </div>
    </div>
  );
}
