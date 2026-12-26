// The PDF reader (phase 16, deliverable 1): reads a PDF kept in the vault
// and turns marked passages into notes. Opened from a PDF's chip ("Ler")
// or from a note a mark made ("Abrir no PDF"), it fills the window, shows
// the pages one under the other, and lists the file's marks at the side.
//
// What it never does: write the file to disk (the bytes go from the vault
// to the engine in memory, and the copy it reads is the clean one the
// isolated reader process made, never the file as it came in), run the
// PDF's scripts, follow its links or fill its forms. A mark is kept in the
// vault, beside the file, so the PDF itself is never changed and the mark
// comes to the other devices with sync.
//
// To mark: select a passage on one page and press "Destacar". The core
// makes a text note with the passage, its citation (ABNT, from the
// article's reference, with the page) and a way back here, and the mark
// shows on the page from then on. The cards button beside a mark in the
// list makes it a spaced review card (phase 16, deliverable 4a), studied
// in the Review tab.
//
// Ctrl+F (Command+F on a Mac) looks for words in the whole file, drawn or
// not, and takes the reader from one match to the next (`useFind`).
//
// Only the pages near the screen are drawn, and a page that scrolls far
// away gives its picture back, so a book of five hundred pages costs about
// as much memory as a short article.
//
// Analogy: a reading room with a highlighter that writes on tracing paper.
// The library's book is never marked; your tracing goes in your folder,
// with a slip naming the book and the page, and lies over the same page
// whenever you open it again, on any desk.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { Alert, Button, IconButton, Progress, Tooltip } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import type { Highlight, HighlightRect, NoteSummary } from "../lib/types";
import { openPdf, PdfError, type PdfDoc, type PdfPage } from "./engine";
import { boxesOf, piecesOf } from "./find";
import { FindBar } from "./FindBar";
import { useFind, type FindSpot, type PageFinds } from "./useFind";
import { isApple, keysLabel } from "../lib/shortcutKeys";
import { MAX_HIGHLIGHT_CHARS, MAX_HIGHLIGHT_RECTS, passageOf, rangeText, toFractions, tooLong } from "./geometry";
import "./reader.css";

/** What to open: a file of the vault, at a page, maybe on one of its marks. */
export interface ReadingTarget {
  attachment: string;
  name: string;
  page: number;
  /** A mark to point out on arrival (the one a note came from). */
  highlight?: string | null;
}

/** The zoom steps, as a share of the page's printed size. */
const ZOOMS = [0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3];
const START_ZOOM = 1.25;

/** How far beyond the screen a page starts being drawn, so it is ready
 * before it scrolls into view. */
const AHEAD = "800px 0px";

/** The marks in reading order: by page, then from the top of the page down
 * (the order the core gives them in). */
function inOrder(marks: Highlight[]): Highlight[] {
  return [...marks].sort((a, b) => a.page - b.page || (a.rects[0]?.y ?? 0) - (b.rects[0]?.y ?? 0) || a.created_at - b.created_at);
}

/** The page element (`data-page`) holding `node`, if any. */
function pageOf(node: Node | null): HTMLElement | null {
  const el = node instanceof Element ? node : (node?.parentElement ?? null);
  return el?.closest<HTMLElement>("[data-page]") ?? null;
}

/** Shuts everything outside `root` away from the keyboard, the mouse and
 * screen readers (`inert`) while the reader is open, so Tab cannot wander
 * into the workspace behind it. Gives back how to undo it: each element
 * goes back to how it was, and an element that was already inert stays so.
 * Analogy: drawing the curtains round the reading room while you read. */
function shutOutside(root: HTMLElement): () => void {
  const shut: HTMLElement[] = [];
  for (let el: HTMLElement | null = root; el && el !== document.body; el = el.parentElement) {
    for (const other of Array.from(el.parentElement?.children ?? [])) {
      if (other !== el && other instanceof HTMLElement && !other.inert) {
        other.inert = true;
        shut.push(other);
      }
    }
  }
  return () => {
    for (const el of shut) el.inert = false;
  };
}

// What Tab can stop on inside the reader: plain controls, and the Material
// buttons the reader is built from (each one a single stop, its own inner
// button hidden in its shadow root).
export const TAB_STOPS = [
  "a[href]",
  "button",
  "input",
  "select",
  "textarea",
  "md-outlined-text-field",
  "md-filled-button",
  "md-filled-tonal-button",
  "md-outlined-button",
  "md-text-button",
  "md-icon-button",
  "md-filled-icon-button",
  "md-filled-tonal-icon-button",
]
  .map((tag) => `${tag}:not([disabled])`)
  .concat('[tabindex]:not([tabindex="-1"])')
  .join(", ");

/** Keeps Tab inside `root`: Tab on its last stop goes to the first, and
 * Shift+Tab on its first stop goes to the last. With the page behind made
 * inert, this is what stops the focus from leaving the reader for the
 * window itself (where nothing would show it) on the way round. */
function keepTabInside(e: ReactKeyboardEvent<HTMLElement>, root: HTMLElement) {
  if (e.key !== "Tab") return;
  const stops = Array.from(root.querySelectorAll<HTMLElement>(TAB_STOPS));
  if (stops.length === 0) return;
  const first = stops[0];
  const last = stops[stops.length - 1];
  const here = document.activeElement;
  const inside = here instanceof HTMLElement && root.contains(here);
  if (e.shiftKey ? !inside || here === first : !inside || here === last) {
    e.preventDefault();
    (e.shiftKey ? last : first).focus();
  }
}

/** Reads `target`. `readOnly` shows the marks without letting new ones be
 * made or old ones removed (a note shared with you to read); "unknown"
 * (the answer still on its way) holds the controls back the same way,
 * without saying the note is read-only. A note a mark
 * made is handed to `onNoteMade`; `onOpenNote` opens a mark's note (the
 * reader closes first). `revision` changes whenever the note holding the
 * file's marks changes (a mark made or removed on another device): the
 * marks are read again, and the file stays open. `cardsVersion` changes
 * when the account's task list changes (where review cards are kept, so a
 * card made or taken out on another device): which marks are cards is read
 * again. */
export function PdfReader({
  target,
  readOnly = false,
  revision = 0,
  cardsVersion = 0,
  onClose,
  onOpenNote,
  onNoteMade,
}: {
  target: ReadingTarget;
  readOnly?: boolean | "unknown";
  revision?: number;
  cardsVersion?: number;
  onClose: () => void;
  onOpenNote: (id: string) => void;
  onNoteMade: (note: NoteSummary) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  // Marks can be made or removed only once the note is known to be writable.
  const locked = readOnly !== false;
  const [doc, setDoc] = useState<PdfDoc | null>(null);
  // The first page's size, used for every page until its own is known.
  const [guess, setGuess] = useState<{ width: number; height: number } | null>(null);
  // Why the file did not open (a PdfError, or the vault's error).
  const [problem, setProblem] = useState<unknown>(null);
  const [scale, setScale] = useState(START_ZOOM);
  const [current, setCurrent] = useState(target.page);
  const [marks, setMarks] = useState<Highlight[]>([]);
  // Which marks are spaced review cards (phase 16, deliverable 4a). The
  // cards are the person's own, kept in their task list, so a mark on a note
  // shared to read can be studied too.
  const [cards, setCards] = useState<ReadonlySet<string>>(new Set());
  // Counts card changes made here, so a read of the cards that started
  // before one does not undo it when it arrives after it.
  const cardWrites = useRef(0);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [panel, setPanel] = useState(true);
  // The passage selected on a page, kept apart from the window's selection
  // so pressing a button that moves the focus does not lose it.
  const picked = useRef<Range | null>(null);
  const [hasPick, setHasPick] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
  // One watcher for all the pages, telling each whether it is near the screen.
  const [observer, setObserver] = useState<IntersectionObserver | null>(null);
  const nearness = useRef(new Map<Element, (near: boolean) => void>());
  const closeRef = useRef<HTMLElement | null>(null);
  const dialog = useRef<HTMLDivElement>(null);
  const pages = useRef(new Map<number, HTMLDivElement>());
  const currentRef = useRef(current);
  currentRef.current = current;
  // The target page is scrolled to once on arrival, then again once its
  // real size is known (pages above it may have been a guess).
  const arrived = useRef(false);
  // The search: open or not, and the words, which stay for the next opening.
  const [finding, setFinding] = useState(false);
  const [query, setQuery] = useState("");
  const findField = useRef<HTMLElement | null>(null);
  const findButton = useRef<HTMLElement | null>(null);
  // The match last brought into view, so a page drawn again later (on the way
  // back from another one, say) does not pull the view to it.
  const spotShown = useRef<FindSpot | null>(null);

  // Open the file: its clean copy, straight from the vault into memory.
  useEffect(() => {
    let alive = true;
    let opened: PdfDoc | null = null;
    setDoc(null);
    setProblem(null);
    void (async () => {
      try {
        const bytes = new Uint8Array(await api.attachmentView(target.attachment));
        const d = await openPdf(bytes);
        if (!alive) return void d.destroy();
        opened = d;
        const first = await d.page(1);
        if (!alive) return;
        setGuess({ width: first.width, height: first.height });
        setDoc(d);
      } catch (e) {
        if (alive) setProblem(e ?? new PdfError("failed"));
      }
    })();
    return () => {
      alive = false;
      void opened?.destroy();
    };
  }, [api, target.attachment]);

  // The file's marks, read again whenever the note holding them changes.
  useEffect(() => {
    let alive = true;
    api.pdfHighlights(target.attachment).then(
      (list) => alive && setMarks(inOrder(list)),
      (e: unknown) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [api, target.attachment, revision]);

  // The marks that are review cards, read again with the marks and when the
  // task list holding the cards changes.
  useEffect(() => {
    let alive = true;
    const writes = cardWrites.current;
    api.reviewMarks(target.attachment).then(
      (ids) => alive && writes === cardWrites.current && setCards(new Set(ids)),
      (e: unknown) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [api, target.attachment, revision, cardsVersion]);

  const pageCount = doc?.pages ?? 0;
  const goTo = useCallback((n: number, smooth = false) => {
    pages.current.get(n)?.scrollIntoView({ block: "start", behavior: smooth ? "smooth" : "auto" });
  }, []);

  // Arrive at the page asked for, as soon as the pages are laid out.
  useLayoutEffect(() => {
    if (!doc || !guess || arrived.current) return;
    goTo(Math.min(Math.max(1, target.page), doc.pages));
  }, [doc, guess, goTo, target.page]);

  // A page learned its real size: if it is the page we came for, land on
  // it again, now that everything above it is the right height.
  const onSized = useCallback(
    (n: number) => {
      if (arrived.current || n !== target.page) return;
      arrived.current = true;
      goTo(n);
    },
    [goTo, target.page],
  );

  const find = useFind(doc, finding ? query : "", useCallback(() => currentRef.current, []));
  const showSpot = useCallback((spot: FindSpot, el: HTMLElement) => {
    if (spotShown.current === spot) return;
    spotShown.current = spot;
    el.scrollIntoView({ block: "center", inline: "nearest" });
  }, []);
  // A match on a page not drawn yet: go to the page, which shows the match
  // once its text is laid out.
  useEffect(() => {
    if (find.spot && spotShown.current !== find.spot) goTo(find.spot.page);
  }, [find.spot, goTo]);

  // A new zoom keeps the page being read in view.
  const zoomTo = (next: number) => {
    const keep = currentRef.current;
    // The match being looked at is brought back once drawn at the new size.
    if (find.spot?.page === keep) spotShown.current = null;
    setScale(next);
    requestAnimationFrame(() => goTo(keep));
  };
  const zoomIndex = ZOOMS.indexOf(scale);

  // Which page is being read: the one crossing the top third of the view.
  const onScroll = useCallback(() => {
    const box = scroller.current?.getBoundingClientRect();
    if (!box) return;
    const line = box.top + box.height / 3;
    for (const [n, el] of pages.current) {
      const r = el.getBoundingClientRect();
      if (r.top <= line && r.bottom >= line) {
        if (n !== currentRef.current) setCurrent(n);
        return;
      }
    }
  }, []);

  // Keep the passage selected on a page (and only there). A selection that
  // is cleared (a click elsewhere) clears the kept one too, so "Destacar"
  // never marks a passage the person no longer sees selected.
  useEffect(() => {
    const onChange = () => {
      const sel = document.getSelection();
      const range = sel && sel.rangeCount > 0 && !sel.isCollapsed ? sel.getRangeAt(0) : null;
      const inside = !!range && (scroller.current?.contains(range.commonAncestorContainer) ?? false);
      picked.current = inside ? range.cloneRange() : null;
      setHasPick(inside);
    };
    document.addEventListener("selectionchange", onChange);
    return () => document.removeEventListener("selectionchange", onChange);
  }, []);

  // The shared watcher. A webview without one draws every page (slower,
  // but still right).
  useEffect(() => {
    if (typeof IntersectionObserver === "undefined" || !scroller.current) return;
    const seen = new IntersectionObserver(
      (entries) => {
        for (const e of entries) nearness.current.get(e.target)?.(e.isIntersecting);
      },
      { root: scroller.current, rootMargin: AHEAD },
    );
    setObserver(seen);
    return () => seen.disconnect();
  }, []);
  const watch = useCallback<Watch>(
    (el, onNear) => {
      if (typeof IntersectionObserver === "undefined") {
        onNear(true);
        return () => undefined;
      }
      if (!observer) return null; // not made yet: the page asks again once it is
      nearness.current.set(el, onNear);
      observer.observe(el);
      return () => {
        observer.unobserve(el);
        nearness.current.delete(el);
      };
    },
    [observer],
  );

  // The field takes the cursor, with its words ready to be replaced.
  const toField = useCallback(() => {
    const field = findField.current as (HTMLInputElement & { updateComplete?: Promise<unknown> }) | null;
    void field?.updateComplete?.then(() => {
      field.focus();
      field.select();
    });
  }, []);
  useEffect(() => {
    if (finding) toField();
  }, [finding, toField]);
  const openFind = useCallback(() => {
    setFinding(true);
    toField(); // when it was open already
  }, [toField]);
  const closeFind = useCallback(() => {
    setFinding(false);
    findButton.current?.focus();
  }, []);

  // Escape closes the search, then the reader. Ctrl+F opens the search, and
  // F3 or Ctrl+G goes on to the next match (with Shift, the one before);
  // left alone, the webview would open its own search over the app.
  const { step } = find;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // While an input method is composing a character, its keys are its own.
      if (e.defaultPrevented || e.isComposing) return;
      const main = (isApple() ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey) && !e.altKey;
      const key = e.key.toLowerCase();
      if (key === "escape") {
        e.preventDefault();
        if (finding) closeFind();
        else onClose();
      } else if (main && !e.shiftKey && key === "f") {
        e.preventDefault();
        if (doc) openFind();
      } else if (key === "f3" || (main && key === "g")) {
        e.preventDefault();
        if (finding) step(e.shiftKey ? -1 : 1);
        else if (doc) openFind();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose, finding, doc, step, openFind, closeFind]);

  // While open, the reader is the only thing the keyboard reaches; on close
  // the focus goes back to where it was (the "Ler" button, say).
  useEffect(() => {
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const reopen = dialog.current ? shutOutside(dialog.current) : () => undefined;
    closeRef.current?.focus();
    return () => {
      reopen();
      if (before?.isConnected) before.focus();
    };
  }, []);

  // Turn the selected passage into a mark and a note.
  const mark = async () => {
    const range = picked.current;
    const start = pageOf(range?.startContainer ?? null);
    const end = pageOf(range?.endContainer ?? null);
    if (!range || !start || !end) return setError(t("pdf:select_first"));
    if (start !== end) return setError(t("pdf:one_page"));
    // Read line by line, so the end of one line and the start of the next
    // are not glued into one word.
    const text = passageOf(rangeText(range));
    if (!text) return setError(t("pdf:select_first"));
    if (tooLong(text)) return setError(t("pdf:too_long", { max: MAX_HIGHLIGHT_CHARS }));
    const rects = toFractions(Array.from(range.getClientRects()), start.getBoundingClientRect());
    if (rects.length === 0) return setError(t("pdf:select_first"));
    // The vault takes so many boxes per mark; a passage past that is refused
    // whole rather than marked only in part.
    if (rects.length > MAX_HIGHLIGHT_RECTS) return setError(t("pdf:too_many_lines"));
    setBusy(true);
    setError(null);
    try {
      const made = await api.pdfHighlightAdd(target.attachment, Number(start.dataset.page), rects, text);
      setMarks((list) => inOrder([...list, made.highlight]));
      document.getSelection()?.removeAllRanges();
      picked.current = null;
      setHasPick(false);
      onNoteMade(made.note);
      setNotice(t("pdf:made", { title: made.note.title }));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  /** Makes mark `h` a review card, or takes it out with its answers. */
  const toggleReview = async (h: Highlight) => {
    const on = !cards.has(h.id);
    setError(null);
    cardWrites.current += 1;
    try {
      await api.reviewSet(target.attachment, h.id, on);
      setCards((now) => {
        const next = new Set(now);
        if (on) next.add(h.id);
        else next.delete(h.id);
        return next;
      });
      setNotice(on ? t("pdf:review_added") : t("pdf:review_removed"));
    } catch (e) {
      setError(errorText(e));
    }
  };

  const remove = async (h: Highlight) => {
    setError(null);
    try {
      await api.pdfHighlightRemove(target.attachment, h.id);
      setMarks((list) => list.filter((m) => m.id !== h.id));
      setNotice(t("pdf:removed"));
    } catch (e) {
      setError(errorText(e));
    }
  };

  const byPage = useMemo(() => {
    const map = new Map<number, Highlight[]>();
    for (const m of marks) map.set(m.page, [...(map.get(m.page) ?? []), m]);
    return map;
  }, [marks]);
  const percent = new Intl.NumberFormat(locale, { style: "percent" }).format(scale);
  const numbers = useMemo(() => Array.from({ length: pageCount }, (_, i) => i + 1), [pageCount]);

  return (
    <div
      ref={dialog}
      className="qn-pdf-reader"
      role="dialog"
      aria-modal="true"
      aria-label={t("pdf:dialog_label", { name: target.name })}
      onKeyDown={(e) => dialog.current && keepTabInside(e, dialog.current)}
    >
      <div className="qn-pdf-bar">
        <span className="qn-pdf-name qn-text" title={target.name}>
          {target.name}
        </span>
        {doc && (
          <>
            <Tooltip title={t("pdf:prev")}>
              <IconButton icon="chevron_left" label={t("pdf:prev")} disabled={current <= 1} onClick={() => goTo(current - 1, true)} />
            </Tooltip>
            <span className="qn-text" aria-live="polite" style={{ whiteSpace: "nowrap" }}>
              {t("pdf:page_of", { page: current, pages: pageCount })}
            </span>
            <Tooltip title={t("pdf:next")}>
              <IconButton icon="chevron_right" label={t("pdf:next")} disabled={current >= pageCount} onClick={() => goTo(current + 1, true)} />
            </Tooltip>
            <Tooltip title={t("pdf:zoom_out")}>
              <IconButton icon="remove" label={t("pdf:zoom_out")} disabled={zoomIndex <= 0} onClick={() => zoomTo(ZOOMS[zoomIndex - 1])} />
            </Tooltip>
            <span className="qn-text" style={{ minWidth: 48, textAlign: "center" }}>
              {percent}
            </span>
            <Tooltip title={t("pdf:zoom_in")}>
              <IconButton
                icon="add"
                label={t("pdf:zoom_in")}
                disabled={zoomIndex >= ZOOMS.length - 1}
                onClick={() => zoomTo(ZOOMS[zoomIndex + 1])}
              />
            </Tooltip>
            <Tooltip title={t("pdf:find_open", { keys: keysLabel("CommandOrControl+KeyF") })}>
              <IconButton ref={findButton} icon="search" label={t("pdf:find")} toggle selected={finding} onClick={finding ? closeFind : openFind} />
            </Tooltip>
            {!locked && (
              <Tooltip title={t("pdf:mark_hint")}>
                <Button
                  variant="filled"
                  icon="border_color"
                  disabled={busy || !hasPick}
                  // Keep the selection: pressing the button must not clear it first.
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => void mark()}
                >
                  {t("pdf:mark")}
                </Button>
              </Tooltip>
            )}
            <Tooltip title={t("pdf:toggle_marks")}>
              <IconButton icon="notes" label={t("pdf:toggle_marks")} toggle selected={panel} onClick={() => setPanel((p) => !p)} />
            </Tooltip>
          </>
        )}
        <Tooltip title={t("pdf:close")}>
          <IconButton ref={closeRef} icon="close" label={t("pdf:close")} onClick={onClose} />
        </Tooltip>
      </div>
      {finding && doc && <FindBar ref={findField} find={find} query={query} onQuery={setQuery} onClose={closeFind} />}
      <div className="qn-pdf-body" style={{ gridTemplateColumns: panel && doc ? undefined : "minmax(0, 1fr)" }}>
        <div className="qn-pdf-scroll" ref={scroller} onScroll={onScroll}>
          {(error || notice || readOnly === true) && (
            <div style={{ width: "min(720px, 100%)", display: "grid", gap: 8 }}>
              {readOnly === true && <Alert severity="info">{t("pdf:read_only")}</Alert>}
              {error && (
                <Alert severity="error" onClose={() => setError(null)}>
                  {error}
                </Alert>
              )}
              {notice && (
                <Alert severity="success" onClose={() => setNotice(null)}>
                  {notice}
                </Alert>
              )}
            </div>
          )}
          {problem ? (
            <Alert severity="error">{problem instanceof PdfError ? t(`pdf:problem_${problem.problem}`) : errorText(problem)}</Alert>
          ) : !doc || !guess ? (
            <Progress kind="circular" size={32} aria-label={t("pdf:loading")} style={{ margin: "auto" }} />
          ) : (
            numbers.map((n) => (
              <PageView
                key={n}
                doc={doc}
                number={n}
                scale={scale}
                guess={guess}
                marks={byPage.get(n)}
                focused={target.highlight ?? null}
                finds={find.found.get(n)}
                spot={find.spot?.page === n ? find.spot : null}
                onSpot={showSpot}
                onSized={onSized}
                watch={watch}
                register={(el) => (el ? pages.current.set(n, el) : pages.current.delete(n))}
              />
            ))
          )}
        </div>
        {panel && doc && (
          <aside className="qn-pdf-panel" aria-label={t("pdf:marks_label")}>
            {marks.length === 0 ? (
              <p className="qn-text" style={{ margin: "8px 12px", color: "var(--md-sys-color-on-surface-variant)" }}>
                {locked ? t("pdf:marks_empty") : t("pdf:marks_empty_hint")}
              </p>
            ) : (
              <ul>
                {marks.map((h) => (
                  <li key={h.id}>
                    <Button onClick={() => goTo(h.page, true)} aria-label={t("pdf:go_page", { page: h.page })}>
                      {t("pdf:page_short", { page: h.page })}
                    </Button>
                    <span className="qn-text qn-pdf-panel-text" title={h.text}>
                      {h.text}
                    </span>
                    <span style={{ display: "flex" }}>
                      <Tooltip title={cards.has(h.id) ? t("pdf:review_remove") : t("pdf:review_add")}>
                        <IconButton
                          size="small"
                          icon="cards_stack"
                          label={cards.has(h.id) ? t("pdf:review_remove") : t("pdf:review_add")}
                          toggle
                          selected={cards.has(h.id)}
                          onClick={() => void toggleReview(h)}
                        />
                      </Tooltip>
                      {h.note && (
                        <Tooltip title={t("pdf:open_note")}>
                          <IconButton size="small" icon="description" label={t("pdf:open_note")} onClick={() => onOpenNote(h.note as string)} />
                        </Tooltip>
                      )}
                      {!locked && (
                        <Tooltip title={t("pdf:remove")}>
                          <IconButton size="small" icon="delete" label={t("pdf:remove")} onClick={() => void remove(h)} />
                        </Tooltip>
                      )}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </aside>
        )}
      </div>
    </div>
  );
}

/** Starts telling `onNear` whether `el` is near the screen; gives back how
 * to stop, or null while the watcher is not ready. */
type Watch = (el: Element, onNear: (near: boolean) => void) => (() => void) | null;

/** The place of `r` on its page, at any zoom. */
function boxStyle(r: HighlightRect): CSSProperties {
  return { left: `${r.x * 100}%`, top: `${r.y * 100}%`, width: `${r.w * 100}%`, height: `${r.h * 100}%` };
}

/** One page: its picture, its marks and its selectable text, drawn only
 * while it is near the screen. Before its own size is known it takes the
 * first page's (`guess`). */
function PageView({
  doc,
  number,
  scale,
  guess,
  marks,
  focused,
  finds,
  spot,
  onSpot,
  onSized,
  watch,
  register,
}: {
  doc: PdfDoc;
  number: number;
  scale: number;
  guess: { width: number; height: number };
  marks: Highlight[] | undefined;
  focused: string | null;
  /** What the search found here, and the match the person is on, if here. */
  finds: PageFinds | undefined;
  spot: FindSpot | null;
  /** Called with the current match's place once it is on the page. */
  onSpot: (spot: FindSpot, el: HTMLElement) => void;
  onSized: (n: number) => void;
  watch: Watch;
  register: (el: HTMLDivElement | null) => void;
}) {
  const { t } = useT();
  const root = useRef<HTMLDivElement | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const text = useRef<HTMLDivElement>(null);
  const [page, setPage] = useState<PdfPage | null>(null);
  const [near, setNear] = useState(false);
  const [failed, setFailed] = useState(false);
  // The elements holding the page's text, once it is laid out.
  const [spans, setSpans] = useState<readonly HTMLElement[] | null>(null);
  // Where the matches sit on the page, and which search they are from.
  const [placed, setPlaced] = useState<{ of: PageFinds; rects: HighlightRect[][] } | null>(null);
  const spotBox = useRef<HTMLDivElement>(null);

  // Learn whether the page is near the screen.
  useEffect(() => {
    const el = root.current;
    if (!el) return;
    return watch(el, setNear) ?? undefined;
  }, [watch]);

  // The page itself, fetched the first time it comes near.
  useEffect(() => {
    if (!near || page) return;
    let alive = true;
    doc.page(number).then(
      (p) => {
        if (!alive) return;
        setPage(p);
        onSized(number);
      },
      () => alive && setFailed(true),
    );
    return () => {
      alive = false;
    };
  }, [near, page, doc, number, onSized]);

  // Draw while near; give the picture and the text back when it goes away
  // or before drawing at a new zoom.
  useEffect(() => {
    const c = canvas.current;
    const layer = text.current;
    if (!near || !page || !c || !layer) return;
    const picture = page.draw(c, scale);
    const words = page.drawText(layer, scale);
    picture.done.catch(() => setFailed(true));
    let alive = true;
    // Without its text the page still reads; it just can't be marked.
    words.done.then(
      () => alive && setSpans(words.spans()),
      () => undefined,
    );
    return () => {
      alive = false;
      setSpans(null);
      picture.cancel();
      words.cancel();
      c.width = 0;
      c.height = 0;
      layer.replaceChildren();
    };
  }, [near, page, scale]);

  // Find each match's place, as fractions of the page: a new zoom keeps them.
  useLayoutEffect(() => {
    if (!finds || !spans || !root.current) return;
    const box = root.current.getBoundingClientRect();
    setPlaced({ of: finds, rects: finds.matches.map((m) => toFractions(boxesOf(spans, piecesOf(finds.text, m)), box)) });
  }, [finds, spans]);
  useLayoutEffect(() => {
    if (spot && spotBox.current) onSpot(spot, spotBox.current);
  }, [spot, placed, onSpot]);
  const places = placed && placed.of === finds ? placed.rects : [];

  const width = Math.floor((page?.width ?? guess.width) * scale);
  const height = Math.floor((page?.height ?? guess.height) * scale);
  const style = {
    width,
    height,
    "--scale-factor": scale,
    "--user-unit": page?.userUnit ?? 1,
  } as CSSProperties;

  return (
    <div
      className="qn-pdf-page"
      data-page={number}
      ref={(el) => {
        root.current = el;
        register(el);
      }}
      style={style}
      aria-label={t("pdf:page_label", { page: number })}
      role="region"
    >
      <canvas ref={canvas} aria-hidden="true" />
      {(failed || !page) && (
        <span className="qn-pdf-page-number qn-text" aria-hidden={!failed}>
          {failed ? t("pdf:page_failed", { page: number }) : number}
        </span>
      )}
      <div className="qn-pdf-marks" aria-hidden="true">
        {marks?.flatMap((m) =>
          m.rects.map((r, i) => (
            <div
              key={`${m.id}:${i}`}
              className="qn-pdf-mark"
              data-focused={m.id === focused}
              style={boxStyle(r)}
            />
          )),
        )}
        {places.flatMap((rects, m) =>
          rects.map((r, i) => (
            <div
              key={`find:${m}:${i}`}
              ref={m === spot?.index && i === 0 ? spotBox : undefined}
              className="qn-pdf-find"
              data-current={m === spot?.index}
              style={boxStyle(r)}
            />
          )),
        )}
      </div>
      <div className="textLayer" ref={text} />
    </div>
  );
}
