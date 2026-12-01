import { describe, expect, it } from "vitest";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { snippet } from "@codemirror/autocomplete";
import fns from "../test/fixtures/functions.json";
import ptCatalog from "../i18n/locales/pt-BR/catalog.json";
import { buildCatalog, catalogId, groupByCategory, hasCopy, snippetDefaultText, toCmSnippet, tokenize, wrapSelection } from "./catalog";
import type { FunctionInfo } from "./types";

const functions = fns as FunctionInfo[];

describe("catalog", () => {
  it("has Portuguese copy for every engine function, and no stale entries", () => {
    const names = functions.map((f) => f.name).sort();
    expect(names.length).toBe(88);
    expect(names.filter((n) => !hasCopy(n))).toEqual([]);
    const described = Object.keys(ptCatalog).filter((k) => k.startsWith("fn_") && k.endsWith("_label")).map((k) => k.slice(3, -6));
    expect(described.filter((id) => !names.map(catalogId).includes(id))).toEqual([]);
  });

  it("groups every function under a known category", () => {
    const groups = groupByCategory(buildCatalog(functions));
    expect(groups.map(([c]) => c)).toEqual(["text", "layout", "document", "references", "slides", "logic", "math"]);
    expect(groups.reduce((n, [, l]) => n + l.length, 0)).toBe(88);
  });

  it("tokenizes placeholders with nested braces", () => {
    expect(tokenize(".code {${1:rust}}\n    ${2:fn main() {}}")).toEqual([
      { kind: "text", text: ".code {" },
      { kind: "field", n: "1", text: "rust" },
      { kind: "text", text: "}\n    " },
      { kind: "field", n: "2", text: "fn main() {}" },
    ]);
  });

  it("escapes literal braces and keeps simple fields", () => {
    expect(toCmSnippet(".docname {${1:My document}}")).toBe(".docname \\{${1:My document}\\}");
    expect(toCmSnippet(".foreach {.range {1} {3}}\n    ${1:n}:\n    Item .${1:n}")).toBe(
      ".foreach \\{.range \\{1\\} \\{3\\}\\}\n    ${1:n}:\n    Item .${1:n}",
    );
  });

  it.each(functions.map((f) => [f.name, f] as const))("%s: snippet inserts the engine's default text", (_name, f) => {
    const parent = document.createElement("div");
    const view = new EditorView({ state: EditorState.create({ doc: "" }), parent });
    snippet(toCmSnippet(f.snippet))(view, { label: f.name }, 0, 0);
    expect(view.state.doc.toString()).toBe(snippetDefaultText(f.snippet));
    view.destroy();
  });

  it("wraps a selection into the first field and its mirrors", () => {
    expect(wrapSelection(".highlight {${1:text}}", "olá")).toBe(".highlight {olá}");
    expect(wrapSelection(".concatenate {${1:a}} {${2:b}}", "x")).toBe(".concatenate {x} {b}");
  });
});
