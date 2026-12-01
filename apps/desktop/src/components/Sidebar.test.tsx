import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { Sidebar } from "./Sidebar";
import { getLocale } from "../i18n";
import type { Folder } from "../lib/types";

const folders: Folder[] = [
  { id: "p", parent_id: null, name: "Pai", sort: 0 },
  { id: "f", parent_id: "p", name: "Filha", sort: 0 },
];

function setup() {
  render(
    <Sidebar
      folders={folders}
      place={{ kind: "all" }}
      onPlace={vi.fn()}
      onNewFolder={vi.fn()}
      onRenameFolder={vi.fn()}
      onDeleteFolder={vi.fn()}
      onLock={vi.fn()}
    />,
  );
}

describe("Sidebar folder tree", () => {
  it("opens a folder with the right arrow and closes it with the left arrow", async () => {
    setup();
    const row = await screen.findByRole("button", { name: /Pai/ });
    expect(row.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Filha")).toBeNull();

    fireEvent.keyDown(row, { key: "ArrowRight" });
    await waitFor(() => expect(row.getAttribute("aria-expanded")).toBe("true"));
    expect(screen.getByText("Filha")).toBeTruthy();

    fireEvent.keyDown(row, { key: "ArrowLeft" });
    await waitFor(() => expect(row.getAttribute("aria-expanded")).toBe("false"));
    expect(screen.queryByText("Filha")).toBeNull();
  });

  it("a folder without subfolders has no expanded state", async () => {
    setup();
    fireEvent.keyDown(await screen.findByRole("button", { name: /Pai/ }), { key: "ArrowRight" });
    const child = await screen.findByRole("button", { name: /Filha/ });
    expect(child.hasAttribute("aria-expanded")).toBe(false);
  });
});

describe("Sidebar header", () => {
  it("keeps the name with the lock and puts the tools on their own line", async () => {
    render(
      <Sidebar
        folders={[]}
        place={{ kind: "all" }}
        onPlace={vi.fn()}
        onNewFolder={vi.fn()}
        onRenameFolder={vi.fn()}
        onDeleteFolder={vi.fn()}
        onLock={vi.fn()}
        onSemantic={vi.fn()}
        onAsk={vi.fn()}
        onVoice={vi.fn()}
        onChangePassword={vi.fn()}
      />,
    );
    // With four tools beside it, the name had about 50px and broke in two.
    const tools = await screen.findByRole("group", { name: "Ferramentas" });
    for (const name of ["Busca por sentido", "Pergunte às notas", "Voz", "Trocar a senha"]) {
      expect(tools.querySelector(`[aria-label="${name}"]`), name).not.toBeNull();
    }
    expect(tools.querySelector('[aria-label="Trancar"]')).toBeNull();
    expect(tools.textContent).not.toContain("Quark Notes");
  });

  it("has no tools line when the vault turns no tool on", async () => {
    setup();
    await screen.findByShadowText("Todas as notas", { selector: "span" });
    expect(screen.queryByRole("group", { name: "Ferramentas" })).toBeNull();
  });
});

describe("Sidebar language", () => {
  it("switches the whole interface to the language picked, at once", async () => {
    setup();
    expect(await screen.findByShadowRole("button", { name: "Trancar" })).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Idioma" }));
    fireEvent.click(await screen.findByShadowText("English"));
    await waitFor(() => expect(getLocale()).toBe("en"));
    expect(await screen.findByShadowRole("button", { name: /All notes/ })).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: /Todas as notas/ })).toBeNull();
    // The icon buttons' names change too. Under the test runner Material
    // does not pass a changed aria-label down to its inner button (its ARIA
    // delegation stays off outside a browser), so this reads the name React
    // gave the element.
    const names = [...document.querySelectorAll("md-icon-button")].map((b) => b.getAttribute("aria-label"));
    expect(names).toContain("Language");
    expect(names).toContain("Lock");
    expect(names).not.toContain("Trancar");
  });
});
