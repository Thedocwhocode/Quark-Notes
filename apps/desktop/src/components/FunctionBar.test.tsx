import { describe, expect, it } from "vitest";
import { fireEvent, render } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { FunctionBar } from "./FunctionBar";
import { buildCatalog } from "../lib/catalog";
import type { FunctionInfo } from "../lib/types";
import fixture from "../test/fixtures/functions.json";

const catalog = buildCatalog(fixture as FunctionInfo[]);

function setup(mode: "edit" | "split" | "preview" = "split") {
  const view = new EditorView({ state: EditorState.create({ doc: "" }), parent: document.body });
  render(<FunctionBar catalog={catalog} getView={() => view} mode={mode} onMode={() => {}} />);
  return view;
}

describe("FunctionBar", () => {
  it("opens one panel listing every category and searches across all of them", async () => {
    setup();
    fireEvent.click(await screen.findByShadowRole("button", { name: /Funções/ }));
    expect(screen.getAllByShadowRole("tab").length).toBe(2 + new Set(catalog.map((e) => e.category)).size);
    fireEvent.input(screen.getByShadowLabelText("Buscar funções"), { target: { value: "caixa" } });
    expect(screen.getByShadowText("Caixa de destaque")).toBeTruthy();
  });

  it("inserts the chosen function into the editor", async () => {
    const view = setup();
    fireEvent.click(await screen.findByShadowRole("button", { name: /Funções/ }));
    fireEvent.input(screen.getByShadowLabelText("Buscar funções"), { target: { value: "caixa de destaque" } });
    fireEvent.click(screen.getByShadowText("Caixa de destaque"));
    expect(view.state.doc.toString()).toContain(".box");
  });

  it("filters by category tab", async () => {
    setup();
    fireEvent.click(await screen.findByShadowRole("button", { name: /Funções/ }));
    fireEvent.click(screen.getByShadowRole("tab", { name: "Matemática" }));
    const math = catalog.filter((e) => e.category === "math");
    expect(screen.getAllByShadowRole("button").filter((b) => b.textContent?.includes(".")).length).toBeGreaterThanOrEqual(math.length);
  });

  it("disables editing tools in preview mode", async () => {
    setup("preview");
    expect(await screen.findByShadowRole("button", { name: /Funções/ })).toHaveProperty("disabled", true);
    expect(await screen.findByShadowRole("button", { name: /Negrito/ })).toHaveProperty("disabled", true);
  });
});

describe("FunctionBar basic blocks", () => {
  it("finds plain Markdown blocks like the table", async () => {
    const view = setup();
    fireEvent.click(await screen.findByShadowRole("button", { name: /Funções/ }));
    fireEvent.input(screen.getByShadowLabelText("Buscar funções"), { target: { value: "tabela" } });
    fireEvent.click(screen.getByShadowText("Tabela"));
    expect(view.state.doc.toString()).toContain("|---|---|");
  });
});
