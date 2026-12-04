// The infinite whiteboard. Drawing, hit testing, selection and undo all run
// in Rust (crates/qn-canvas, compiled to WebAssembly); this component only
// forwards input, overlays a text box while typing, shows the toolbars and
// stores what changed in the encrypted vault.
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { Alert, Button, Divider, Icon, IconButton, Progress, Snackbar, Tooltip, useDark } from "../ui";
import { useApi } from "../lib/context";
import { useT } from "../i18n";
import { PlaygroundButton, ShareButton } from "../components/ShareButton";
import { errorText } from "../lib/api";
import type { NoteSummary } from "../lib/types";
import { Persister } from "./persist";
import { StylePanel } from "./StylePanel";
import { DiagramDialog, type InsertResult } from "./DiagramDialog";
import { ArrangeDialog, type ListedShape, type ListedUnit } from "./ArrangeDialog";
import {
  loadCanvasModule,
  randomSeed,
  type CanvasApp,
  type CanvasChange,
  type CanvasState,
  type CanvasStyle,
  type TextEditInfo,
  type Tool,
} from "./wasm";

const diamond = <Icon name="crop_square" size={20} style={{ transform: "rotate(45deg) scale(0.85)" }} />;

/** The tools, with the translation key of their names and their shortcut keys. */
const TOOLS: { tool: Tool; name: string; keys: string[]; icon: ReactNode }[] = [
  { tool: "hand", name: "hand", keys: ["H"], icon: <Icon name="pan_tool" size={20} /> },
  { tool: "select", name: "select", keys: ["V", "1"], icon: <Icon name="near_me" size={20} style={{ transform: "scaleX(-1)" }} /> },
  { tool: "rectangle", name: "rectangle", keys: ["R", "2"], icon: <Icon name="crop_square" size={20} /> },
  { tool: "diamond", name: "diamond", keys: ["D", "3"], icon: diamond },
  { tool: "ellipse", name: "ellipse", keys: ["O", "4"], icon: <Icon name="radio_button_unchecked" size={20} /> },
  { tool: "arrow", name: "arrow", keys: ["A", "5"], icon: <Icon name="east" size={20} /> },
  { tool: "line", name: "line", keys: ["L", "6"], icon: <Icon name="horizontal_rule" size={20} /> },
  { tool: "freedraw", name: "freedraw", keys: ["P", "7"], icon: <Icon name="gesture" size={20} /> },
  { tool: "text", name: "text", keys: ["T", "8"], icon: <Icon name="text_fields" size={20} /> },
  { tool: "eraser", name: "eraser", keys: ["E", "0"], icon: <Icon name="ink_eraser" size={20} /> },
];

const DARK_FILTER = "invert(93%) hue-rotate(180deg)";

/** Whether keys typed at `t` go into a text field, so the board's shortcuts leave them alone. */
function inEditable(t: EventTarget | null) {
  return t instanceof HTMLElement && (t.isContentEditable || t.tagName === "INPUT" || t.tagName === "TEXTAREA");
}

/** Runs one change the canvas's reader checks first: how many things it put
 * on the board, or the reader's complaint, which comes back as JSON. */
function readerOutcome(change: () => number): InsertResult {
  try {
    return { ok: true, count: change() };
  } catch (e) {
    try {
      const p = JSON.parse(String(e)) as { code?: string; line?: number | null };
      return { ok: false, code: p.code ?? "", line: p.line ?? null };
    } catch {
      return { ok: false, code: "", line: null };
    }
  }
}

const REMOTE_RETRY = 400;

/** The whiteboard of canvas note `noteId`: draws with the Rust canvas module, shows the
 * tools, style panel and dialogs, and stores what changed in the vault. Another device's
 * change comes in when `remoteVersion` goes up. */
export function CanvasEditor({ noteId, onSummary, remoteVersion = 0, onShare, onPlayground }: { noteId: string; onSummary: (n: NoteSummary) => void; remoteVersion?: number; onShare?: () => void; onPlayground?: () => void }) {
  const api = useApi();
  const { t, tr } = useT();
  const dark = useDark();
  const wrapRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const textRef = useRef<HTMLTextAreaElement>(null);
  const appRef = useRef<CanvasApp | null>(null);
  const persistRef = useRef<Persister | null>(null);
  const [ui, setUi] = useState<CanvasState | null>(null);
  const [text, setText] = useState<TextEditInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [diagramOpen, setDiagramOpen] = useState(false);
  const [arrangeOpen, setArrangeOpen] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const stateJson = useRef("");

  const fail = useCallback((e: unknown) => setError(errorText(e)), []);

  // After any input: store changes, open the text box if asked, refresh UI.
  const sync = useCallback(() => {
    const app = appRef.current;
    if (!app) return;
    const changes = JSON.parse(app.take_changes()) as CanvasChange[];
    persistRef.current?.push(changes);
    const req = app.take_text_request();
    if (req) setText(JSON.parse(req) as TextEditInfo);
    const s = app.state();
    if (s !== stateJson.current) {
      stateJson.current = s;
      setUi(JSON.parse(s) as CanvasState);
    }
  }, []);

  const run = useCallback(
    (f: (app: CanvasApp) => void) => {
      const app = appRef.current;
      if (!app) return;
      f(app);
      sync();
    },
    [sync],
  );

  // A Mermaid flowchart onto the board, as one undo step. The reader's
  // complaint comes back as JSON, for the dialog to put in words.
  const insertMermaid = useCallback(
    (src: string): InsertResult => {
      const app = appRef.current;
      if (!app) return { ok: false, code: "", line: null };
      return readerOutcome(() => {
        const count = app.insert_mermaid(src);
        sync();
        return count;
      });
    },
    [sync],
  );

  // The shapes "Organizar" may name: the ones picked, or all of them. Both
  // come from the board itself at this moment, not from the last render.
  const listShapes = useCallback((): { shapes: ListedShape[]; picked: boolean } => {
    const app = appRef.current;
    if (!app) return { shapes: [], picked: false };
    try {
      const now = JSON.parse(app.state()) as CanvasState;
      return { shapes: JSON.parse(app.shapes()) as ListedShape[], picked: now.selection > 0 };
    } catch {
      return { shapes: [], picked: false };
    }
  }, []);

  // Loose actions onto the board, as one undo step. The reader's
  // complaint comes back as JSON, for the dialog to put in words.
  const applyActions = useCallback(
    (actions: string, shapes: ListedUnit[]): InsertResult => {
      const app = appRef.current;
      if (!app) return { ok: false, code: "", line: null };
      return readerOutcome(() => {
        const count = app.apply_actions(actions, JSON.stringify(shapes));
        sync();
        return count;
      });
    },
    [sync],
  );

  // Boot: load the WebAssembly module and the drawing, then draw every frame
  // that something changed.
  useEffect(() => {
    let alive = true;
    let frame = 0;
    let observer: ResizeObserver | null = null;
    const persister = new Persister((puts, removes) => api.canvasApply(noteId, puts, removes), onSummary, fail);
    persistRef.current = persister;
    (async () => {
      try {
        const [mod, stored] = await Promise.all([loadCanvasModule(), api.canvasElements(noteId)]);
        await document.fonts?.load?.('20px "Caveat Variable"').catch(() => undefined);
        if (!alive || !canvasRef.current || !wrapRef.current) return;
        const app = new mod.CanvasApp(canvasRef.current, randomSeed());
        appRef.current = app;
        const elements: unknown[] = [];
        for (const e of stored) {
          try {
            elements.push(JSON.parse(e.json));
          } catch {
            // Skip an unreadable element instead of losing the whole board.
          }
        }
        app.load(JSON.stringify(elements));
        const fit = () => {
          const r = wrapRef.current?.getBoundingClientRect();
          if (r) app.resize(r.width, r.height, window.devicePixelRatio || 1);
        };
        fit();
        app.zoom_to_fit();
        observer = new ResizeObserver(() => {
          fit();
          app.render(true);
        });
        observer.observe(wrapRef.current);
        const loop = () => {
          app.render(false);
          frame = requestAnimationFrame(loop);
        };
        loop();
        sync();
        wrapRef.current.focus();
      } catch (e) {
        if (alive) setFailed(errorText(e));
      }
    })();
    return () => {
      alive = false;
      cancelAnimationFrame(frame);
      observer?.disconnect();
      const app = appRef.current;
      appRef.current = null;
      if (app) {
        persister.push(JSON.parse(app.take_changes()) as CanvasChange[]);
        app.free();
      }
      void persister.flush();
    };
  }, [api, noteId, onSummary, fail, sync]);

  // Another device changed this drawing: store our own changes first, then
  // take the merged scene from the vault. Wait while the user is mid-gesture.
  useEffect(() => {
    if (remoteVersion === 0) return;
    let cancelled = false;
    let timer: number | undefined;
    const attempt = async () => {
      const app = appRef.current;
      const persister = persistRef.current;
      if (cancelled || !app || !persister) return;
      if (app.busy()) {
        timer = window.setTimeout(() => void attempt(), REMOTE_RETRY);
        return;
      }
      try {
        await persister.flush();
        const before = persister.version;
        const stored = await api.canvasElements(noteId);
        const now = appRef.current;
        if (cancelled || !now) return;
        const elements: unknown[] = [];
        for (const e of stored) {
          try {
            elements.push(JSON.parse(e.json));
          } catch {
            // Skip an unreadable element instead of losing the whole board.
          }
        }
        // A change made while the vault was being read may be missing from
        // what came back: read again rather than show an older scene.
        if (persister.pending || persister.version !== before || !now.reload_stored(JSON.stringify(elements))) {
          timer = window.setTimeout(() => void attempt(), REMOTE_RETRY);
          return;
        }
        sync();
      } catch (e) {
        if (!cancelled) fail(e);
      }
    };
    void attempt();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [api, noteId, remoteVersion, sync, fail]);

  // Wheel must be non-passive to stop the page from zooming or scrolling.
  useEffect(() => {
    const el = canvasRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const scale = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? r.height : 1;
      run((app) => app.wheel(e.clientX - r.left, e.clientY - r.top, e.deltaX * scale, e.deltaY * scale, e.shiftKey, e.ctrlKey || e.metaKey));
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [run]);

  // Clipboard: our selection travels as Excalidraw-compatible JSON.
  useEffect(() => {
    const owns = () => !!wrapRef.current && wrapRef.current.contains(document.activeElement) && !inEditable(document.activeElement);
    const onCopy = (e: ClipboardEvent) => {
      if (!owns()) return;
      const data = e.type === "cut" ? appRef.current?.cut() : appRef.current?.copy();
      if (data && e.clipboardData) {
        e.clipboardData.setData("text/plain", data);
        e.preventDefault();
        sync();
      }
    };
    const onPaste = (e: ClipboardEvent) => {
      if (!owns()) return;
      const data = e.clipboardData?.getData("text/plain");
      if (data) {
        e.preventDefault();
        run((app) => void app.paste(data));
      }
    };
    document.addEventListener("copy", onCopy);
    document.addEventListener("cut", onCopy);
    document.addEventListener("paste", onPaste);
    return () => {
      document.removeEventListener("copy", onCopy);
      document.removeEventListener("cut", onCopy);
      document.removeEventListener("paste", onPaste);
    };
  }, [run, sync]);

  const point = (e: { clientX: number; clientY: number }) => {
    const r = canvasRef.current!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top] as const;
  };

  const onPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (text) return;
    e.preventDefault(); // no text selection or native drag while drawing
    wrapRef.current?.focus();
    e.currentTarget.setPointerCapture(e.pointerId);
    const [x, y] = point(e);
    run((app) => app.pointer_down(x, y, e.button, e.shiftKey, e.altKey, e.ctrlKey || e.metaKey));
  };
  const onPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const app = appRef.current;
    if (!app) return;
    const [x, y] = point(e);
    app.pointer_move(x, y, e.shiftKey, e.altKey, e.ctrlKey || e.metaKey);
    e.currentTarget.style.cursor = app.cursor(x, y);
  };
  const onPointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const [x, y] = point(e);
    run((app) => app.pointer_up(x, y, e.shiftKey, e.altKey, e.ctrlKey || e.metaKey));
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (inEditable(e.target) || text) return;
    const ctrl = e.ctrlKey || e.metaKey;
    if (ctrl && ["c", "x", "v"].includes(e.key.toLowerCase())) return; // clipboard events
    if (e.key === " ") {
      appRef.current?.set_space(true);
      e.preventDefault();
      return;
    }
    let used = false;
    run((app) => (used = app.key_down(e.key, e.shiftKey, e.altKey, ctrl)));
    if (used) {
      e.preventDefault();
      e.stopPropagation();
    }
  };
  const onKeyUp = (e: React.KeyboardEvent) => {
    if (e.key === " ") appRef.current?.set_space(false);
  };

  // Text box: grows with the text and commits on blur, Escape or Ctrl+Enter.
  useLayoutEffect(() => {
    if (text && textRef.current) {
      textRef.current.value = text.text;
      textRef.current.focus();
      textRef.current.select();
    }
    // oxlint-disable-next-line react-hooks/exhaustive-deps -- runs when the box opens or closes, not at every key typed in it
  }, [text?.id]);

  const commitText = () => {
    const box = textRef.current;
    if (!text || !box) return;
    const value = box.value;
    setText(null);
    run((app) => app.commit_text(text.id, value));
    wrapRef.current?.focus();
  };
  const onTextInput = () => {
    const app = appRef.current;
    if (!app || !text || !textRef.current) return;
    app.update_text(text.id, textRef.current.value);
    const info = app.text_edit_info(text.id);
    if (info) setText(JSON.parse(info) as TextEditInfo);
  };

  const textStyle: CSSProperties | undefined = text
    ? {
        position: "absolute",
        left: text.centerX - text.width / 2,
        top: text.centerY - text.height / 2,
        width: text.width + text.fontSize,
        height: text.height,
        transform: `rotate(${text.angle}rad)`,
        transformOrigin: `${text.width / 2}px ${text.height / 2}px`,
        font: `${text.fontSize}px ${text.fontFamily}`,
        lineHeight: text.lineHeight,
        color: text.color,
        textAlign: text.align,
        background: "transparent",
        border: 0,
        outline: 0,
        padding: 0,
        margin: 0,
        resize: "none",
        overflow: "hidden",
        whiteSpace: "pre",
        caretColor: text.color,
      }
    : undefined;

  if (failed) {
    return (
      <div style={{ margin: "auto", maxWidth: 420, padding: 24 }}>
        <Alert severity="error">
          {tr("canvas:open_failed", { detail: failed.replace(/\.+$/, ""), script: <code>{"./scripts/build-canvas.sh"}</code> })}
        </Alert>
      </div>
    );
  }

  return (
    <div style={{ position: "relative", flex: 1, minHeight: 0, overflow: "hidden", userSelect: "none", WebkitUserSelect: "none", background: dark ? "#121212" : "#fff" }}>
      {(onShare || onPlayground) && (
        <div className="qn-paper qn-outline" style={{ position: "absolute", top: 12, right: 12, zIndex: 3, borderRadius: 16, display: "flex" }}>
          {onPlayground && <PlaygroundButton onClick={onPlayground} />}
          {onShare && <ShareButton onClick={onShare} />}
        </div>
      )}
      <div style={{ position: "absolute", inset: 0, outline: "none", filter: dark ? DARK_FILTER : "none" }}
        ref={wrapRef}
        tabIndex={0}
        role="application"
        aria-roledescription={t("canvas:board_role")}
        aria-label={t("canvas:board")}
        onKeyDown={onKeyDown}
        onKeyUp={onKeyUp}>
        <canvas
          ref={canvasRef}
          style={{ width: "100%", height: "100%", display: "block", touchAction: "none" }}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
          onDoubleClick={(e) => {
            const [x, y] = point(e);
            run((app) => app.double_click(x, y));
          }}
          onContextMenu={(e) => e.preventDefault()}
        />
        {text && (
          <textarea
            ref={textRef}
            aria-label={t("canvas:board_text")}
            spellCheck={false}
            style={textStyle}
            onInput={onTextInput}
            onBlur={commitText}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Escape" || (e.key === "Enter" && (e.ctrlKey || e.metaKey))) {
                e.preventDefault();
                commitText();
              }
            }}
          />
        )}
      </div>

      {!ui && (
        <div style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center" }}>
          <Progress kind="circular" size={24} aria-label={t("canvas:loading")} />
        </div>
      )}

      {ui && (
        <>
          <div className="qn-paper" style={{ position: "absolute", top: 12, left: "50%", transform: "translateX(-50%)", display: "flex", alignItems: "center", gap: 2, padding: 4, border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: 20, boxShadow: "0 6px 24px rgba(0,0,0,0.08)" }}

            role="toolbar"
            aria-label={t("canvas:tools")}>
            <Tooltip title={t("canvas:with_shortcut", { label: ui.toolLocked ? t("canvas:keep_tool_on") : t("canvas:keep_tool_hint"), keys: "Q" })}>
              <IconButton
                toggle
                selected={ui.toolLocked}
                variant={ui.toolLocked ? "tonal" : "standard"}
                label={t("canvas:keep_tool")}
                icon={ui.toolLocked ? "lock" : "lock_open"}
                iconSize={20}
                onClick={() => run((app) => app.set_tool_locked(!ui.toolLocked))}
              />
            </Tooltip>
            <Divider vertical style={{ height: 20, margin: "0 2px", alignSelf: "center" }} />
            {TOOLS.map((tool) => {
              const label = t(`canvas:tool_${tool.name}`);
              const keys = tool.keys.length > 1 ? t("canvas:key_or", { first: tool.keys[0], second: tool.keys[1] }) : tool.keys[0];
              return (
                <Tooltip key={tool.tool} title={t("canvas:with_shortcut", { label, keys })}>
                  <IconButton
                    toggle
                    selected={ui.tool === tool.tool}
                    variant={ui.tool === tool.tool ? "filled" : "standard"}
                    label={label}
                    onClick={() => {
                      run((app) => void app.set_tool(tool.tool));
                      wrapRef.current?.focus();
                    }}
                  >
                    {tool.icon}
                  </IconButton>
                </Tooltip>
              );
            })}
            <Divider vertical style={{ height: 20, margin: "0 2px", alignSelf: "center" }} />
            <Tooltip title={t("canvas:diagram_hint")}>
              <IconButton label={t("canvas:diagram")} icon="account_tree" iconSize={20} onClick={() => setDiagramOpen(true)} />
            </Tooltip>
            <Tooltip title={t("canvas:arrange_hint")}>
              <IconButton label={t("canvas:arrange")} icon="auto_awesome_mosaic" iconSize={20} onClick={() => setArrangeOpen(true)} />
            </Tooltip>
          </div>

          <div style={{ position: "absolute", top: 68, left: 12 }}>
            <StylePanel
              state={ui}
              onStyle={(s: CanvasStyle) => run((app) => app.set_style(JSON.stringify(s)))}
              onReorder={(f, end) => run((app) => app.reorder(f, end))}
              onDuplicate={() => run((app) => app.duplicate())}
              onDelete={() => run((app) => app.delete_selection())}
              onLock={() => run((app) => app.toggle_lock())}
            />
          </div>

          <div style={{ position: "absolute", bottom: 12, left: 12, display: "flex", gap: 8 }}>
            <div className="qn-paper" style={{ display: "flex", alignItems: "center", border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: 16 }}>
              <Tooltip title={t("canvas:with_shortcut", { label: t("canvas:zoom_out"), keys: "Ctrl −" })}>
                <IconButton size="small" label={t("canvas:zoom_out")} icon="remove" onClick={() => run((app) => app.zoom_step(false))} />
              </Tooltip>
              <Tooltip title={t("canvas:with_shortcut", { label: t("canvas:zoom_reset"), keys: "Ctrl 0" })}>
                <Button aria-label={t("canvas:zoom")} onClick={() => run((app) => app.reset_zoom())} style={{ minWidth: 56, fontVariantNumeric: "tabular-nums" }}>
                  {Math.round(ui.zoom * 100)}%
                </Button>
              </Tooltip>
              <Tooltip title={t("canvas:with_shortcut", { label: t("canvas:zoom_in"), keys: "Ctrl +" })}>
                <IconButton size="small" label={t("canvas:zoom_in")} icon="add" onClick={() => run((app) => app.zoom_step(true))} />
              </Tooltip>
              <Tooltip title={t("canvas:with_shortcut", { label: t("canvas:zoom_fit"), keys: "Shift 1" })}>
                <IconButton size="small" label={t("canvas:zoom_fit")} icon="fit_screen" onClick={() => run((app) => app.zoom_to_fit())} />
              </Tooltip>
            </div>
            <div className="qn-paper" style={{ display: "flex", border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: 16 }}>
              <Tooltip title={t("canvas:with_shortcut", { label: t("canvas:undo"), keys: "Ctrl Z" })}>
                <span>
                  <IconButton size="small" label={t("canvas:undo")} icon="undo" disabled={!ui.canUndo} onClick={() => run((app) => app.undo())} />
                </span>
              </Tooltip>
              {/* i18n-ignore: keyboard shortcut */}
              <Tooltip title={t("canvas:with_shortcut", { label: t("canvas:redo"), keys: "Ctrl Shift Z" })}>
                <span>
                  <IconButton size="small" label={t("canvas:redo")} icon="redo" disabled={!ui.canRedo} onClick={() => run((app) => app.redo())} />
                </span>
              </Tooltip>
            </div>
          </div>

          {ui.empty && ui.tool === "select" && (
            <p className="qn-text" style={{ position: "absolute", top: "45%", left: 0, right: 0, textAlign: "center", color: "var(--md-sys-color-on-surface-variant)", pointerEvents: "none", fontSize: 15 }}>
              {t("canvas:empty_hint")}
            </p>
          )}
        </>
      )}

      <DiagramDialog
        open={diagramOpen}
        boardId={noteId}
        onClose={() => {
          setDiagramOpen(false);
          wrapRef.current?.focus();
        }}
        onInsert={insertMermaid}
        onDone={(_count, cut) => {
          setDiagramOpen(false);
          setNotice(cut ? t("canvas:diagram_done_cut") : t("canvas:diagram_done"));
          wrapRef.current?.focus();
        }}
      />
      <ArrangeDialog
        open={arrangeOpen}
        list={listShapes}
        onClose={() => {
          setArrangeOpen(false);
          wrapRef.current?.focus();
        }}
        onApply={applyActions}
        onDone={(count) => {
          setArrangeOpen(false);
          setNotice(t("canvas:arrange_done", { count }));
          wrapRef.current?.focus();
        }}
      />
      <Snackbar open={!!notice} onClose={() => setNotice(null)}>
        {notice}
      </Snackbar>

      {error && (
        <Alert style={{ position: "absolute", bottom: 12, right: 12, maxWidth: 360 }} severity="error" onClose={() => setError(null)}>
          {error}
        </Alert>
      )}
    </div>
  );
}
