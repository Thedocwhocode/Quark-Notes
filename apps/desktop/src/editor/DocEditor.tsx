// A note's editor: CodeMirror on the left, the engine's rendering on the
// right. Every keystroke becomes a CRDT edit in Rust (through EditQueue);
// the preview re-renders shortly after typing pauses.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Box, Snackbar } from "@mui/material";
import { Chip, Progress } from "../ui";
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
import { ShareButton } from "../components/ShareButton";
import { VoiceButtons } from "../components/VoiceButtons";
import { FunctionBar, type ViewMode } from "../components/FunctionBar";
import { FloatingMenu } from "../components/FloatingMenu";
import { Preview } from "../preview/Preview";
import type { CatalogEntry } from "../lib/catalog";
import type { Diagnostic, NoteSummary, Rendered } from "../lib/types";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";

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
}

const lockable = (ro: boolean) => [
  EditorState.readOnly.of(ro),
  EditorView.editable.of(!ro),
];

export function DocEditor({
  noteId,
  catalog,
  onSummary,
  initialMode = "split",
  remoteVersion = 0,
  readOnly = false,
  onShare,
  onVoiceSetup,
}: DocEditorProps) {
  const api = useApi();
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
              `Não consegui salvar a última alteração (${errorText(e)}). A nota foi recarregada.`,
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
            EditorView.contentAttributes.of({ "aria-label": "Texto da nota" }),
            history(),
            drawSelection(),
            highlightActiveLine(),
            highlightSelectionMatches(),
            closeBrackets(),
            indentUnit.of("    "),
            placeholder(
              "Comece a escrever… digite / para inserir qualquer função",
            ),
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

  const jump = useCallback((pos: number) => {
    const view = viewRef.current;
    if (!view) return;
    const p = Math.min(pos, view.state.doc.length);
    view.dispatch({ selection: { anchor: p }, scrollIntoView: true });
    view.focus();
  }, []);

  const diagnostics: Diagnostic[] = rendered?.diagnostics ?? [];
  const showEditor = mode !== "preview";
  const showPreview = mode !== "edit";

  return (
    <Box
      sx={{
        height: "100%",
        display: "flex",
        flexDirection: "column",
        minWidth: 0,
      }}
    >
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
            {onShare && <ShareButton onClick={onShare} />}
          </>
        }
        readOnly={readOnly}
      />
      <Box
        ref={area}
        sx={{ flex: 1, display: "flex", minHeight: 0, position: "relative" }}
      >
        {!loaded && (
          <Box
            sx={{
              position: "absolute",
              inset: 0,
              display: "grid",
              placeItems: "center",
            }}
          >
            <Progress kind="circular" size={24} aria-label="Carregando a nota" />
          </Box>
        )}
        <Box
          ref={host}
          data-testid="editor"
          sx={{
            flex: 1,
            minWidth: 0,
            display: showEditor ? "block" : "none",
            overflow: "hidden",
            "& .cm-editor": { height: "100%" },
          }}
        />
        {showPreview && (
          <Box
            sx={{
              flex: 1,
              minWidth: 0,
              borderLeft: showEditor ? 1 : 0,
              borderColor: "divider",
              bgcolor: "background.default",
            }}
          >
            <Preview
              rendered={rendered}
              source={source}
              onJump={jump}
              cursor={showEditor ? cursor : undefined}
            />
          </Box>
        )}
        {bubble && viewRef.current && showEditor && (
          <FloatingMenu
            view={viewRef.current}
            top={bubble.top}
            left={bubble.left}
            catalog={catalog}
          />
        )}
      </Box>
      {(diagnostics.length > 0 || engineDown) && (
        <Box
          sx={{
            display: "flex",
            gap: 1,
            px: 2,
            py: 0.75,
            borderTop: 1,
            borderColor: "divider",
            overflowX: "auto",
          }}
        >
          {engineDown && (
            <Chip tone="error" outlined label={`Visualização indisponível: ${engineDown}`} />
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
        </Box>
      )}
      <Snackbar
        open={!!error}
        autoHideDuration={6000}
        onClose={() => setError(null)}
      >
        <Alert severity="error" onClose={() => setError(null)} variant="filled">
          {error}
        </Alert>
      </Snackbar>
    </Box>
  );
}
