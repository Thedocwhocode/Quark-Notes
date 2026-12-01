// Everything a button can do to the text. Buttons never require the
// person to know the syntax: they insert it, select the first field and let
// Tab move through the rest.
import { snippet, type Completion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { EditorSelection } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { CATEGORY_LABELS, wrapSelection, type CatalogEntry } from "../lib/catalog";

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

/** Toggles a pair of marks (`**`, `*`, `~~`, `` ` ``) around each selection. */
export function toggleWrap(view: EditorView, mark: string): void {
  const { state } = view;
  const tr = state.changeByRange((r) => {
    const before = state.sliceDoc(r.from - mark.length, r.from);
    const after = state.sliceDoc(r.to, r.to + mark.length);
    if (before === mark && after === mark) {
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

/** Inserts a plain snippet (tables, links, math) at the cursor. */
export function insertTemplate(view: EditorView, template: string, block = false): void {
  const sel = view.state.selection.main;
  const selected = view.state.sliceDoc(sel.from, sel.to);
  let t = template.replace("$SEL", selected.replace(/[{}]/g, (c) => "\\" + c) || "texto");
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

export const TEMPLATES = {
  link: "[${1:$SEL}](${2:https://})",
  math: "$ ${1:x^2} $",
  mathBlock: "$ ${1:E = mc^2} $",
  table: "| ${1:Coluna} | ${2:Coluna} |\n|---|---|\n| ${3:valor} | ${4:valor} |",
  image: "![${1:descrição}](${2:imagem.png})",
  codeFence: "```${1:linguagem}\n${2:código}\n```",
  rule: "---",
};

/** Plain Markdown building blocks, offered next to the engine functions. */
export interface BasicBlock {
  id: string;
  label: string;
  summaryPt: string;
  run: (view: EditorView) => void;
}

export const BASIC_SECTION = "Básico";

export const BASIC_BLOCKS: BasicBlock[] = [
  { id: "h1", label: "Título", summaryPt: "Título principal da seção.", run: (v) => toggleLinePrefix(v, "# ") },
  { id: "h2", label: "Subtítulo", summaryPt: "Título de segundo nível.", run: (v) => toggleLinePrefix(v, "## ") },
  { id: "h3", label: "Título menor", summaryPt: "Título de terceiro nível.", run: (v) => toggleLinePrefix(v, "### ") },
  { id: "list", label: "Lista", summaryPt: "Lista com marcadores.", run: (v) => toggleLinePrefix(v, "- ") },
  { id: "olist", label: "Lista numerada", summaryPt: "Lista com números.", run: (v) => toggleLinePrefix(v, "1. ") },
  { id: "task", label: "Lista de tarefas", summaryPt: "Itens com caixa de seleção.", run: (v) => toggleLinePrefix(v, "- [ ] ") },
  { id: "quote", label: "Citação", summaryPt: "Trecho citado, recuado.", run: (v) => toggleLinePrefix(v, "> ") },
  { id: "table", label: "Tabela", summaryPt: "Tabela de duas colunas para começar.", run: (v) => insertTemplate(v, TEMPLATES.table, true) },
  { id: "image", label: "Imagem", summaryPt: "Imagem com descrição.", run: (v) => insertTemplate(v, TEMPLATES.image) },
  { id: "link", label: "Link", summaryPt: "Texto que leva a um endereço.", run: (v) => insertTemplate(v, TEMPLATES.link) },
  { id: "math", label: "Fórmula na linha", summaryPt: "Fórmula matemática dentro do texto.", run: (v) => insertTemplate(v, TEMPLATES.math) },
  { id: "mathBlock", label: "Fórmula em destaque", summaryPt: "Fórmula centralizada em linha própria.", run: (v) => insertTemplate(v, TEMPLATES.mathBlock, true) },
  { id: "code", label: "Bloco de código", summaryPt: "Código com destaque de linguagem.", run: (v) => insertTemplate(v, TEMPLATES.codeFence, true) },
  { id: "rule", label: "Linha divisória", summaryPt: "Separa partes do texto.", run: (v) => insertTemplate(v, TEMPLATES.rule, true) },
];

export function basicMatches(block: BasicBlock, query: string): number {
  const q = normalize(query);
  if (!q) return 1;
  const label = normalize(block.label);
  if (label.startsWith(q)) return 3;
  if (label.split(/\s+/).some((w) => w.startsWith(q))) return 2;
  if (label.includes(q) || normalize(block.summaryPt).includes(q)) return 1;
  return 0;
}

function normalize(s: string): string {
  return s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

function score(entry: CatalogEntry, q: string): number {
  if (!q) return 1;
  const label = normalize(entry.label);
  const name = entry.name.toLowerCase();
  if (name.startsWith(q) || label.startsWith(q)) return 3;
  if (label.split(/\s+/).some((w) => w.startsWith(q))) return 2;
  if (name.includes(q) || label.includes(q)) return 1;
  return 0;
}

function toCompletion(entry: CatalogEntry, rank: number): Completion {
  return {
    label: entry.label,
    detail: "." + entry.name,
    info: entry.summaryPt,
    section: CATEGORY_LABELS[entry.category] ?? entry.category,
    boost: rank,
    apply: (view, _c, from, to) => {
      view.dispatch({ changes: { from, to, insert: "" } });
      const cursor = view.state.selection.main.from;
      view.dispatch({ selection: EditorSelection.cursor(cursor) });
      insertFunction(view, entry);
    },
  };
}

/** `/` at the start of a word opens the function menu, searchable in Portuguese. */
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
        section: { name: BASIC_SECTION, rank: -1 },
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
      .map((e) => ({ ...toCompletion(e, 0), label: "." + e.name, detail: e.label }));
    return { from: m.from + dot, options, filter: false };
  };
}
