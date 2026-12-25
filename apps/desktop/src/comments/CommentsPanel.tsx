// The comments beside a text note (phase 17, deliverable 4a): threads
// pinned to words of the text, so an advisor and a student talk about the
// words themselves. Select words, press "Comentar" (or Ctrl+Alt+M, Cmd+Option+M
// on a Mac), write;
// the thread shows here and its words are highlighted in the editor.
// Anyone the note is shared with as editor can answer and settle a thread;
// only its author rewrites or removes a comment.
//
// The same draft can instead suggest other words for the selected ones
// (deliverable 4b): the suggestion shows here and in the text, struck
// through with the proposed words after them, until someone who may write
// the note accepts it (the text takes them) or turns it down.
//
// Every read and change asks the vault to place the threads in the text
// the editor shows (its version, `base`), and the editor's highlights keep
// up with what is typed meanwhile (see ./marks.ts). Threads whose words
// came from another device and are not on the screen yet wait at the end
// of the list until the editor shows them.
//
// Analogy: the margin of a printed draft, where each pencil note has an
// arrow to the words it is about; turning the page keeps the arrows on.
import { useCallback, useEffect, useRef, useState, type MutableRefObject } from "react";
import type { EditorView } from "@codemirror/view";
import { Alert, Button, Chip, Icon, IconButton, Switch, TextField } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { newId } from "../lib/newId";
import { isApple } from "../lib/shortcutKeys";
import { useT } from "../i18n";
import type { CommentOp, CommentThread, CommentsView, NoteSuggestion } from "../lib/types";
import { draftRange, draftText, marksFor, markRange, setActiveMark, setCommentMarks, setDraftMark, trackChanges, watchDraft } from "./marks";
import { authorName, namesTaken, placeLabel, When, type CardProps } from "./people";
import { SuggestionCard } from "./SuggestionCard";

/** The longest comment the vault takes (crates/qn-core/src/comments.rs).
 * The field counts UTF-16 units and the vault characters, so an emoji
 * costs two here: the field is the stricter of the two, never looser. */
const MAX_COMMENT = 4000;
/** The longest suggested words (crates/qn-core/src/suggestions.rs), the
 * field counting the same way. */
const MAX_SUGGESTED = 4000;
/** The longest name a person goes by in comments. */
const MAX_NAME = 80;

export interface CommentsPanelProps {
  noteId: string;
  /** Goes up each time the editor took in another device's change to
   * this note (the text, the comments, or both): the comments are read
   * again then, placed in the text it now shows. */
  textRead: number;
  /** The note may only be read here: the comments too. */
  readOnly: boolean;
  getView: () => EditorView | null;
  /** The version of the text the editor shows. */
  base: MutableRefObject<string>;
  /** Runs a step once what was typed reached the vault, telling it
   * whether the editor's text is the stored one (not after a refused save,
   * until the note was read again): offsets are read in it only then. */
  flush: (then: (ok: boolean) => void) => void;
  /** Goes up each time "Comentários" is pressed: the words selected then
   * get a new comment. */
  ask: number;
  /** A comment written while the panel was open was stored after it
   * closed: a panel opened again meanwhile may have read the comments
   * before it, so the editor has it read them again. */
  onWritten: () => void;
  /** An accepted suggestion changed the text: the editor reads it again. */
  onTextChanged: () => void;
  onClose: () => void;
  onError: (message: string) => void;
}

/** The keys that comment on the selected words, as this computer names
 * them: the editor binds "Mod-Alt-m", and CodeMirror's "Mod" is Cmd on an
 * Apple computer (the same test it makes), Ctrl elsewhere. */
export function commentKeys(platform: string = navigator.platform): string {
  return isApple(platform) ? "Cmd+Option+M" : "Ctrl+Alt+M";
}

/** The comments panel of text note `noteId`, beside its editor. */
export function CommentsPanel({
  noteId,
  textRead,
  readOnly,
  getView,
  base,
  flush,
  ask,
  onWritten,
  onTextChanged,
  onClose,
  onError,
}: CommentsPanelProps) {
  const api = useApi();
  const { t } = useT();
  const [data, setData] = useState<CommentsView | null>(null);
  const [active, setActive] = useState<string | null>(null);
  const [showDone, setShowDone] = useState(false);
  const [drafting, setDrafting] = useState(false);
  const [draft, setDraft] = useState("");
  // The draft suggests other words (with the words it would replace, to
  // tell when nothing would change) instead of commenting.
  const [suggesting, setSuggesting] = useState(false);
  const [noSelection, setNoSelection] = useState(false);
  // The draft's words as the editor shows them now, kept in step by the
  // editor's notice, so the panel draws again when they change.
  const [target, setTarget] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState<string | null>(null);
  // The newest call wins: an older answer that lands later is dropped;
  // none lands once the panel closed.
  const seq = useRef(0);
  const alive = useRef(true);
  const errorRef = useRef(onError);
  errorRef.current = onError;
  const writtenRef = useRef(onWritten);
  writtenRef.current = onWritten;
  const textChangedRef = useRef(onTextChanged);
  textChangedRef.current = onTextChanged;
  // A change is on its way: a press of "Comentários" meanwhile does not
  // move the draft its text is being sent for.
  const busyRef = useRef(false);
  const readRef = useRef<() => Promise<boolean>>(() => Promise.resolve(false));

  // The highlights go with the panel, and no answer lands after it.
  const getViewRef = useRef(getView);
  getViewRef.current = getView;
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      getViewRef.current()?.dispatch({
        effects: [setCommentMarks.of({ marks: [], tracked: false }), setDraftMark.of(null), setActiveMark.of(null)],
      });
    };
  }, []);

  /**
   * Once the typing reached the vault, runs `call` with the version the
   * editor shows and shows what it gives back, the highlights moved
   * through what was typed while it ran. Resolves to whether it worked.
   * A change (`write`) whose answer a newer read overtook reads once more,
   * since that read may have been made before the change was saved; one
   * stored after the panel closed tells the editor (see `onWritten`).
   * Nothing is sent when the editor's text is not the stored one (a
   * refused save being undone): its offsets would name other words.
   */
  const run = useCallback(
    (call: (at: string, view: EditorView | null) => Promise<CommentsView>, write = false) =>
      new Promise<boolean>((done) =>
        flush((ok) => {
          // The panel closed while the typing was on its way, or the
          // typing was refused (the editor says so, and reads it again).
          if (!ok || !alive.current) return done(false);
          const view = getView();
          const at = base.current;
          const mine = ++seq.current;
          view?.dispatch({ effects: trackChanges.of(true) });
          const shown = () => alive.current && view !== null && getView() === view;
          call(at, view).then(
            (next) => {
              // A change made on the newest text hands back the version it
              // made, with that same text: the editor takes it as its own,
              // unless a save moved it on meanwhile, so its next save
              // needs no copy of the note at an older version.
              if (base.current === at) base.current = next.version;
              // An accepted suggestion: the editor reads the new text,
              // and the panel with it (see `textRead`).
              if (next.text_changed) textChangedRef.current();
              if (!alive.current) {
                if (write) writtenRef.current();
                return done(true);
              }
              // Stored, but not read back: read again rather than show
              // the empty lists that came with it.
              if (next.unread) {
                void readRef.current();
              } else if (mine === seq.current) {
                setData(next);
                if (view && shown()) {
                  view.dispatch({
                    effects: setCommentMarks.of({ marks: marksFor(next.threads, next.suggestions), tracked: true }),
                  });
                }
              } else if (write) {
                void readRef.current();
              }
              done(true);
            },
            (e) => {
              if (alive.current && mine === seq.current) {
                errorRef.current(errorText(e));
                if (view && shown()) view.dispatch({ effects: trackChanges.of(false) });
              }
              done(false);
            },
          );
        }),
      ),
    [flush, getView, base],
  );

  const read = useCallback(() => run((at) => api.commentsRead(noteId, at)), [run, api, noteId]);
  readRef.current = read;

  // On open, and each time the editor took in another device's change:
  // by then the editor shows that change's words, so threads pinned to
  // them have their place.
  useEffect(() => {
    void read();
  }, [read, textRead]);


  // "Comentários" pressed: the words selected now get a draft comment.
  // Pressed with nothing selected, it only opens the panel the first time,
  // and says how to comment after that.
  const opening = useRef(true);
  useEffect(() => {
    const first = opening.current;
    opening.current = false;
    if (readOnly || busyRef.current) return;
    const view = getView();
    const sel = view?.state.selection.main;
    if (!view || !sel || sel.empty) {
      if (!first) setNoSelection(true);
      return;
    }
    setNoSelection(false);
    setDrafting(true);
    view.dispatch({ effects: setDraftMark.of({ from: sel.from, to: sel.to }) });
  }, [ask, getView, readOnly]);

  // Follows the draft's words while one is being written.
  useEffect(() => {
    const view = getView();
    if (!view || !drafting) return;
    const follow = () => setTarget(draftText(view.state));
    follow();
    return watchDraft(view, follow);
  }, [getView, drafting]);

  /** Drops the comment being written and its dashed highlight. */
  const cancelDraft = () => {
    setDrafting(false);
    setDraft("");
    setSuggesting(false);
    getView()?.dispatch({ effects: setDraftMark.of(null) });
  };

  /** Turns the draft into a suggestion, its field starting from the
   * words it is about, or back into a comment. */
  const toggleSuggesting = (on: boolean) => {
    setSuggesting(on);
    setDraft(on ? (target ?? "") : "");
  };

  /** Saves `ops` and shows the comments as they then stand. */
  const change = async (ops: (at: string, view: EditorView | null) => CommentOp[]) => {
    setBusy(true);
    busyRef.current = true;
    const ok = await run((at, view) => {
      try {
        return api.commentsApply(noteId, ops(at, view), at);
      } catch (e) {
        return Promise.reject(e);
      }
    }, true);
    busyRef.current = false;
    setBusy(false);
    return ok;
  };

  /** Sends the comment being written, pinned to where its words stand
   * now (they may have moved, or gone, while it was written). */
  const sendDraft = async () => {
    // Suggested words are sent as typed (spaces count); a comment trimmed.
    const text = suggesting ? draft : draft.trim();
    if (!canSend) return;
    const ok = await change((_, view) => {
      const range = view ? draftRange(view.state) : null;
      if (!view || !range) throw new Error(t("comments:words_gone"));
      const seen = view.state.sliceDoc(range.from, range.to);
      // The words may have changed while the suggestion was written: one
      // that now reads as they do would change nothing.
      if (suggesting && text === seen) throw new Error(t("comments:suggest_same"));
      const op = suggesting ? "suggest" : "comment";
      return [{ op, id: newId(), from: range.from, to: range.to, text, seen }];
    });
    if (ok) cancelDraft();
  };

  /** Picks `item` (or lets it go when picked already): its words are
   * drawn stronger, and the editor's cursor goes to them. */
  const pick = (item: { id: string }) => {
    const next = active === item.id ? null : item.id;
    setActive(next);
    const view = getView();
    if (!view) return;
    view.dispatch({ effects: setActiveMark.of(next) });
    const at = next ? markRange(view.state, next) : null;
    if (at) view.dispatch({ selection: { anchor: at.from }, scrollIntoView: true });
  };

  // A suggestion's field is compared with the words as the editor shows
  // them now (they may have been typed into, or the draft moved, since it
  // was started).
  const canSend = suggesting ? draft !== target : draft.trim() !== "";
  const threads = data?.threads ?? [];
  const suggestions = data?.suggestions ?? [];
  const items = listed(threads, suggestions);
  const shown = items.filter((x) => showDone || !x.settled || x.item.id === active);
  const settled = items.filter((x) => x.settled).length;
  const writable = !readOnly && !busy;
  const taken = namesTaken({ threads, suggestions }, data?.my_name ?? "");

  return (
    <aside
      aria-label={t("comments:title")}
      data-testid="comments-panel"
      style={{
        width: 320,
        flexShrink: 0,
        display: "flex",
        flexDirection: "column",
        borderLeft: "1px solid var(--md-sys-color-outline-variant)",
        background: "var(--md-sys-color-surface-container-low)",
        minHeight: 0,
      }}
    >
      <header style={{ display: "flex", alignItems: "center", gap: 8, padding: "8px 8px 8px 12px" }}>
        <Icon name="forum" size={20} />
        <span style={{ flex: 1, font: "var(--md-sys-typescale-title-small)" }}>{t("comments:title")}</span>
        <IconButton size="small" icon="close" label={t("comments:close")} onClick={onClose} />
      </header>
      <div style={{ flex: 1, overflowY: "auto", padding: "0 12px 12px", display: "flex", flexDirection: "column", gap: 12 }}>
        {readOnly && <Alert severity="info">{t("comments:read_only")}</Alert>}
        {noSelection && !drafting && <Alert severity="info" onClose={() => setNoSelection(false)}>{t("comments:select_first", { keys: commentKeys() })}</Alert>}
        {drafting && (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void sendDraft();
            }}
            style={{ display: "flex", flexDirection: "column", gap: 8 }}
          >
            <Switch
              checked={suggesting}
              onChange={toggleSuggesting}
              label={t("comments:suggest_switch")}
              disabled={busy}
            />
            <TextField
              label={suggesting ? t("comments:suggest_label") : t("comments:draft_label")}
              value={draft}
              onValue={setDraft}
              multiline
              rows={3}
              maxLength={suggesting ? MAX_SUGGESTED : MAX_COMMENT}
              helperText={suggesting ? t("comments:suggest_hint") : undefined}
              autoFocus
              disabled={busy}
              data-testid="comment-draft"
            />
            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <Button onClick={cancelDraft} disabled={busy}>
                {t("comments:cancel")}
              </Button>
              <Button variant="filled" type="submit" disabled={!canSend || busy}>
                {suggesting ? t("comments:suggest") : t("comments:send")}
              </Button>
            </div>
          </form>
        )}
        {data && !readOnly && (
          <NameField
            name={name ?? data.my_name}
            saved={data.my_name}
            onName={setName}
            disabled={!writable}
            onSave={async (value) => {
              if (await change(() => [{ op: "setName", name: value }])) setName(null);
            }}
          />
        )}
        {settled > 0 && (
          <Switch checked={showDone} onChange={setShowDone} label={t("comments:show_done", { count: settled })} />
        )}
        {data && items.length === 0 && !drafting && (
          <p style={{ color: "var(--md-sys-color-on-surface-variant)", margin: 0 }}>{t("comments:empty")}</p>
        )}
        {shown.map(({ item }) =>
          "comments" in item ? (
            <ThreadCard
              key={item.id}
              thread={item}
              active={item.id === active}
              writable={writable}
              onPick={() => pick(item)}
              onChange={change}
              taken={taken}
            />
          ) : (
            <SuggestionCard
              key={item.id}
              suggestion={item}
              active={item.id === active}
              writable={writable}
              onPick={() => pick(item)}
              onChange={change}
              taken={taken}
            />
          ),
        )}
      </div>
    </aside>
  );
}

/** Threads and suggestions in one list, in reading order (those whose
 * words have no place last), each marked settled when it is resolved or
 * decided: the switch shows those. */
function listed(
  threads: CommentThread[],
  suggestions: NoteSuggestion[],
): { item: CommentThread | NoteSuggestion; settled: boolean }[] {
  const unplaced = (x: { place: string }) => x.place === "later" || x.place === "lost";
  return [
    ...threads.map((th) => ({ item: th as CommentThread | NoteSuggestion, settled: th.done })),
    ...suggestions.map((s) => ({ item: s, settled: s.state !== "open" })),
  ].sort(
    ({ item: a }, { item: b }) =>
      Number(unplaced(a)) - Number(unplaced(b)) || a.from - b.from || a.to - b.to || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0),
  );
}

/** The name this vault goes by in the note's comments, with its Save. */
function NameField({
  name,
  saved,
  onName,
  onSave,
  disabled,
}: {
  name: string;
  saved: string;
  onName: (name: string) => void;
  onSave: (name: string) => void;
  disabled: boolean;
}) {
  const { t } = useT();
  const changed = name.trim() !== saved;
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (changed) onSave(name.trim());
      }}
      style={{ display: "flex", gap: 8, alignItems: "flex-start" }}
    >
      <TextField
        label={t("comments:name_label")}
        value={name}
        onValue={onName}
        maxLength={MAX_NAME}
        helperText={t("comments:name_hint")}
        disabled={disabled}
        style={{ flex: 1 }}
      />
      {changed && (
        <Button type="submit" disabled={disabled} style={{ marginTop: 8 }}>
          {t("comments:save")}
        </Button>
      )}
    </form>
  );
}

/** One thread: its words, its comments, and what can be done with them. */
function ThreadCard({
  thread,
  active,
  writable,
  onPick,
  onChange,
  taken,
}: { thread: CommentThread } & CardProps) {
  const { t } = useT();
  const [replying, setReplying] = useState(false);
  const [reply, setReply] = useState("");
  const [editing, setEditing] = useState<{ id: string; text: string } | null>(null);
  const place = placeLabel(t, thread.place);

  /** Sends the reply being written to this thread. */
  const sendReply = async () => {
    const text = reply.trim();
    if (!text) return;
    if (await onChange(() => [{ op: "reply", id: newId(), parent: thread.id, text }])) {
      setReply("");
      setReplying(false);
    }
  };

  /** Saves the comment being rewritten. */
  const saveEdit = async () => {
    if (!editing || !editing.text.trim()) return;
    const { id, text } = editing;
    if (await onChange(() => [{ op: "edit", id, text: text.trim() }])) setEditing(null);
  };

  return (
    <article
      data-testid="comment-thread"
      style={{
        borderRadius: 12,
        padding: 12,
        background: "var(--md-sys-color-surface)",
        outline: active ? "2px solid var(--md-sys-color-tertiary)" : "1px solid var(--md-sys-color-outline-variant)",
        opacity: thread.done && !active ? 0.75 : 1,
        display: "flex",
        flexDirection: "column",
        gap: 8,
      }}
    >
      <button
        type="button"
        onClick={onPick}
        aria-pressed={active}
        aria-label={t("comments:show_words", { quote: thread.quote })}
        style={{
          all: "unset",
          cursor: "pointer",
          borderLeft: "3px solid var(--md-sys-color-tertiary)",
          paddingLeft: 8,
          fontStyle: "italic",
          color: "var(--md-sys-color-on-surface-variant)",
          overflow: "hidden",
          display: "-webkit-box",
          WebkitLineClamp: 3,
          WebkitBoxOrient: "vertical",
          textDecoration: thread.place === "gone" ? "line-through" : undefined,
        }}
      >
        {thread.quote}
      </button>
      {(place || thread.done) && (
        <div style={{ display: "flex", gap: 4, flexWrap: "wrap" }}>
          {place && <Chip label={place} tone="warning" outlined />}
          {thread.done && <Chip label={t("comments:done")} tone="success" outlined icon="check_circle" />}
        </div>
      )}
      {thread.comments.map((c) => (
        <div key={c.id} data-testid="comment" style={{ display: "flex", flexDirection: "column", gap: 2 }}>
          <div style={{ display: "flex", alignItems: "baseline", gap: 6 }}>
            <strong style={{ font: "var(--md-sys-typescale-label-large)" }}>{authorName(t, c, taken)}</strong>
            <When at={c.at} />
            <span style={{ flex: 1 }} />
            {c.mine && writable && editing?.id !== c.id && (
              <>
                <IconButton size="small" icon="edit" label={t("comments:edit")} onClick={() => setEditing({ id: c.id, text: c.text })} />
                <IconButton
                  size="small"
                  icon="delete"
                  label={c.id === thread.id ? t("comments:remove_thread") : t("comments:remove")}
                  onClick={() => void onChange(() => [{ op: "remove", id: c.id }])}
                />
              </>
            )}
          </div>
          {editing?.id === c.id ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void saveEdit();
              }}
              style={{ display: "flex", flexDirection: "column", gap: 4 }}
            >
              <TextField
                label={t("comments:edit_label")}
                value={editing.text}
                onValue={(text) => setEditing({ id: c.id, text })}
                multiline
                rows={2}
                maxLength={MAX_COMMENT}
                autoFocus
                disabled={!writable}
              />
              <div style={{ display: "flex", justifyContent: "flex-end", gap: 4 }}>
                <Button onClick={() => setEditing(null)} disabled={!writable}>
                  {t("comments:cancel")}
                </Button>
                <Button type="submit" variant="tonal" disabled={!editing.text.trim() || !writable}>
                  {t("comments:save")}
                </Button>
              </div>
            </form>
          ) : (
            <p style={{ margin: 0, whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>{c.text}</p>
          )}
        </div>
      ))}
      {writable && (
        <div style={{ display: "flex", gap: 4, justifyContent: "flex-end" }}>
          {!replying && (
            <Button icon="reply" onClick={() => setReplying(true)}>
              {t("comments:reply")}
            </Button>
          )}
          <Button
            icon={thread.done ? "undo" : "check_circle"}
            onClick={() => void onChange(() => [{ op: "resolve", id: thread.id, done: !thread.done }])}
          >
            {thread.done ? t("comments:reopen") : t("comments:resolve")}
          </Button>
        </div>
      )}
      {/* Kept while a reply is being sent, its field locked, so nothing
          typed meanwhile is cleared with it. */}
      {replying && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void sendReply();
          }}
          style={{ display: "flex", flexDirection: "column", gap: 4 }}
        >
          <TextField
            label={t("comments:reply_label")}
            value={reply}
            onValue={setReply}
            multiline
            rows={2}
            maxLength={MAX_COMMENT}
            autoFocus
            disabled={!writable}
          />
          <div style={{ display: "flex", justifyContent: "flex-end", gap: 4 }}>
            <Button onClick={() => setReplying(false)} disabled={!writable}>
              {t("comments:cancel")}
            </Button>
            <Button type="submit" variant="tonal" disabled={!reply.trim() || !writable}>
              {t("comments:reply")}
            </Button>
          </div>
        </form>
      )}
    </article>
  );
}
