// Quarkdown on top of CodeMirror's Markdown: function-call highlighting and
// a "live preview" that hides Markdown marks on lines the cursor is not on,
// so the note reads like a formatted page while staying plain text.
import { insertNewlineContinueMarkup, markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { HighlightStyle, syntaxHighlighting, syntaxTree } from "@codemirror/language";
import { ChangeSet, type EditorState, type Extension, Prec, RangeSetBuilder, type StateCommand, type Transaction } from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  keymap,
  MatchDecorator,
  ViewPlugin,
  type ViewUpdate,
  WidgetType,
} from "@codemirror/view";
import { tags as t } from "@lezer/highlight";

const fnMark = Decoration.mark({ class: "cm-qd-fn" });
const argMark = Decoration.mark({ class: "cm-qd-arg" });
const mathMark = Decoration.mark({ class: "cm-qd-math" });

// `.name` at a word boundary: a Quarkdown function call.
const fnMatcher = new MatchDecorator({
  regexp: /(?<![\w\\])\.[A-Za-z][A-Za-z0-9]*/g,
  decoration: () => fnMark,
});
// `name:{` named arguments.
const argMatcher = new MatchDecorator({
  regexp: /\b[A-Za-z][A-Za-z0-9]*:(?=\{)/g,
  decoration: () => argMark,
});
// `$ ... $` math (Quarkdown wants spaces inside the dollars).
const mathMatcher = new MatchDecorator({
  regexp: /\$ [^$\n]+? \$/g,
  decoration: () => mathMark,
});

/** A view plugin that keeps the marks of one regex matcher up to date as the text
 * and the viewport change. */
function matcherPlugin(m: MatchDecorator) {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = m.createDeco(view);
      }
      update(u: ViewUpdate) {
        this.decorations = m.updateDeco(u, this.decorations);
      }
    },
    { decorations: (v) => v.decorations },
  );
}

/** Lines that hold a cursor or touch a selection keep their raw marks. */
function activeLines(state: EditorState): Set<number> {
  const lines = new Set<number>();
  for (const r of state.selection.ranges) {
    const a = state.doc.lineAt(r.from).number;
    const b = state.doc.lineAt(r.to).number;
    for (let n = a; n <= b; n++) lines.add(n);
  }
  return lines;
}

class BulletWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const s = document.createElement("span");
    s.className = "cm-qd-bullet";
    s.textContent = "•";
    return s;
  }
}

const hidden = Decoration.replace({});
const bullet = Decoration.replace({ widget: new BulletWidget() });
const HIDE_MARKS = new Set(["EmphasisMark", "CodeMark", "StrikethroughMark"]);

/** The live preview's decorations for the visible `ranges`: heading, quote and code
 * lines get their classes, and Markdown marks are hidden (bullets drawn as dots) except
 * on lines with the cursor or a selection. */
export function livePreviewDecorations(state: EditorState, ranges: readonly { from: number; to: number }[]): DecorationSet {
  const active = activeLines(state);
  const found: { from: number; to: number; deco: Decoration }[] = [];
  const tree = syntaxTree(state);
  for (const { from, to } of ranges) {
    tree.iterate({
      from,
      to,
      enter: (node) => {
        const line = state.doc.lineAt(node.from);
        const name = node.name;
        const heading = /^ATXHeading(\d)$/.exec(name);
        if (heading) {
          found.push({ from: line.from, to: line.from, deco: Decoration.line({ class: `cm-qd-h cm-qd-h${heading[1]}` }) });
        }
        if (name === "Blockquote") {
          for (let n = line.number; n <= state.doc.lineAt(node.to).number; n++) {
            const l = state.doc.line(n);
            found.push({ from: l.from, to: l.from, deco: Decoration.line({ class: "cm-qd-quote" }) });
          }
        }
        if (name === "FencedCode") {
          for (let n = line.number; n <= state.doc.lineAt(node.to).number; n++) {
            const l = state.doc.line(n);
            found.push({ from: l.from, to: l.from, deco: Decoration.line({ class: "cm-qd-codeblock" }) });
          }
          return;
        }
        if (active.has(line.number)) return;
        if (name === "HeaderMark") {
          const after = state.doc.sliceString(node.to, node.to + 1);
          found.push({ from: node.from, to: node.to + (after === " " ? 1 : 0), deco: hidden });
        } else if (HIDE_MARKS.has(name)) {
          // An inline code mark hides; a fence mark belongs to a code block and stays.
          if (name === "CodeMark" && node.node.parent?.name !== "InlineCode") return;
          found.push({ from: node.from, to: node.to, deco: hidden });
        } else if (name === "ListMark") {
          const text = state.doc.sliceString(node.from, node.to);
          if (text === "-" || text === "*" || text === "+") found.push({ from: node.from, to: node.to, deco: bullet });
        } else if (name === "QuoteMark") {
          const after = state.doc.sliceString(node.to, node.to + 1);
          found.push({ from: node.from, to: node.to + (after === " " ? 1 : 0), deco: hidden });
        } else if (name === "URL" && node.node.parent?.name === "Link") {
          found.push({ from: node.from - 1, to: node.to + 1, deco: hidden });
        } else if (name === "LinkMark") {
          const parent = node.node.parent?.name;
          if (parent === "Link") found.push({ from: node.from, to: node.to, deco: hidden });
        }
      },
    });
  }
  found.sort((a, b) => a.from - b.from || a.to - b.to);
  const b = new RangeSetBuilder<Decoration>();
  let lastTo = -1;
  for (const f of found) {
    const isLine = f.from === f.to;
    if (!isLine && f.from < lastTo) continue; // never overlap replacements
    b.add(f.from, f.to, f.deco);
    if (!isLine) lastTo = f.to;
  }
  return b.finish();
}

const livePreview = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = livePreviewDecorations(view.state, view.visibleRanges);
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.selectionSet || u.viewportChanged || syntaxTree(u.startState) !== syntaxTree(u.state)) {
        this.decorations = livePreviewDecorations(u.state, u.view.visibleRanges);
      }
    }
  },
  { decorations: (v) => v.decorations },
);

const highlight = HighlightStyle.define([
  { tag: t.heading1, fontSize: "1.6em", fontWeight: "700" },
  { tag: t.heading2, fontSize: "1.35em", fontWeight: "700" },
  { tag: t.heading3, fontSize: "1.15em", fontWeight: "650" },
  { tag: [t.heading4, t.heading5, t.heading6], fontWeight: "650" },
  { tag: t.strong, fontWeight: "700" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strikethrough, textDecoration: "line-through" },
  { tag: t.link, color: "var(--qn-accent)", textDecoration: "underline" },
  { tag: t.url, color: "var(--qn-muted)" },
  { tag: t.monospace, fontFamily: "var(--qn-mono)", fontSize: "0.92em" },
  { tag: t.quote, color: "var(--qn-muted)" },
  { tag: [t.processingInstruction, t.meta], color: "var(--qn-muted)" },
  { tag: t.contentSeparator, color: "var(--qn-muted)" },
]);

export const editorTheme = EditorView.theme({
  "&": { height: "100%", fontSize: "16px", backgroundColor: "transparent", color: "var(--qn-ink)" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "var(--qn-sans)", lineHeight: "1.7", padding: "24px 0 40vh" },
  ".cm-content": { maxWidth: "760px", margin: "0 auto", padding: "0 32px", caretColor: "var(--qn-accent)" },
  ".cm-line": { padding: "0" },
  ".cm-cursor": { borderLeftColor: "var(--qn-accent)", borderLeftWidth: "2px" },
  // CodeMirror's own is blue on the light page and a heavy grey on the dark one.
  ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--md-sys-color-on-surface) 4%, transparent)" },
  ".cm-placeholder": { color: "var(--md-sys-color-on-surface-variant)" },
  ".cm-selectionBackground, &.cm-focused .cm-selectionBackground, ::selection": {
    backgroundColor: "var(--qn-selection) !important",
  },
  ".cm-qd-fn": { color: "var(--qn-fn)", fontFamily: "var(--qn-mono)", fontSize: "0.92em", fontWeight: "600" },
  ".cm-qd-arg": { color: "var(--qn-arg)", fontFamily: "var(--qn-mono)", fontSize: "0.88em" },
  ".cm-qd-math": { color: "var(--qn-math)", fontFamily: "var(--qn-mono)", fontSize: "0.92em" },
  ".cm-qd-h": { paddingTop: "0.4em !important" },
  ".cm-qd-quote": { borderLeft: "3px solid var(--qn-rule)", paddingLeft: "14px !important" },
  ".cm-qd-codeblock": { fontFamily: "var(--qn-mono)", fontSize: "0.9em", backgroundColor: "var(--qn-code-bg)" },
  ".cm-qd-bullet": { color: "var(--qn-accent)", fontWeight: "700", padding: "0 2px" },
  ".cm-tooltip.cm-tooltip-autocomplete": {
    border: "1px solid var(--qn-rule)",
    borderRadius: "10px",
    overflow: "hidden",
    backgroundColor: "var(--qn-paper)",
    boxShadow: "0 12px 32px rgba(0,0,0,.14)",
  },
  ".cm-tooltip-autocomplete > ul": { fontFamily: "var(--qn-sans)", maxHeight: "320px" },
  ".cm-tooltip-autocomplete > ul > li": { padding: "6px 12px !important", lineHeight: "1.3" },
  ".cm-tooltip-autocomplete > ul > li[aria-selected]": { backgroundColor: "var(--qn-selection)", color: "var(--qn-ink)" },
  ".cm-completionDetail": { fontFamily: "var(--qn-mono)", fontStyle: "normal", color: "var(--qn-muted)", marginLeft: "8px" },
  ".cm-completionSection": { fontSize: "11px", textTransform: "uppercase", letterSpacing: ".06em", color: "var(--qn-muted)", padding: "8px 12px 2px" },
  ".cm-completionInfo": { fontFamily: "var(--qn-sans)", padding: "8px 12px", maxWidth: "280px" },
});

/** Whether `text` holds nothing but blank space and quote marks. */
const isBlank = (text: string) => !/[^\s>]/.test(text);

/** Enter on an empty item leaves the list, and leaves a blank line behind it.
 * The library's own Enter only takes the marker off, and Markdown reads the
 * next line, glued under the last item, as part of that item: on the page
 * and in the exported PDF the new paragraph ended up inside the bullet. */
export const leaveList: StateCommand = ({ state, dispatch }) => {
  const { main, ranges } = state.selection;
  const line = state.doc.lineAt(main.head);
  if (ranges.length > 1 || !main.empty || line.number === 1 || !/^[\s>]*(?:[-*+]|\d+[.)])(?:\s+\[[ xX]\])?\s*$/.test(line.text)) return false;
  let taken: Transaction | undefined;
  insertNewlineContinueMarkup({ state, dispatch: (tr) => (taken = tr) });
  if (!taken) return false;
  const after = taken.state.doc.lineAt(taken.state.selection.main.head);
  // Still in a list (one level up), or a blank line is there already.
  if (!isBlank(after.text) || after.number !== line.number || isBlank(state.doc.line(line.number - 1).text)) {
    dispatch(taken);
    return true;
  }
  const blank = ChangeSet.of({ from: after.from, insert: `${after.text}${state.lineBreak}` }, taken.state.doc.length, state.lineBreak);
  dispatch(
    state.update({
      changes: taken.changes.compose(blank),
      selection: { anchor: after.to + after.length + 1 },
      scrollIntoView: true,
      userEvent: "input",
    }),
  );
  return true;
};

/** The editor's Quarkdown language: Markdown without indented code blocks, function
 * calls, named arguments and math highlighted, the live preview and line wrapping. */
export function quarkdown(): Extension {
  return [
    // Ahead of the Enter `markdown` brings, which would run first.
    Prec.highest(keymap.of([{ key: "Enter", run: leaveList }])),
    // The engine has no indented code blocks: indentation is how a call's
    // body is written. Without this, a `.box` body looks like code.
    markdown({ base: markdownLanguage, extensions: [{ remove: ["IndentedCode"] }] }),
    syntaxHighlighting(highlight),
    matcherPlugin(fnMatcher),
    matcherPlugin(argMatcher),
    matcherPlugin(mathMatcher),
    livePreview,
    EditorView.lineWrapping,
  ];
}
