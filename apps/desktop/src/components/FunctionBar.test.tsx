import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { FunctionBar, fitting } from "./FunctionBar";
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

describe("the formatting in a narrow pane", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("keeps room for the button that holds the rest, and leaves no divider hanging", () => {
    const items = ["a", "b", "sep", "c", "d", "e"];
    const all = 5 * 34 + 11;
    expect(fitting(items, all)).toBe(6);
    // One pixel short: "e" goes, and "d" gives its place to the button.
    expect(fitting(items, all - 1)).toBe(4);
    // With "c" gone too, the divider before it goes.
    expect(fitting(items, 34 * 3 + 11)).toBe(2);
    expect(fitting(items, 0)).toBe(0);
  });

  it("moves what does not fit to a menu, where it still works", async () => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(200);
    const view = setup();
    expect(await screen.findByShadowRole("button", { name: /Negrito/ })).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Tabela" })).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Mais formatação" }));
    const item = await screen.findByShadowRole("menuitem", { name: "Tabela" });
    await act(async () => void fireEvent.click(item));
    expect(view.state.doc.toString()).toContain("|---|");
  });

  it("closes the menu when the pane grows and everything fits", async () => {
    const seen: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(l: () => void) {
          seen.push(l);
        }
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    const width = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(200);
    setup();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mais formatação" }));
    expect(document.querySelector("md-menu")).toBeTruthy();
    width.mockReturnValue(5000);
    act(() => seen.forEach((l) => l()));
    expect(screen.queryByShadowRole("button", { name: "Mais formatação" })).toBeNull();
    expect(document.querySelector("md-menu")).toBeNull();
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
