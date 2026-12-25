// How a code note looks: monospaced, line numbers in a quiet gutter, and the
// language's parts (keywords, strings, numbers, comments) in the app's own
// colors, which follow the light or dark theme.
//
// Analogy: a highlighter set with four pens. Every language is marked with
// the same pens, so a string is the same green in Python as in SQL, and the
// pens swap shades when the room goes dark.
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import type { Extension } from "@codemirror/state";
import { tags as t } from "@lezer/highlight";

const colors = HighlightStyle.define([
  { tag: [t.keyword, t.controlKeyword, t.operatorKeyword, t.definitionKeyword, t.moduleKeyword], color: "var(--qn-fn)", fontWeight: "600" },
  { tag: [t.string, t.special(t.string), t.regexp, t.character], color: "var(--qn-math)" },
  { tag: [t.number, t.bool, t.null, t.atom, t.unit], color: "var(--qn-arg)" },
  { tag: [t.comment, t.lineComment, t.blockComment, t.docComment], color: "var(--qn-muted)", fontStyle: "italic" },
  { tag: [t.function(t.variableName), t.function(t.propertyName), t.macroName], color: "var(--qn-accent)" },
  { tag: [t.typeName, t.className, t.namespace, t.tagName], color: "var(--qn-arg)", fontWeight: "600" },
  { tag: [t.attributeName, t.propertyName, t.labelName], color: "var(--qn-fn)" },
  { tag: [t.meta, t.processingInstruction, t.annotation], color: "var(--qn-muted)" },
  { tag: t.invalid, textDecoration: "underline wavy var(--qn-accent)" },
  // Markdown and LaTeX notes use the heading and emphasis marks too.
  { tag: t.heading, fontWeight: "700" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strong, fontWeight: "700" },
  { tag: t.link, color: "var(--qn-accent)", textDecoration: "underline" },
]);

const look = EditorView.theme({
  "&": { height: "100%", fontSize: "14px", backgroundColor: "var(--qn-code-bg)", color: "var(--qn-ink)", borderRadius: "12px" },
  "&.cm-focused": { outline: "2px solid var(--md-sys-color-primary)", outlineOffset: "-2px" },
  ".cm-scroller": { fontFamily: "var(--qn-mono)", lineHeight: "1.6", padding: "12px 0" },
  ".cm-content": { caretColor: "var(--qn-accent)", padding: "0 16px 0 4px" },
  ".cm-gutters": { backgroundColor: "transparent", color: "var(--qn-muted)", border: "none" },
  ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--qn-ink)" },
  ".cm-activeLine": { backgroundColor: "var(--qn-selection)" },
  ".cm-cursor": { borderLeftColor: "var(--qn-accent)", borderLeftWidth: "2px" },
  ".cm-placeholder": { color: "var(--md-sys-color-on-surface-variant)" },
  ".cm-selectionBackground, &.cm-focused .cm-selectionBackground, ::selection": {
    backgroundColor: "var(--qn-selection) !important",
  },
  ".cm-matchingBracket": { outline: "1px solid var(--qn-muted)", backgroundColor: "transparent" },
});

/** The code note's look: the theme and the colors of the language's parts. */
export const codeLook: Extension = [look, syntaxHighlighting(colors)];
