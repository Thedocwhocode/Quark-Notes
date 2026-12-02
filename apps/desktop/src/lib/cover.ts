// What the window adds to a cover: the context only it knows (the kinds of
// study in its language, the palette and the time zone), the page the
// engine's HTML is laid on, and the names of the app's own templates.
import { PALETTE, PALETTE_NAMES } from "./folderStyle";
import type { CoverContext, CoverTemplate, StudyType } from "./types";

/** Most covers asked for in one call (MAX_COVERS_PER_CALL in Rust). */
export const COVERS_PER_CALL = 200;

/** The page a cover is drawn on, in CSS pixels (a 1:√2 sheet, as A4). */
export const COVER_PAGE = { width: 420, height: 594 } as const;

/** The fields a template reads with `.read {name}` (COVER_FIELDS in Rust). */
export const COVER_FIELDS = [
  "titulo",
  "subtitulo",
  "autores",
  "revista",
  "ano",
  "tipo",
  "doi",
  "data",
  "pasta",
  "cor",
  "tinta",
] as const;

const STUDIES: StudyType[] = [
  "intervention",
  "observational",
  "diagnostic",
  "qualitative",
  "scoping-review",
  "systematic-review",
  "other",
];

/** The context sent with every drawing. A cover is a printed page, so the
 * palette's light shades are used in either theme. */
export function coverContext(t: (key: string) => string, now = new Date()): CoverContext {
  return {
    study: Object.fromEntries(
      STUDIES.map((s) => [s, t(`reference:study_${s === "other" ? "unlisted" : s}`)]),
    ),
    colors: Object.fromEntries(PALETTE_NAMES.map((n) => [n, PALETTE[n].light])),
    tz_offset_min: -now.getTimezoneOffset(),
  };
}

/** A template's name: the person's, or the app's own in the window's language. */
export function templateName(tpl: CoverTemplate, t: (key: string) => string): string {
  return tpl.builtin ? t(`cover:builtin_${tpl.id}`) : tpl.name;
}

/** Laid over the engine's document styles: a white page of a fixed size,
 * whatever the theme, on which `height:{100%}` fills the page. */
export const COVER_CSS = `
:host { display: block; }
.qn-cover-page {
  --qn-ink: #1d1d1f; --qn-muted: #5f6368; --qn-rule: #dadce0; --qn-accent: #1565c0;
  --qn-code-bg: #f1f3f4; --qn-page: #ffffff; --qn-paper: #ffffff;
  width: ${COVER_PAGE.width}px; height: ${COVER_PAGE.height}px; overflow: hidden;
  background: #ffffff; color: var(--qn-ink); transform-origin: 0 0; position: relative;
}
.qn-cover-page .qd-doc, .qn-cover-page article {
  max-width: none; min-height: 0; height: 100%; margin: 0; padding: 0;
  box-shadow: none; background: transparent; font-size: 15px; line-height: 1.4;
  /* The first block's top margin stays inside the page instead of pushing
     the whole document 15px down past its bottom edge. */
  display: flow-root;
}
.qn-cover-page .qd-container { box-sizing: border-box; }
/* A title too long even at its least size keeps the lines that fit. */
.qn-cover-page [data-qn-lines] {
  display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden;
}
.qn-cover-page [data-qn-lines="1"] { -webkit-line-clamp: 1; }
.qn-cover-page [data-qn-lines="2"] { -webkit-line-clamp: 2; }
.qn-cover-page [data-qn-lines="3"] { -webkit-line-clamp: 3; }
.qn-cover-page [data-qn-lines="4"] { -webkit-line-clamp: 4; }
.qn-cover-page [data-qn-lines="5"] { -webkit-line-clamp: 5; }
.qn-cover-page [data-qn-lines="6"] { -webkit-line-clamp: 6; }
.qn-cover-page h1 { margin: .4em 0 .3em; }
`;
