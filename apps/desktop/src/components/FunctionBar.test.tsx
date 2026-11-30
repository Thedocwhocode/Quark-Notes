import { describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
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
  it("opens one panel listing every category and searches across all of them", () => {
    setup();
    fireEvent.click(screen.getByRole("button", { name: /Funções/ }));
    expect(screen.getAllByRole("tab").length).toBe(2 + new Set(catalog.map((e) => e.category)).size);
    fireEvent.change(screen.getByLabelText("Buscar funções"), { target: { value: "caixa" } });
    expect(screen.getByText("Caixa de destaque")).toBeTruthy();
  });

  it("inserts the chosen function into the editor", () => {
    const view = setup();
    fireEvent.click(screen.getByRole("button", { name: /Funções/ }));
    fireEvent.change(screen.getByLabelText("Buscar funções"), { target: { value: "caixa de destaque" } });
    fireEvent.click(screen.getByText("Caixa de destaque"));
    expect(view.state.doc.toString()).toContain(".box");
  });

  it("filters by category tab", () => {
    setup();
    fireEvent.click(screen.getByRole("button", { name: /Funções/ }));
    fireEvent.click(screen.getByRole("tab", { name: "Matemática" }));
    const math = catalog.filter((e) => e.category === "math");
    expect(screen.getAllByRole("button").filter((b) => b.textContent?.includes(".")).length).toBeGreaterThanOrEqual(math.length);
  });

  it("disables editing tools in preview mode", () => {
    setup("preview");
    expect(screen.getByRole("button", { name: /Funções/ })).toHaveProperty("disabled", true);
    expect(screen.getByRole("button", { name: /Negrito/ })).toHaveProperty("disabled", true);
  });
});

describe("FunctionBar basic blocks", () => {
  it("finds plain Markdown blocks like the table", () => {
    const view = setup();
    fireEvent.click(screen.getByRole("button", { name: /Funções/ }));
    fireEvent.change(screen.getByLabelText("Buscar funções"), { target: { value: "tabela" } });
    fireEvent.click(screen.getByText("Tabela"));
    expect(view.state.doc.toString()).toContain("|---|---|");
  });
});
