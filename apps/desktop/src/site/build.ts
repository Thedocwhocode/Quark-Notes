// "Exportar como site" (phase 19, deliverable 2): turns the pages Rust
// rendered into the files of a small static site, ready to open in any
// browser or to put on any host. The rules come from
// docs/PUBLICACAO-NA-WEB.md:
//
// - each page's HTML goes through DOMPurify, as in the preview, and then
//   through a second, stricter pass: no script, no style attribute, no
//   data-* attribute, no form, no media, nothing that loads from elsewhere;
// - math is written as MathML, which browsers draw on their own, so the
//   site needs no script and no font;
// - a picture is replaced by its description (no image is ever fetched);
// - a link stays only when it points to another page of the site, to a
//   place on the same page, or to a web or mail address; any other link
//   keeps its words and loses the link;
// - every page carries a content policy that forbids scripts, forms and
//   connections, and allows only styles and pictures from its own folder.
//
// Analogy: a print shop's proofreader. Rust hands over the galleys; the
// proofreader strikes every mark the printed page must not carry (a
// note to the typesetter, an ink that glows, a pointer to another shop)
// before the plates are made.
import DOMPurify from "dompurify";
import katex from "katex";
import icon from "../brand/icon.svg?raw";
import { DOC_CSS } from "../preview/docStyles";
import { safeEngineCss, sanitize } from "../preview/Preview";
import type { SiteFile, SitePage } from "../lib/types";

/** The content policy every page of the site carries. */
export const SITE_CSP =
  "default-src 'none'; style-src 'self'; img-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'";

/** The words the site shows that are not in any note, in the person's language. */
export interface SiteLabels {
  /** The page language, as an HTML `lang` value. */
  lang: string;
  /** The title and heading of the list of pages. */
  index: string;
  /** The link back to that list, on every page. */
  home: string;
}

/** Tags the finished pages never carry: scripts, styles, frames, forms and
 * anything that would load a file from somewhere. */
const FORBIDDEN_TAGS = [
  "script",
  "style",
  "link",
  "meta",
  "base",
  "iframe",
  "frame",
  "object",
  "embed",
  "form",
  "input",
  "button",
  "textarea",
  "select",
  "img",
  "picture",
  "source",
  "video",
  "audio",
  "track",
  "svg",
  "canvas",
];

/** `text` safe to put inside HTML, between tags or in an attribute. */
export function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/** Whether a link to `href` may stay on a page whose site has `pages`. */
function keptLink(href: string, pages: ReadonlySet<string>): boolean {
  if (href.startsWith("#")) return true;
  if (pages.has(href)) return true;
  return /^(https?:\/\/|mailto:)/i.test(href);
}

/** The body of one page: `html` cleaned, its math as MathML, its pictures
 * as their descriptions, its links kept only where `pages` allows. */
export function cleanBody(html: string, pages: ReadonlySet<string>): string {
  // An inert document: nothing in it runs or loads while it is edited.
  const doc = document.implementation.createHTMLDocument("");
  doc.body.innerHTML = sanitize(html);
  const root = doc.body;

  root.querySelectorAll<HTMLElement>(".qd-math[data-tex]").forEach((el) => {
    const tex = el.dataset.tex ?? "";
    try {
      el.innerHTML = katex.renderToString(tex, {
        displayMode: el.classList.contains("qd-display"),
        throwOnError: false,
        output: "mathml",
      });
    } catch {
      el.textContent = tex;
    }
  });
  // KaTeX keeps the formula's source in an <annotation>, which the second
  // pass below would otherwise turn into loose text on the page.
  root.querySelectorAll("annotation, annotation-xml").forEach((a) => a.remove());

  root.querySelectorAll("img").forEach((img) => {
    const alt = img.getAttribute("alt")?.trim() ?? "";
    img.replaceWith(doc.createTextNode(alt ? `[${alt}]` : ""));
  });

  // A ticked task stays readable without its box.
  root.querySelectorAll<HTMLInputElement>('input[type="checkbox"]').forEach((box) => {
    box.replaceWith(doc.createTextNode(box.hasAttribute("checked") ? "☑ " : "☐ "));
  });

  root.querySelectorAll("a").forEach((a) => {
    const href = a.getAttribute("href") ?? "";
    if (!keptLink(href, pages)) {
      a.replaceWith(...Array.from(a.childNodes));
      return;
    }
    a.removeAttribute("target");
    if (/^https?:/i.test(href)) a.setAttribute("rel", "noopener noreferrer");
  });

  return DOMPurify.sanitize(root.innerHTML, {
    USE_PROFILES: { html: true, mathMl: true },
    FORBID_TAGS: FORBIDDEN_TAGS,
    FORBID_ATTR: ["style", "srcset", "target", "ping", "action", "formaction", "background", "poster"],
    ALLOW_DATA_ATTR: false,
  });
}

/** The app's icon, shown on the browser's tab. Rust takes this name only with this very picture. */
const SITE_ICON = "icone.svg";

/** One finished page around `body`. */
function document_(title: string, body: string, css: string | null, labels: SiteLabels): string {
  const extra = css ? `\n<link rel="stylesheet" href="${escapeHtml(css)}">` : "";
  return `<!doctype html>
<html lang="${escapeHtml(labels.lang)}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${SITE_CSP}">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<title>${escapeHtml(title)}</title>
<link rel="icon" type="image/svg+xml" href="${SITE_ICON}">
<link rel="stylesheet" href="estilo.css">${extra}
</head>
<body>
<nav class="site-nav"><a href="index.html">${escapeHtml(labels.home)}</a></nav>
<main>
${body}
</main>
</body>
</html>
`;
}

/** The look every page shares: the preview's styles, with the app's
 * colours written in (light and dark) and a plain page around them. */
const SITE_CSS = `:root {
  --qn-ink: #1d1d1f; --qn-muted: #6e6e73; --qn-accent: #3a5bd9; --qn-rule: #e2e2e6;
  --qn-page: #ffffff; --qn-paper: #fafafa; --qn-code-bg: #f2f2f5; --qn-mark: #fff2a8;
  --qn-sans: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
  --qn-serif: Georgia, "Times New Roman", serif;
  --qn-mono: ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace;
  color-scheme: light dark;
}
@media (prefers-color-scheme: dark) {
  :root {
    --qn-ink: #ececf0; --qn-muted: #a1a1aa; --qn-accent: #8ea4ff; --qn-rule: #33333a;
    --qn-page: #1c1c20; --qn-paper: #16161a; --qn-code-bg: #26262c; --qn-mark: #6b5a12;
  }
}
body { margin: 0; background: var(--qn-paper); color: var(--qn-ink); font-family: var(--qn-serif); }
.site-nav { max-width: 720px; margin: 0 auto; padding: 16px 40px 0; font-family: var(--qn-sans); font-size: 14px; }
.site-index { max-width: 720px; margin: 0 auto; padding: 32px 40px; line-height: 1.65; }
${DOC_CSS}
/* After the note styles, whose .qd-doc padding would otherwise win. */
@media (max-width: 600px) { .qd-doc, .site-index, .site-nav { padding-left: 16px; padding-right: 16px; } }`;

/** The files of a site made of `pages`, with the list of pages first. */
export function buildSite(pages: SitePage[], labels: SiteLabels): SiteFile[] {
  const names = new Set(pages.map((p) => p.file));
  const files: SiteFile[] = [];
  const items = pages
    .map((p) => `<li><a href="${escapeHtml(p.file)}">${escapeHtml(p.title)}</a></li>`)
    .join("\n");
  files.push({
    name: "index.html",
    text: document_(
      labels.index,
      `<div class="site-index">\n<h1>${escapeHtml(labels.index)}</h1>\n<ul>\n${items}\n</ul>\n</div>`,
      null,
      labels,
    ),
  });
  files.push({ name: "estilo.css", text: SITE_CSS });
  for (const page of pages) {
    const stem = page.file.replace(/\.html$/, "");
    const css = safeEngineCss(page.css).trim();
    const sheet = css ? `${stem}.css` : null;
    files.push({ name: page.file, text: document_(page.title, cleanBody(page.html, names), sheet, labels) });
    if (sheet) files.push({ name: sheet, text: css });
  }
  files.push({ name: SITE_ICON, text: icon });
  return files;
}
