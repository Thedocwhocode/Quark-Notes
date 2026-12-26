import { useEffect, useRef, useState, useSyncExternalStore, type DragEvent, type MouseEvent } from "react";
import { Divider, Icon, IconButton, List, ListItem, Menu, MenuItem, Tooltip } from "../ui";
import type { CoverRendered, Folder, NoteKind, NoteSummary } from "../lib/types";
import type { IconName } from "../ui/icons";
import { CoverThumb } from "./CoverThumb";
import { ImageThumb } from "./ImageThumb";
import { getLocale, useT, type Locale } from "../i18n";
import { startNoteDrag } from "../lib/noteDrag";
import { noteSaves } from "../lib/noteSaves";

/** Two formatters per language, built once: the list formats a date for
 * every note on every render, and building a formatter costs far more than
 * using one. */
const formatters = new Map<Locale, { time: Intl.DateTimeFormat; date: Intl.DateTimeFormat }>();
/** The cached time and date formatters for `locale`, built on first use. */
function formattersFor(locale: Locale) {
  let f = formatters.get(locale);
  if (!f) {
    f = {
      time: new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" }),
      date: new Intl.DateTimeFormat(locale, { day: "2-digit", month: "short" }),
    };
    formatters.set(locale, f);
  }
  return f;
}

/** The hour for today, the day and month otherwise, in the app's language. */
export function formatWhen(ms: number, now = Date.now(), locale: Locale = getLocale()): string {
  const d = new Date(ms);
  // A time no date can hold (a damaged or forged value) shows as nothing,
  // rather than stopping the whole list from drawing.
  if (!Number.isFinite(d.getTime())) return "";
  const today = new Date(now).toDateString() === d.toDateString();
  const f = formattersFor(locale);
  return (today ? f.time : f.date).format(d);
}

/** Renders a search snippet, where the store marks hits with [ and ]. */
export function Snippet({ text }: { text: string }) {
  const parts = text.split(/(\[[^\]]*\])/g);
  return (
    <>
      {parts.map((p, i) =>
        p.startsWith("[") && p.endsWith("]") ? (
          <mark style={{ background: "var(--qn-mark)", color: "inherit", borderRadius: 4 }} key={i}>
            {p.slice(1, -1)}
          </mark>
        ) : (
          <span key={i}>{p}</span>
        ),
      )}
    </>
  );
}

/** "Salvo" beside the time of the note on screen, once something changed in it.
 * Notes save by themselves, and this is where the app says so. */
function SavedMark({ noteId }: { noteId: string }) {
  const { t } = useT();
  const state = useSyncExternalStore(noteSaves.subscribe, () => noteSaves.state(noteId));
  if (state !== "saving" && state !== "saved") return null;
  return (
    <span data-testid="saved-mark" style={{ marginRight: 6, whiteSpace: "nowrap" }}>
      {state === "saving" ? (
        t("notes:saving")
      ) : (
        <>
          <Icon name="check" size={13} style={{ verticalAlign: "-2px", marginInlineEnd: 2 }} />
          {t("notes:saved")}
        </>
      )}
    </span>
  );
}

/** The small mark beside a note that is not plain text. */
const KIND_ICON: Record<NoteKind, IconName> = {
  doc: "edit_note",
  canvas: "gesture",
  table: "table",
  mindmap: "hub",
  dashboard: "space_dashboard",
  code: "code",
  matrix: "grid_on",
  screening: "fact_check",
  manuscript: "menu_book",
};

/** The kinds of note the list's buttons create, in button order. */
const CREATED: NoteKind[] = ["doc", "canvas", "table", "mindmap", "dashboard", "code", "matrix", "screening", "manuscript"];

/** Rows drawn at a time. Each row costs a cover laid out and measured, so
 * a vault of thousands of notes drawn whole would hold the window for many
 * seconds; the next rows come as the list is scrolled near its end. */
export const ROWS_PER_STEP = 60;
/** How far below the visible part of the list the next rows are drawn. */
const AHEAD = "1200px 0px";

/** How many of `count` rows to draw: the first {@link ROWS_PER_STEP}, and as
 * many again each time the last one drawn comes near sight. It starts over
 * when `place` changes. `pane` holds the list. */
function useRowsDrawn(pane: { current: HTMLElement | null }, place: string, notes: NoteSummary[]): number {
  const count = notes.length;
  const [drawn, setDrawn] = useState({ place, rows: ROWS_PER_STEP });
  // Kept at once, so that coming back to a place starts over too.
  if (drawn.place !== place) setDrawn({ place, rows: ROWS_PER_STEP });
  const rows = drawn.place === place ? drawn.rows : ROWS_PER_STEP;
  // Another note may come to be the last one drawn, and it is the one to watch.
  const lastId = notes[Math.min(rows, count) - 1]?.id;
  useEffect(() => {
    if (rows >= count) return;
    const more = () => setDrawn({ place, rows: rows + ROWS_PER_STEP });
    const list = pane.current?.querySelector(".qn-list");
    const last = [...(list?.querySelectorAll(".qn-note-item") ?? [])].at(-1);
    // A webview without the watcher draws every row (slower, but still right).
    if (typeof IntersectionObserver === "undefined" || !list || !last) return more();
    const near = new IntersectionObserver((seen) => seen.some((e) => e.isIntersecting) && more(), {
      root: list,
      rootMargin: AHEAD,
    });
    near.observe(last);
    return () => near.disconnect();
  }, [pane, place, rows, count, lastId]);
  return Math.min(rows, count);
}

export interface NoteListProps {
  title: string;
  /** Tells this place from every other: two folders may have the same title. */
  place: string;
  notes: NoteSummary[];
  snippets?: Record<string, string>;
  /** Notes the search found by meaning only. */
  byMeaning?: Record<string, boolean>;
  /** The page of the note's PDF its snippet comes from, when it comes from a PDF. */
  pdfPages?: Record<string, number>;
  /** The note's image the search matched by meaning (attachment id); its snippet is the image's name. */
  images?: Record<string, string>;
  /** Notes whose match is a figure on the PDF page in `pdfPages`, read as a picture. */
  figures?: Record<string, boolean>;
  /** Each note's cover, drawn; a note without one shows none. */
  covers?: Record<string, CoverRendered>;
  selectedId: string | null;
  folders: Folder[];
  inTrash: boolean;
  canCreate: boolean;
  onSelect: (id: string) => void;
  onCreate: (kind: NoteKind) => void;
  onPin: (n: NoteSummary) => void;
  /** Marks the note sensitive or takes its own mark off (phase 20, 8b). */
  onSensitive?: (n: NoteSummary) => void;
  onShare?: (n: NoteSummary) => void;
  onMove: (n: NoteSummary, folderId: string | null) => void;
  onTrash: (n: NoteSummary) => void;
  onRestore: (n: NoteSummary) => void;
  onPurge: (n: NoteSummary) => void;
  /** Whether the library view of this place is on; the toggle shows only with `onLibrary`. */
  library?: boolean;
  onLibrary?: () => void;
}

/** The list of notes beside the editor: titles, excerpts or search snippets, covers and
 * dates, each note's menu (pin, move, share, trash or restore) and the buttons for a new
 * note or canvas. */
export function NoteList(props: NoteListProps) {
  const { place, title, notes, snippets, byMeaning, pdfPages, images, figures, covers, selectedId, folders, inTrash, canCreate, onSelect, onCreate, library, onLibrary } = props;
  const { t, locale } = useT();
  const [menu, setMenu] = useState<{ el: HTMLElement; note: NoteSummary } | null>(null);
  const [moveMenu, setMoveMenu] = useState<{ el: HTMLElement; note: NoteSummary } | null>(null);
  const pane = useRef<HTMLDivElement>(null);
  const drawn = useRowsDrawn(pane, place, notes);

  return (
    <div ref={pane} style={{ height: "100%", display: "flex", flexDirection: "column", background: "var(--qn-list)", borderRight: "1px solid var(--md-sys-color-outline-variant)" }}>
      <div style={{ display: "flex", alignItems: "center", paddingLeft: 20, paddingRight: 14, paddingTop: 16, paddingBottom: canCreate ? 0 : 8, gap: 4 }}>
        <p className="qn-text" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontWeight: 700, flex: 1 }}>
          {title}
        </p>
        {onLibrary && (
          <Tooltip title={t("library:show")}>
            <IconButton size="small" toggle selected={!!library} onClick={onLibrary} label={t("library:show")} icon="table_chart" />
          </Tooltip>
        )}
      </div>
      {canCreate && (
        // The buttons for a new note sit on their own row, so the place's
        // title keeps the width of the pane however many kinds there are.
        <div className="qn-tool-row" style={{ padding: "0 15px 8px 14px" }}>
          {CREATED.map((kind) => {
            // The plain note's button says just "new note"; the others
            // name their kind and say what it holds.
            const label = kind === "doc" ? t("notes:new_note") : t(`notes:new_${kind}`);
            return (
              <Tooltip key={kind} title={kind === "doc" ? label : t(`notes:new_${kind}_hint`)}>
                <IconButton size="small" onClick={() => onCreate(kind)} label={label} icon={KIND_ICON[kind]} />
              </Tooltip>
            );
          })}
        </div>
      )}
      <List total={notes.length || undefined} style={{ flex: 1, overflow: "auto", padding: "0 8px" }}>
        {notes.slice(0, drawn).map((n) => (
          <ListItem
            key={n.id}
            selected={n.id === selectedId}
            onClick={() => onSelect(n.id)}
            onContextMenu={(e: MouseEvent<HTMLElement>) => {
              e.preventDefault();
              setMenu({ el: e.currentTarget, note: n });
            }}
            className="qn-note-item"
            data-testid="note-item"
            // Outside the trash a note can be dragged onto a board, which
            // pins a card for it (phase 18, deliverable 4a), or into a folder.
            draggable={!inTrash}
            onDragStart={inTrash ? undefined : (e: DragEvent<HTMLElement>) => startNoteDrag(e, n.id, n.title || t("notes:untitled"))}
          >
            <div style={{ display: "flex", gap: 10, minWidth: 0 }}>
              {/* A cover can carry the note's words: none for a guarded one. */}
              {!n.guarded && covers?.[n.id] && <CoverThumb cover={covers[n.id]} width={38} inTurn />}
              {images?.[n.id] && !n.guarded && <ImageThumb id={images[n.id]} name={snippets?.[n.id] ?? ""} side={38} />}
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
                  {n.kind !== "doc" && (
                    <Icon name={KIND_ICON[n.kind]} size={15} style={{ color: "var(--md-sys-color-on-surface-variant)" }} />
                  )}
                  <p className="qn-text" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontWeight: 650, fontSize: 14, flex: 1 }}>
                    {n.title || t("notes:untitled")}
                  </p>
                  {n.guarded && (
                    <span role="img" aria-label={t("notes:sensitive")} title={t("notes:sensitive")} style={{ display: "inline-flex" }}>
                      <Icon name="lock" size={14} style={{ color: "var(--md-sys-color-on-surface-variant)" }} />
                    </span>
                  )}
                  {n.pinned && <Icon name="keep_fill" size={14} style={{ color: "var(--md-sys-color-primary)" }} />}
                </div>
                <p className="qn-text" style={{ fontSize: 13, color: "var(--md-sys-color-on-surface-variant)", display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden", marginTop: 2 }}>
                  <span style={{ marginRight: 6 }}>
                    {formatWhen(n.updated_at, Date.now(), locale)}
                  </span>
                  {n.id === selectedId && !inTrash && <SavedMark noteId={n.id} />}
                  {byMeaning?.[n.id] && (
                    <span style={{ color: "var(--md-sys-color-primary)", fontWeight: 600, marginRight: 6 }}>
                      {t("notes:by_meaning")}
                    </span>
                  )}
                  {pdfPages?.[n.id] && (
                    <span style={{ color: "var(--md-sys-color-primary)", fontWeight: 600, marginRight: 6 }}>
                      {figures?.[n.id]
                        ? t("notes:in_pdf_figure", { page: pdfPages[n.id] })
                        : t("notes:in_pdf_page", { page: pdfPages[n.id] })}
                    </span>
                  )}
                  {images?.[n.id] && (
                    <span style={{ color: "var(--md-sys-color-primary)", fontWeight: 600, marginRight: 6 }}>
                      {t("notes:in_image")}
                    </span>
                  )}
                  {/* A sensitive note shows its title only: no passage of its text. */}
                  {n.guarded ? null : snippets?.[n.id] ? <Snippet text={snippets[n.id]} /> : n.excerpt}
                </p>
              </div>
            </div>
          </ListItem>
        ))}
        {notes.length === 0 && (
          <p className="qn-text" style={{ padding: 24, textAlign: "center", fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
            {inTrash ? t("notes:trash_empty") : t("notes:none_here")}
          </p>
        )}
      </List>
      <Menu anchor={menu?.el} open={!!menu} onClose={() => setMenu(null)}>
        {menu && !inTrash && [
          <MenuItem key="pin" onClick={() => { props.onPin(menu.note); setMenu(null); }}>
            {menu.note.pinned ? t("notes:unpin") : t("notes:pin")}
          </MenuItem>,
          ...(props.onSensitive
            ? [
                <MenuItem key="sensitive" onClick={() => { props.onSensitive?.(menu.note); setMenu(null); }}>
                  {menu.note.sensitive ? t("notes:unmark_sensitive") : t("notes:mark_sensitive")}
                </MenuItem>,
              ]
            : []),
          <MenuItem key="move" onClick={() => { setMoveMenu({ el: menu.el, note: menu.note }); setMenu(null); }}>
            {t("notes:move_to")}
          </MenuItem>,
          ...(props.onShare
            ? [
                <MenuItem key="share" onClick={() => { props.onShare?.(menu.note); setMenu(null); }}>
                  {t("notes:share")}
                </MenuItem>,
              ]
            : []),
          <Divider key="d" />,
          <MenuItem key="trash" onClick={() => { props.onTrash(menu.note); setMenu(null); }} tone="error">
            {t("notes:to_trash")}
          </MenuItem>,
        ]}
        {menu && inTrash && [
          <MenuItem key="restore" onClick={() => { props.onRestore(menu.note); setMenu(null); }}>
            {t("notes:restore")}
          </MenuItem>,
          <MenuItem key="purge" onClick={() => { props.onPurge(menu.note); setMenu(null); }} tone="error">
            {t("notes:purge")}
          </MenuItem>,
        ]}
      </Menu>
      <Menu anchor={moveMenu?.el} open={!!moveMenu} onClose={() => setMoveMenu(null)}>
        <MenuItem onClick={() => { if (moveMenu) props.onMove(moveMenu.note, null); setMoveMenu(null); }}>{t("notes:no_folder")}</MenuItem>
        {folders.map((f) => (
          <MenuItem key={f.id} onClick={() => { if (moveMenu) props.onMove(moveMenu.note, f.id); setMoveMenu(null); }}>
            {f.name}
          </MenuItem>
        ))}
      </Menu>
    </div>
  );
}
