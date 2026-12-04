// Renders the engine's HTML in a shadow root (so its styles never leak into
// the app), after DOMPurify, with KaTeX for math. A click on a block jumps
// the editor to that block's source.
import { useEffect, useRef } from "react";
import DOMPurify from "dompurify";
import katex from "katex";
import katexCss from "katex/dist/katex.min.css?inline";
import { DOC_CSS } from "./docStyles";
import type { Rendered } from "../lib/types";
import { byteToUtf16 } from "../lib/offsets";

/** The engine's HTML with scripts, styles, frames, forms and `srcset` taken out; keeps
 * the `data-*` attributes the preview reads. */
export function sanitize(html: string): string {
  return DOMPurify.sanitize(html, {
    USE_PROFILES: { html: true },
    ADD_ATTR: ["data-src", "data-tex", "data-lang", "target"],
    FORBID_TAGS: ["style", "script", "iframe", "object", "embed", "form"],
    FORBID_ATTR: ["srcset"],
  });
}

/** Typesets every `.qd-math[data-tex]` inside `root`. */
export function typesetMath(root: ParentNode): void {
  root.querySelectorAll<HTMLElement>(".qd-math[data-tex]").forEach((el) => {
    const tex = el.dataset.tex ?? "";
    try {
      katex.render(tex, el, { displayMode: el.classList.contains("qd-display"), throwOnError: false, output: "html" });
    } catch {
      el.textContent = tex;
    }
  });
}

/** Only @page and qd-* rules from the engine are kept; nothing that can load resources. */
export function safeEngineCss(css: string): string {
  return css
    .split("\n")
    .filter((l) => !/url\s*\(|@import|expression\s*\(/i.test(l))
    .join("\n");
}

export interface PreviewProps {
  rendered: Rendered | null;
  source: string;
  onJump?: (utf16: number) => void;
  /** UTF-16 cursor position in the editor, to keep the preview in view. */
  cursor?: number;
}

/** The engine's rendering of the note, in a shadow root: math typeset, a click on a block
 * jumps to its place in the text, and the block under the editor's cursor kept in view. */
export function Preview({ rendered, source, onJump, cursor }: PreviewProps) {
  const host = useRef<HTMLDivElement>(null);
  const shadow = useRef<ShadowRoot | null>(null);
  const body = useRef<HTMLDivElement | null>(null);
  const engineStyle = useRef<HTMLStyleElement | null>(null);
  const sourceRef = useRef(source);
  sourceRef.current = source;
  const jumpRef = useRef(onJump);
  jumpRef.current = onJump;

  useEffect(() => {
    if (!host.current || shadow.current) return;
    const root = host.current.attachShadow({ mode: "open" });
    const base = document.createElement("style");
    base.textContent = katexCss + DOC_CSS;
    engineStyle.current = document.createElement("style");
    body.current = document.createElement("div");
    root.append(base, engineStyle.current, body.current);
    root.addEventListener("click", (ev) => {
      const target = ev.target as HTMLElement;
      const link = target.closest("a");
      if (link) {
        const href = link.getAttribute("href") ?? "";
        ev.preventDefault();
        if (href.startsWith("#")) {
          root.getElementById(decodeURIComponent(href.slice(1)))?.scrollIntoView({ behavior: "smooth" });
        }
        return;
      }
      const block = target.closest<HTMLElement>("[data-src]");
      const range = block?.dataset.src?.split("-").map(Number);
      if (range && jumpRef.current) jumpRef.current(byteToUtf16(sourceRef.current, range[0]));
    });
    shadow.current = root;
  }, []);

  useEffect(() => {
    if (!body.current || !engineStyle.current) return;
    engineStyle.current.textContent = rendered ? safeEngineCss(rendered.css) : "";
    body.current.innerHTML = rendered ? sanitize(rendered.html) : "";
    typesetMath(body.current);
  }, [rendered]);

  // Follow the editor: bring the block under the cursor into view.
  useEffect(() => {
    if (cursor === undefined || !body.current) return;
    const blocks = body.current.querySelectorAll<HTMLElement>(":scope > article > [data-src]");
    let best: HTMLElement | null = null;
    for (const b of blocks) {
      const start = Number(b.dataset.src?.split("-")[0]);
      if (byteToUtf16(sourceRef.current, start) <= cursor) best = b;
      else break;
    }
    best?.scrollIntoView({ block: "nearest" });
  }, [cursor, rendered]);

  return <div ref={host} className="qn-preview" data-testid="preview" />;
}
