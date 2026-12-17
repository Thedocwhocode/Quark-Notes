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
import { getLocale, hasKey, modelSlug, showMessage, useT } from "../i18n";
import { isCancelled, useAskEvents } from "../lib/modelJob";
import type { AskModel, AskSource, AskStatus, ChatMessage, ChatSummary } from "../lib/types";
import { megabytes } from "./SemanticDialog";
import { splitCitations } from "./askCitations";
import { MemoryPanel } from "./MemoryPanel";
import { CloudPanel } from "./CloudPanel";
import { DownloadProgress, ModelFrame } from "./modelRows";
import { usePolledStatus } from "../lib/polledStatus";
import { useSensitiveOpen } from "../lib/sensitive";

/** What a citation needs to show and open its note. */
type Cited = Pick<AskSource, "n" | "note_id" | "title">;

/** An earlier question and its answer, as the thread shows it. */
export interface Turn {
  question: string;
  text: string;
  sources: Cited[];
  /** Shown but not kept in the conversation, so the model never sees it. */
  unsaved?: boolean;
  /** The question asked to remember this fact: shown as "Vou lembrar disso: …". */
  remembered?: string;
  /** Drawn from a note deleted since: the window says so where the answer was. */
  forgotten?: boolean;
  /** Drawn from a sensitive note while those are closed: the window says so where the answer was. */
  held?: boolean;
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
      const turn: Turn = { question, text: m.text, sources: m.sources ?? [] };
      if (m.remembered !== undefined) turn.remembered = m.remembered;
      if (m.forgotten) turn.forgotten = true;
      if (m.held) turn.held = true;
      out.push(turn);
      question = null;
    }
  }
  if (question !== null) out.push({ question, text: "", sources: [] });
  return out;
}

/** What a kept turn shows where its answer goes: the memory it kept, a word that the
 * note it came from was deleted or is sensitive and closed, or the answer itself. */
export function answerShown(turn: Turn, t: (key: string, params?: Record<string, string>) => string): string {
  if (turn.remembered !== undefined) return t("ask:remembered", { fact: turn.remembered });
  if (turn.forgotten) return t("ask:forgotten");
  if (turn.held) return t("ask:held");
  return turn.text;
}

/** A model size in whole gigabytes, written the way the app's language writes numbers. */
function gigabytes(bytes: number, locale: string = getLocale()): string {
  return `${Math.round(bytes / 1024 ** 3).toLocaleString(locale)} GB`;
}

/** One local model in the list: its name and size in this language, whether it is
 * recommended or in use, and its buttons to download, use or delete it. */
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
  const { t, locale } = useT();
  // The model's words in this language; Rust's Portuguese when a new model has none yet.
  const slug = modelSlug(model.id);
  const label = hasKey(`ask:model_${slug}_label`) ? t(`ask:model_${slug}_label`) : model.label;
  const note = hasKey(`ask:model_${slug}_note`) ? t(`ask:model_${slug}_note`) : model.note;
  const inUse = status.chosen === model.id && model.installed;
  const downloading = status.downloading?.[0] === model.id ? status.downloading : null;
  const busy = !!status.downloading || status.asking;
  const recommended = status.recommended === model.id;
  const tight = status.ram > 0 && !model.fits;
  return (
    <ModelFrame label={label} inUse={inUse}>
      <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "center" }}>
        <div style={{ flex: 1, minWidth: 0 }}>
          <p className="qn-text" style={{ fontWeight: 650 }}>
            {label}
            {recommended && <Chip label={t("ask:recommended")} tone="primary" outlined style={{ marginLeft: 8 }} />}
            {inUse && (
              <span
                role="img"
                aria-label={t("ask:in_use")}
                style={{ color: "var(--md-sys-color-primary)", marginLeft: 6, verticalAlign: "-3px" }}
              >
                <Icon name="check_circle" size={16} />
              </span>
            )}
          </p>
          <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
            {t("ask:model_meta", { note: note, size: megabytes(model.bytes, locale), ram: gigabytes(model.min_ram, locale) })}
          </p>
          {tight && (
            <p className="qn-text" style={{ color: "var(--qn-warning)", fontSize: 13 }}>
              {t("ask:low_memory")}
            </p>
          )}
        </div>
        {!model.installed && !downloading && (
          <Button variant="outlined" disabled={busy} onClick={() => onAct(api.askDownload(model.id))}>
            {t("ask:download")}
          </Button>
        )}
        {downloading && (
          <Button onClick={() => onAct(api.askCancelDownload())}>
            {t("ask:cancel")}
          </Button>
        )}
        {model.installed && !inUse && (
          <Button variant="outlined" disabled={busy} onClick={() => onAct(api.askChoose(model.id))}>
            {t("ask:use")}
          </Button>
        )}
        {model.installed && (
          <Button tone="error" disabled={busy} onClick={() => onAct(api.askRemove(model.id))}>
            {t("ask:delete")}
          </Button>
        )}
      </div>
      {downloading && (
        <DownloadProgress
          done={downloading[1]}
          total={downloading[2]}
          text={t("ask:downloading", { done: megabytes(downloading[1], locale), total: megabytes(downloading[2], locale) })}
          label={t("ask:download_label", { model: label })}
        />
      )}
    </ModelFrame>
  );
}

/** An answer with each citation number turned into a chip that opens the note it came
 * from; a number with no source stays plain text. */
function AnswerText({
  text,
  sources,
  onOpen,
}: {
  text: string;
  sources: Cited[];
  onOpen: (s: Cited) => void;
}) {
  const { t } = useT();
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
                aria-label={t("ask:source_label", { n, title: s.title || t("ask:untitled") })}
                style={{ margin: "0 2px", height: 20, fontSize: 12, verticalAlign: "1px" }}
              />
            );
          })
        ),
      )}
    </div>
  );
}

/** "Pergunte às notas": asks the local (or cloud) model about the notes, in a
 * conversation kept in the vault, with the models, conversations and memories beside it. */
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
  const { t, locale } = useT();
  const { status, statusError, actionError, setActionError, refresh, act } = usePolledStatus<AskStatus>(open, () =>
    api.askStatus(),
  );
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
  // The answer shown below is a fact kept on request, not the model's words.
  const [liveRemembered, setLiveRemembered] = useState(false);
  const [sources, setSources] = useState<AskSource[]>([]);
  const [cited, setCited] = useState<number[] | null>(null);
  const [asking, setAsking] = useState(false);
  const [loadingModel, setLoadingModel] = useState(false);

  // The answer arrives in pieces while askQuestion is still running.
  useAskEvents(api, open, setLoadingModel, (e) => {
    // The pieces of a question asked under an older number (the dialog
    // moved to another conversation, or closed and opened again) belong
    // to that one: they must not write over what is shown now.
    if (streaming.current !== loads.current) {
      /* an older question's piece: dropped */
    } else if (e.tipo === "fontes") {
      setLoadingModel(false);
      setSources(e.fontes);
    } else if (e.tipo === "texto") setText((prev) => prev + e.texto);
    else if (e.tipo === "lembrado") {
      setText(e.fato);
      setLiveRemembered(true);
    }
  });

  // A question running when the dialog closes is stopped: the answer
  // arrives in pieces that only the open dialog listens to.
  useEffect(() => {
    if (!open && asking) void api.askCancel().catch(() => undefined);
  }, [api, open, asking]);

  // The cloud, once chosen, answers in place of a model here.
  const usable =
    !!status?.cloud || (!!status?.chosen && !!status.models.find((m) => m.id === status.chosen)?.installed);
  // Removing the chosen model while managing would hide the way back and
  // the conversations: without a usable model there is nothing to manage
  // from, so the screen returns to the plain list of models.
  useEffect(() => {
    if (!usable) setManaging(false);
  }, [usable]);

  const clearLive = () => {
    setLiveUnsaved(false);
    setLiveRemembered(false);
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
  const nextLoad = useCallback(() => {
    loading.current = null;
    return ++loads.current;
  }, []);
  // The number of the question whose answer is arriving in pieces now.
  const streaming = useRef(-1);
  // Which conversation is being loaded, and which one is shown at the last
  // render: a delete reads both when it ends, not when it started.
  const shown = useRef<string | null>(null);
  shown.current = conversation;
  // The drawer of sensitive notes as this window shows it. Every read of a
  // conversation or of the list asks Rust for it as closed while the window
  // shows it closed, even when Rust's drawer is open (closing it failed and
  // its answer was lost too): what the window says is closed is never
  // handed over by a read (phase 20, 8b2).
  const sensitiveOpen = useSensitiveOpen();
  const drawerForReads = useRef(sensitiveOpen);
  drawerForReads.current = sensitiveOpen;

  // Loads a kept conversation into the thread. With keepLive, an answer
  // shown below that the conversation does not hold (it could not be
  // written) stays where it is; any other live answer is already among the
  // stored messages and would show twice.
  const openConversation = useCallback(
    async (id: string, keepLive = false) => {
      const load = nextLoad();
      loading.current = id;
      const messages = await api.askConversation(id, !drawerForReads.current);
      if (load !== loads.current) return false;
      loading.current = null;
      setConversation(id);
      setHistory(turnsOf(messages));
      if (!keepLive) {
        setLiveUnsaved(false);
        setLiveRemembered(false);
        setAsked(null);
        setText("");
        setSources([]);
        setCited(null);
      }
      return true;
    },
    [api, nextLoad],
  );

  // The list of conversations takes its own numbers: only the latest read
  // is shown, so one that started before a delete cannot bring the deleted
  // conversation back. A read that is out of date gives null.
  const lists = useRef(0);
  const loadConversations = useCallback(async () => {
    const read = ++lists.current;
    const list = await api.askConversations(!drawerForReads.current);
    if (read !== lists.current) return null;
    setConversations(list);
    return list;
  }, [api]);

  // Picks up the latest conversation where it stopped: on opening the
  // dialog, and again when the drawer closes before that first read came
  // back (its answer, read with the drawer open, is dropped). `resuming`
  // holds the number of the resume still on its way, until the
  // conversation itself lands, not only the list, so a close while either
  // read is on its way knows to start over. A conversation picked or a
  // question asked meanwhile takes over (`resuming` goes back to null), so
  // a close then reads what the person chose, not the latest one again;
  // and a resume that fails lets go only while it is still the one on its
  // way, like a relay runner who hands the baton on and stops running.
  const resuming = useRef<number | null>(null);
  const resumes = useRef(0);
  const resume = useCallback(() => {
    const load = nextLoad();
    const mine = ++resumes.current;
    resuming.current = mine;
    const done = () => {
      if (resuming.current === mine) resuming.current = null;
    };
    void loadConversations()
      .then(async (list) => {
        if (load !== loads.current || list === null) return;
        if (list.length > 0) {
          // A read dropped for a newer one leaves `resuming` to whatever
          // replaced it (a new resume, a new conversation).
          if (await openConversation(list[0].id)) done();
          return;
        }
        done();
        // Nothing left (perhaps deleted on another device): nothing shown.
        setConversation(null);
        setHistory([]);
        setAsked(null);
        setText("");
        setSources([]);
        setCited(null);
      })
      .catch((e) => {
        done();
        setActionError(errorText(e));
      });
  }, [nextLoad, loadConversations, openConversation, setActionError]);

  // Opening the dialog picks up the latest conversation where it stopped.
  const resumed = useRef(false);
  useEffect(() => {
    if (!open) {
      resumed.current = false;
      resuming.current = null;
      nextLoad();
      setView("ask");
      return;
    }
    if (resumed.current) return;
    resumed.current = true;
    resume();
  }, [open, nextLoad, resume]);

  const newConversation = () => {
    resuming.current = null;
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

  // The drawer of sensitive notes closing takes back what it let through
  // (phase 20, 8b2): a running question stops, its pieces are dropped, and
  // the conversation and the list are read again from Rust, which now holds
  // every answer drawn from a guarded note. The dialog stays mounted while
  // hidden, so this runs on every close: what it keeps is cleared then too,
  // and only the reads wait for the dialog to be open (opening it reads
  // everything again anyway).
  const drawerWas = useRef(sensitiveOpen);
  useEffect(() => {
    const shut = drawerWas.current && !sensitiveOpen;
    drawerWas.current = sensitiveOpen;
    if (!shut) return;
    if (asking) void api.askCancel().catch(() => undefined);
    // What the guarded notes gave goes off the screen at once, before the
    // reads below come back: like turning a page face down, not waiting
    // for the next one to cover it. Every read still on its way, of a
    // conversation or of the list, was made with the drawer open and is
    // dropped when it lands. The thread, the answer arriving, its sources
    // and each conversation's last line are read again held. The
    // conversation read again is the one the person last chose, even when
    // its read was still on its way: a slow read does not take the pick
    // back to the conversation shown before it, and, once it lands, it is
    // shown as the pick would have shown it.
    const picked = loading.current;
    const chosen = picked ?? shown.current;
    nextLoad();
    lists.current++;
    clearLive();
    setHistory([]);
    setConversations((cs) => cs?.map((c) => ({ ...c, excerpt: "" })) ?? null);
    if (!open) return;
    if (resuming.current !== null) {
      resume();
      return;
    }
    const fail = (e: unknown) => setActionError(errorText(e));
    if (chosen)
      void openConversation(chosen)
        .then((opened) => opened && picked && setView("ask"))
        .catch(fail);
    void loadConversations().catch(fail);
  }, [
    api,
    sensitiveOpen,
    open,
    asking,
    nextLoad,
    resume,
    openConversation,
    loadConversations,
    setActionError,
  ]);

  // Warm the model up while the question is typed.
  const prepared = useRef(false);
  useEffect(() => {
    if (open && usable && !status?.cloud && status?.server_found && status.cpu_ok && !prepared.current) {
      prepared.current = true;
      void api.askPrepare().catch(() => undefined);
    }
    if (!open) prepared.current = false;
  }, [api, open, usable, status?.cloud, status?.server_found, status?.cpu_ok]);

  // Back from the memories: one forgotten there took out the exchange that
  // saved it, so the thread is read again from the vault. A live answer the
  // conversation could not keep stays shown; a remembered one does not,
  // since the memory it showed may be gone.
  const backFromMemory = () => {
    setView("ask");
    // Without a conversation nothing was kept, so nothing can have changed.
    if (!conversation) return;
    void openConversation(conversation, liveUnsaved).catch((e) => setActionError(errorText(e)));
  };

  const ask = async (e?: FormEvent) => {
    e?.preventDefault();
    const q = question.trim();
    if (!q || asking) return;
    // The previous answer joins the thread above.
    // An answer that was not kept keeps saying so there.
    if (asked && text) {
      const done: Turn = {
        question: asked,
        text,
        sources,
        ...(liveUnsaved ? { unsaved: true } : {}),
        ...(liveRemembered ? { remembered: text } : {}),
      };
      setHistory((h) => [...h, done]);
    }
    setLiveUnsaved(false);
    setLiveRemembered(false);
    // Asked here, in the conversation shown: a resume still on its way
    // no longer decides what a close of the drawer reads again.
    resuming.current = null;
    const load = nextLoad();
    streaming.current = load;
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
      setText((prev) => prev.trim());
      setCited(a.cited);
      setLiveRemembered(a.remembered);
      if (a.conversation) {
        // The conversation shown was gone (deleted on another device) and
        // the answer started a new one: the turns above were the old one's.
        if (conversation && a.conversation !== conversation) setHistory([]);
        setConversation(a.conversation);
      } else {
        // Answered, but the conversation could not be written.
        setLiveUnsaved(true);
        // Shown when an answer could not be added to the conversation.
        setActionError(t("ask:not_kept"));
      }
    } catch (err) {
      // A question stopped on purpose: nothing to show.
      if (!isCancelled(err) && load === loads.current) setActionError(errorText(err));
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
      title={t("ask:title")}
      actions={
        <>
          {s && !managing && view === "ask" && (
            <>
              {usable && (
                <Button onClick={newConversation} disabled={asking}>
                  {t("ask:new_conversation")}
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
                {t("ask:conversations")}
              </Button>
              <Button onClick={() => setView("memory")} disabled={asking}>
                {t("ask:memories")}
              </Button>
              {usable && <Button onClick={() => setManaging(true)}>{t("ask:models")}</Button>}
            </>
          )}
          <Button onClick={onClose}>{t("ask:close")}</Button>
        </>
      }
    >
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          {s && !s.cloud && !s.server_found && (
            <Alert severity="warning">
              {t("ask:no_server")}
            </Alert>
          )}
          {s && !s.cloud && s.server_found && !s.cpu_ok && (
            <Alert severity="warning">
              {t("ask:no_avx2")}
            </Alert>
          )}
          {showModels && s && (
            <>
              <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
                {t("ask:intro")}
              </p>
              <p className="qn-text" style={{ fontSize: 14 }}>
                {t("ask:computer", { ram: gigabytes(s.ram, locale), count: s.cpus })}
              </p>
              <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                {s.models.map((m) => (
                  <ModelRow key={m.id} model={m} status={s} onAct={act} />
                ))}
              </div>
              <CloudPanel onChanged={refresh} disabled={s.asking} />
              {usable && (
                <div>
                  <Button onClick={() => setManaging(false)}>{t("ask:back")}</Button>
                </div>
              )}
            </>
          )}
          {s && view === "memory" && <MemoryPanel onBack={backFromMemory} />}
          {s && view === "conversations" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              {conversations && conversations.length === 0 && (
                <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
                  {t("ask:no_conversations")}
                </p>
              )}
              {conversations && conversations.length > 0 && (
                <List aria-label={t("ask:conversations")}>
                  {conversations.map((c) =>
                    deleting === c.id ? (
                      <ListItem
                        key={c.id}
                        headline={t("ask:delete_confirm", { title: c.title || t("ask:untitled_conversation") })}
                        supporting={t("ask:delete_hint")}
                        end={
                          <div style={{ display: "flex", gap: 4 }}>
                            <Button onClick={() => setDeleting(null)}>{t("ask:cancel")}</Button>
                            <Button tone="error" variant="filled" onClick={() => void deleteConversation(c.id)}>
                              {t("ask:delete")}
                            </Button>
                          </div>
                        }
                      />
                    ) : (
                      <ListItem
                        key={c.id}
                        selected={c.id === conversation}
                        onClick={() => {
                          // The person's pick takes over from a resume.
                          resuming.current = null;
                          void openConversation(c.id)
                            .then((opened) => opened && setView("ask"))
                            .catch((e) => setActionError(errorText(e)));
                        }}
                        headline={c.title || t("ask:untitled_conversation")}
                        supporting={c.unreadable ? t("ask:conversation_unreadable") : c.excerpt}
                        end={
                          <IconButton
                            icon="delete"
                            tone="error"
                            label={c.title ? t("ask:delete_conversation_label", { title: c.title }) : t("ask:delete_untitled_label")}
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
                <Button onClick={() => setView("ask")}>{t("ask:back")}</Button>
              </div>
            </div>
          )}
          {s && view === "ask" && !managing && history.length > 0 && (
                <div
                  role="log"
                  aria-label={t("ask:conversation")}
                  style={{ display: "flex", flexDirection: "column", gap: 8, maxHeight: "40vh", overflowY: "auto" }}
                >
                  {history.map((turn, i) => (
                    <div
                      key={i}
                      style={{ border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: 24, padding: 16 }}
                    >
                      <p className="qn-text qn-muted" style={{ fontSize: 13, marginBottom: 8 }}>
                        {turn.question}
                      </p>
                      <AnswerText
                        text={answerShown(turn, t)}
                        sources={turn.sources}
                        onOpen={openSource}
                      />
                      {turn.unsaved && (
                        <p className="qn-text qn-muted" style={{ fontSize: 12, marginTop: 8 }}>
                          {t("ask:not_kept")}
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
                    label={t("ask:question_label")}
                    placeholder={t("ask:question_placeholder")}
                    value={question}
                    onValue={setQuestion}
                    disabled={asking}
                    maxLength={500}
                    style={{ flex: 1 }}
                  />
                  {asking ? (
                    <Button variant="outlined" onClick={() => void api.askCancel()}>
                      {t("ask:stop")}
                    </Button>
                  ) : (
                    <Button type="submit" variant="filled" disabled={!question.trim() || !(s.cloud || (s.server_found && s.cpu_ok))}>
                      {t("ask:ask")}
                    </Button>
                  )}
                </div>
              </form>
              {asking && loadingModel && (
                <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                  <p className="qn-text" style={{ fontSize: 14 }}>
                    {t("ask:loading_model")}
                  </p>
                  <Progress aria-label={t("ask:loading_model_label")} />
                </div>
              )}
              {asking && !loadingModel && !text && <Progress aria-label={t("ask:thinking")} />}
              {asked && (text || cited) && (
                <div style={{ border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: 24, padding: 16 }}>
                  <p className="qn-text qn-muted" style={{ fontSize: 13, marginBottom: 8 }}>
                    {asked}
                  </p>
                  <AnswerText
                    text={liveRemembered ? t("ask:remembered", { fact: text }) : text}
                    sources={sources}
                    onOpen={openSource}
                  />
                </div>
              )}
              {sources.length > 0 && (
                <div>
                  <p className="qn-text" style={{ fontWeight: 650, fontSize: 14 }}>{t("ask:passages")}</p>
                  <List dense aria-label={t("ask:passages")}>
                    {sources.map((src) => {
                      const used = !cited || cited.includes(src.n);
                      return (
                        <ListItem
                          key={src.n}
                          dense
                          onClick={() => openSource(src)}
                          style={{ opacity: used ? 1 : 0.6 }}
                          headline={`[${src.n}] ${src.title || t("ask:untitled")}`}
                          supporting={src.text.length > 180 ? `${src.text.slice(0, 180)}…` : src.text}
                        />
                      );
                    })}
                  </List>
                </div>
              )}
              <p className="qn-text qn-muted" style={{ fontSize: 12 }}>
                {t("ask:disclaimer")}
              </p>
              {s.cloud && (
                <p className="qn-text qn-muted" style={{ fontSize: 12 }}>
                  {t("cloud:on_notice")}
                </p>
              )}
            </>
          )}
          {error && <Alert severity="error">{showMessage(error, locale)}</Alert>}
        </div>
    </Dialog>
  );
}
