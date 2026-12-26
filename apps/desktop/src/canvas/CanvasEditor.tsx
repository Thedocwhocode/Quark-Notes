// The infinite whiteboard. Drawing, hit testing, selection and undo all run
// in Rust (crates/qn-canvas, compiled to WebAssembly); this component only
// forwards input, overlays a text box while typing, shows the toolbars and
// stores what changed in the encrypted vault. Note cards (phase 18,
// deliverable 4a): a note dragged from the list, or picked with "Adicionar
// notas", becomes a card that shows the note as it is now, and opens it
// beside the board on a double click.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { Alert, Button, Divider, Icon, IconButton, Progress, Snackbar, Tooltip, useDark } from "../ui";
import { useApi } from "../lib/context";
import { useT } from "../i18n";
import { PlaygroundButton, ShareButton } from "../components/ShareButton";
import { isTyping } from "../lib/typing";
import { errorText } from "../lib/api";
import { noteSaves } from "../lib/noteSaves";
import type { NoteSummary } from "../lib/types";
import { carriesNote, droppedNote } from "../lib/noteDrag";
import { noteCache } from "../editor/noteLinks";
import { NoteTickPicker } from "../components/NoteTickPicker";
import { SensitiveLock } from "../components/SensitiveLock";
import { useSensitiveOpen, useSensitiveUnlock } from "../lib/sensitive";
import { Persister } from "./persist";
import { NoteCards, cardTexts } from "./NoteCards";
import { CardPanel } from "./CardPanel";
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
  type CardView,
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

type CanvasEditorProps = {
  noteId: string;
  onSummary: (n: NoteSummary) => void;
  remoteVersion?: number;
  /** Goes up when the vault changed (a sync): the cards read their notes again. */
  vaultVersion?: number;
  onShare?: () => void;
  onPlayground?: () => void;
  /** Leaves the board for note `id` (a card's note that is not text, or "Abrir a nota"). */
  onOpenNote?: (id: string) => void;
  /** The editor of text note `id`, shown beside the board when its card is
   * opened; it calls `onSummary` as the note is saved, so the card and the
   * panel's title follow what is typed. */
  noteEditor?: (id: string, readOnly: boolean, onSummary: (note: NoteSummary) => void) => ReactNode;
};

/** The whiteboard of canvas note `noteId`: draws with the Rust canvas module, shows the
 * tools, style panel and dialogs, and stores what changed in the vault. Another device's
 * change comes in when `remoteVersion` goes up. */
export function CanvasEditor({ noteId, onSummary, remoteVersion = 0, vaultVersion = 0, onShare, onPlayground, onOpenNote, noteEditor }: CanvasEditorProps) {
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
  // The cards on screen, and the notes they stand for as last read.
  const [cards, setCards] = useState<CardView[]>([]);
  const cardsKey = useRef<number | null>(null);
  // The most cards one addition takes in, as the board says (picker limit).
  const [maxCards, setMaxCards] = useState(0);
  const cache = useMemo(() => noteCache((ids) => api.noteLinkTitles(ids)), [api]);
  const [cardNotes, setCardNotes] = useState<ReadonlyMap<string, NoteSummary | null>>(new Map());
  const [readVersion, setReadVersion] = useState(0);
  // Saves from the panel, counted, and the count at each note's last save:
  // a read of the vault started before a save never undoes it on its card.
  const saveSeq = useRef(0);
  const savedAt = useRef(new Map<string, number>());
  const [pickerOpen, setPickerOpen] = useState(false);
  const [panel, setPanel] = useState<{ note: NoteSummary; readOnly: boolean } | null>(null);
  // The cards' text as last handed to the board (JSON), for a board loaded later.
  const textsJson = useRef("{}");
  const panelRef = useRef(panel);
  panelRef.current = panel;
  // The card's note beside the board follows the drawer of sensitive
  // notes (phase 20, 8b2b3): a guarded one shows the password box instead
  // of its editor while the drawer is closed, as it does in its own place.
  const drawer = useSensitiveOpen();
  const unlock = useSensitiveUnlock();
  const drawerWas = useRef(drawer);
  const drawerNow = useRef(drawer);
  drawerNow.current = drawer;
  // The card's note whose guard is in doubt since the drawer last closed,
  // or since the vault changed with it closed: it stays locked until a
  // fresh read says it is open, even if that read fails, since a mark may
  // have come after the panel opened.
  const [doubted, setDoubted] = useState<string | null>(null);
  // Each read of the guard counts: one that a newer read overtook (a sync
  // after the drawer closed) changes nothing when it lands, so an older
  // "open" never lifts a newer doubt.
  const guardReads = useRef(0);
  // Takes from a fresh read of the open card's note `open` only its guard,
  // never its title or words (a save from the panel that landed meanwhile
  // keeps them), and lifts the doubt when it reads as open; only when it is
  // the newest read (`read`).
  const takeGuard = useCallback((open: string, fresh: NoteSummary, read: number) => {
    if (read !== guardReads.current) return;
    setPanel((p) =>
      p && p.note.id === open
        ? { ...p, note: { ...p.note, folder_id: fresh.folder_id, sensitive: fresh.sensitive, guarded: fresh.guarded } }
        : p,
    );
    if (!fresh.guarded && !fresh.sensitive) setDoubted((d) => (d === open ? null : d));
  }, []);

  const fail = useCallback((e: unknown) => setError(errorText(e)), []);

  // Each opening of a card counts. One that a newer opening, the panel
  // closing, a change in the vault or leaving the board overtook while it
  // waited on the vault drops what it read, so it never brings back a note
  // as it was before (say, before it went to the trash) or a closed panel.
  const openSeq = useRef(0);

  // Opens a card's note: a text note beside the board, any other kind in
  // its own place, and a note this vault lacks only says so.
  const openCard = useCallback(
    async (id: string) => {
      const seq = ++openSeq.current;
      const current = () => seq === openSeq.current;
      try {
        const note = (await cache.read([id])).get(id) ?? null;
        if (!current()) return;
        if (!note) return setNotice(t("canvas:card_missing_open"));
        if (note.kind === "doc" && !note.trashed && noteEditor) {
          const writable = await api.noteWritable(id);
          if (current()) setPanel({ note, readOnly: !writable });
        } else onOpenNote?.(id);
      } catch (e) {
        if (current()) fail(e);
      }
    },
    [api, cache, noteEditor, onOpenNote, fail, t],
  );
  // `sync` is built once; it reaches the current `openCard` through here.
  const openCardRef = useRef(openCard);
  openCardRef.current = openCard;

  // The board's cards after it drew a frame. The board gives a short key
  // that changes only when a card comes, goes or changes place in the
  // drawing order, so the list is built and React hears of it only then,
  // not on every frame of a pan or a drag.
  const refreshCards = useCallback(() => {
    const app = appRef.current;
    if (!app) return;
    const key = app.cards_key();
    if (key === cardsKey.current) return;
    cardsKey.current = key;
    setCards(JSON.parse(app.cards()) as CardView[]);
  }, []);

  // After any input: store changes, open the text box if asked, refresh UI.
  const sync = useCallback(() => {
    const app = appRef.current;
    if (!app) return;
    const changes = JSON.parse(app.take_changes()) as CanvasChange[];
    persistRef.current?.push(changes);
    const req = app.take_text_request();
    if (req) setText(JSON.parse(req) as TextEditInfo);
    const card = app.take_card_request();
    if (card) void openCardRef.current(card);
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
    const persister = new Persister(noteId, (puts, removes) => api.canvasApply(noteId, puts, removes), onSummary, fail);
    persistRef.current = persister;
    (async () => {
      try {
        const [mod, stored] = await Promise.all([loadCanvasModule(), api.canvasElements(noteId)]);
        await document.fonts?.load?.('20px "Caveat Variable"').catch(() => undefined);
        if (!alive || !canvasRef.current || !wrapRef.current) return;
        const app = new mod.CanvasApp(canvasRef.current, randomSeed());
        appRef.current = app;
        setMaxCards(mod.CanvasApp.max_cards_at_once());
        const elements: unknown[] = [];
        for (const e of stored) {
          try {
            elements.push(JSON.parse(e.json));
          } catch {
            // Skip an unreadable element instead of losing the whole board.
          }
        }
        app.load(JSON.stringify(elements));
        app.set_card_texts(textsJson.current);
        const fit = () => {
          const r = wrapRef.current?.getBoundingClientRect();
          if (r) app.resize(r.width, r.height, window.devicePixelRatio || 1);
        };
        fit();
        app.zoom_to_fit();
        observer = new ResizeObserver(() => {
          fit();
          app.render(true);
          refreshCards();
        });
        observer.observe(wrapRef.current);
        const loop = () => {
          if (app.render(false)) refreshCards();
          frame = requestAnimationFrame(loop);
        };
        loop();
        sync();
        // The board is on screen as the vault kept it: a change lost before
        // is gone. Not earlier, or an opening that fails would hide the loss.
        noteSaves.reread(noteId);
        // Not from a search being typed while the board loaded.
        if (!isTyping()) wrapRef.current.focus();
      } catch (e) {
        if (alive) setFailed(errorText(e));
      }
    })();
    return () => {
      alive = false;
      // Leaving the board: a card still opening opens nothing.
      openSeq.current += 1;
      cancelAnimationFrame(frame);
      observer?.disconnect();
      const app = appRef.current;
      appRef.current = null;
      if (app) {
        persister.push(JSON.parse(app.take_changes()) as CanvasChange[]);
        app.free();
      }
      persister.release();
    };
  }, [api, noteId, onSummary, fail, sync, refreshCards]);

  // The notes of the board's cards, read once each (the cache keeps them)
  // and again when the vault changed (a sync, or a note trashed, restored
  // or purged here).
  const wanted = useMemo(() => [...new Set(cards.map((c) => c.note))].sort().join(","), [cards]);
  const pinned = useMemo(() => new Set(cards.map((c) => c.note)), [cards]);
  useEffect(() => {
    if (vaultVersion === 0) return;
    // A card opening that read the vault before this change is out of date.
    openSeq.current += 1;
    cache.forget();
    setReadVersion((v) => v + 1);
    // The note open beside the board may be the one that went to the trash
    // or left the vault: its panel then closes instead of editing a note
    // that is no longer there.
    const open = panelRef.current?.note.id;
    if (!open) return;
    // With the drawer closed, the change may have marked it (phase 20,
    // 8b2b3): locked until the read says otherwise.
    if (!drawerNow.current) setDoubted(open);
    const guardRead = ++guardReads.current;
    let live = true;
    cache.read([open]).then(
      (read) => {
        const note = read.get(open);
        if (!live) return;
        if (note && !note.trashed) return takeGuard(open, note, guardRead);
        setPanel((p) => (p && p.note.id === open ? null : p));
        setNotice(t("canvas:card_panel_gone"));
      },
      (e: unknown) => live && fail(e),
    );
    return () => {
      live = false;
    };
  }, [cache, vaultVersion, fail, t, takeGuard]);
  useEffect(() => {
    if (!wanted) return;
    let live = true;
    // A note saved in the panel while this read waited keeps what was
    // saved: the read may hold the note as it was before the save.
    const from = saveSeq.current;
    cache.read(wanted.split(",")).then(
      (read) =>
        live &&
        setCardNotes((had) => {
          const next = new Map(had);
          for (const [id, note] of read) if ((savedAt.current.get(id) ?? 0) <= from) next.set(id, note);
          return next;
        }),
      (e: unknown) => live && fail(e),
    );
    return () => {
      live = false;
    };
  }, [cache, wanted, readVersion, fail]);

  // Pins cards for `ids` (never the board itself), at the screen point
  // `(x, y)` of a drop or else where the board finds room, and says how
  // many came in.
  const addCards = (ids: string[], x?: number, y?: number) => {
    const pins = ids.filter((id) => id !== noteId);
    if (pins.length === 0) return;
    // A drop with no position on screen counts as no drop point.
    const at = Number.isFinite(x) && Number.isFinite(y) ? ([x, y] as const) : ([undefined, undefined] as const);
    // "Busy" only when the board turns additions away (mid-gesture or while
    // a text is being edited); notes it already shows add nothing, silently.
    let count = 0;
    let busy = false;
    run((app) => {
      busy = !app.can_insert();
      if (!busy) count = app.insert_cards(JSON.stringify(pins), ...at);
    });
    if (busy) setNotice(t("canvas:cards_busy"));
    else if (count > 0) setNotice(t("canvas:cards_added", { count }));
    wrapRef.current?.focus();
  };

  // The picker lists every note but the board itself.
  const notThisBoard = useCallback((n: NoteSummary) => n.id !== noteId, [noteId]);
  const pickWords = useMemo(
    () => ({
      title: t("canvas:pick_title"),
      filter: t("canvas:pick_filter"),
      add: (count: number) => t("canvas:pick_add", { count }),
      over: (count: number) => t("canvas:pick_over", { count, max: maxCards }),
      full: t("canvas:pick_full", { max: maxCards }),
      loading: t("canvas:pick_loading"),
      noneMatch: t("canvas:pick_none_match"),
      empty: t("canvas:pick_empty"),
      order: (n: number) => t("canvas:pick_order", { n }),
      untitled: t("canvas:card_untitled"),
    }),
    [t, maxCards],
  );
  const cardWords = useMemo(
    () => ({ untitled: t("canvas:card_untitled"), missing: t("canvas:card_missing"), trashed: t("canvas:card_trashed"), list: t("canvas:cards_list") }),
    [t],
  );

  // The text each card writes, handed to the board whenever a note is read
  // again or the language changes; the board redraws only when it differs.
  const texts = useMemo(() => cardTexts(cardNotes, cardWords), [cardNotes, cardWords]);
  useEffect(() => {
    textsJson.current = JSON.stringify(texts);
    appRef.current?.set_card_texts(textsJson.current);
  }, [texts]);

  // The note open beside the board was saved: its card and the panel's
  // title follow it at once, without asking the vault again.
  const panelSaved = useCallback(
    (note: NoteSummary) => {
      saveSeq.current += 1;
      savedAt.current.set(note.id, saveSeq.current);
      cache.remember(note);
      setCardNotes((had) => (had.has(note.id) ? new Map(had).set(note.id, note) : had));
      setPanel((open) => (open && open.note.id === note.id ? { ...open, note } : open));
    },
    [cache],
  );
  // When the drawer closes, the open card's note is read again, so a mark
  // made on it (or on a folder above it) since it opened locks it too.
  useEffect(() => {
    const shut = drawerWas.current && !drawer;
    drawerWas.current = drawer;
    if (drawer) setDoubted(null);
    const open = panelRef.current?.note.id;
    if (!shut || !open) return;
    setDoubted(open);
    const guardRead = ++guardReads.current;
    api
      .noteLinkTitles([open])
      .then((found) => {
        const fresh = found.find((n) => n.id === open);
        if (fresh) takeGuard(open, fresh, guardRead);
      })
      // A failed read leaves it locked: the doubt stands.
      .catch(() => {});
  }, [api, drawer, takeGuard]);
  const panelLocked =
    !!panel && !drawer && (panel.note.guarded || panel.note.sensitive || doubted === panel.note.id);

  const closePanel = () => {
    openSeq.current += 1;
    setPanel(null);
    wrapRef.current?.focus();
  };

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
      <div style={{ position: "absolute", inset: 0, outline: "none", filter: dark ? DARK_FILTER : "none" }}
        ref={wrapRef}
        tabIndex={0}
        role="application"
        aria-roledescription={t("canvas:board_role")}
        aria-label={t("canvas:board")}
        onKeyDown={onKeyDown}
        onKeyUp={onKeyUp}
        // A note dragged from the list lands as a card where it is dropped.
        onDragOver={(e) => {
          if (!carriesNote(e)) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = "copy";
        }}
        onDrop={(e) => {
          const id = droppedNote(e);
          if (!id) return;
          e.preventDefault();
          const [x, y] = point(e);
          addCards([id], x, y);
        }}>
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

      <NoteCards
        cards={cards}
        texts={texts}
        label={cardWords.list}
        openLabel={(name) => t("canvas:card_open", { name })}
        onOpen={(note) => void openCard(note)}
      />

      {!ui && (
        <div style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center" }}>
          <Progress kind="circular" size={24} aria-label={t("canvas:loading")} />
        </div>
      )}

      {/* What floats over the top of the board. In a narrow window the tools
          take a second line, and what is under them moves down with them. */}
      <div className="qn-cv-top">
        <div className="qn-cv-bar">
          {ui && (
            <div
              className="qn-paper qn-cv-tools"
              role="toolbar"
              aria-label={t("canvas:tools")}
            >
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
              <Tooltip title={t("canvas:cards_hint")}>
                <IconButton label={t("canvas:cards_add")} icon="note_add" iconSize={20} onClick={() => setPickerOpen(true)} />
              </Tooltip>
            </div>
          )}
          {(onShare || onPlayground) && (
            <div className="qn-paper qn-outline qn-cv-share">
              {onPlayground && <PlaygroundButton onClick={onPlayground} />}
              {onShare && <ShareButton onClick={onShare} />}
            </div>
          )}
        </div>
        <div className="qn-cv-body">
          {ui && (
            <StylePanel
              state={ui}
              onStyle={(s: CanvasStyle) => run((app) => app.set_style(JSON.stringify(s)))}
              onReorder={(f, end) => run((app) => app.reorder(f, end))}
              onDuplicate={() => run((app) => app.duplicate())}
              onDelete={() => run((app) => app.delete_selection())}
              onLock={() => run((app) => app.toggle_lock())}
            />
          )}
          {panel && noteEditor && (
            <CardPanel
              note={panel.note}
              editor={
                !panelLocked ? (
                  noteEditor(panel.note.id, panel.readOnly, panelSaved)
                ) : unlock ? (
                  // Keyed by the note, so the box starts empty for each one.
                  <SensitiveLock key={`lock:${panel.note.id}`} title={panel.note.title} unlock={unlock} />
                ) : (
                  <p className="qn-text qn-muted" style={{ padding: 16 }}>
                    {t("errors:sensitive_locked")}
                  </p>
                )
              }
              onOpen={onOpenNote && (() => onOpenNote(panel.note.id))}
              onClose={closePanel}
            />
          )}
        </div>
      </div>

      {ui && (
        <>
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
        onBoard={onSummary}
        onDone={(_count, cut) => {
          setDiagramOpen(false);
          setNotice(cut ? t("canvas:diagram_done_cut") : t("canvas:diagram_done"));
          wrapRef.current?.focus();
        }}
      />
      <ArrangeDialog
        open={arrangeOpen}
        noteId={noteId}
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
      <NoteTickPicker
        open={pickerOpen}
        have={pinned}
        room={maxCards}
        accept={notThisBoard}
        words={pickWords}
        onClose={() => {
          setPickerOpen(false);
          wrapRef.current?.focus();
        }}
        onAdd={(ids) => addCards(ids)}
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
