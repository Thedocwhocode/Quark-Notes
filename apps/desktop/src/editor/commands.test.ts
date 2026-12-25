import { describe, expect, it } from "vitest";
import { EditorState, EditorSelection } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import fns from "../test/fixtures/functions.json";
import { buildCatalog } from "../lib/catalog";
import type { FunctionInfo } from "../lib/types";
import { insertFunction, insertTemplate, TEMPLATES, toggleLinePrefix, toggleWrap } from "./commands";
import { livePreviewDecorations, quarkdown } from "./quarkdown";

const catalog = buildCatalog(fns as FunctionInfo[]);
const fn = (name: string) => catalog.find((e) => e.name === name)!;

function makeView(doc: string, anchor: number, head = anchor) {
  const parent = document.createElement("div");
  return new EditorView({ state: EditorState.create({ doc, selection: EditorSelection.single(anchor, head), extensions: quarkdown() }), parent });
}

describe("format commands", () => {
  it("toggles bold on and off", () => {
    const v = makeView("olá mundo", 4, 9);
    toggleWrap(v, "**");
    expect(v.state.doc.toString()).toBe("olá **mundo**");
    toggleWrap(v, "**");
    expect(v.state.doc.toString()).toBe("olá mundo");
  });

  it("adds italic to bold and bold to italic, and takes off only the one asked for", () => {
    const v = makeView("**negrito**", 2, 9);
    toggleWrap(v, "*");
    expect(v.state.doc.toString()).toBe("***negrito***");
    toggleWrap(v, "**");
    expect(v.state.doc.toString()).toBe("*negrito*");
    toggleWrap(v, "**");
    expect(v.state.doc.toString()).toBe("***negrito***");
    toggleWrap(v, "*");
    expect(v.state.doc.toString()).toBe("**negrito**");
  });

  it("sets, swaps and clears line prefixes", () => {
    const v = makeView("Título", 0);
    toggleLinePrefix(v, "# ");
    expect(v.state.doc.toString()).toBe("# Título");
    toggleLinePrefix(v, "## ");
    expect(v.state.doc.toString()).toBe("## Título");
    toggleLinePrefix(v, "## ");
    expect(v.state.doc.toString()).toBe("Título");
  });
});

describe("insertTemplate", () => {
  it("puts the selected text inside a formula, braces and all", () => {
    const v = makeView("a dose \\frac{a}{b} aqui", 7, 18);
    insertTemplate(v, TEMPLATES.math);
    expect(v.state.doc.toString()).toBe("a dose $ \\frac{a}{b} $ aqui");
  });

  it("makes the selected text an image's description, and waits for the file", () => {
    const v = makeView("Curva de sobrevida", 0, 18);
    insertTemplate(v, TEMPLATES.image);
    expect(v.state.doc.toString()).toMatch(/^!\[Curva de sobrevida\]\(.+\)$/);
    const sel = v.state.selection.main;
    expect(v.state.sliceDoc(sel.to, sel.to + 1)).toBe(")");
    expect(sel.empty).toBe(false);
  });

  it("leaves the lines of the selected text as they are", () => {
    const v = makeView("  a\n\tb", 2, 6);
    insertTemplate(v, TEMPLATES.math);
    expect(v.state.doc.toString()).toBe("  $ a\n\tb $");
  });

  it("offers an example to type over when nothing is selected", () => {
    const v = makeView("", 0);
    insertTemplate(v, TEMPLATES.math);
    expect(v.state.doc.toString()).toBe("$ x^2 $");
    const sel = v.state.selection.main;
    expect(v.state.sliceDoc(sel.from, sel.to)).toBe("x^2");
  });
});

describe("insertFunction", () => {
  it("puts a block function on its own paragraph", () => {
    const v = makeView("Texto", 5);
    insertFunction(v, fn("pagebreak"));
    expect(v.state.doc.toString()).toBe("Texto\n\n.pagebreak");
  });

  it("selects the first field so typing replaces it", () => {
    const v = makeView("", 0);
    insertFunction(v, fn("docname"));
    const sel = v.state.selection.main;
    expect(v.state.sliceDoc(sel.from, sel.to)).toBe("My document");
  });

  it("wraps a selection with an inline function", () => {
    const v = makeView("isso importa", 5, 12);
    insertFunction(v, fn("highlight"));
    expect(v.state.doc.toString()).toBe("isso .highlight {importa}");
  });
});

describe("live preview", () => {
  it("hides marks off the cursor line and shows them on it", () => {
    const doc = "# Título\n\ntexto **forte**";
    const away = makeView(doc, doc.length).state;
    const hiddenAway: string[] = [];
    livePreviewDecorations(away, [{ from: 0, to: doc.length }]).between(0, doc.length, (from, to) => {
      if (to > from) hiddenAway.push(doc.slice(from, to));
    });
    expect(hiddenAway).toContain("# ");
    expect(hiddenAway).not.toContain("**");

    const top = makeView(doc, 0).state;
    const hiddenTop: string[] = [];
    livePreviewDecorations(top, [{ from: 0, to: doc.length }]).between(0, doc.length, (from, to) => {
      if (to > from) hiddenTop.push(doc.slice(from, to));
    });
    expect(hiddenTop).not.toContain("# ");
    expect(hiddenTop.filter((s) => s === "**")).toHaveLength(2);
  });
});

describe("slash menu basics", () => {
  it("offers the table block first for /tab and inserts it", async () => {
    const { slashSource } = await import("./commands");
    const { CompletionContext } = await import("@codemirror/autocomplete");
    const { EditorState } = await import("@codemirror/state");
    const { EditorView } = await import("@codemirror/view");
    const view = new EditorView({ state: EditorState.create({ doc: "/tab" }) });
    const ctx = new CompletionContext(view.state, 4, false);
    const res = slashSource(() => [])(ctx)!;
    const table = res.options.find((o) => o.label === "Tabela")!;
    expect(table).toBeTruthy();
    (table.apply as (v: typeof view, c: typeof table, f: number, t: number) => void)(view, table, res.from, 4);
    expect(view.state.doc.toString().startsWith("| Coluna")).toBe(true);
  });
});
