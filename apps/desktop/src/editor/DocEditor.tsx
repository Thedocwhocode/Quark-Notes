// A note's editor: CodeMirror on the left, the engine's rendering on the
// right. Every keystroke becomes a CRDT edit in Rust (through EditQueue);
// the preview re-renders shortly after typing pauses.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Alert, Chip, Progress, Snackbar } from "../ui";
import { EditorState, Compartment } from "@codemirror/state";
import {
  EditorView,
  keymap,
  drawSelection,
  highlightActiveLine,
} from "@codemirror/view";
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
} from "@codemirror/commands";
import {
  autocompletion,
  closeBrackets,
  completionKeymap,
} from "@codemirror/autocomplete";
import { searchKeymap, highlightSelectionMatches } from "@codemirror/search";
import { indentUnit } from "@codemirror/language";
import { quarkdown, editorTheme } from "./quarkdown";
import { closeStaleFind, findLook, findWords } from "./find";
import { changesToEdits, type EditQueue } from "./edits";
import { fromStore, lockable, phrases, textQueue, useRemoteText, useTextRecovery, type NoteTextQueue } from "./syncedText";
import {
  dotSource,
  insertTemplate,
  slashSource,
  TEMPLATES,
  toggleWrap,
} from "./commands";
import {
  AssistantButton,
  CiteCheckButton,
  CommentsButton,
  PlaygroundButton,
  ShareButton,
  TranslateButton,
} from "../components/ShareButton";
import { CiteCheckDialog } from "../components/CiteCheckDialog";
import { ToolsDialog } from "../components/ToolsDialog";
import { madeText, NoteTasks } from "../components/NoteTasks";
import { NoteBacklinks } from "../components/NoteBacklinks";
import { NoteGraph } from "../graph/NoteGraph";
import { todayIso } from "../lib/tasks";
import { placeBlock } from "./insert";
import { VoiceButtons } from "../components/VoiceButtons";
import { FunctionBar, type ViewMode } from "../components/FunctionBar";
import { FloatingMenu } from "../components/FloatingMenu";
import { Preview } from "../preview/Preview";
import type { CatalogEntry } from "../lib/catalog";
import type { Diagnostic, Folder, NoteSummary, Rendered } from "../lib/types";
import { useApi } from "../lib/context";
import { noteSaves } from "../lib/noteSaves";
import { isTyping } from "../lib/typing";
import { ReloadNotice } from "../components/ReloadNotice";
import { errorText } from "../lib/api";
import { citeIdSource, citeRange, type CiteAsk } from "./citeById";
import { CiteIdDialog } from "./CiteIdDialog";
import { forgetLinkTitles, linkText, linkTitleCache, noteLinkSource, noteLinks, redrawLinks } from "./noteLinks";
import { CommentsPanel } from "../comments/CommentsPanel";
import { commentMarks } from "../comments/marks";
import { getLocale, useT, type I18n } from "../i18n";

/** The folders of a note shown without the vault's list (its graph then
 * colors every folder from the palette). */
const NO_FOLDERS: readonly Folder[] = [];

const RENDER_DELAY = 150;

export interface DocEditorProps {
  noteId: string;
  catalog: CatalogEntry[];
  onSummary: (n: NoteSummary) => void;
  initialMode?: ViewMode;
  /** Goes up when another device changed this note. */
  remoteVersion?: number;
  /** Goes up when another device changed any note, or a note was
   * trashed, restored or purged here: the references at the foot of the
   * note are read again then, as other notes may now link to it or name it. */
  vaultVersion?: number;
  /** The vault's folders, for the colors of the note's graph. */
  folders?: readonly Folder[];
  /** A shared note you may only read (reader role, or access removed). */
  readOnly?: boolean;
  /** Opens the share dialog; no button without it. */
  onShare?: () => void;
  /** Opens the "Voz" dialog; no voice buttons without it. */
  onVoiceSetup?: () => void;
  /** Opens "Traduzir nota"; no button without it. */
  onTranslate?: () => void;
  /** Opens "O que o servidor vê"; no button without it. */
  onPlayground?: () => void;
  /**
   * A new note was made from an "Assistente" draft. No assistant button
   * without it.
   */
  onNoteMade?: (made: NoteSummary) => void;
  /**
   * Citing by `@doi:`/`@pmid:` made a new reference note, or a `[[` link
   * made a new note for its title: the notes list should show it, while
   * this note stays open.
   */
  onReferenceMade?: () => void;
  /** A button for the note's attachments, shown beside the share button. */
  attach?: ReactNode;
  /**
   * The task list's version (it goes up when sync or another tab changed
   * it). With it, the note's linked tasks show above the text and an
   * "Assistente" task list can become tasks; without it, neither.
   */
  tasksVersion?: number;
  /**
   * Opens another note by its id. With it, the toolbar has "Conferir
   * referências", whose results open the cited references' notes, a
   * `[[` link's title opens the note it points to (the workspace asks
   * where that note is when the link is opened, in the trash or not), and
   * the foot of the note lists the notes that link to it or name it.
   */
  onOpenNote?: (id: string) => void;
}

/** The editor's own phrases, swapped in place when the language changes. */
const editorPhrases = (t: I18n["t"]) => [phrases(t("editor:text_label"), t("editor:placeholder")), findWords(t)];

/** A note's editor: CodeMirror with the function bar, the engine's preview beside it and
 * the note's buttons. Each keystroke goes to Rust as an edit; another device's change
 * comes in when `remoteVersion` goes up. */
export function DocEditor({
  noteId,
  catalog,
  onSummary,
  initialMode = "split",
  remoteVersion = 0,
  vaultVersion = 0,
  folders = NO_FOLDERS,
  readOnly = false,
  onShare,
  onVoiceSetup,
  onTranslate,
  onPlayground,
  onNoteMade,
  onReferenceMade,
  attach,
  tasksVersion,
  onOpenNote,
}: DocEditorProps) {
  const api = useApi();
  const i18n = useT();
  const { t } = i18n;
  // The editor is built once per note; it reads the current language here.
  const i18nRef = useRef(i18n);
  i18nRef.current = i18n;
  const host = useRef<HTMLDivElement>(null);
  const area = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const queueRef = useRef<EditQueue | null>(null);
  // The version of the text the editor shows; every edit is sent with it,
  // so changes from other devices merged meanwhile never shift it.
  const baseRef = useRef("");
  const catalogRef = useRef(catalog);
  catalogRef.current = catalog;
  // The editor is built once per note; these read the current callbacks.
  const openRef = useRef(onOpenNote);
  openRef.current = onOpenNote;
  const madeRef = useRef(onReferenceMade);
  madeRef.current = onReferenceMade;
  // The titles of the notes this one links to, read once for the editor
  // and the preview both, and forgotten when the note is read again. The
  // editor is mounted once per note (keyed by its id), so each note starts
  // with an empty cache.
  const linkTitles = useMemo(() => linkTitleCache((ids) => api.noteLinkTitles(ids)), [api]);
  // This note's title as last saved: the references panel looks for
  // mentions of it, so it reads them again when the title changes.
  const [title, setTitle] = useState<string | null>(null);
  // Goes up with each save of this note, so its graph shows a link just typed.
  const [saves, setSaves] = useState(0);
  const summaryRef = useRef(onSummary);
  summaryRef.current = (note: NoteSummary) => {
    setTitle(note.title);
    setSaves((n) => n + 1);
    onSummary(note);
  };
  const lock = useRef(new Compartment());
  const phrases = useRef(new Compartment());
  const readOnlyRef = useRef(readOnly);
  readOnlyRef.current = readOnly;
  // Stable, so children that subscribe to events with it do not resubscribe
  // (and miss events) on every keystroke.
  const getView = useCallback(() => viewRef.current, []);

  const [loaded, setLoaded] = useState(false);
  const [mode, setMode] = useState<ViewMode>(initialMode);
  const [source, setSource] = useState("");
  const [rendered, setRendered] = useState<Rendered | null>(null);
  const [cursor, setCursor] = useState(0);
  const [bubble, setBubble] = useState<{ top: number; left: number } | null>(
    null,
  );
  const [error, setError] = useState<string | null>(null);
  const [assisting, setAssisting] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  // An `@doi:`/`@pmid:` lookup waiting on the person's yes (CiteIdDialog).
  const [citeAsk, setCiteAsk] = useState<CiteAsk | null>(null);
  const [engineDown, setEngineDown] = useState<string | null>(null);
  // The comments panel is open; `commentAsk` goes up with each press of
  // "Comentários" (or Ctrl+Alt+M), which comments on the selected words.
  const [commenting, setCommenting] = useState(false);
  const [commentAsk, setCommentAsk] = useState(0);
  const comment = useCallback(() => {
    setCommenting(true);
    setCommentAsk((n) => n + 1);
  }, []);
  const commentRef = useRef(comment);
  commentRef.current = comment;
  // How many times the editor's text was replaced by the vault's: by
  // another device's change, by the stored text shown again after a
  // refused save, or by a comment written after its panel closed. The
  // comments panel reads again on each, so its highlights are placed in
  // the text now shown.
  const [textRead, setTextRead] = useState(0);
  const textWasRead = useCallback(() => setTextRead((n) => n + 1), []);
  // How many suggestions accepted here changed the text: the editor reads
  // the note again on each, as it does for another device's change.
  const [accepted, setAccepted] = useState(0);
  const textChanged = useCallback(() => setAccepted((n) => n + 1), []);
  // A refused edit locks the editor until the note is read again.
  const recovery = useTextRecovery(
    () => api.readNote(noteId),
    viewRef,
    baseRef,
    lock,
    (e) => setError(errorText(e)),
    textWasRead,
  );
  const recoverRef = useRef(recovery.recover);
  recoverRef.current = recovery.recover;

  // Render with a short delay; a newer request makes older answers irrelevant.
  const renderSeq = useRef(0);
  const renderTimer = useRef<number | undefined>(undefined);
  const scheduleRender = useCallback(
    (text: string) => {
      window.clearTimeout(renderTimer.current);
      renderTimer.current = window.setTimeout(() => {
        const seq = ++renderSeq.current;
        api.render(text).then(
          (r) => {
            if (seq !== renderSeq.current) return;
            setRendered(r);
            setEngineDown(null);
          },
          (e) => {
            if (seq === renderSeq.current) setEngineDown(errorText(e));
          },
        );
      }, RENDER_DELAY);
    },
    [api],
  );

  useEffect(() => {
    let cancelled = false;
    let queue: NoteTextQueue | null = null;

    // A queue an earlier editor of this note left saving lands first, so
    // the text read here already holds what was typed there.
    noteSaves
      .settle(noteId)
      .then(() => api.readNote(noteId))
      .then(
      (content) => {
        if (cancelled || !host.current) return;
        baseRef.current = content.version;
        queue = textQueue(
          noteId,
          (base, edits) => api.editNote(noteId, base, edits),
          baseRef,
          (note) => summaryRef.current(note),
          (e) => {
            setError(
              i18nRef.current.t("editor:save_failed", { error: errorText(e) }),
            );
            if (!cancelled) recoverRef.current();
          },
        );
        const q = queue;
        queueRef.current = queue;
        const state = EditorState.create({
          doc: content.body,
          extensions: [
            lock.current.of(lockable(readOnlyRef.current)),
            phrases.current.of(editorPhrases(i18nRef.current.t)),
            history(),
            drawSelection(),
            highlightActiveLine(),
            highlightSelectionMatches(),
            closeBrackets(),
            indentUnit.of("    "),
            citeRange,
            commentMarks,
            noteLinks({
              titles: linkTitles,
              open: (id) => openRef.current?.(id),
              t: (key, vars) => i18nRef.current.t(key, vars),
            }),
            autocompletion({
              override: [
                slashSource(() => catalogRef.current),
                dotSource(() => catalogRef.current),
                citeIdSource({
                  find: (kind, id) => api.referenceFindId(kind, id),
                  ask: setCiteAsk,
                  t: (key, vars) => i18nRef.current.t(key, vars),
                }),
                noteLinkSource({
                  search: (query) => api.search(query).then((hits) => hits.map((h) => h.note)),
                  titled: (title) => api.noteTitled(title, noteId),
                  create: (title) => api.createLinkedNote(noteId, title),
                  titles: linkTitles,
                  self: noteId,
                  made: () => madeRef.current?.(),
                  failed: (e) =>
                    setError(i18nRef.current.t("editor:link_failed", { error: errorText(e) })),
                  t: (key, vars) => i18nRef.current.t(key, vars),
                }),
              ],
              icons: false,
              closeOnBlur: true,
            }),
            keymap.of([
              { key: "Mod-b", run: (v) => (toggleWrap(v, "**"), true) },
              { key: "Mod-i", run: (v) => (toggleWrap(v, "*"), true) },
              { key: "Mod-e", run: (v) => (toggleWrap(v, "`"), true) },
              { key: "Mod-Shift-x", run: (v) => (toggleWrap(v, "~~"), true) },
              { key: "Mod-Alt-m", run: () => (commentRef.current(), true) },
              {
                key: "Mod-k",
                run: (v) => (insertTemplate(v, TEMPLATES.link), true),
              },
              ...completionKeymap,
              ...searchKeymap,
              ...historyKeymap,
              indentWithTab,
              ...defaultKeymap,
            ]),
            quarkdown(),
            editorTheme,
            findLook,
            EditorView.updateListener.of((u) => {
              if (u.docChanged) {
                const text = u.state.doc.toString();
                setSource(text);
                scheduleRender(text);
                if (!u.transactions.some((t) => t.annotation(fromStore)))
                  q.push(changesToEdits(u.changes));
              }
              if (u.selectionSet || u.docChanged || u.focusChanged) {
                const sel = u.state.selection.main;
                setCursor(sel.head);
                const box = area.current?.getBoundingClientRect();
                const coords =
                  !sel.empty && u.view.hasFocus
                    ? u.view.coordsAtPos(sel.from)
                    : null;
                const end =
                  !sel.empty && u.view.hasFocus
                    ? u.view.coordsAtPos(sel.to)
                    : null;
                if (coords && end && box) {
                  const sameLine = Math.abs(coords.top - end.top) < 4;
                  const left = sameLine
                    ? (coords.left + end.left) / 2
                    : coords.left + 80;
                  setBubble({
                    top: coords.top - box.top - 8,
                    left: Math.max(150, left - box.left),
                  });
                } else {
                  setBubble(null);
                }
              }
            }),
          ],
        });
        const view = new EditorView({ state, parent: host.current });
        viewRef.current = view;
        setSource(content.body);
        scheduleRender(content.body);
        setTitle(content.note.title);
        setLoaded(true);
        // A note also opens beside a search being typed, whose next letters
        // would land in the text if the cursor were taken from it.
        if (!isTyping()) view.focus();
      },
      (e) => !cancelled && setError(errorText(e)),
    );

    return () => {
      cancelled = true;
      window.clearTimeout(renderTimer.current);
      // What was typed last still goes out, and a reopened note waits for it.
      queue?.release();
      queueRef.current = null;
      viewRef.current?.destroy();
      viewRef.current = null;
      // A lookup asked about this note's text is not asked about the next one.
      setCiteAsk(null);
    };
  }, [api, noteId, scheduleRender, linkTitles]);

  // Another device changed this note: bring in only the difference. A
  // failed read's error goes once a later read works, unless another
  // message took its place meanwhile.
  const syncFailure = useRef<string | null>(null);
  const remote = useRemoteText(
    remoteVersion + accepted,
    // The note's summary may have changed with the text (an accepted
    // suggestion in its title): the list takes it from the read.
    () =>
      api.readNote(noteId).then((content) => {
        summaryRef.current(content.note);
        return content;
      }),
    viewRef,
    queueRef,
    baseRef,
    (e) => {
      const text = errorText(e);
      syncFailure.current = text;
      setError(text);
    },
    noteId,
    () => {
      const text = syncFailure.current;
      syncFailure.current = null;
      if (text !== null) setError((shown) => (shown === text ? null : shown));
      textWasRead();
    },
  );

  // Linked notes can be renamed elsewhere (synced from another device, or
  // in another window): their titles are read again each time this note's
  // text is, and when the window comes back to the front. `linkRound`
  // tells the preview to show them again too.
  const [linkRound, setLinkRound] = useState(0);
  const forgetTitles = useCallback(() => {
    viewRef.current?.dispatch({ effects: forgetLinkTitles.of(null) });
    setLinkRound((n) => n + 1);
  }, []);
  useEffect(() => {
    if (textRead) forgetTitles();
  }, [textRead, forgetTitles]);
  useEffect(() => {
    window.addEventListener("focus", forgetTitles);
    return () => window.removeEventListener("focus", forgetTitles);
  }, [forgetTitles]);

  const locked = readOnly || recovery.locked;
  useEffect(() => {
    viewRef.current?.dispatch({
      effects: lock.current.reconfigure(lockable(locked)),
    });
  }, [locked, loaded]);

  useEffect(() => {
    closeStaleFind(viewRef.current);
    viewRef.current?.dispatch({
      // The links' words for a missing or untitled note change with the language too.
      effects: [phrases.current.reconfigure(editorPhrases(t)), redrawLinks.of(null)],
    });
  }, [t, loaded]);

  const jump = useCallback((pos: number) => {
    const view = viewRef.current;
    if (!view) return;
    const p = Math.min(pos, view.state.doc.length);
    view.dispatch({ selection: { anchor: p }, scrollIntoView: true });
    view.focus();
  }, []);

  // An "Assistente" draft goes in as one edit of the editor's own, after
  // the cursor's line and outside any code block: it reaches the store like
  // typing does, and one Ctrl+Z takes it out again.
  /** Puts `text` in a paragraph of its own at the cursor; `userEvent`
   * says where it came from (the assistant's draft, or an accepted link
   * suggestion). False when no editor is open to take it, or the editor
   * is locked right now (read only, or being read again after the store
   * refused an edit): its own read-only state is asked at the moment of
   * the press, not a value a caller saw earlier. */
  const insertDraft = useCallback((text: string, userEvent = "input.assistant"): boolean => {
    const view = viewRef.current;
    if (!view || view.state.readOnly) return false;
    const { from, insert } = placeBlock(view.state.doc.toString(), view.state.selection.main.head, text);
    view.dispatch({
      changes: { from, insert },
      selection: { anchor: from + insert.trimEnd().length },
      scrollIntoView: true,
      userEvent,
    });
    view.focus();
    return true;
  }, []);
  /** A suggested note accepted at the foot of the note (phase 18,
   * deliverable 5): its link goes in at the cursor, as if typed, so it is
   * saved, synced and indexed like any other link. */
  const insertLink = useCallback((id: string) => insertDraft(linkText(id), "input.link"), [insertDraft]);

  /**
   * Runs `then` once what was just typed has reached the store, so a tool
   * reads the note as it is on the screen. If another note was opened, or
   * the editor closed, meanwhile, the click is dropped: it was for the note
   * that went. `then` is told whether the screen's text is the stored one:
   * not when the store refused what was typed and the note is still being
   * read again, so a step that reads offsets on the screen stops there.
   */
  const recovering = recovery.recovering;
  const afterFlush = useCallback(
    (then: (ok: boolean) => void) => {
      const queue = queueRef.current;
      if (!queue) return then(!recovering());
      void queue.flush().then((ok) => {
        if (queueRef.current === queue) then(ok && !recovering());
      });
    },
    [recovering],
  );

  // "Comentários" on the toolbar: comments on the selected words, or, with
  // the panel open and nothing selected, closes it.
  const toggleComments = () => {
    const sel = viewRef.current?.state.selection.main;
    if (commenting && (!sel || sel.empty)) setCommenting(false);
    else comment();
  };

  // Tasks made here (from an "Assistente" list) bump the panel's version,
  // so it reads the list again without waiting for sync.
  const [tasksMade, setTasksMade] = useState(0);
  // "Conferir referências" is open.
  const [checking, setChecking] = useState(false);
  const readText = useCallback(() => viewRef.current?.state.doc.toString() ?? "", []);
  // The dialog closes only once the tasks were made; a failure stays in it with the
  // draft, for another try.
  const draftToTasks = async (text: string) => {
    const made = await api.tasksFromNote(noteId, text, todayIso(), getLocale());
    // Nothing new made (no open box, or every box already a task): say why
    // in the dialog and keep the draft there, as for a failed call.
    if (made.added.length === 0) throw new Error(madeText(t, made));
    setAssisting(false);
    setTasksMade((n) => n + 1);
    setNotice(madeText(t, made));
  };

  const diagnostics: Diagnostic[] = rendered?.diagnostics ?? [];
  const showEditor = mode !== "preview";
  const showPreview = mode !== "edit";

  return (
    // Gives way to the panels around it, but never below what its own parts
    // need, the text's 240px among them; then the column scrolls.
    <div style={{ height: "100%", minHeight: "min-content", display: "flex", flexDirection: "column", minWidth: 0 }}>
      <FunctionBar
        catalog={catalog}
        getView={getView}
        mode={mode}
        onMode={setMode}
        trailing={
          <>
            {onVoiceSetup && (
              <VoiceButtons
                getView={getView}
                disabled={readOnly || mode === "preview"}
                onSetup={onVoiceSetup}
              />
            )}
            {onTranslate && (
              <TranslateButton onClick={() => afterFlush(() => onTranslate())} />
            )}
            {onNoteMade && (
              <AssistantButton onClick={() => afterFlush(() => setAssisting(true))} />
            )}
            {onOpenNote && <CiteCheckButton disabled={!loaded} onClick={() => setChecking(true)} />}
            <CommentsButton selected={commenting} onClick={toggleComments} />
            {onPlayground && <PlaygroundButton onClick={() => afterFlush(() => onPlayground())} />}
            {attach}
            {onShare && <ShareButton onClick={onShare} />}
          </>
        }
        readOnly={readOnly}
      />
      {recovery.stuck && <ReloadNotice onRetry={recovery.recover} />}
      {/* The newest read failed (another device's change, or a suggestion
          accepted here): the text shown may be older than the vault's. */}
      {remote.behind && !recovery.stuck && <ReloadNotice stale onRetry={remote.retry} />}
      {/* Only once the text is in: before that the boxes would read as none. */}
      {tasksVersion !== undefined && loaded && (
        <NoteTasks noteId={noteId} version={tasksVersion + tasksMade} readText={readText} flush={afterFlush} />
      )}
      {/* From 0px, not from the text's length: a long note scrolls in here. */}
      <div style={{ flex: "1 1 0px", display: "flex", minHeight: 240, position: "relative" }}
        ref={area}>
        {!loaded && (
          <div style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center" }}>
            <Progress kind="circular" size={24} aria-label={t("editor:loading")} />
          </div>
        )}
        <div
          ref={host}
          data-testid="editor"
          className="qn-editor-host"
          style={{ flex: 1, minWidth: 0, display: showEditor ? "block" : "none", overflow: "hidden" }}
        />
        {showPreview && (
          <div style={{ flex: 1, minWidth: 0, borderLeft: showEditor ? "1px solid var(--md-sys-color-outline-variant)" : "none", background: "var(--md-sys-color-surface)" }}>
            <Preview
              rendered={rendered}
              source={source}
              onJump={jump}
              cursor={showEditor ? cursor : undefined}
              links={{
                titles: linkTitles,
                missing: t("editor:link_missing"),
                untitled: t("editor:link_untitled"),
                open: onOpenNote,
                round: linkRound,
              }}
            />
          </div>
        )}
        {commenting && loaded && (
          <CommentsPanel
            key={noteId}
            noteId={noteId}
            textRead={textRead}
            readOnly={locked}
            getView={getView}
            base={baseRef}
            flush={afterFlush}
            ask={commentAsk}
            onWritten={textWasRead}
            onTextChanged={textChanged}
            onClose={() => setCommenting(false)}
            onError={setError}
          />
        )}
        {bubble && viewRef.current && showEditor && (
          <FloatingMenu
            view={viewRef.current}
            top={bubble.top}
            left={bubble.left}
            catalog={catalog}
          />
        )}
      </div>
      {(diagnostics.length > 0 || engineDown) && (
        <div style={{ display: "flex", gap: 8, paddingLeft: 16, paddingRight: 16, paddingTop: 6, paddingBottom: 6, borderTop: "1px solid var(--md-sys-color-outline-variant)", overflowX: "auto" }}>
          {engineDown && (
            <Chip tone="error" outlined label={t("editor:preview_down", { error: engineDown })} />
          )}
          {diagnostics.map((d, i) => (
            <Chip
              key={i}
              tone={d.severity === "error" ? "error" : "warning"}
              outlined
              label={d.message}
              onClick={() => jump(d.start)}
            />
          ))}
        </div>
      )}
      {/* The notes that link here or name this note, at its foot; only once
          the text is in, so a note still opening asks nothing yet. */}
      {/* Each panel's key names it too: two siblings keyed by the note's id
          alone made React copy the panel on later updates. */}
      {onOpenNote && loaded && (
        <NoteBacklinks
          key={`backlinks-${noteId}`}
          noteId={noteId}
          version={remoteVersion + vaultVersion + saves}
          title={title ?? ""}
          onOpenNote={onOpenNote}
          onLink={readOnly ? undefined : insertLink}
          readText={readText}
        />
      )}
      {onOpenNote && loaded && (
        <NoteGraph key={`graph-${noteId}`} noteId={noteId} version={remoteVersion + vaultVersion + saves} folders={folders} onOpenNote={onOpenNote} />
      )}
      {onNoteMade && (
        <ToolsDialog
          noteId={assisting ? noteId : null}
          canInsert={!readOnly}
          onClose={() => setAssisting(false)}
          onInsert={(text) => {
            // Locked meanwhile: the dialog stays, with its draft, so it
            // can still become a new note.
            if (!insertDraft(text)) return;
            setAssisting(false);
            setNotice(t("tools:inserted"));
          }}
          onNoteMade={(made) => {
            setAssisting(false);
            onNoteMade(made);
          }}
          onTasks={tasksVersion === undefined ? undefined : draftToTasks}
        />
      )}
      {onOpenNote && (
        <CiteCheckDialog
          open={checking}
          onClose={() => setChecking(false)}
          readText={readText}
          onOpenNote={onOpenNote}
        />
      )}
      <CiteIdDialog
        ask={citeAsk}
        api={api}
        getView={getView}
        onClose={() => setCiteAsk(null)}
        onCited={(message, cited) => {
          setNotice(message);
          if (cited.added) onReferenceMade?.();
        }}
      />
      <Snackbar open={!!notice} autoHideDuration={6000} onClose={() => setNotice(null)}>
        <Alert severity="success" onClose={() => setNotice(null)} variant="filled">
          {notice}
        </Alert>
      </Snackbar>
      <Snackbar
        open={!!error}
        autoHideDuration={6000}
        onClose={() => setError(null)}
      >
        <Alert severity="error" onClose={() => setError(null)} variant="filled">
          {error}
        </Alert>
      </Snackbar>
    </div>
  );
}
