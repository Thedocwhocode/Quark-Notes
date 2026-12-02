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
export function coverHtml(html: string): string {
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
 * fits, or has no headings, is left as it is. A title still too long at
 * the least size keeps only the lines that fit, ending in "…", so what
 * follows it is never cut off.
 */
export function fitCover(page: HTMLElement): number {
  const heads = [...page.querySelectorAll<HTMLElement>("h1, h2, h3")];
  for (const h of heads) {
    h.style.fontSize = "";
    delete h.dataset.qnLines;
  }
  const sizes = heads.map((h) => parseFloat(getComputedStyle(h).fontSize));
  if (heads.length === 0 || sizes.some((s) => !(s > 0))) return 1;
  const shrink = (tenths: number) =>
    heads.forEach((h, i) => (h.style.fontSize = tenths === 10 ? "" : `${(sizes[i] * tenths) / 10}px`));
  let tenths = 10;
  let height = page.scrollHeight;
  while (height > page.clientHeight + 1 && tenths > FIT_MIN * 10) {
    shrink(tenths - 1);
    const next = page.scrollHeight;
    // What spills over is not the headings: shrinking them does not help,
    // so they keep the size they had.
    if (next >= height) {
      shrink(tenths);
      break;
    }
    tenths -= 1;
    height = next;
  }
  if (height > page.clientHeight + 1 && tenths <= FIT_MIN * 10) clampTitle(page, heads, height);
  return tenths / 10;
}

/** The most lines a title keeps when it does not fit even at its least size. */
export const CLAMP_MAX_LINES = 6;

/** Cuts the tallest heading, the title, to fewer and fewer lines until the
 * page fits; when cutting it does not help, it is left whole. */
function clampTitle(page: HTMLElement, heads: HTMLElement[], height: number) {
  const title = heads.reduce((a, b) => (b.scrollHeight > a.scrollHeight ? b : a));
  let now = height;
  for (let lines = CLAMP_MAX_LINES; lines >= 1; lines--) {
    title.dataset.qnLines = String(lines);
    now = page.scrollHeight;
    if (now <= page.clientHeight + 1) return;
  }
  if (now >= height) delete title.dataset.qnLines;
}

export interface CoverThumbProps {
  cover: CoverRendered;
  /** Width on screen, in pixels; the height follows the page. */
  width: number;
  /** Shown to screen readers; the cover itself is decoration. */
  label?: string;
}

export function CoverThumb({ cover, width, label }: CoverThumbProps) {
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
    if (!page.current || !engineStyle.current) return;
    engineStyle.current.textContent = safeEngineCss(cover.css);
    page.current.innerHTML = coverHtml(cover.html);
    // Laid out at its own size whatever the scale, so the fit holds at
    // every width.
    fitCover(page.current);
  }, [cover.html, cover.css]);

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
