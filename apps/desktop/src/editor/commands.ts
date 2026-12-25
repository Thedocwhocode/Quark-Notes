// Everything a button can do to the text. Buttons never require the
// person to know the syntax: they insert it, select the first field and let
// Tab move through the rest.
import { snippet, type Completion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { EditorSelection, type EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import * as i18n from "../i18n";
import { categoryLabel, wrapSelection, type CatalogEntry } from "../lib/catalog";

/** Inserts a catalog function where the cursor is. */
export function insertFunction(view: EditorView, entry: CatalogEntry): void {
  const { state } = view;
  const sel = state.selection.main;
  const selected = state.sliceDoc(sel.from, sel.to);

  // Inline function over a selection: the selection becomes its argument.
  if (!entry.block && selected && !selected.includes("\n")) {
    const text = wrapSelection(entry.snippet, selected);
    view.dispatch({
      changes: { from: sel.from, to: sel.to, insert: text },
      selection: EditorSelection.cursor(sel.from + text.length),
      userEvent: "input.function",
    });
    view.focus();
    return;
  }

  let from = sel.from;
  let to = sel.to;
  let template = entry.cmSnippet;
  if (entry.block) {
    // A block function starts on its own line, separated by a blank line.
    const line = state.doc.lineAt(from);
    const before = state.sliceDoc(line.from, from);
    if (before.trim() !== "") {
      from = to = line.to;
      template = "\n\n" + template;
    } else if (line.number > 1 && state.doc.line(line.number - 1).text.trim() !== "") {
      template = "\n" + template;
    }
  }
  snippet(template)(view, { label: entry.name }, from, to);
  view.focus();
}

/** Whether the text between `from` and `to` already has `mark` around it. Bold
 * and italic share the asterisk, so theirs are counted: one is italic, two are
 * bold and three are both. */
function isWrapped(state: EditorState, from: number, to: number, mark: string): boolean {
  if (mark !== "*" && mark !== "**") {
    return state.sliceDoc(from - mark.length, from) === mark && state.sliceDoc(to, to + mark.length) === mark;
  }
  const before = /\**$/.exec(state.sliceDoc(Math.max(0, from - 3), from))![0].length;
  const after = /^\**/.exec(state.sliceDoc(to, to + 3))![0].length;
  const stars = Math.min(before, after);
  return mark === "**" ? stars >= 2 : stars % 2 === 1;
}

/** Toggles a pair of marks (`**`, `*`, `~~`, `` ` ``) around each selection. */
export function toggleWrap(view: EditorView, mark: string): void {
  const { state } = view;
  const tr = state.changeByRange((r) => {
    if (isWrapped(state, r.from, r.to, mark)) {
      return {
        changes: [
          { from: r.from - mark.length, to: r.from, insert: "" },
          { from: r.to, to: r.to + mark.length, insert: "" },
        ],
        range: EditorSelection.range(r.from - mark.length, r.to - mark.length),
      };
    }
    return {
      changes: [
        { from: r.from, insert: mark },
        { from: r.to, insert: mark },
      ],
      range: EditorSelection.range(r.from + mark.length, r.to + mark.length),
    };
  });
  view.dispatch(state.update(tr, { userEvent: "input.format" }));
  view.focus();
}

const LINE_PREFIXES = /^(#{1,6} |> |- \[[ xX]\] |[-*+] |\d+\. )/;

/** Sets (or clears, if already set) a line prefix on every selected line. */
export function toggleLinePrefix(view: EditorView, prefix: string): void {
  const { state } = view;
  const changes: { from: number; to: number; insert: string }[] = [];
  const seen = new Set<number>();
  for (const r of state.selection.ranges) {
    for (let n = state.doc.lineAt(r.from).number; n <= state.doc.lineAt(r.to).number; n++) {
      if (seen.has(n)) continue;
      seen.add(n);
      const line = state.doc.line(n);
      const current = LINE_PREFIXES.exec(line.text)?.[0] ?? "";
      const insert = current === prefix ? "" : prefix;
      changes.push({ from: line.from, to: line.from + current.length, insert });
    }
  }
  view.dispatch({ changes, userEvent: "input.format" });
  view.focus();
}

/** The field of a template that takes the selected text: `${1:$SEL}`, or
 * `${1:$SEL|x^2}` with the words it shows when nothing is selected. */
const SELECTED = /\$\{(\d+):\$SEL(?:\|([^{}]*))?\}/;

/** Puts `before` and `after` around the selected text, which stays exactly as it
 * is: a snippet would indent its lines and break on the braces of LaTeX. The
 * example in `after` ("https://") is left selected, to type over. */
function wrapSelected(view: EditorView, before: string, after: string): void {
  const { from, to } = view.state.selection.main;
  const field = /\$\{\d+:([^{}]*)\}/.exec(after);
  const end = field ? after.replace(field[0], () => field[1]) : after;
  const anchor = to + before.length + (field ? field.index : end.length);
  view.dispatch({
    changes: [
      { from, insert: before },
      { from: to, insert: end },
    ],
    selection: { anchor, head: anchor + (field ? field[1].length : 0) },
    scrollIntoView: true,
    userEvent: "input",
  });
  view.focus();
}

/** Inserts a plain snippet (tables, links, math) at the cursor, or around the
 * selected text when the template has a place for it. */
export function insertTemplate(view: EditorView, template: string, block = false): void {
  const sel = view.state.selection.main;
  const place = SELECTED.exec(template);
  if (place && !sel.empty) {
    wrapSelected(view, template.slice(0, place.index), template.slice(place.index + place[0].length));
    return;
  }
  let t = template.replace(SELECTED, (_, field: string, empty?: string) => `\${${field}:${empty ?? i18n.t("commands:template_text")}}`);
  let from = sel.from;
  let to = sel.to;
  if (block) {
    const line = view.state.doc.lineAt(from);
    if (line.text.trim() !== "") {
      from = to = line.to;
      t = "\n\n" + t;
    }
  }
  snippet(t)(view, { label: "template" }, from, to);
  view.focus();
}

/**
 * Puts dictated text at the cursor as plain text (no snippet fields), with a
 * space before it when it would otherwise stick to the previous word. With
 * `block`, it goes in a paragraph of its own instead, with a blank line on
 * each side that has text. Returns false, changing nothing, when the note
 * cannot be edited right now.
 */
export function insertDictation(view: EditorView, text: string, block = false): boolean {
  const clean = text.trim();
  if (!clean) return true;
  if (view.state.readOnly) return false;
  const doc = view.state.doc;
  const sel = view.state.selection.main;
  let from = sel.from;
  let to = sel.to;
  let before = "";
  let after = "";
  if (block) {
    const line = doc.lineAt(from);
    const filled = (n: number) => n >= 1 && n <= doc.lines && doc.line(n).text.trim() !== "";
    if (line.text.trim() !== "") {
      // After the current paragraph's line: a blank line before, and one
      // after if text follows right below.
      from = to = line.to;
      before = "\n\n";
      if (filled(line.number + 1)) after = "\n";
    } else {
      // On an empty line: take it, and keep the text around apart.
      from = line.from;
      to = line.to;
      if (filled(line.number - 1)) before = "\n";
      if (filled(line.number + 1)) after = "\n";
    }
  } else {
    const prev = view.state.sliceDoc(Math.max(0, from - 1), from);
    if (prev && !/\s/.test(prev)) before = " ";
  }
  view.dispatch({
    changes: { from, to, insert: before + clean + after },
    selection: { anchor: from + before.length + clean.length },
    scrollIntoView: true,
    userEvent: "input.dictation",
  });
  return true;
}

/** Snippets for plain Markdown. Their placeholder words are read in the
 * current language each time a template is used. */
export const TEMPLATES = {
  link: "[${1:$SEL}](${2:https://})",
  math: "$ ${1:$SEL|x^2} $",
  mathBlock: "$ ${1:E = mc^2} $",
  get table() {
    const column = i18n.t("commands:template_column");
    const value = i18n.t("commands:template_value");
    return `| \${1:${column}} | \${2:${column}} |\n|---|---|\n| \${3:${value}} | \${4:${value}} |`;
  },
  get image() {
    return `![\${1:$SEL|${i18n.t("commands:template_image_alt")}}](\${2:${i18n.t("commands:template_image_file")}})`;
  },
  get codeFence() {
    return `\`\`\`\${1:${i18n.t("commands:template_language")}}\n\${2:${i18n.t("commands:template_code")}}\n\`\`\``;
  },
  rule: "---",
};

/** Plain Markdown building blocks, offered next to the engine functions.
 * `label` and `summaryPt` are read in the current language on each access. */
export interface BasicBlock {
  id: string;
  label: string;
  summaryPt: string;
  run: (view: EditorView) => void;
}

/** The name of the section that holds the basic blocks. */
export function basicSectionLabel(t: (key: string) => string = i18n.t): string {
  return t("commands:basic_section");
}

/** A basic block whose label and summary are read in the current language each time. */
function basic(id: string, key: string, run: (view: EditorView) => void): BasicBlock {
  return {
    id,
    get label() {
      return i18n.t(`commands:block_${key}`);
    },
    get summaryPt() {
      return i18n.t(`commands:block_${key}_summary`);
    },
    run,
  };
}

export const BASIC_BLOCKS: BasicBlock[] = [
  basic("h1", "h1", (v) => toggleLinePrefix(v, "# ")),
  basic("h2", "h2", (v) => toggleLinePrefix(v, "## ")),
  basic("h3", "h3", (v) => toggleLinePrefix(v, "### ")),
  basic("list", "list", (v) => toggleLinePrefix(v, "- ")),
  basic("olist", "olist", (v) => toggleLinePrefix(v, "1. ")),
  basic("task", "task", (v) => toggleLinePrefix(v, "- [ ] ")),
  basic("quote", "quote", (v) => toggleLinePrefix(v, "> ")),
  basic("table", "table", (v) => insertTemplate(v, TEMPLATES.table, true)),
  basic("image", "image", (v) => insertTemplate(v, TEMPLATES.image)),
  basic("link", "link", (v) => insertTemplate(v, TEMPLATES.link)),
  basic("math", "math", (v) => insertTemplate(v, TEMPLATES.math)),
  basic("mathBlock", "math_block", (v) => insertTemplate(v, TEMPLATES.mathBlock, true)),
  basic("code", "code", (v) => insertTemplate(v, TEMPLATES.codeFence, true)),
  basic("rule", "rule", (v) => insertTemplate(v, TEMPLATES.rule, true)),
];

/** How well a basic block matches what was typed after "/": 3 when its label starts
 * with it, 2 when a word does, 1 for any other match (or nothing typed), 0 for none. */
export function basicMatches(block: BasicBlock, query: string): number {
  const q = normalize(query);
  if (!q) return 1;
  const label = normalize(block.label);
  if (label.startsWith(q)) return 3;
  if (label.split(/\s+/).some((w) => w.startsWith(q))) return 2;
  if (label.includes(q) || normalize(block.summaryPt).includes(q)) return 1;
  return 0;
}

/** Lower case with the accents taken off, so "título" matches "titulo". */
function normalize(s: string): string {
  return s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

/** How well a catalog entry matches the query, ranked like `basicMatches`, by its
 * label or its engine name. */
function score(entry: CatalogEntry, q: string): number {
  if (!q) return 1;
  const label = normalize(entry.label);
  const name = entry.name.toLowerCase();
  if (name.startsWith(q) || label.startsWith(q)) return 3;
  if (label.split(/\s+/).some((w) => w.startsWith(q))) return 2;
  if (name.includes(q) || label.includes(q)) return 1;
  return 0;
}

/** A catalog entry as a completion: picking it removes the typed text and inserts the
 * function's snippet. */
function toCompletion(entry: CatalogEntry, rank: number): Completion {
  return {
    label: entry.label,
    detail: "." + entry.name,
    info: entry.summaryPt,
    section: categoryLabel(entry.category),
    boost: rank,
    apply: (view, _c, from, to) => {
      view.dispatch({ changes: { from, to, insert: "" } });
      const cursor = view.state.selection.main.from;
      view.dispatch({ selection: EditorSelection.cursor(cursor) });
      insertFunction(view, entry);
    },
  };
}

/** `/` at the start of a word opens the function menu, searchable in the current language. */
export function slashSource(getCatalog: () => CatalogEntry[]) {
  return (ctx: CompletionContext): CompletionResult | null => {
    const m = ctx.matchBefore(/(?:^|\s)\/[\p{L}\d]*$/u);
    if (!m) return null;
    const slash = m.text.indexOf("/");
    const from = m.from + slash;
    const q = normalize(m.text.slice(slash + 1));
    const basics: Completion[] = BASIC_BLOCKS.map((b) => [b, basicMatches(b, q)] as const)
      .filter(([, s]) => s > 0)
      .map(([b, s]) => ({
        label: b.label,
        info: b.summaryPt,
        section: { name: basicSectionLabel(), rank: -1 },
        boost: s,
        apply: (view: EditorView, _c: Completion, f: number, t: number) => {
          view.dispatch({ changes: { from: f, to: t, insert: "" }, selection: EditorSelection.cursor(f) });
          b.run(view);
        },
      }));
    const options = getCatalog()
      .map((e) => [e, score(e, q)] as const)
      .filter(([, s]) => s > 0)
      .map(([e, s]) => toCompletion(e, s));
    return { from, options: [...basics, ...options], filter: false };
  };
}

/** `.na…` completes function names for people who already know them. */
export function dotSource(getCatalog: () => CatalogEntry[]) {
  return (ctx: CompletionContext): CompletionResult | null => {
    const m = ctx.matchBefore(/(?:^|\s)\.[A-Za-z]*$/);
    if (!m || (!ctx.explicit && m.text.trim() === ".")) return null;
    const dot = m.text.indexOf(".");
    const q = m.text.slice(dot + 1).toLowerCase();
    const options = getCatalog()
      .filter((e) => e.name.startsWith(q))
      // toCompletion makes a new object each time: filled in place, not copied.
      .map((e) => Object.assign(toCompletion(e, 0), { label: "." + e.name, detail: e.label }));
    return { from: m.from + dot, options, filter: false };
  };
}
