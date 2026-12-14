// Loads the Rust canvas (crates/qn-canvas) compiled to WebAssembly.
// scripts/build-canvas.sh writes the package to ./pkg (not committed). The
// glob import lets Vite bundle it when present, while type checks and unit
// tests run without it.
import { t } from "../i18n";

export type Tool =
  | "select"
  | "hand"
  | "rectangle"
  | "diamond"
  | "ellipse"
  | "arrow"
  | "line"
  | "freedraw"
  | "text"
  | "eraser";

export type Kind = "rectangle" | "ellipse" | "diamond" | "line" | "arrow" | "freedraw" | "text";
export type FillStyle = "hachure" | "cross-hatch" | "solid" | "zigzag";
export type StrokeStyle = "solid" | "dashed" | "dotted";
export type TextAlign = "left" | "center" | "right";
export type Arrowhead = "arrow" | "triangle" | "bar" | "dot";

export interface CanvasStyle {
  strokeColor: string;
  backgroundColor: string;
  fillStyle: FillStyle;
  strokeWidth: number;
  strokeStyle: StrokeStyle;
  roughness: number;
  opacity: number;
  fontSize: number;
  fontFamily: number;
  textAlign: TextAlign;
  endArrowhead: Arrowhead | null;
  startArrowhead: Arrowhead | null;
}

export interface CanvasState {
  tool: Tool;
  toolLocked: boolean;
  zoom: number;
  canUndo: boolean;
  canRedo: boolean;
  selection: number;
  kinds: Kind[];
  style: CanvasStyle;
  editing: string | null;
  empty: boolean;
}

export interface TextEditInfo {
  id: string;
  text: string;
  centerX: number;
  centerY: number;
  width: number;
  height: number;
  angle: number;
  fontFamily: string;
  fontSize: number;
  lineHeight: number;
  color: string;
  align: TextAlign;
}

/** A note card on screen (phase 18, deliverable 4a): its box and its note.
 * The board writes the note's text itself; the host reads the note and
 * hands the text back with `set_card_texts`. */
export interface CardView {
  id: string;
  note: string;
}

/** What a card writes inside its box, already translated: the title (or the
 * words for a note this device lacks, with `missing`), a short tag such as
 * "Na lixeira", and the note's first lines. */
export interface CardText {
  title: string;
  tag: string;
  body: string;
  missing: boolean;
}

export type CanvasChange =
  | { op: "put"; id: string; element: Record<string, unknown> }
  | { op: "remove"; id: string };

/** The methods of the Rust `CanvasApp`, as wasm-bindgen exports them. */
export interface CanvasApp {
  free(): void;
  load(json: string): void;
  resize(width: number, height: number, dpr: number): void;
  pointer_down(x: number, y: number, button: number, shift: boolean, alt: boolean, ctrl: boolean): void;
  pointer_move(x: number, y: number, shift: boolean, alt: boolean, ctrl: boolean): void;
  pointer_up(x: number, y: number, shift: boolean, alt: boolean, ctrl: boolean): void;
  double_click(x: number, y: number): void;
  wheel(x: number, y: number, dx: number, dy: number, shift: boolean, ctrl: boolean): void;
  key_down(key: string, shift: boolean, alt: boolean, ctrl: boolean): boolean;
  set_space(down: boolean): void;
  cursor(x: number, y: number): string;
  set_tool(name: string): boolean;
  set_tool_locked(locked: boolean): void;
  set_grid(on: boolean): void;
  state(): string;
  set_style(json: string): void;
  take_changes(): string;
  take_text_request(): string | undefined;
  text_edit_info(id: string): string | undefined;
  update_text(id: string, text: string): void;
  commit_text(id: string, text: string): void;
  apply_remote(json: string): void;
  remove_remote(id: string): void;
  reload_stored(json: string): boolean;
  busy(): boolean;
  undo(): void;
  redo(): void;
  zoom_step(up: boolean): void;
  reset_zoom(): void;
  zoom_to_fit(): void;
  delete_selection(): void;
  duplicate(): void;
  reorder(forward: boolean, toEnd: boolean): void;
  group(): void;
  ungroup(): void;
  toggle_lock(): void;
  select_all(): void;
  copy(): string | undefined;
  cut(): string | undefined;
  paste(data: string): boolean;
  /** Throws JSON `{code, line}` when the reader turns the text down. */
  insert_mermaid(src: string): number;
  /** The shapes loose actions may name, as JSON `[{id, kind, label, members}]`. */
  shapes(): string;
  /** Throws JSON `{code, line}` when the actions are turned down; `listed` is a JSON array of `{id, members}`. */
  apply_actions(src: string, listed: string): number;
  /** Pins cards for the notes in `notes` (a JSON array of ids), centred on `(x, y)` when given; returns how many came in. */
  insert_cards(notes: string, x?: number, y?: number): number;
  /** The cards on screen, as JSON `CardView[]`. */
  cards(): string;
  /** Changes when the list `cards` gives changes, and only then (not on a pan or a drag). */
  cards_key(): number;
  /** What each card writes, as JSON `Record<noteId, CardText>`; redraws only when it changed. */
  set_card_texts(json: string): void;
  /** Whether something may be added now (false mid-gesture or while editing text). */
  can_insert(): boolean;
  /** The note of the card the user asked to open (double click, or Enter on it), once. */
  take_card_request(): string | undefined;
  elements(): string;
  render(force: boolean): boolean;
}

export interface CanvasModule {
  CanvasApp: {
    new (canvas: HTMLCanvasElement, seed: number): CanvasApp;
    /** The most cards one addition takes in (the picker's limit too). */
    max_cards_at_once(): number;
  };
}

const packages = import.meta.glob("./pkg/qn_canvas.js");

let loading: Promise<CanvasModule> | null = null;

/** Loads the canvas WebAssembly module once and shares it; a failed load is forgotten,
 * so the next call tries again. */
export function loadCanvasModule(): Promise<CanvasModule> {
  loading ??= (async () => {
    const load = packages["./pkg/qn_canvas.js"];
    if (!load) throw new Error(t("canvas:module_missing"));
    const mod = (await load()) as CanvasModule & { default: () => Promise<unknown> };
    await mod.default();
    return mod;
  })().catch((e: unknown) => {
    loading = null;
    throw e;
  });
  return loading;
}

/** A random seed from the OS RNG, as a float the binding accepts. */
export function randomSeed(): number {
  const b = new Uint32Array(2);
  crypto.getRandomValues(b);
  return b[0] * 2 ** 21 + (b[1] >>> 11);
}
