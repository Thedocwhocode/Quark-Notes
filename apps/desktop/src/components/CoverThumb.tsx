// A cover drawn by the engine, shown at any width: the page is laid out at
// its own size (420 × 594) and scaled down, in a shadow root so the
// engine's styles never reach the app. The HTML goes through the same
// sanitizer as the preview, and the engine's CSS through the same filter.
// A cover is drawn for every note in the list just by looking at it, from a
// template that may have come from another device, so it also loads
// nothing from outside: an address in it is dropped before it is shown,
// even where the window's own rules would block it anyway. A long title
// shrinks to fit, so it never pushes the rest of the cover off the page.
import { useEffect, useRef } from "react";
import { DOC_CSS } from "../preview/docStyles";
import { safeEngineCss, sanitize } from "../preview/Preview";
import { COVER_CSS, COVER_PAGE } from "../lib/cover";
import type { CoverRendered } from "../lib/types";

/** Attributes that make the page fetch or go somewhere. */
const LINKING = ["src", "href", "xlink:href", "poster", "background", "action", "formaction", "data-src"];

/** The cover's HTML, sanitized, with every address that leaves the page
 * taken out: a picture with one goes, a link keeps its text. */
function coverHtml(html: string): string {
  const box = document.createElement("template");
  box.innerHTML = sanitize(html);
  for (const el of box.content.querySelectorAll("*")) {
    for (const name of LINKING) {
      const v = el.getAttribute(name);
      if (v === null) continue;
      const v2 = v.trim().toLowerCase();
      if (v2.startsWith("#") || v2.startsWith("data:image/")) continue;
      el.removeAttribute(name);
      if (["img", "video", "audio", "source", "track", "image", "picture"].includes(el.tagName.toLowerCase())) el.remove();
    }
  }
  return box.innerHTML;
}

/** The least a cover's headings shrink to, as a share of their own size. */
export const FIT_MIN = 0.5;

/**
 * Shrinks the headings of a cover laid out on `page`, a tenth at a time,
 * until its text fits the page, and returns the share they kept. A long
 * title then stays whole and does not push what follows it (the authors,
 * the journal, the date) off the bottom of the page. It stops at
 * {@link FIT_MIN}, or when shrinking stops helping; a page that already
 * fits is left as it is. When the page still spills over, its text is cut
 * to the lines that fit, ending in "…": the title first, then what follows
 * it, the tallest first, so the authors and the date are not hidden by the
 * bottom of the page.
 */
function fitCover(page: HTMLElement): number {
  for (const b of page.querySelectorAll<HTMLElement>("[data-qn-lines]")) delete b.dataset.qnLines;
  const heads = [...page.querySelectorAll<HTMLElement>("h1, h2, h3")];
  for (const h of heads) h.style.fontSize = "";
  const sizes = heads.map((h) => parseFloat(getComputedStyle(h).fontSize));
  if (sizes.some((s) => !(s > 0))) return 1;
  const shrink = (tenths: number) =>
    heads.forEach((h, i) => (h.style.fontSize = tenths === 10 ? "" : `${(sizes[i] * tenths) / 10}px`));
  let tenths = 10;
  let height = page.scrollHeight;
  let headsHelp = heads.length > 0;
  while (height > page.clientHeight + 1 && tenths > FIT_MIN * 10 && headsHelp) {
    shrink(tenths - 1);
    const next = page.scrollHeight;
    // What spills over is not the headings: shrinking them does not help,
    // so they keep the size they had.
    if (next >= height) {
      shrink(tenths);
      headsHelp = false;
      break;
    }
    tenths -= 1;
    height = next;
  }
  if (height > page.clientHeight + 1) clampText(page, height, headsHelp ? heads : [], headsHelp ? [] : heads);
  return tenths / 10;
}

/** The most lines a block of text keeps when the cover does not fit. */
export const CLAMP_MAX_LINES = 6;

const TEXT_BLOCKS = "h1, h2, h3, h4, h5, h6, p, li";

/**
 * Cuts the cover's text to fewer and fewer lines until the page fits: the
 * tallest of `titles` first, then every other block of text, the tallest
 * first, each from {@link CLAMP_MAX_LINES} lines down to one; once it fits,
 * the blocks cut before get back the lines there is room for. `skip` holds
 * the headings that shrinking showed are not what spills over, which are
 * left alone. When cutting does not help at all, every block is left whole.
 */
function clampText(page: HTMLElement, height: number, titles: HTMLElement[], skip: HTMLElement[]) {
  const fits = () => page.scrollHeight <= page.clientHeight + 1;
  const title = titles.length ? titles.reduce((a, b) => (b.scrollHeight > a.scrollHeight ? b : a)) : null;
  const rest = [...page.querySelectorAll<HTMLElement>(TEXT_BLOCKS)]
    .filter((b) => b !== title && !skip.includes(b) && !b.querySelector(TEXT_BLOCKS))
    .map((b) => ({ b, tall: b.offsetHeight }))
    .sort((x, y) => y.tall - x.tall)
    .map((x) => x.b);
  const order = title ? [title, ...rest] : rest;
  // Once the page fits, the blocks cut before the last one get back the
  // lines there is now room for, the title first.
  const giveBack = (cut: HTMLElement[]) => {
    for (const b of cut) {
      for (let lines = Number(b.dataset.qnLines); lines < CLAMP_MAX_LINES; lines++) {
        b.dataset.qnLines = String(lines + 1);
        if (!fits()) {
          b.dataset.qnLines = String(lines);
          break;
        }
      }
      // Room for all it kept: it may fit whole.
      if (b.dataset.qnLines === String(CLAMP_MAX_LINES)) {
        delete b.dataset.qnLines;
        if (!fits()) b.dataset.qnLines = String(CLAMP_MAX_LINES);
      }
    }
  };
  for (const [i, b] of order.entries()) {
    for (let lines = CLAMP_MAX_LINES; lines >= 1; lines--) {
      b.dataset.qnLines = String(lines);
      if (fits()) return giveBack(order.slice(0, i));
    }
  }
  if (page.scrollHeight >= height) for (const b of order) delete b.dataset.qnLines;
}

/** How long, in milliseconds, covers may hold the window in each frame.
 * Drawing one asks for its height several times, and each time the page is
 * laid out: a list that shows many at once would freeze until the last. */
const FRAME_BUDGET = 8;
/** Covers waiting for a frame with time left, in the order they asked. */
const waiting = new Set<() => void>();
let spent = 0;
let asked = false;

/** Draws one cover and adds the time it took to what this frame has spent. */
function timed(draw: () => void) {
  const start = performance.now();
  try {
    draw();
  } finally {
    spent += performance.now() - start;
  }
}

/** Gives the next frame a budget of its own, and the covers waiting a go. */
function nextFrame() {
  if (asked) return;
  asked = true;
  requestAnimationFrame(() => {
    asked = false;
    spent = 0;
    try {
      for (const draw of waiting) {
        waiting.delete(draw);
        timed(draw);
        if (spent >= FRAME_BUDGET) break;
      }
    } finally {
      if (waiting.size > 0) nextFrame();
    }
  });
}

/** Runs `draw` now when this frame still has time for it, and in one of the
 * next frames otherwise. Returns what takes it off the queue. */
function drawInTurn(draw: () => void): () => void {
  if (waiting.size === 0 && spent < FRAME_BUDGET) timed(draw);
  else waiting.add(draw);
  nextFrame();
  return () => void waiting.delete(draw);
}

export interface CoverThumbProps {
  cover: CoverRendered;
  /** Width on screen, in pixels; the height follows the page. */
  width: number;
  /** Shown to screen readers; the cover itself is decoration. */
  label?: string;
  /** Where many covers show at once: each waits for a frame with time for it,
   * and is a blank page until then. */
  inTurn?: boolean;
}

/** A cover drawn by the engine at `width`: the page laid out at its own size and scaled
 * down in a shadow root, sanitized and with every outside address dropped. */
export function CoverThumb({ cover, width, label, inTurn = false }: CoverThumbProps) {
  const host = useRef<HTMLDivElement>(null);
  const page = useRef<HTMLDivElement | null>(null);
  const engineStyle = useRef<HTMLStyleElement | null>(null);
  const scale = width / COVER_PAGE.width;

  useEffect(() => {
    const el = host.current;
    if (!el || page.current) return;
    const root = el.shadowRoot ?? el.attachShadow({ mode: "open" });
    const base = document.createElement("style");
    base.textContent = DOC_CSS + COVER_CSS;
    engineStyle.current = document.createElement("style");
    page.current = document.createElement("div");
    page.current.className = "qn-cover-page";
    page.current.setAttribute("data-testid", "cover-page");
    root.append(base, engineStyle.current, page.current);
  }, []);

  useEffect(() => {
    const [sheet, style] = [page.current, engineStyle.current];
    if (!sheet || !style) return;
    const draw = () => {
      style.textContent = safeEngineCss(cover.css);
      sheet.innerHTML = coverHtml(cover.html);
      // Laid out at its own size whatever the scale, so the fit holds at
      // every width.
      fitCover(sheet);
    };
    if (inTurn) return drawInTurn(draw);
    draw();
  }, [cover.html, cover.css, inTurn]);

  useEffect(() => {
    if (page.current) page.current.style.transform = `scale(${scale})`;
  }, [scale]);

  return (
    <div
      ref={host}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      className="qn-cover-thumb"
      data-testid="cover-thumb"
      style={{
        width,
        height: Math.round(COVER_PAGE.height * scale),
        overflow: "hidden",
        flex: "none",
        borderRadius: 3,
        boxShadow: "0 0 0 1px var(--md-sys-color-outline-variant)",
        background: "#ffffff",
      }}
    />
  );
}
