// A note's editor: CodeMirror on the left, the engine's rendering on the
// right. Every keystroke becomes a CRDT edit in Rust (through EditQueue);
// the preview re-renders shortly after typing pauses.
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Alert, Chip, Progress, Snackbar } from "../ui";
import {
  EditorState,
  Annotation,
  Compartment,
  Transaction,
} from "@codemirror/state";
import {
  EditorView,
  keymap,
  drawSelection,
  highlightActiveLine,
  placeholder,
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
import { changesToEdits, EditQueue, minimalChange } from "./edits";
import {
  dotSource,
  insertTemplate,
  slashSource,
  TEMPLATES,
  toggleWrap,
} from "./commands";
import { AssistantButton, PlaygroundButton, ShareButton, TranslateButton } from "../components/ShareButton";
import { ToolsDialog } from "../components/ToolsDialog";
import { madeText, NoteTasks } from "../components/NoteTasks";
import { todayIso } from "../lib/tasks";
import { placeBlock } from "./insert";
import { VoiceButtons } from "../components/VoiceButtons";
import { FunctionBar, type ViewMode } from "../components/FunctionBar";
import { FloatingMenu } from "../components/FloatingMenu";
import { Preview } from "../preview/Preview";
import type { CatalogEntry } from "../lib/catalog";
import type { Diagnostic, NoteSummary, Rendered } from "../lib/types";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { getLocale, useT, type I18n } from "../i18n";

/** Marks transactions that come from the store, so they are not sent back to it. */
const fromStore = Annotation.define<boolean>();

const RENDER_DELAY = 150;
const REMOTE_RETRY = 400;

export interface DocEditorProps {
  noteId: string;
  catalog: CatalogEntry[];
  onSummary: (n: NoteSummary) => void;
  initialMode?: ViewMode;
  /** Goes up when another device changed this note. */
  remoteVersion?: number;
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
  /** A button for the note's attachments, shown beside the share button. */
  attach?: ReactNode;
  /**
   * The task list's version (it goes up when sync or another tab changed
   * it). With it, the note's linked tasks show above the text and an
   * "Assistente" task list can become tasks; without it, neither.
   */
  tasksVersion?: number;
}

/** The extensions that make the editor read-only (or editable again), swapped in a compartment. */
const lockable = (ro: boolean) => [
  EditorState.readOnly.of(ro),
  EditorView.editable.of(!ro),
];

/** The editor's own phrases, swapped in place when the language changes. */
const editorPhrases = (t: I18n["t"]) => [
  EditorView.contentAttributes.of({ "aria-label": t("editor:text_label") }),
  placeholder(t("editor:placeholder")),
];

/** A note's editor: CodeMirror with the function bar, the engine's preview beside it and
 * the note's buttons. Each keystroke goes to Rust as an edit; another device's change
 * comes in when `remoteVersion` goes up. */
export function DocEditor({
  noteId,
  catalog,
  onSummary,
  initialMode = "split",
  remoteVersion = 0,
  readOnly = false,
  onShare,
  onVoiceSetup,
  onTranslate,
  onPlayground,
  onNoteMade,
  attach,
  tasksVersion,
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
  const summaryRef = useRef(onSummary);
  summaryRef.current = onSummary;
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
  const [engineDown, setEngineDown] = useState<string | null>(null);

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
    let queue: EditQueue | null = null;

    const reload = async () => {
      const content = await api.readNote(noteId);
      const view = viewRef.current;
      if (!view || cancelled) return;
      baseRef.current = content.version;
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: content.body },
        annotations: fromStore.of(true),
      });
    };

    api.readNote(noteId).then(
      (content) => {
        if (cancelled || !host.current) return;
        baseRef.current = content.version;
        queue = new EditQueue(
          async (edits) => {
            const r = await api.editNote(noteId, baseRef.current, edits);
            baseRef.current = r.version;
            summaryRef.current(r.note);
          },
          (e) => {
            setError(
              i18nRef.current.t("editor:save_failed", { error: errorText(e) }),
            );
            void reload();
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
            autocompletion({
              override: [
                slashSource(() => catalogRef.current),
                dotSource(() => catalogRef.current),
              ],
              icons: false,
              closeOnBlur: true,
            }),
            keymap.of([
              { key: "Mod-b", run: (v) => (toggleWrap(v, "**"), true) },
              { key: "Mod-i", run: (v) => (toggleWrap(v, "*"), true) },
              { key: "Mod-e", run: (v) => (toggleWrap(v, "`"), true) },
              { key: "Mod-Shift-x", run: (v) => (toggleWrap(v, "~~"), true) },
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
        setLoaded(true);
        view.focus();
      },
      (e) => !cancelled && setError(errorText(e)),
    );

    return () => {
      cancelled = true;
      window.clearTimeout(renderTimer.current);
      void queue?.flush();
      queueRef.current = null;
      viewRef.current?.destroy();
      viewRef.current = null;
    };
  }, [api, noteId, scheduleRender]);

  // Another device changed this note: once our own edits are stored, read
  // the merged text and apply only the difference, so the cursor and the
  // undo history of untouched text survive. If the user typed meanwhile,
  // try again a moment later.
  useEffect(() => {
    if (remoteVersion === 0) return;
    let cancelled = false;
    let timer: number | undefined;
    let tries = 0;
    const later = () => {
      // Give up after about a minute; the next remote change tries again.
      if (++tries < 150)
        timer = window.setTimeout(() => void attempt(), REMOTE_RETRY);
    };
    const attempt = async () => {
      if (cancelled) return;
      const view = viewRef.current;
      const queue = queueRef.current;
      // Still opening, typing, or composing an accented letter: wait.
      if (!view || !queue || !queue.idle || view.composing) {
        later();
        return;
      }
      const before = view.state.doc.toString();
      try {
        const content = await api.readNote(noteId);
        const now = viewRef.current;
        if (cancelled || !now) return;
        if (
          !queue.idle ||
          now.composing ||
          now.state.doc.toString() !== before
        ) {
          later();
          return;
        }
        baseRef.current = content.version;
        const change = minimalChange(before, content.body);
        if (change) {
          now.dispatch({
            changes: {
              from: change.from,
              to: change.to,
              insert: change.insert,
            },
            annotations: [
              fromStore.of(true),
              Transaction.addToHistory.of(false),
            ],
          });
        }
      } catch (e) {
        if (!cancelled) setError(errorText(e));
      }
    };
    void attempt();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [api, noteId, remoteVersion]);

  useEffect(() => {
    viewRef.current?.dispatch({
      effects: lock.current.reconfigure(lockable(readOnly)),
    });
  }, [readOnly, loaded]);

  useEffect(() => {
    viewRef.current?.dispatch({
      effects: phrases.current.reconfigure(editorPhrases(t)),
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
  const insertDraft = useCallback((text: string) => {
    const view = viewRef.current;
    if (!view) return;
    const { from, insert } = placeBlock(view.state.doc.toString(), view.state.selection.main.head, text);
    view.dispatch({
      changes: { from, insert },
      selection: { anchor: from + insert.trimEnd().length },
      scrollIntoView: true,
      userEvent: "input.assistant",
    });
    view.focus();
  }, []);

  /**
   * Runs `then` once what was just typed has reached the store, so a tool
   * reads the note as it is on the screen. If another note was opened, or
   * the editor closed, meanwhile, the click is dropped: it was for the note
   * that went.
   */
  const afterFlush = (then: () => void) => {
    const queue = queueRef.current;
    if (!queue) return then();
    void queue.flush().then(() => {
      if (queueRef.current === queue) then();
    });
  };

  // Tasks made here (from an "Assistente" list) bump the panel's version,
  // so it reads the list again without waiting for sync.
  const [tasksMade, setTasksMade] = useState(0);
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
    <div style={{ height: "100%", display: "flex", flexDirection: "column", minWidth: 0 }}>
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
              <TranslateButton onClick={() => afterFlush(onTranslate)} />
            )}
            {onNoteMade && (
              <AssistantButton onClick={() => afterFlush(() => setAssisting(true))} />
            )}
            {onPlayground && <PlaygroundButton onClick={() => afterFlush(onPlayground)} />}
            {attach}
            {onShare && <ShareButton onClick={onShare} />}
          </>
        }
        readOnly={readOnly}
      />
      {/* Only once the text is in: before that the boxes would read as none. */}
      {tasksVersion !== undefined && loaded && (
        <NoteTasks noteId={noteId} version={tasksVersion + tasksMade} readText={readText} flush={afterFlush} />
      )}
      <div style={{ flex: 1, display: "flex", minHeight: 0, position: "relative" }}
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
            />
          </div>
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
      {onNoteMade && (
        <ToolsDialog
          noteId={assisting ? noteId : null}
          canInsert={!readOnly}
          onClose={() => setAssisting(false)}
          onInsert={(text) => {
            setAssisting(false);
            insertDraft(text);
            setNotice(t("tools:inserted"));
          }}
          onNoteMade={(made) => {
            setAssisting(false);
            onNoteMade(made);
          }}
          onTasks={tasksVersion === undefined ? undefined : draftToTasks}
        />
      )}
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
