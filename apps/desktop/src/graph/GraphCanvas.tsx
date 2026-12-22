// The note graph on screen (phase 18, deliverable 3): the dots and lines the
// vault laid out, drawn on a plain <canvas> (no library), with a camera
// that pans by dragging or with the arrow keys and zooms with the wheel,
// the + and − keys or the buttons. Pointing at a dot shows its title and
// lights its lines; clicking it opens the note. "Encontrar no grafo" finds a
// note by its title and brings the camera to it, for keyboards and for
// crowded graphs alike.
//
// Only what changed is redrawn, on the next frame, and only the dots on
// screen are painted, so a 10,000-note vault pans and zooms smoothly.
import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button, IconButton, TextField, useDark } from "../ui";
import { useT } from "../i18n";
import type { Folder, Graph } from "../lib/types";
import { Grid, type View, findNodes, fit, fitLabel, folderColors, labelled, panBy, radius, toScreen, toWorld, zoomAt } from "./view";

/** How far one arrow key moves the camera, in pixels. */
const STEP = 60;
/** How much one zoom step (a key, a button, a wheel notch) magnifies. */
const ZOOM = 1.25;
/** A press that moves less than this many pixels is a click, not a drag. */
const CLICK_SLOP = 4;
/** Pixels of slack around a dot when pointing at it. */
const HIT_SLACK = 4;
/** Widest a dot's title is drawn, in pixels; a longer one ends in "…". */
const LABEL_MAX = 220;

/** The theme colors the drawing reads from the page. */
function themeColors(el: Element) {
  const css = getComputedStyle(el);
  const v = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  return {
    line: v("--md-sys-color-outline-variant", "#c4c7c5"),
    lit: v("--md-sys-color-primary", "#3b6ea8"),
    text: v("--md-sys-color-on-surface", "#1d1b20"),
    halo: v("--md-sys-color-surface", "#ffffff"),
    root: v("--md-sys-color-outline", "#747775"),
  };
}

/** Draws `graph` and lets the reader move over it, find a note and open it. */
export function GraphCanvas({
  graph,
  folders,
  onOpenNote,
  label,
  height = "100%",
}: {
  graph: Graph;
  folders: readonly Folder[];
  /** Opens a note by its id. */
  onOpenNote: (id: string) => void;
  /** What the drawing shows, for screen readers. */
  label: string;
  height?: number | string;
}) {
  const { t } = useT();
  const dark = useDark();
  const wrapRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const viewRef = useRef<View>({ x: 0, y: 0, scale: 1 });
  const sizeRef = useRef({ w: 0, h: 0 });
  const frame = useRef(0);
  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  // The dot pointed at and the one picked, each kept with the graph it
  // belongs to: a dot is a place in that graph's list, so once a filter
  // brings another graph the old place (which may now be another note, or
  // none) counts as nothing, before anything is drawn or titled.
  const [hoverAt, setHoverAt] = useState<{ graph: Graph; i: number } | null>(null);
  const [selectedAt, setSelectedAt] = useState<{ graph: Graph; i: number } | null>(null);
  const hover = hoverAt?.graph === graph ? hoverAt.i : null;
  const selected = selectedAt?.graph === graph ? selectedAt.i : null;
  const setHover = (i: number | null) => setHoverAt(i === null ? null : { graph, i });
  const setSelected = (i: number | null) => setSelectedAt(i === null ? null : { graph, i });
  const [query, setQuery] = useState("");
  const keysId = useId();

  const grid = useMemo(() => new Grid(graph.nodes), [graph]);
  // Each note's lines, for lighting those of the note pointed at.
  const lines = useMemo(() => {
    const by: number[][] = graph.nodes.map(() => []);
    graph.edges.forEach(([a, b], i) => {
      by[a].push(i);
      by[b].push(i);
    });
    return by;
  }, [graph]);
  const colorOf = useMemo(() => folderColors(folders, dark), [folders, dark]);
  const found = useMemo(() => findNodes(graph.nodes, query), [graph, query]);

  const paint = useCallback(() => {
    frame.current = 0;
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const { w, h } = sizeRef.current;
    const ratio = window.devicePixelRatio || 1;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, w, h);
    const v = viewRef.current;
    const colors = themeColors(canvas);
    const { nodes, edges } = graph;
    const at = (i: number) => toScreen(v, w, h, nodes[i].x, nodes[i].y);
    // The lines, all in one stroke.
    ctx.lineWidth = 1;
    ctx.strokeStyle = colors.line;
    ctx.beginPath();
    for (const [a, b] of edges) {
      const [ax, ay] = at(a);
      const [bx, by] = at(b);
      ctx.moveTo(ax, ay);
      ctx.lineTo(bx, by);
    }
    ctx.stroke();
    const focus = hover ?? selected;
    if (focus !== null) {
      ctx.lineWidth = 2;
      ctx.strokeStyle = colors.lit;
      ctx.beginPath();
      for (const e of lines[focus]) {
        const [a, b] = edges[e];
        const [ax, ay] = at(a);
        const [bx, by] = at(b);
        ctx.moveTo(ax, ay);
        ctx.lineTo(bx, by);
      }
      ctx.stroke();
    }
    // The dots on screen, one fill per color.
    const byColor = new Map<string, number[]>();
    nodes.forEach((n, i) => {
      const r = Math.max(1.5, radius(n.links) * v.scale);
      const [sx, sy] = at(i);
      if (sx < -r || sy < -r || sx > w + r || sy > h + r) return;
      const c = colorOf(n.folder_id, colors.root);
      const list = byColor.get(c);
      if (list) list.push(i);
      else byColor.set(c, [i]);
    });
    for (const [c, list] of byColor) {
      ctx.fillStyle = c;
      ctx.beginPath();
      for (const i of list) {
        const r = Math.max(1.5, radius(nodes[i].links) * v.scale);
        const [sx, sy] = at(i);
        ctx.moveTo(sx + r, sy);
        ctx.arc(sx, sy, r, 0, Math.PI * 2);
      }
      ctx.fill();
    }
    // A ring around the note of this graph and the one found or pointed at.
    for (const i of new Set([graph.center, selected, hover])) {
      if (i === null || i === undefined) continue;
      const r = Math.max(1.5, radius(nodes[i].links) * v.scale) + 3;
      const [sx, sy] = at(i);
      ctx.lineWidth = 2;
      ctx.strokeStyle = colors.lit;
      ctx.beginPath();
      ctx.arc(sx, sy, r, 0, Math.PI * 2);
      ctx.stroke();
    }
    // The titles that fit, and always those of the notes in focus.
    ctx.font = "12px system-ui, sans-serif";
    ctx.textAlign = "center";
    ctx.textBaseline = "top";
    ctx.lineWidth = 3;
    ctx.strokeStyle = colors.halo;
    ctx.fillStyle = colors.text;
    const shown = new Set(labelled(nodes, v, w, h));
    for (const i of [graph.center, selected, hover]) if (i !== null && i !== undefined) shown.add(i);
    for (const i of shown) {
      const n = nodes[i];
      const [sx, sy] = at(i);
      const y = sy + Math.max(1.5, radius(n.links) * v.scale) + 2;
      const text = fitLabel(n.title || t("graph:untitled"), LABEL_MAX, (s) => ctx.measureText(s).width);
      ctx.strokeText(text, sx, y);
      ctx.fillText(text, sx, y);
    }
  }, [graph, hover, selected, lines, colorOf, t]);

  // The newest painter, so the frame below draws the current state while
  // `redraw` (and the effects that use it) stay the same from one render to
  // the next: pointing at a dot must repaint, not re-fit the camera.
  const paintRef = useRef(paint);
  useLayoutEffect(() => {
    paintRef.current = paint;
  }, [paint]);

  /** Draws on the next frame (once, however many changes come first). */
  const redraw = useCallback(() => {
    if (!frame.current) frame.current = requestAnimationFrame(() => paintRef.current());
  }, []);

  const setView = useCallback(
    (v: View) => {
      viewRef.current = v;
      redraw();
    },
    [redraw],
  );

  // The canvas follows its box; a new graph is shown whole.
  useEffect(() => {
    const wrap = wrapRef.current;
    const canvas = canvasRef.current;
    if (!wrap || !canvas) return;
    const measure = () => {
      const r = wrap.getBoundingClientRect();
      const ratio = window.devicePixelRatio || 1;
      sizeRef.current = { w: r.width, h: r.height };
      canvas.width = Math.round(r.width * ratio);
      canvas.height = Math.round(r.height * ratio);
    };
    measure();
    viewRef.current = fit(graph.nodes, sizeRef.current.w, sizeRef.current.h);
    redraw();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => {
      measure();
      redraw();
    });
    observer.observe(wrap);
    return () => observer.disconnect();
  }, [graph, redraw]);

  // A new pointer, selection, theme or folder color repaints.
  useEffect(() => {
    redraw();
  }, [paint, redraw]);

  // A frame waiting when the canvas goes is dropped, and forgotten: React
  // runs effects twice in development, and a canceled frame left on record
  // would keep `redraw` from ever asking for another.
  useEffect(
    () => () => {
      cancelAnimationFrame(frame.current);
      frame.current = 0;
    },
    [],
  );

  // The wheel zooms toward the pointer. React listens to the wheel passively,
  // so the page around (the note under its graph) would scroll too; a
  // listener of our own can keep the wheel for the drawing.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = canvas.getBoundingClientRect();
      const { w, h } = sizeRef.current;
      setView(zoomAt(viewRef.current, e.deltaY < 0 ? ZOOM : 1 / ZOOM, w, h, e.clientX - r.left, e.clientY - r.top));
    };
    canvas.addEventListener("wheel", onWheel, { passive: false });
    return () => canvas.removeEventListener("wheel", onWheel);
  }, [setView]);

  /** The dot under a pointer event, if any. */
  const nodeAt = (e: React.PointerEvent | React.MouseEvent) => {
    const r = canvasRef.current?.getBoundingClientRect();
    if (!r) return null;
    const { w, h } = sizeRef.current;
    const v = viewRef.current;
    const [x, y] = toWorld(v, w, h, e.clientX - r.left, e.clientY - r.top);
    return grid.at(x, y, HIT_SLACK / v.scale);
  };

  const onPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    drag.current = { x: e.clientX, y: e.clientY, moved: false };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const onPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const d = drag.current;
    if (d) {
      const dx = e.clientX - d.x;
      const dy = e.clientY - d.y;
      if (d.moved || Math.hypot(dx, dy) > CLICK_SLOP) {
        d.moved = true;
        d.x = e.clientX;
        d.y = e.clientY;
        setView(panBy(viewRef.current, dx, dy));
      }
      return;
    }
    const n = nodeAt(e);
    if (n !== hover) setHover(n);
  };
  const onPointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const d = drag.current;
    drag.current = null;
    if (d && !d.moved) {
      const n = nodeAt(e);
      if (n !== null) onOpenNote(graph.nodes[n].id);
    }
  };
  // A gesture the system took over (a touch turned into a scroll, a
  // capture lost) ends without opening anything, so the next move only
  // points again.
  const onPointerCancel = () => {
    drag.current = null;
  };
  const zoomBy = (factor: number, sx?: number, sy?: number) => {
    const { w, h } = sizeRef.current;
    setView(zoomAt(viewRef.current, factor, w, h, sx ?? w / 2, sy ?? h / 2));
  };
  const showAll = () => setView(fit(graph.nodes, sizeRef.current.w, sizeRef.current.h));
  const onKeyDown = (e: React.KeyboardEvent<HTMLCanvasElement>) => {
    const move: Record<string, [number, number]> = {
      ArrowLeft: [STEP, 0],
      ArrowRight: [-STEP, 0],
      ArrowUp: [0, STEP],
      ArrowDown: [0, -STEP],
    };
    if (e.key in move) setView(panBy(viewRef.current, ...move[e.key]));
    else if (e.key === "+" || e.key === "=") zoomBy(ZOOM);
    else if (e.key === "-") zoomBy(1 / ZOOM);
    else if (e.key === "0") showAll();
    else if (e.key === "Enter" && selected !== null) onOpenNote(graph.nodes[selected].id);
    else return;
    e.preventDefault();
  };

  /** Brings the camera to dot `i`, close enough to read its title. */
  const goTo = (i: number) => {
    const n = graph.nodes[i];
    setSelected(i);
    setView({ x: n.x, y: n.y, scale: Math.max(viewRef.current.scale, 1.5) });
  };

  const title = (i: number) => graph.nodes[i].title || t("graph:untitled");

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 6, height, minHeight: 0 }}>
      <div style={{ display: "flex", alignItems: "center", gap: 4, flexWrap: "wrap" }}>
        <div style={{ flex: "1 1 200px", minWidth: 160 }}>
          <TextField label={t("graph:find")} value={query} onValue={setQuery} maxLength={200} />
        </div>
        <IconButton size="small" icon="zoom_in" label={t("graph:zoom_in")} onClick={() => zoomBy(ZOOM)} />
        <IconButton size="small" icon="zoom_out" label={t("graph:zoom_out")} onClick={() => zoomBy(1 / ZOOM)} />
        <IconButton size="small" icon="fit_screen" label={t("graph:fit")} onClick={showAll} />
      </div>
      {query.trim() !== "" && (
        <ul aria-label={t("graph:found")} style={{ listStyle: "none", margin: 0, padding: 0, display: "flex", flexWrap: "wrap", gap: 4 }}>
          {found.map((i) => (
            <li key={graph.nodes[i].id}>
              {/* A string: on a custom element React writes `true` as an empty attribute,
                  which announces nothing. */}
              <Button variant="text" aria-pressed={selected === i ? "true" : "false"} onClick={() => goTo(i)}>
                {title(i)}
              </Button>
            </li>
          ))}
          {found.length === 0 && <li className="qn-caption qn-muted">{t("graph:found_none")}</li>}
        </ul>
      )}
      {selected !== null && (
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span className="qn-text" style={{ fontWeight: 500 }}>{title(selected)}</span>
          <span className="qn-caption qn-muted">{t("graph:links", { count: graph.nodes[selected].links })}</span>
          <Button variant="text" onClick={() => onOpenNote(graph.nodes[selected].id)}>
            {t("graph:open")}
          </Button>
        </div>
      )}
      <div ref={wrapRef} style={{ position: "relative", flex: 1, minHeight: 160 }}>
        <canvas
          ref={canvasRef}
          role="application"
          aria-label={label}
          aria-describedby={keysId}
          tabIndex={0}
          title={hover !== null ? title(hover) : undefined}
          style={{ position: "absolute", inset: 0, width: "100%", height: "100%", cursor: hover !== null ? "pointer" : "grab", touchAction: "none" }}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerCancel}
          onLostPointerCapture={onPointerCancel}
          onPointerLeave={() => setHover(null)}
          onKeyDown={onKeyDown}
        />
      </div>
      <p id={keysId} className="qn-caption qn-muted" style={{ margin: 0 }}>{t("graph:keys")}</p>
    </div>
  );
}
