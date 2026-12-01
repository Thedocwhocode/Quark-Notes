// "Pergunte às notas": a question answered by a model running on this
// computer, from passages of the user's own notes, with every claim
// pointing at the note it came from. Nothing is sent anywhere; the first
// use downloads one model, checked against a pinned checksum.
//
// Questions form a conversation kept in the vault: closing the app and
// opening it again picks up where it stopped, and a follow-up ("e o
// exame?") is understood. What the user asked to remember is kept too,
// and shown (to edit or forget) under "Lembranças".
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { Alert, Button, Chip, Dialog, Icon, IconButton, List, ListItem, Progress, TextField } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { AskModel, AskSource, AskStatus, ChatMessage, ChatSummary } from "../lib/types";
import { megabytes } from "./SemanticDialog";
import { splitCitations } from "./askCitations";
import { MemoryPanel } from "./MemoryPanel";

/** What a citation needs to show and open its note. */
type Cited = Pick<AskSource, "n" | "note_id" | "title">;

/** An earlier question and its answer, as the thread shows it. */
export interface Turn {
  question: string;
  text: string;
  sources: Cited[];
  /** Shown but not kept in the conversation, so the model never sees it. */
  unsaved?: boolean;
}

/** The turns of a kept conversation: each question with its answer. */
export function turnsOf(messages: ChatMessage[]): Turn[] {
  const out: Turn[] = [];
  let question: string | null = null;
  for (const m of messages) {
    if (m.role === "user") {
      if (question !== null) out.push({ question, text: "", sources: [] });
      question = m.text;
    } else if (question !== null) {
      out.push({ question, text: m.text, sources: m.sources ?? [] });
      question = null;
    }
  }
  if (question !== null) out.push({ question, text: "", sources: [] });
  return out;
}

const CANCELLED = "Pergunta cancelada.";

export function gigabytes(bytes: number): string {
  return `${Math.round(bytes / 1024 ** 3).toLocaleString("pt-BR")} GB`;
}

function ModelRow({
  model,
  status,
  onAct,
}: {
  model: AskModel;
  status: AskStatus;
  onAct: (p: Promise<void>) => void;
}) {
  const api = useApi();
  const inUse = status.chosen === model.id && model.installed;
  const downloading = status.downloading?.[0] === model.id ? status.downloading : null;
  const busy = !!status.downloading || status.asking;
  const recommended = status.recommended === model.id;
  const tight = status.ram > 0 && status.ram < model.min_ram;
  return (
    <div style={{ border: `1px solid ${inUse ? "var(--md-sys-color-primary)" : "var(--md-sys-color-outline-variant)"}`, borderRadius: 24, paddingLeft: 16, paddingRight: 16, paddingTop: 12, paddingBottom: 12, background: inUse ? "color-mix(in srgb, var(--md-sys-color-on-surface) 8%, transparent)" : "transparent" }}
      role="group"
      aria-label={model.label}>
      <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "center" }}>
        <div style={{ flex: 1, minWidth: 0 }}>
          <p className="qn-text" style={{ fontWeight: 650 }}>
            {model.label}
            {recommended && <Chip label="Recomendado" tone="primary" outlined style={{ marginLeft: 8 }} />}
            {inUse && (
              <span
                role="img"
                aria-label="em uso"
                style={{ color: "var(--md-sys-color-primary)", marginLeft: 6, verticalAlign: "-3px" }}
              >
                <Icon name="check_circle" size={16} />
              </span>
            )}
          </p>
          <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
            {model.note} · {megabytes(model.bytes)} · pede {gigabytes(model.min_ram)} de memória
          </p>
          {tight && (
            <p className="qn-text" style={{ color: "var(--qn-warning)", fontSize: 13 }}>
              Este computador tem menos memória que isso; deve ficar lento.
            </p>
          )}
        </div>
        {!model.installed && !downloading && (
          <Button variant="outlined" disabled={busy} onClick={() => onAct(api.askDownload(model.id))}>
            Baixar
          </Button>
        )}
        {downloading && (
          <Button onClick={() => onAct(api.askCancelDownload())}>
            Cancelar
          </Button>
        )}
        {model.installed && !inUse && (
          <Button variant="outlined" disabled={busy} onClick={() => onAct(api.askChoose(model.id))}>
            Usar
          </Button>
        )}
        {model.installed && (
          <Button tone="error" disabled={busy} onClick={() => onAct(api.askRemove(model.id))}>
            Apagar
          </Button>
        )}
      </div>
      {downloading && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 8 }}>
          <p className="qn-text" style={{ fontSize: 13 }}>
            Baixando: {megabytes(downloading[1])} de {megabytes(downloading[2])}
          </p>
          <Progress
            value={downloading[2] ? downloading[1] / downloading[2] : 0}
            aria-label={`Download do modelo ${model.label}`}
          />
        </div>
      )}
    </div>
  );
}

function AnswerText({
  text,
  sources,
  onOpen,
}: {
  text: string;
  sources: Cited[];
  onOpen: (s: Cited) => void;
}) {
  return (
    <div className="qn-text" style={{ whiteSpace: "pre-wrap", lineHeight: 1.6 }}   aria-live="polite">
      {splitCitations(text, sources.length).map((p, i) =>
        "text" in p ? (
          <span key={i}>{p.text}</span>
        ) : (
          p.numbers.map((n) => {
            const s = sources[n - 1];
            if (!s) return <span key={`${i}-${n}`}>[{n}]</span>;
            return (
              <Chip
                key={`${i}-${n}`}
                label={String(n)}
                onClick={() => onOpen(s)}
                aria-label={`Fonte ${n}: ${s.title || "Sem título"}`}
                style={{ margin: "0 2px", height: 20, fontSize: 12, verticalAlign: "1px" }}
              />
            );
          })
        ),
      )}
    </div>
  );
}

/** Shown when an answer could not be added to the conversation. */
export const NOT_KEPT = "A resposta não pôde ser guardada na conversa.";

export function AskDialog({
  open,
  onClose,
  onOpenNote,
}: {
  open: boolean;
  onClose: () => void;
  /** Opens the note a citation points at. */
  onOpenNote: (noteId: string) => void;
}) {
  const api = useApi();
  const [status, setStatus] = useState<AskStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [managing, setManaging] = useState(false);
  const [view, setView] = useState<"ask" | "conversations" | "memory">("ask");
  const [conversation, setConversation] = useState<string | null>(null);
  const [history, setHistory] = useState<Turn[]>([]);
  const [conversations, setConversations] = useState<ChatSummary[] | null>(null);
  const [deleting, setDeleting] = useState<string | null>(null);
  const [question, setQuestion] = useState("");
  const [asked, setAsked] = useState<string | null>(null);
  const [text, setText] = useState("");
  // The answer shown below could not be kept in the conversation.
  const [liveUnsaved, setLiveUnsaved] = useState(false);
  const [sources, setSources] = useState<AskSource[]>([]);
  const [cited, setCited] = useState<number[] | null>(null);
  const [asking, setAsking] = useState(false);
  const [loadingModel, setLoadingModel] = useState(false);

  // Only the newest status request may update the dialog.
  const latest = useRef(0);
  const refresh = useCallback(() => {
    const request = ++latest.current;
    api.askStatus().then(
      (st) => {
        if (request !== latest.current) return;
        setStatus(st);
        setStatusError(null);
      },
      (e) => {
        if (request === latest.current) setStatusError(errorText(e));
      },
    );
  }, [api]);

  useEffect(() => {
    if (!open) return;
    refresh();
    const t = setInterval(refresh, 1000);
    return () => clearInterval(t);
  }, [open, refresh]);

  // The answer arrives in pieces while askQuestion is still running.
  useEffect(() => {
    if (!open) return;
    let off: (() => void) | undefined;
    let alive = true;
    void api.onAsk((e) => {
      if (e.tipo === "carregando") setLoadingModel(true);
      else if (e.tipo === "pronto") setLoadingModel(false);
      else if (e.tipo === "fontes") {
        setLoadingModel(false);
        setSources(e.fontes);
      } else if (e.tipo === "texto") setText((t) => t + e.texto);
    }).then((f) => {
      if (alive) off = f;
      else f();
    });
    return () => {
      alive = false;
      off?.();
    };
  }, [api, open]);

  // A question running when the dialog closes is stopped: the answer
  // arrives in pieces that only the open dialog listens to.
  useEffect(() => {
    if (!open && asking) void api.askCancel().catch(() => undefined);
  }, [api, open, asking]);

  const usable = !!status?.chosen && !!status.models.find((m) => m.id === status.chosen)?.installed;
  // Removing the chosen model while managing would hide the way back and
  // the conversations: without a usable model there is nothing to manage
  // from, so the screen returns to the plain list of models.
  useEffect(() => {
    if (!usable) setManaging(false);
  }, [usable]);

  const clearLive = () => {
    setLiveUnsaved(false);
    setAsked(null);
    setText("");
    setSources([]);
    setCited(null);
  };

  // Every change of conversation (a new one, another picked, one deleted,
  // a question sent, the dialog closed) takes a new number; a load that
  // comes back under an older number is out of date and is dropped.
  const loads = useRef(0);
  const loading = useRef<string | null>(null);
  const nextLoad = () => {
    loading.current = null;
    return ++loads.current;
  };
  // Which conversation is being loaded, and which one is shown at the last
  // render: a delete reads both when it ends, not when it started.
  const shown = useRef<string | null>(null);
  shown.current = conversation;

  const openConversation = useCallback(
    async (id: string) => {
      const load = nextLoad();
      loading.current = id;
      const messages = await api.askConversation(id);
      if (load !== loads.current) return false;
      loading.current = null;
      setConversation(id);
      setHistory(turnsOf(messages));
      setAsked(null);
      setText("");
      setSources([]);
      setCited(null);
      return true;
    },
    [api],
  );

  // The list of conversations takes its own numbers: only the latest read
  // is shown, so one that started before a delete cannot bring the deleted
  // conversation back. A read that is out of date gives null.
  const lists = useRef(0);
  const loadConversations = useCallback(async () => {
    const read = ++lists.current;
    const list = await api.askConversations();
    if (read !== lists.current) return null;
    setConversations(list);
    return list;
  }, [api]);

  // Opening the dialog picks up the latest conversation where it stopped.
  const resumed = useRef(false);
  useEffect(() => {
    if (!open) {
      resumed.current = false;
      nextLoad();
      setView("ask");
      return;
    }
    if (resumed.current) return;
    resumed.current = true;
    const load = nextLoad();
    void loadConversations()
      .then((list) => {
        if (load !== loads.current || list === null) return;
        if (list.length > 0) return openConversation(list[0].id);
        // Nothing left (perhaps deleted on another device): nothing shown.
        setConversation(null);
        setHistory([]);
        setAsked(null);
        setText("");
        setSources([]);
        setCited(null);
      })
      .catch((e) => setActionError(errorText(e)));
  }, [open, loadConversations, openConversation]);

  const newConversation = () => {
    nextLoad();
    setConversation(null);
    setHistory([]);
    clearLive();
    setActionError(null);
    setView("ask");
  };

  const deleteConversation = async (id: string) => {
    try {
      // A load of this conversation still on its way would bring it back,
      // and so would a read of the list that started before the delete.
      if (loading.current === id) nextLoad();
      lists.current++;
      await api.askDeleteConversation(id);
      setDeleting(null);
      if (loading.current === id) nextLoad();
      if (id === shown.current) {
        nextLoad();
        setConversation(null);
        setHistory([]);
        clearLive();
      }
      await loadConversations();
    } catch (e) {
      setActionError(errorText(e));
    }
  };

  // Warm the model up while the question is typed.
  const prepared = useRef(false);
  useEffect(() => {
    if (open && usable && status?.server_found && status.cpu_ok && !prepared.current) {
      prepared.current = true;
      void api.askPrepare().catch(() => undefined);
    }
    if (!open) prepared.current = false;
  }, [api, open, usable, status?.server_found, status?.cpu_ok]);

  const act = (p: Promise<void>) =>
    p.then(
      () => {
        setActionError(null);
        refresh();
      },
      (e) => setActionError(errorText(e)),
    );

  const ask = async (e?: FormEvent) => {
    e?.preventDefault();
    const q = question.trim();
    if (!q || asking) return;
    // The previous answer joins the thread above.
    // An answer that was not kept keeps saying so there.
    if (asked && text) {
      const done: Turn = { question: asked, text, sources, ...(liveUnsaved ? { unsaved: true } : {}) };
      setHistory((h) => [...h, done]);
    }
    setLiveUnsaved(false);
    const load = nextLoad();
    setQuestion("");
    setAsked(q);
    setText("");
    setSources([]);
    setCited(null);
    setActionError(null);
    setAsking(true);
    try {
      // The text and the sources came as events; the reply only says
      // which sources the text cites.
      const a = await api.askQuestion(q, conversation);
      // The dialog moved to another conversation, or was closed and opened
      // again, while this question ran: its reply belongs to the old one.
      if (load !== loads.current) return;
      setText((t) => t.trim());
      setCited(a.cited);
      if (a.conversation) {
        // The conversation shown was gone (deleted on another device) and
        // the answer started a new one: the turns above were the old one's.
        if (conversation && a.conversation !== conversation) setHistory([]);
        setConversation(a.conversation);
      } else {
        // Answered, but the conversation could not be written.
        setLiveUnsaved(true);
        setActionError(NOT_KEPT);
      }
    } catch (err) {
      const msg = errorText(err);
      if (msg !== CANCELLED && load === loads.current) setActionError(msg);
    } finally {
      setAsking(false);
      setLoadingModel(false);
    }
  };

  const openSource = (s: Cited) => {
    onOpenNote(s.note_id);
    onClose();
  };

  const s = status;
  const error = actionError ?? statusError ?? s?.error;
  // Without a model there is nothing to ask, but the conversations and
  // memories already kept stay open to read and to delete.
  const showModels = !!s && (managing || !usable) && view === "ask";

  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="md"
      title="Pergunte às notas"
      actions={
        <>
          {s && !managing && view === "ask" && (
            <>
              {usable && (
                <Button onClick={newConversation} disabled={asking}>
                  Nova conversa
                </Button>
              )}
              <Button
                onClick={() => {
                  setDeleting(null);
                  setView("conversations");
                  void loadConversations().catch((e) => setActionError(errorText(e)));
                }}
                disabled={asking}
              >
                Conversas
              </Button>
              <Button onClick={() => setView("memory")} disabled={asking}>
                Lembranças
              </Button>
              {usable && <Button onClick={() => setManaging(true)}>Modelos</Button>}
            </>
          )}
          <Button onClick={onClose}>Fechar</Button>
        </>
      }
    >
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          {s && !s.server_found && (
            <Alert severity="warning">
              Esta instalação não trouxe o llama-server, o programa que roda o modelo. Instale a
              versão completa do Quark Notes para usar as perguntas.
            </Alert>
          )}
          {s && s.server_found && !s.cpu_ok && (
            <Alert severity="warning">
              Este processador não tem as instruções (AVX2) que o modelo local usa. Por enquanto,
              perguntar às notas precisa de um computador mais novo.
            </Alert>
          )}
          {showModels && s && (
            <>
              <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
                Um modelo de linguagem roda neste computador e responde só com o que está nas suas
                notas, dizendo de qual nota veio cada parte. Nada sai daqui. Baixe um modelo uma vez.
              </p>
              <p className="qn-text" style={{ fontSize: 14 }}>
                Este computador tem {gigabytes(s.ram)} de memória e {s.cpus}{" "}
                {s.cpus === 1 ? "processador" : "processadores"}; o recomendado cabe nele com folga.
              </p>
              <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                {s.models.map((m) => (
                  <ModelRow key={m.id} model={m} status={s} onAct={act} />
                ))}
              </div>
              {usable && (
                <div>
                  <Button onClick={() => setManaging(false)}>Voltar às perguntas</Button>
                </div>
              )}
            </>
          )}
          {s && view === "memory" && <MemoryPanel onBack={() => setView("ask")} />}
          {s && view === "conversations" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              {conversations && conversations.length === 0 && (
                <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
                  Nenhuma conversa guardada.
                </p>
              )}
              {conversations && conversations.length > 0 && (
                <List aria-label="Conversas">
                  {conversations.map((c) =>
                    deleting === c.id ? (
                      <ListItem
                        key={c.id}
                        headline={`Apagar “${c.title || "Conversa sem título"}”?`}
                        supporting="Some deste e dos seus outros aparelhos, para sempre."
                        end={
                          <div style={{ display: "flex", gap: 4 }}>
                            <Button onClick={() => setDeleting(null)}>Cancelar</Button>
                            <Button tone="error" variant="filled" onClick={() => void deleteConversation(c.id)}>
                              Apagar
                            </Button>
                          </div>
                        }
                      />
                    ) : (
                      <ListItem
                        key={c.id}
                        selected={c.id === conversation}
                        onClick={() => {
                          void openConversation(c.id)
                            .then((opened) => opened && setView("ask"))
                            .catch((e) => setActionError(errorText(e)));
                        }}
                        headline={c.title || "Conversa sem título"}
                        supporting={c.excerpt}
                        end={
                          <IconButton
                            icon="delete"
                            tone="error"
                            label={`Apagar a conversa “${c.title || "sem título"}”`}
                            onClick={(e) => {
                              e.stopPropagation();
                              setDeleting(c.id);
                            }}
                          />
                        }
                      />
                    ),
                  )}
                </List>
              )}
              <div>
                <Button onClick={() => setView("ask")}>Voltar às perguntas</Button>
              </div>
            </div>
          )}
          {s && view === "ask" && !managing && history.length > 0 && (
                <div
                  role="log"
                  aria-label="Conversa"
                  style={{ display: "flex", flexDirection: "column", gap: 8, maxHeight: "40vh", overflowY: "auto" }}
                >
                  {history.map((t, i) => (
                    <div
                      key={i}
                      style={{ border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: 24, padding: 16 }}
                    >
                      <p className="qn-text qn-muted" style={{ fontSize: 13, marginBottom: 8 }}>
                        {t.question}
                      </p>
                      <AnswerText text={t.text} sources={t.sources} onOpen={openSource} />
                      {t.unsaved && (
                        <p className="qn-text qn-muted" style={{ fontSize: 12, marginTop: 8 }}>
                          {NOT_KEPT}
                        </p>
                      )}
                    </div>
                  ))}
                </div>
          )}
          {!showModels && s && view === "ask" && (
            <>
              <form onSubmit={ask}>
                <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "flex-start" }}>
                  <TextField
                    autoFocus
                    label="Sua pergunta"
                    placeholder="Quando é o retorno no cardiologista?"
                    value={question}
                    onValue={setQuestion}
                    disabled={asking}
                    maxLength={500}
                    style={{ flex: 1 }}
                  />
                  {asking ? (
                    <Button variant="outlined" onClick={() => void api.askCancel()}>
                      Parar
                    </Button>
                  ) : (
                    <Button type="submit" variant="filled" disabled={!question.trim() || !s.server_found || !s.cpu_ok}>
                      Perguntar
                    </Button>
                  )}
                </div>
              </form>
              {asking && loadingModel && (
                <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                  <p className="qn-text" style={{ fontSize: 14 }}>
                    Carregando o modelo na memória. Só a primeira pergunta espera por isso.
                  </p>
                  <Progress aria-label="Carregando o modelo" />
                </div>
              )}
              {asking && !loadingModel && !text && <Progress aria-label="Pensando" />}
              {asked && (text || cited) && (
                <div style={{ border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: 24, padding: 16 }}>
                  <p className="qn-text qn-muted" style={{ fontSize: 13, marginBottom: 8 }}>
                    {asked}
                  </p>
                  <AnswerText text={text} sources={sources} onOpen={openSource} />
                </div>
              )}
              {sources.length > 0 && (
                <div>
                  <p className="qn-text" style={{ fontWeight: 650, fontSize: 14 }}>Trechos lidos</p>
                  <List dense aria-label="Trechos lidos">
                    {sources.map((src) => {
                      const used = !cited || cited.includes(src.n);
                      return (
                        <ListItem
                          key={src.n}
                          dense
                          onClick={() => openSource(src)}
                          style={{ opacity: used ? 1 : 0.6 }}
                          headline={`[${src.n}] ${src.title || "Sem título"}`}
                          supporting={src.text.length > 180 ? `${src.text.slice(0, 180)}…` : src.text}
                        />
                      );
                    })}
                  </List>
                </div>
              )}
              <p className="qn-text qn-muted" style={{ fontSize: 12 }}>
                As respostas vêm só das suas notas, mas um modelo pode errar: confira nas fontes.
              </p>
            </>
          )}
          {error && <Alert severity="error">{error}</Alert>}
        </div>
    </Dialog>
  );
}
