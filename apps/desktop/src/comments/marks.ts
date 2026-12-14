// The editor's highlight of the words comments are pinned to (phase 17,
// deliverable 4a): a soft background under each open thread's words, a
// stronger one under the thread picked in the panel, and a dashed one
// under the words a comment is being written about. An open suggested
// change (deliverable 4b) strikes its words through and shows the words
// proposed in their place right after them, in the text itself.
//
// The places come from the vault (CommentThread.from/to), as offsets into
// the text at the version the read was made for. Typing goes on while the
// read is on its way, so the field keeps the changes made since the read
// started ("tracking") and moves the places through them when they land.
// After that, the highlights move with the text like a selection does.
//
// Analogy: a transparent sheet laid over the page with highlighter strokes
// on it; when a line is added above, the sheet slides down with the words.
import { ChangeSet, StateEffect, StateField, type EditorState, type Extension, type Range } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import type { CommentThread, NoteSuggestion } from "../lib/types";

/** One thread's words, in the editor's offsets. A settled thread keeps a
 * mark too, drawn only while it is the picked one, so it can be found.
 * A suggestion's mark carries the words it proposes (`text`, "" to delete
 * them); a thread's has none. */
export interface CommentMark {
  id: string;
  from: number;
  to: number;
  done: boolean;
  text?: string;
}

/** The words a suggestion proposes, drawn after the words it replaces;
 * not part of the text (nothing typed or saved goes through them). */
class Proposed extends WidgetType {
  constructor(readonly text: string) {
    super();
  }
  eq(other: Proposed): boolean {
    return other.text === this.text;
  }
  toDOM(): HTMLElement {
    const span = document.createElement("span");
    span.className = "qn-suggest-ins";
    span.textContent = this.text;
    return span;
  }
}

/** Starts keeping the changes made from now on, for a read about to go
 * out (`true`), or stops keeping them, for a read that failed (`false`). */
export const trackChanges = StateEffect.define<boolean>();

/** Replaces every thread mark with `marks`, given in the offsets of the
 * text as it was at the last `trackChanges` (`tracked`) or as it is now. */
export const setCommentMarks = StateEffect.define<{ marks: CommentMark[]; tracked: boolean }>();

/** Draws the thread `id` stronger (the one picked in the panel), or none. */
export const setActiveMark = StateEffect.define<string | null>();

/** Puts the dashed highlight of a comment being written on `from..to`, or
 * takes it off (`null`). */
export const setDraftMark = StateEffect.define<{ from: number; to: number } | null>();

/** The dashed highlight under the words a comment is being written about. */
const draft = Decoration.mark({ class: "qn-comment-draft" });

/** The class a thread's words get: an open one is highlighted, a settled
 * one only when picked; a suggestion's words are struck through too. */
function markClass(m: CommentMark, active: string | null): string {
  const picked = m.id === active;
  const struck = m.text !== undefined && (picked || !m.done) ? " qn-suggest-del" : "";
  if (picked) return `qn-comment-mark qn-comment-mark-active${struck}`;
  return (m.done ? "qn-comment-done" : "qn-comment-mark") + struck;
}

/** `marks` as decorations over a text `length` long: each clamped to the
 * text, an empty one left out, in the order CodeMirror needs. Each keeps
 * its item's id, state and proposed words in its spec, for
 * `setActiveMark`; an open suggestion's proposed words follow its own. */
export function decorations(marks: CommentMark[], active: string | null, length: number): DecorationSet {
  const ranges: Range<Decoration>[] = [];
  for (const m of marks) {
    const from = Math.max(0, Math.min(m.from, length));
    const to = Math.max(0, Math.min(m.to, length));
    if (to <= from) continue;
    ranges.push(Decoration.mark({ class: markClass(m, active), id: m.id, done: m.done, text: m.text }).range(from, to));
    if (m.text && !m.done) ranges.push(Decoration.widget({ widget: new Proposed(m.text), side: 1 }).range(to));
  }
  return Decoration.set(ranges, true);
}

/** The marks for `threads` and `suggestions`: those whose words are still
 * in the text; a decided suggestion is drawn only while picked. */
export function marksFor(threads: CommentThread[], suggestions: NoteSuggestion[] = []): CommentMark[] {
  const here = <T extends { place: string }>(items: T[]) => items.filter((x) => x.place === "here");
  return [
    ...here(threads).map((th) => ({ id: th.id, from: th.from, to: th.to, done: th.done })),
    ...here(suggestions).map((s) => ({ id: s.id, from: s.from, to: s.to, done: s.state !== "open", text: s.text })),
  ];
}

/** The marks `set` holds, where they stand now (the proposed words drawn
 * after a suggestion are not marks of their own). */
function marksIn(set: DecorationSet, length: number): CommentMark[] {
  const out: CommentMark[] = [];
  set.between(0, length, (from, to, deco) => {
    if (deco.spec.widget) return;
    const { id, done, text } = deco.spec as { id: string; done: boolean; text?: string };
    out.push({ id, done, from, to, ...(text === undefined ? {} : { text }) });
  });
  return out;
}

/** What the field holds: the threads' highlights and which one is picked,
 * the draft's highlight, and the changes a read on its way must skip. */
interface Marks {
  threads: DecorationSet;
  active: string | null;
  draft: DecorationSet;
  /** The changes made since the last `trackChanges`, or none kept. */
  since: ChangeSet | null;
}

/** The highlights, moved with every change to the text; the effects above
 * replace or restyle them. */
const field = StateField.define<Marks>({
  create: () => ({ threads: Decoration.none, active: null, draft: Decoration.none, since: null }),
  update(value, tr) {
    let { threads, active, draft: drafted, since } = value;
    const length = tr.state.doc.length;
    threads = threads.map(tr.changes);
    drafted = drafted.map(tr.changes);
    if (since) since = since.compose(tr.changes);
    for (const e of tr.effects) {
      if (e.is(trackChanges)) since = e.value ? ChangeSet.empty(length) : null;
      if (e.is(setCommentMarks)) {
        const move = e.value.tracked ? since : null;
        const marks = move
          ? e.value.marks.map((m) => ({ ...m, from: move.mapPos(m.from, 1), to: move.mapPos(m.to, -1) }))
          : e.value.marks;
        threads = decorations(marks, active, length);
        if (e.value.tracked) since = null;
      }
      if (e.is(setActiveMark)) {
        active = e.value;
        threads = decorations(marksIn(threads, length), active, length);
      }
      if (e.is(setDraftMark)) {
        const at = e.value;
        drafted = at && at.to > at.from ? Decoration.set([draft.range(at.from, at.to)]) : Decoration.none;
      }
    }
    return { threads, active, draft: drafted, since };
  },
  provide: (f) => [EditorView.decorations.from(f, (v) => v.threads), EditorView.decorations.from(f, (v) => v.draft)],
});

/** How each highlight looks, in the theme's tertiary color. */
const theme = EditorView.baseTheme({
  ".qn-comment-mark": {
    backgroundColor: "color-mix(in srgb, var(--md-sys-color-tertiary, #7d5260) 16%, transparent)",
    borderBottom: "2px solid color-mix(in srgb, var(--md-sys-color-tertiary, #7d5260) 55%, transparent)",
  },
  ".qn-comment-mark-active": {
    backgroundColor: "color-mix(in srgb, var(--md-sys-color-tertiary, #7d5260) 34%, transparent)",
  },
  // A settled thread's words: tracked, not drawn.
  ".qn-comment-done": {},
  ".qn-comment-draft": {
    borderBottom: "2px dashed var(--md-sys-color-tertiary, #7d5260)",
  },
  // A suggestion's words, struck through, and the ones proposed after them.
  ".qn-suggest-del": {
    textDecoration: "line-through",
    textDecorationColor: "var(--md-sys-color-error, #b3261e)",
  },
  ".qn-suggest-ins": {
    color: "var(--md-sys-color-tertiary, #7d5260)",
    textDecoration: "underline",
    marginLeft: "2px",
  },
});

/** Who wants to hear, per editor, when the draft's words change. */
const draftWatchers = new WeakMap<EditorView, Set<() => void>>();

/** Tells the watchers of an editor when the words of the comment being
 * written read differently: typed into, or the draft moved elsewhere. */
const draftNotice = EditorView.updateListener.of((update) => {
  const watchers = draftWatchers.get(update.view);
  if (!watchers?.size || draftText(update.startState) === draftText(update.state)) return;
  watchers.forEach((watch) => watch());
});

/** The editor extension that draws the highlights. */
export const commentMarks: Extension = [field, theme, draftNotice];

/** Calls `watch` each time the draft's words in `view` change; gives the
 * function that stops it. */
export function watchDraft(view: EditorView, watch: () => void): () => void {
  const watchers = draftWatchers.get(view) ?? new Set();
  draftWatchers.set(view, watchers.add(watch));
  return () => watchers.delete(watch);
}

/** The words of the comment being written, as they read now; null when
 * none is being written. */
export function draftText(state: EditorState): string | null {
  const range = draftRange(state);
  return range ? state.sliceDoc(range.from, range.to) : null;
}

/** Where the words of the comment being written stand now, or null when
 * none is being written (or its words were all deleted). */
export function draftRange(state: EditorState): { from: number; to: number } | null {
  const set = state.field(field, false)?.draft;
  if (!set || set.size === 0) return null;
  const cursor = set.iter();
  return { from: cursor.from, to: cursor.to };
}

/** Where thread `id`'s words stand now, or null when it has no mark. */
export function markRange(state: EditorState, id: string): { from: number; to: number } | null {
  const marks = state.field(field, false);
  const found = marks ? marksIn(marks.threads, state.doc.length).find((m) => m.id === id) : undefined;
  return found ? { from: found.from, to: found.to } : null;
}

/** The thread marks drawn highlighted now, as `[from, to]` pairs: for tests. */
export function drawnMarks(state: EditorState): [number, number][] {
  return marksIn(state.field(field).threads, state.doc.length)
    .filter((m) => !m.done || m.id === state.field(field).active)
    .map((m) => [m.from, m.to]);
}
