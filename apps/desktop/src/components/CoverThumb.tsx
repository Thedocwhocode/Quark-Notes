// A cover drawn by the engine, shown at any width: the page is laid out at
// its own size (420 × 594) and scaled down, in a shadow root so the
// engine's styles never reach the app. The HTML goes through the same
// sanitizer as the preview, and the engine's CSS through the same filter.
// A cover is drawn for every note in the list just by looking at it, from a
// template that may have come from another device, so it also loads
// nothing from outside: an address in it is dropped before it is shown,
// even where the window's own rules would block it anyway.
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
