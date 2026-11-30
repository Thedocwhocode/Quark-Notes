// The infinite whiteboard. Drawing, hit testing, selection and undo all run
// in Rust (crates/qn-canvas, compiled to WebAssembly); this component only
// forwards input, overlays a text box while typing, shows the toolbars and
// stores what changed in the encrypted vault.
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import { Alert, Box, Button, CircularProgress, IconButton, Paper, ToggleButton, Tooltip, Typography, useTheme } from "@mui/material";
import NearMeOutlined from "@mui/icons-material/NearMeOutlined";
import PanToolOutlined from "@mui/icons-material/PanToolOutlined";
import CropSquareOutlined from "@mui/icons-material/CropSquareOutlined";
import RadioButtonUncheckedOutlined from "@mui/icons-material/RadioButtonUncheckedOutlined";
import EastOutlined from "@mui/icons-material/EastOutlined";
import HorizontalRuleOutlined from "@mui/icons-material/HorizontalRuleOutlined";
import GestureOutlined from "@mui/icons-material/GestureOutlined";
import TextFieldsOutlined from "@mui/icons-material/TextFieldsOutlined";
import AutoFixNormalOutlined from "@mui/icons-material/AutoFixNormalOutlined";
import LockOutlined from "@mui/icons-material/LockOutlined";
import LockOpenOutlined from "@mui/icons-material/LockOpenOutlined";
import UndoOutlined from "@mui/icons-material/UndoOutlined";
import RedoOutlined from "@mui/icons-material/RedoOutlined";
import AddOutlined from "@mui/icons-material/AddOutlined";
import RemoveOutlined from "@mui/icons-material/RemoveOutlined";
import FitScreenOutlined from "@mui/icons-material/FitScreenOutlined";
import { useApi } from "../lib/context";
import { ShareButton } from "../components/ShareButton";
import { errorText } from "../lib/api";
import type { NoteSummary } from "../lib/types";
import { Persister } from "./persist";
import { StylePanel } from "./StylePanel";
import { loadCanvasModule, randomSeed } from "./wasm";
import type { CanvasApp, CanvasChange, CanvasState, CanvasStyle, TextEditInfo, Tool } from "./wasm";

const diamond = <CropSquareOutlined fontSize="small" sx={{ transform: "rotate(45deg) scale(0.85)" }} />;

export const TOOLS: { tool: Tool; label: string; key: string; icon: ReactNode }[] = [
  { tool: "hand", label: "Mão", key: "H", icon: <PanToolOutlined fontSize="small" /> },
  { tool: "select", label: "Seleção", key: "V ou 1", icon: <NearMeOutlined fontSize="small" sx={{ transform: "scaleX(-1)" }} /> },
  { tool: "rectangle", label: "Retângulo", key: "R ou 2", icon: <CropSquareOutlined fontSize="small" /> },
  { tool: "diamond", label: "Losango", key: "D ou 3", icon: diamond },
  { tool: "ellipse", label: "Elipse", key: "O ou 4", icon: <RadioButtonUncheckedOutlined fontSize="small" /> },
  { tool: "arrow", label: "Seta", key: "A ou 5", icon: <EastOutlined fontSize="small" /> },
  { tool: "line", label: "Linha", key: "L ou 6", icon: <HorizontalRuleOutlined fontSize="small" /> },
  { tool: "freedraw", label: "Desenho livre", key: "P ou 7", icon: <GestureOutlined fontSize="small" /> },
  { tool: "text", label: "Texto", key: "T ou 8", icon: <TextFieldsOutlined fontSize="small" /> },
  { tool: "eraser", label: "Borracha", key: "E ou 0", icon: <AutoFixNormalOutlined fontSize="small" /> },
];

const DARK_FILTER = "invert(93%) hue-rotate(180deg)";

function inEditable(t: EventTarget | null) {
  return t instanceof HTMLElement && (t.isContentEditable || t.tagName === "INPUT" || t.tagName === "TEXTAREA");
}

const REMOTE_RETRY = 400;

export function CanvasEditor({ noteId, onSummary, remoteVersion = 0, onShare }: { noteId: string; onSummary: (n: NoteSummary) => void; remoteVersion?: number; onShare?: () => void }) {
  const api = useApi();
  const theme = useTheme();
  const dark = theme.palette.mode === "dark";
  const wrapRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const textRef = useRef<HTMLTextAreaElement>(null);
  const appRef = useRef<CanvasApp | null>(null);
  const persistRef = useRef<Persister | null>(null);
  const [ui, setUi] = useState<CanvasState | null>(null);
  const [text, setText] = useState<TextEditInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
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
  }, [text?.id]);

  const commitText = () => {
    const t = textRef.current;
    if (!text || !t) return;
    const value = t.value;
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
      <Box sx={{ m: "auto", maxWidth: 420, p: 3 }}>
        <Alert severity="error">
          O quadro não pôde ser aberto ({failed.replace(/\.+$/, "")}). Rode <code>./scripts/build-canvas.sh</code> e abra de novo.
        </Alert>
      </Box>
    );
  }

  return (
    <Box sx={{ position: "relative", flex: 1, minHeight: 0, overflow: "hidden", userSelect: "none", WebkitUserSelect: "none", bgcolor: dark ? "#121212" : "#fff" }}>
      {onShare && (
        <Paper variant="outlined" sx={{ position: "absolute", top: 12, right: 12, zIndex: 3, borderRadius: 2 }}>
          <ShareButton onClick={onShare} />
        </Paper>
      )}
      <Box
        ref={wrapRef}
        tabIndex={0}
        aria-label="Quadro"
        onKeyDown={onKeyDown}
        onKeyUp={onKeyUp}
        sx={{ position: "absolute", inset: 0, outline: "none", filter: dark ? DARK_FILTER : "none" }}
      >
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
            aria-label="Texto do quadro"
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
      </Box>

      {!ui && (
        <Box sx={{ position: "absolute", inset: 0, display: "grid", placeItems: "center" }}>
          <CircularProgress size={24} />
        </Box>
      )}

      {ui && (
        <>
          <Paper
            elevation={0}
            role="toolbar"
            aria-label="Ferramentas"
            sx={{
              position: "absolute",
              top: 12,
              left: "50%",
              transform: "translateX(-50%)",
              display: "flex",
              alignItems: "center",
              gap: 0.25,
              p: 0.5,
              border: 1,
              borderColor: "divider",
              borderRadius: 2.5,
              boxShadow: "0 6px 24px rgba(0,0,0,0.08)",
            }}
          >
            <Tooltip title={ui.toolLocked ? "Manter ferramenta: ligado (Q)" : "Manter ferramenta após desenhar (Q)"}>
              <ToggleButton
                value="lock"
                size="small"
                selected={ui.toolLocked}
                aria-label="Manter ferramenta"
                onChange={() => run((app) => app.set_tool_locked(!ui.toolLocked))}
                sx={{ border: 0, borderRadius: 1.5, p: 0.75 }}
              >
                {ui.toolLocked ? <LockOutlined fontSize="small" /> : <LockOpenOutlined fontSize="small" />}
              </ToggleButton>
            </Tooltip>
            <Box sx={{ width: "1px", height: 20, bgcolor: "divider", mx: 0.25 }} />
            {TOOLS.map((t) => (
              <Tooltip key={t.tool} title={`${t.label} (${t.key})`}>
                <ToggleButton
                  value={t.tool}
                  size="small"
                  selected={ui.tool === t.tool}
                  aria-label={t.label}
                  onChange={() => {
                    run((app) => void app.set_tool(t.tool));
                    wrapRef.current?.focus();
                  }}
                  sx={{
                    border: 0,
                    borderRadius: 1.5,
                    p: 0.75,
                    "&.Mui-selected": { bgcolor: "primary.main", color: "primary.contrastText" },
                    "&.Mui-selected:hover": { bgcolor: "primary.dark" },
                  }}
                >
                  {t.icon}
                </ToggleButton>
              </Tooltip>
            ))}
          </Paper>

          <Box sx={{ position: "absolute", top: 68, left: 12 }}>
            <StylePanel
              state={ui}
              onStyle={(s: CanvasStyle) => run((app) => app.set_style(JSON.stringify(s)))}
              onReorder={(f, end) => run((app) => app.reorder(f, end))}
              onDuplicate={() => run((app) => app.duplicate())}
              onDelete={() => run((app) => app.delete_selection())}
              onLock={() => run((app) => app.toggle_lock())}
            />
          </Box>

          <Box sx={{ position: "absolute", bottom: 12, left: 12, display: "flex", gap: 1 }}>
            <Paper elevation={0} sx={{ display: "flex", alignItems: "center", border: 1, borderColor: "divider", borderRadius: 2 }}>
              <Tooltip title="Menos zoom (Ctrl −)">
                <IconButton size="small" aria-label="Menos zoom" onClick={() => run((app) => app.zoom_step(false))}>
                  <RemoveOutlined fontSize="small" />
                </IconButton>
              </Tooltip>
              <Tooltip title="Voltar a 100% (Ctrl 0)">
                <Button size="small" aria-label="Zoom" onClick={() => run((app) => app.reset_zoom())} sx={{ minWidth: 56, color: "text.primary", fontVariantNumeric: "tabular-nums" }}>
                  {Math.round(ui.zoom * 100)}%
                </Button>
              </Tooltip>
              <Tooltip title="Mais zoom (Ctrl +)">
                <IconButton size="small" aria-label="Mais zoom" onClick={() => run((app) => app.zoom_step(true))}>
                  <AddOutlined fontSize="small" />
                </IconButton>
              </Tooltip>
              <Tooltip title="Ver tudo (Shift 1)">
                <IconButton size="small" aria-label="Ver tudo" onClick={() => run((app) => app.zoom_to_fit())}>
                  <FitScreenOutlined fontSize="small" />
                </IconButton>
              </Tooltip>
            </Paper>
            <Paper elevation={0} sx={{ display: "flex", border: 1, borderColor: "divider", borderRadius: 2 }}>
              <Tooltip title="Desfazer (Ctrl Z)">
                <span>
                  <IconButton size="small" aria-label="Desfazer" disabled={!ui.canUndo} onClick={() => run((app) => app.undo())}>
                    <UndoOutlined fontSize="small" />
                  </IconButton>
                </span>
              </Tooltip>
              <Tooltip title="Refazer (Ctrl Shift Z)">
                <span>
                  <IconButton size="small" aria-label="Refazer" disabled={!ui.canRedo} onClick={() => run((app) => app.redo())}>
                    <RedoOutlined fontSize="small" />
                  </IconButton>
                </span>
              </Tooltip>
            </Paper>
          </Box>

          {ui.empty && ui.tool === "select" && (
            <Typography
              sx={{ position: "absolute", top: "45%", left: 0, right: 0, textAlign: "center", color: "text.secondary", pointerEvents: "none", fontSize: 15 }}
            >
              Escolha uma ferramenta acima ou dê dois cliques para escrever.
            </Typography>
          )}
        </>
      )}

      {error && (
        <Alert severity="error" onClose={() => setError(null)} sx={{ position: "absolute", bottom: 12, right: 12, maxWidth: 360 }}>
          {error}
        </Alert>
      )}
    </Box>
  );
}
