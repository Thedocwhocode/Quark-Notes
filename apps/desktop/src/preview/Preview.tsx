// Renders the engine's HTML in a shadow root (so its styles never leak into
// the app), after DOMPurify, with KaTeX for math. A click on a block jumps
// the editor to that block's source.
import { useEffect, useRef, useState } from "react";
import DOMPurify from "dompurify";
import katex from "katex";
import katexCss from "katex/dist/katex.min.css?inline";
import { DOC_CSS } from "./docStyles";
import type { Rendered } from "../lib/types";
import { Alert, Button } from "../ui";
import { useT } from "../i18n";
import { byteToUtf16 } from "../lib/offsets";
import { findLinks, linkLabel, type LinkTitle, type LinkTitleCache } from "../editor/noteLinks";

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

/** What the preview needs to show `[[qn:id]]` links as their notes' titles. */
export interface PreviewLinks {
  titles: LinkTitleCache;
  /** Shown for a note this vault does not have. */
  missing: string;
  /** Shown for a linked note with no title. */
  untitled: string;
  /** Opens a linked note; without it the titles show but open nothing. */
  open?: (id: string) => void;
  /** Goes up when the titles were forgotten, so they are shown again. */
  round?: number;
}

/**
 * Turns each `[[qn:id]]` written in `root`'s text (outside code) into a
 * link element showing the note's title, read from `links.titles`; a note
 * the vault does not have shows `links.missing`, and a link whose title
 * was not read yet keeps its own text until it is. The engine leaves the
 * link as text, so the source offsets the preview jumps to stay right.
 * `current` says whether this rendering is still the one shown when the
 * titles arrive.
 */
export function showNoteLinks(root: HTMLElement, links: PreviewLinks, current: () => boolean): void {
  // A note the vault has gets an href, which puts the link in the Tab order
  // and lets Enter open it (the click handler reads `data-note` first); a
  // note it lacks, or one not read yet, is muted text with no href.
  const mark = (a: HTMLAnchorElement, title: LinkTitle | undefined) => {
    a.classList.toggle("qn-note-link-missing", title === null);
    if (title != null && links.open) a.setAttribute("href", "#");
    else a.removeAttribute("href");
  };
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const found: { node: Text; at: ReturnType<typeof findLinks> }[] = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const node = n as Text;
    // Code shows the link as written, and text already inside a link
    // (a link's own label) is never made a second, nested link.
    if (!node.data.includes("[[qn:") || node.parentElement?.closest("code, pre, a")) continue;
    const at = findLinks(node.data);
    if (at.length) found.push({ node, at });
  }
  const anchors: HTMLAnchorElement[] = [];
  for (const { node, at } of found) {
    const parts = document.createDocumentFragment();
    let last = 0;
    for (const link of at) {
      parts.append(node.data.slice(last, link.from));
      const a = document.createElement("a");
      a.className = "qn-note-link";
      a.dataset.note = link.id;
      const title = links.titles.get(link.id);
      a.textContent = title === undefined ? node.data.slice(link.from, link.to) : linkLabel(title, links.untitled, links.missing);
      mark(a, title);
      anchors.push(a);
      parts.append(a);
      last = link.to;
    }
    parts.append(node.data.slice(last));
    node.replaceWith(parts);
  }
  if (!anchors.length) return;
  const label = (titles: Map<string, string | null>) => {
    for (const a of anchors) {
      const title = titles.get(a.dataset.note ?? "") ?? null;
      a.textContent = linkLabel(title, links.untitled, links.missing);
      mark(a, title);
    }
  };
  links.titles.titles(anchors.map((a) => a.dataset.note ?? "")).then(
    (titles) => current() && label(titles),
    // The vault could not be read: the links keep the text they show.
    () => undefined,
  );
}

export interface PreviewProps {
  rendered: Rendered | null;
  source: string;
  onJump?: (utf16: number) => void;
  /** UTF-16 cursor position in the editor, to keep the preview in view. */
  cursor?: number;
  /** Shows note links as their titles; without it they stay as written. */
  links?: PreviewLinks;
}

/** The engine's rendering of the note, in a shadow root: math typeset, a click on a block
 * jumps to its place in the text, and the block under the editor's cursor kept in view. */
export function Preview({ rendered, source, onJump, cursor, links }: PreviewProps) {
  const host = useRef<HTMLDivElement>(null);
  const shadow = useRef<ShadowRoot | null>(null);
  const body = useRef<HTMLDivElement | null>(null);
  const engineStyle = useRef<HTMLStyleElement | null>(null);
  const sourceRef = useRef(source);
  sourceRef.current = source;
  const jumpRef = useRef(onJump);
  jumpRef.current = onJump;
  const linksRef = useRef(links);
  linksRef.current = links;
  const { t } = useT();
  // The address of the outside link last clicked, and the one last copied: a
  // copy that ends after another link was clicked says nothing of that one.
  const [outside, setOutside] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);
  // The notice is about the text it was clicked in: gone with another note or an edit.
  useEffect(() => setOutside(null), [rendered]);
  // Counts the renderings shown, so titles arriving for an older one are dropped.
  const shown = useRef(0);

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
      const note = link?.dataset.note;
      if (note) {
        // A note link: opens the note it points to, when the vault has it.
        ev.preventDefault();
        if (linksRef.current?.titles.get(note) != null) linksRef.current.open?.(note);
        return;
      }
      if (link) {
        const href = link.getAttribute("href") ?? "";
        ev.preventDefault();
        if (href.startsWith("#")) {
          root.getElementById(decodeURIComponent(href.slice(1)))?.scrollIntoView({ behavior: "smooth" });
        } else if (href) {
          setOutside(href);
          setCopied(null);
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
    const round = ++shown.current;
    if (linksRef.current) showNoteLinks(body.current, linksRef.current, () => round === shown.current);
  }, [rendered, links?.round, links?.missing, links?.untitled]);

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

  return (
    <div className="qn-preview">
      <div ref={host} data-testid="preview" />
      {outside !== null && (
        <Alert className="qn-outside" onClose={() => setOutside(null)}>
          {t("editor:link_outside")} <strong>{outside}</strong>{" "}
          <Button onClick={() => void navigator.clipboard.writeText(outside).then(() => setCopied(outside), () => undefined)}>
            {copied === outside ? t("editor:link_copied") : t("editor:link_copy")}
          </Button>
        </Alert>
      )}
    </div>
  );
}
