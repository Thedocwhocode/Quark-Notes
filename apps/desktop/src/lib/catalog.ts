// The engine owns the list of functions (name, signature, snippet). This
// file adds what a person needs to use them without knowing the syntax:
// a translated label, a one-line explanation, an icon group and a
// conversion of the engine's snippet into CodeMirror's snippet grammar. The
// copy lives in the `catalog` namespace (`fn_<id>_label`, `fn_<id>_summary`).
import * as i18n from "../i18n";
import type { FunctionInfo } from "./types";

/** A stable translation id for an engine function: its name in lower case,
 * with anything outside [a-z0-9_] turned into `_`. */
export function catalogId(name: string): string {
  return name.toLowerCase().replace(/[^a-z0-9_]/g, "_");
}

/** The label a category shows, in the current language (or `t` given). */
export function categoryLabel(category: string, t: (key: string) => string = i18n.t): string {
  return i18n.hasKey(`catalog:category_${category}`) ? t(`catalog:category_${category}`) : category;
}

const CATEGORY_ORDER = ["text", "layout", "document", "references", "slides", "logic", "math"];

/** Whether the locale files describe this engine function. */
export function hasCopy(name: string): boolean {
  const id = catalogId(name);
  return i18n.hasKey(`catalog:fn_${id}_label`) && i18n.hasKey(`catalog:fn_${id}_summary`);
}

/** The function's label in the current language, or its engine name when the locale
 * files have none. */
function label(f: FunctionInfo): string {
  const id = catalogId(f.name);
  return i18n.hasKey(`catalog:fn_${id}_label`) ? i18n.t(`catalog:fn_${id}_label`) : f.name;
}

/** The function's summary in the current language, or the engine's own when the locale
 * files have none. */
function summary(f: FunctionInfo): string {
  const id = catalogId(f.name);
  return i18n.hasKey(`catalog:fn_${id}_summary`) ? i18n.t(`catalog:fn_${id}_summary`) : f.summary;
}

export interface CatalogEntry extends FunctionInfo {
  label: string;
  /** The translated one-line explanation (the name predates other languages). */
  summaryPt: string;
  cmSnippet: string;
}

/**
 * Adds the person-facing copy to the engine's list. `label` and `summaryPt`
 * are read in the current language each time they are accessed, so a catalog
 * built once follows a change of language.
 */
export function buildCatalog(fns: FunctionInfo[]): CatalogEntry[] {
  return fns.map((f) => ({
    ...f,
    get label() {
      return label(f);
    },
    get summaryPt() {
      return summary(f);
    },
    cmSnippet: toCmSnippet(f.snippet),
  }));
}

/** Catalog entries grouped by category: the known categories in their fixed order, then
 * any others in the order they first appear. */
export function groupByCategory(entries: CatalogEntry[]): [string, CatalogEntry[]][] {
  const map = new Map<string, CatalogEntry[]>();
  for (const e of entries) {
    const list = map.get(e.category) ?? [];
    list.push(e);
    map.set(e.category, list);
  }
  const known = CATEGORY_ORDER.filter((c) => map.has(c));
  const extra = [...map.keys()].filter((c) => !CATEGORY_ORDER.includes(c));
  return [...known, ...extra].map((c) => [c, map.get(c)!]);
}

type Token = { kind: "text"; text: string } | { kind: "field"; n: string; text: string };

/** Splits `${n:placeholder}` fields out of an engine snippet. Placeholders may hold balanced braces. */
export function tokenize(snippet: string): Token[] {
  const out: Token[] = [];
  let buf = "";
  let i = 0;
  while (i < snippet.length) {
    const m = /^\$\{(\d+):/.exec(snippet.slice(i));
    if (m) {
      let depth = 1;
      let j = i + m[0].length;
      const start = j;
      while (j < snippet.length && depth > 0) {
        if (snippet[j] === "{") depth++;
        else if (snippet[j] === "}") depth--;
        if (depth > 0) j++;
      }
      if (depth === 0) {
        if (buf) out.push({ kind: "text", text: buf });
        buf = "";
        out.push({ kind: "field", n: m[1], text: snippet.slice(start, j) });
        i = j + 1;
        continue;
      }
    }
    buf += snippet[i];
    i++;
  }
  if (buf) out.push({ kind: "text", text: buf });
  return out;
}

// Only `\{` and `\}` are escapes in CodeMirror snippets; a backslash alone stays literal.
const escapeLiteral = (s: string) => s.replace(/[{}]/g, (c) => "\\" + c);

/**
 * CodeMirror's snippet grammar reads `${n:x}` per line and does not allow
 * braces inside x. A placeholder with braces or a line break therefore
 * becomes plain text, keeping the result valid and the inserted text equal
 * to the engine's default.
 */
export function toCmSnippet(snippet: string): string {
  return tokenize(snippet)
    .map((t) => {
      if (t.kind === "text") return escapeLiteral(t.text);
      if (/[{}\n]/.test(t.text)) return escapeLiteral(t.text);
      return "${" + t.n + ":" + t.text + "}";
    })
    .join("");
}

/** The text the snippet inserts with every placeholder at its default. */
export function snippetDefaultText(snippet: string): string {
  return tokenize(snippet)
    .map((t) => t.text)
    .join("");
}

/**
 * Functions that wrap a selection: when text is selected, it replaces the
 * first placeholder instead of the default.
 */
export function wrapSelection(snippet: string, selected: string): string {
  let used = false;
  let firstN: string | null = null;
  return tokenize(snippet)
    .map((t) => {
      if (t.kind === "text") return t.text;
      if (!used) {
        used = true;
        firstN = t.n;
        return selected;
      }
      if (t.n === firstN) return selected;
      return t.text;
    })
    .join("");
}
