// Links between notes (phase 18, deliverable 1). A link is written in the
// text as `[[qn:<id>]]`: only the linked note's id, never its title, so a
// renamed note keeps every link to it and a shared note never carries the
// titles of notes the reader does not have. The editor shows the current
// title in place of the id, and typing `[[` searches the vault and inserts
// the link (or makes a new note with the typed title).
//
// Analogy: a library card that names a book by its call number. The card
// never goes stale when the book gets a new cover, and the catalogue (this
// module) reads the call number out loud as the book's current title.
import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { StateEffect, type EditorState, type Extension, type Range } from "@codemirror/state";
import {
  Decoration,
  EditorView,
  ViewPlugin,
  WidgetType,
  keymap,
  type DecorationSet,
  type ViewUpdate,
} from "@codemirror/view";
import type { NoteSummary } from "../lib/types";

/** A whole link: `[[qn:` + a lowercase note id + `]]` (the same form the vault indexes). */
const LINK = /\[\[qn:([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\]\]/g;

/** At most this many ids in one title lookup (the vault refuses more). */
export const MAX_LOOKUP = 500;

/** The longest title typed after `[[` that is searched for (and the longest a new note gets). */
const MAX_QUERY = 120;

/** How many notes the `[[` menu offers. */
const MAX_OFFERS = 8;

/** How long typing must pause before the vault is searched, in milliseconds. */
const PAUSE_MS = 150;

/** The text of a link to the note `id`. */
export function linkText(id: string): string {
  return `[[qn:${id}]]`;
}

/** Every link in `text`, with where it starts and ends and the id it names. */
export function findLinks(text: string): { from: number; to: number; id: string }[] {
  const found: { from: number; to: number; id: string }[] = [];
  for (const m of text.matchAll(LINK)) found.push({ from: m.index, to: m.index + m[0].length, id: m[1] });
  return found;
}

/** A note's title as the vault keeps it ("" for an untitled note); null when the vault does not have it. */
export type LinkTitle = string | null;

/** The words a link shows: the title, "untitled" for an empty one, or `missing` for a note the vault lacks. */
export function linkLabel(title: LinkTitle, untitled: string, missing: string): string {
  return title === null ? missing : title || untitled;
}

/**
 * Notes read from the vault by id, asked once per id and kept until
 * `forget` (after a sync may have renamed or trashed one). Ids the vault
 * does not have come back as null. The link titles below and the cards of
 * a board (phase 18, deliverable 4a) both read through it.
 */
export function noteCache(lookup: (ids: string[]) => Promise<NoteSummary[]>) {
  const known = new Map<string, NoteSummary | null>();
  // Goes up at each `forget`: a lookup asked before it answers for an older
  // state of the vault, so its notes are returned but never kept.
  let generation = 0;
  return {
    /** The note already read for `id` (null: the vault lacks it), or undefined when it was not asked yet. */
    get: (id: string): NoteSummary | null | undefined => known.get(id),
    /** Reads the notes of `ids` not read yet (in batches the vault accepts) and returns all of them. */
    async read(ids: string[]): Promise<Map<string, NoteSummary | null>> {
      const asked = generation;
      const read = new Map<string, NoteSummary | null>();
      for (const id of ids) {
        const note = known.get(id);
        if (note !== undefined) read.set(id, note);
      }
      const missing = [...new Set(ids)].filter((id) => !read.has(id));
      for (let i = 0; i < missing.length; i += MAX_LOOKUP) {
        const batch = missing.slice(i, i + MAX_LOOKUP);
        const rows = new Map((await lookup(batch)).map((r) => [r.id, r]));
        for (const id of batch) {
          const row = rows.get(id) ?? null;
          read.set(id, row);
          if (asked === generation) known.set(id, row);
        }
      }
      return read;
    },
    /** Keeps a note learned another way (picked in the `[[` menu, or just made from a link). */
    remember: (note: NoteSummary) => {
      known.set(note.id, note);
    },
    /** Forgets every note, so the next read asks the vault again. */
    forget: () => {
      known.clear();
      generation += 1;
    },
  };
}

/**
 * Titles of linked notes, read through a `noteCache` while the note is
 * open. Shared by the editor and the preview, so each id is read once for
 * both.
 */
export function linkTitleCache(lookup: (ids: string[]) => Promise<NoteSummary[]>) {
  const notes = noteCache(lookup);
  return {
    /** The title already read for `id`, or undefined when it was not asked yet. */
    get: (id: string): LinkTitle | undefined => {
      const note = notes.get(id);
      return note === undefined ? undefined : (note?.title ?? null);
    },
    /** Reads the titles of `ids` not read yet and returns all of them. */
    async titles(ids: string[]): Promise<Map<string, LinkTitle>> {
      const read = await notes.read(ids);
      return new Map(ids.map((id) => [id, read.get(id)?.title ?? null]));
    },
    remember: notes.remember,
    forget: notes.forget,
  };
}

export type LinkTitleCache = ReturnType<typeof linkTitleCache>;

/** What the `[[` menu and the link titles need from the app. */
export interface NoteLinkDeps {
  /** The vault's search (local), best first. */
  search: (query: string) => Promise<NoteSummary[]>;
  /** The note titled exactly `title` (case and spaces aside) other than the open one, or null. */
  titled: (title: string) => Promise<NoteSummary | null>;
  /** Makes a new note titled `title` (in the open note's folder) and returns it. */
  create: (title: string) => Promise<NoteSummary>;
  /** The titles of linked notes. */
  titles: LinkTitleCache;
  /** The open note's id: a note is never offered as a link to itself. */
  self: string;
  /** Opens a linked note; without it the titles show but do not open anything. */
  open?: (id: string) => void;
  /** A note was made from a link: the notes list should show it. */
  made?: (note: NoteSummary) => void;
  /** Making a note from a link failed. */
  failed?: (error: unknown) => void;
  t: (key: string, vars?: Record<string, string>) => string;
  /** Overrides the typing pause (tests). */
  pause?: number;
}

/** Puts a link to `id` over `from..to`, taking the `]]` that closeBrackets typed after it too. */
function putLink(view: EditorView, from: number, to: number, id: string) {
  const end = view.state.sliceDoc(to, to + 2) === "]]" ? to + 2 : to;
  const insert = linkText(id);
  view.dispatch({ changes: { from, to: end, insert }, selection: { anchor: from + insert.length } });
}

/**
 * The completion source for `[[`: the note titled exactly what was typed
 * after it (whatever its rank in the search), then the notes whose titles
 * or text match it (asked of the local vault after a short pause), then
 * "Criar nota" when no note has that title. Nothing is offered for a
 * locked note, before anything is typed, or for a link already written
 * out as `[[qn:`.
 */
export function noteLinkSource(deps: NoteLinkDeps) {
  return async (ctx: CompletionContext): Promise<CompletionResult | null> => {
    if (ctx.state.readOnly) return null;
    const typed = ctx.matchBefore(/\[\[[^[\]\n]*$/);
    if (!typed) return null;
    const query = typed.text.slice(2);
    const title = query.trim().replace(/\s+/g, " ");
    if (!title || title.length > MAX_QUERY || query.startsWith("qn:")) return null;
    // More typing during the pause aborts this query: only the last one asks.
    await new Promise((done) => setTimeout(done, deps.pause ?? PAUSE_MS));
    if (ctx.aborted) return null;
    let notes: NoteSummary[];
    let same: NoteSummary | null;
    try {
      // The ranked search shows a few notes; the exact title is asked on
      // its own, so a note further down is never made a second time.
      [notes, same] = await Promise.all([deps.search(title), deps.titled(title)]);
    } catch {
      // The vault could not be searched (locked, say): no menu at all, so
      // nothing claims the note does not exist.
      return null;
    }
    if (ctx.aborted) return null;
    const seen = new Set([deps.self]);
    const offers: Completion[] = [];
    for (const note of same ? [same, ...notes] : notes) {
      if (seen.has(note.id) || offers.length >= MAX_OFFERS) continue;
      seen.add(note.id);
      offers.push({
        label: note.title || deps.t("editor:link_untitled"),
        detail: deps.t("editor:link_detail"),
        apply: (view, _c, from, to) => {
          deps.titles.remember(note);
          putLink(view, from, to, note.id);
        },
      });
    }
    if (!same) {
      offers.push({
        label: title,
        displayLabel: deps.t("editor:link_create", { title }),
        apply: (view, _c, from, to) => void createAndLink(view, from, to, title, deps),
      });
    }
    return offers.length ? { from: typed.from, options: offers, filter: false } : null;
  };
}

/** The `[[title` written at `from`, to the end of its run on the line (more typing lengthens it). */
function typedAt(state: EditorState, from: number): string {
  const rest = state.sliceDoc(from, state.doc.lineAt(from).to);
  return /^\[\[[^[\]\n]*/.exec(rest)?.[0] ?? "";
}

/**
 * Makes a note titled `title` and links it in place of the `[[title` typed
 * at `from..to`, when that text is still there, nothing was typed onto its
 * end, and the note can be edited. Otherwise the new note is kept (the list
 * shows it) and the text is left as it is, so nothing is written over what
 * the person typed meanwhile.
 */
async function createAndLink(view: EditorView, from: number, to: number, title: string, deps: NoteLinkDeps) {
  const typed = view.state.sliceDoc(from, to);
  const run = typedAt(view.state, from);
  let note: NoteSummary;
  try {
    note = await deps.create(title);
  } catch (e) {
    deps.failed?.(e);
    return;
  }
  deps.titles.remember(note);
  deps.made?.(note);
  const same = view.state.sliceDoc(from, to) === typed && typedAt(view.state, from) === run;
  if (!view.state.readOnly && same) putLink(view, from, to, note.id);
}

/** Draws the links again: titles came back, or the words for a missing or untitled note changed (the language). */
export const redrawLinks = StateEffect.define<null>();

/** Asks the editor to read every link's title again (another device may have renamed one). */
export const forgetLinkTitles = StateEffect.define<null>();

/** Whether `u` brought in titles or asked for them to be forgotten: the links are drawn again. */
function titlesChanged(u: ViewUpdate, effect: typeof redrawLinks | typeof forgetLinkTitles): boolean {
  return u.transactions.some((t) => t.effects.some((e) => e.is(effect)));
}

/** A link drawn as its note's title (or "a note you don't have"); a click opens the note. */
class LinkChip extends WidgetType {
  constructor(
    readonly id: string,
    readonly label: string,
    readonly had: boolean,
    readonly open?: (id: string) => void,
  ) {
    super();
  }
  eq(other: LinkChip): boolean {
    return other.id === this.id && other.label === this.label && other.had === this.had;
  }
  toDOM(): HTMLElement {
    const chip = document.createElement("span");
    chip.className = this.had ? "qn-note-link" : "qn-note-link qn-note-link-missing";
    chip.textContent = this.label;
    chip.dataset.note = this.id;
    if (this.had && this.open) {
      chip.setAttribute("role", "link");
      chip.addEventListener("mousedown", (ev) => {
        ev.preventDefault();
        this.open?.(this.id);
      });
    }
    return chip;
  }
}

/** Whether the selection touches `from..to`: a link being edited shows its own text. */
function touched(state: EditorState, from: number, to: number): boolean {
  return state.selection.ranges.some((r) => r.from <= to && r.to >= from);
}

/**
 * The links in view drawn as their notes' titles. Titles not read yet are
 * asked for (once each) and the link keeps its own text until they come.
 */
function linkDecorations(deps: Pick<NoteLinkDeps, "titles" | "open" | "t">) {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      // Ids asked for and not answered yet; never asked twice meanwhile.
      asking = new Set<string>();
      // Goes up when the titles are forgotten: a lookup asked before then
      // must not clear what a newer one is still asking for.
      round = 0;
      constructor(readonly view: EditorView) {
        this.decorations = this.build();
      }
      // Set when the editor is gone: a lookup answering late changes nothing.
      gone = false;
      update(u: ViewUpdate) {
        const forgot = titlesChanged(u, forgetLinkTitles);
        if (forgot) {
          deps.titles.forget();
          this.asking.clear();
          this.round += 1;
        }
        if (u.docChanged || u.viewportChanged || u.selectionSet || forgot || titlesChanged(u, redrawLinks))
          this.decorations = this.build();
      }
      destroy() {
        this.gone = true;
      }
      build(): DecorationSet {
        const marks: Range<Decoration>[] = [];
        const unread: string[] = [];
        const missing = deps.t("editor:link_missing");
        const untitled = deps.t("editor:link_untitled");
        for (const { from, to } of this.view.visibleRanges) {
          for (const link of findLinks(this.view.state.sliceDoc(from, to))) {
            const start = from + link.from;
            const end = from + link.to;
            const title = deps.titles.get(link.id);
            if (title === undefined) {
              if (!this.asking.has(link.id)) unread.push(link.id);
              continue;
            }
            if (touched(this.view.state, start, end)) continue;
            const label = linkLabel(title, untitled, missing);
            const chip = new LinkChip(link.id, label, title !== null, deps.open);
            marks.push(Decoration.replace({ widget: chip }).range(start, end));
          }
        }
        if (unread.length) this.read(unread);
        return Decoration.set(marks, true);
      }
      read(ids: string[]) {
        for (const id of ids) this.asking.add(id);
        const round = this.round;
        deps.titles.titles(ids).then(
          () => {
            if (round === this.round) for (const id of ids) this.asking.delete(id);
            if (!this.gone) this.view.dispatch({ effects: redrawLinks.of(null) });
          },
          // The vault could not be read (locked, say): the links keep their
          // own text, and are not asked for again until the titles are forgotten.
          () => undefined,
        );
      }
    },
    { decorations: (p) => p.decorations },
  );
}

/** Opens the linked note under the cursor (Alt-Enter), when there is one and it can be opened. */
function openAtCursor(deps: Pick<NoteLinkDeps, "titles" | "open">) {
  return (view: EditorView): boolean => {
    if (!deps.open) return false;
    const head = view.state.selection.main.head;
    const line = view.state.doc.lineAt(head);
    const link = findLinks(line.text).find((l) => line.from + l.from <= head && head <= line.from + l.to);
    // A note the vault lacks (null) or not read yet (undefined) opens nothing.
    if (!link || deps.titles.get(link.id) == null) return false;
    deps.open(link.id);
    return true;
  };
}

/** How a link looks: the title as a soft chip in the theme's primary color; one you don't have, muted. */
const linkTheme = EditorView.baseTheme({
  ".qn-note-link": {
    color: "var(--md-sys-color-primary, #6750a4)",
    backgroundColor: "color-mix(in srgb, var(--md-sys-color-primary, #6750a4) 10%, transparent)",
    borderRadius: "4px",
    padding: "0 3px",
    textDecoration: "underline dotted",
    textUnderlineOffset: "3px",
  },
  ".qn-note-link[role=link]": { cursor: "pointer" },
  ".qn-note-link-missing": {
    color: "var(--md-sys-color-on-surface-variant, #49454f)",
    fontStyle: "italic",
  },
});

/** The editor side of note links: titles in place of ids, and Alt-Enter to open one. */
export function noteLinks(deps: Pick<NoteLinkDeps, "titles" | "open" | "t">): Extension {
  return [linkDecorations(deps), linkTheme, keymap.of([{ key: "Alt-Enter", run: openAtCursor(deps) }])];
}
