import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { Sidebar } from "./Sidebar";
import { getLocale } from "../i18n";
import type { Folder } from "../lib/types";
import { DarkContext } from "../ui";
import { PALETTE } from "../lib/folderStyle";

const folders: Folder[] = [
  { id: "p", parent_id: null, name: "Pai", sort: 0, icon: null, color: null, sensitive: false },
  { id: "f", parent_id: "p", name: "Filha", sort: 0, icon: null, color: null, sensitive: false },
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

describe("Sidebar folder icon and color", () => {
  const styled: Folder[] = [
    { id: "c", parent_id: null, name: "Cardio", sort: 0, icon: "tabler:heart", color: "red", sensitive: false },
    { id: "o", parent_id: null, name: "Outra", sort: 1, icon: "tabler:no-such-icon", color: "#336699", sensitive: false },
    { id: "n", parent_id: null, name: "Nova", sort: 2, icon: null, color: null, sensitive: false },
  ];
  const draw = (dark: boolean, onFolderStyle = vi.fn()) =>
    render(
      <DarkContext.Provider value={dark}>
        <Sidebar folders={styled} place={{ kind: "all" }} onPlace={vi.fn()} onNewFolder={vi.fn()} onRenameFolder={vi.fn()} onDeleteFolder={vi.fn()} onFolderStyle={onFolderStyle} onLock={vi.fn()} />
      </DarkContext.Provider>,
    );
  const row = (name: string) => screen.getByRole("button", { name: new RegExp(name) });

  for (const dark of [false, true]) {
    it(`draws a folder's own icon in its color, in the ${dark ? "dark" : "light"} shade`, async () => {
      const { unmount } = draw(dark);
      // The icon set is a large file read on first use; on a cold run of
      // the whole suite that alone can take more than waitFor's 1 s (the test itself has 5 s).
      const own = await waitFor(
        () => {
          const el = row("Cardio").querySelector('[data-icon="tabler:heart"] svg') as SVGElement | null;
          expect(el).not.toBeNull();
          return el!;
        },
        { timeout: 4_000 },
      );
      expect(own.style.color).toBe(hexToRgb(PALETTE.red[dark ? "dark" : "light"]));
      unmount();
    });
  }

  it("falls back to the usual folder for an unknown icon, keeping the color", async () => {
    draw(false);
    await waitFor(() => expect(row("Cardio").querySelector("[data-icon]")).not.toBeNull(), { timeout: 4_000 });
    expect(row("Outra").querySelector("[data-icon]")).toBeNull();
    expect((row("Outra").querySelector(".qn-folder-icon") as HTMLElement).style.color).toBe("rgb(51, 102, 153)");
    expect(row("Nova").querySelector("[data-icon]")).toBeNull();
  });

  it("opens the icon and color choice from the folder's menu", async () => {
    const onFolderStyle = vi.fn();
    draw(false, onFolderStyle);
    fireEvent.contextMenu(row("Nova"));
    fireEvent.click(await screen.findByShadowText("Ícone e cor…"));
    expect(onFolderStyle).toHaveBeenCalledWith(styled[2]);
  });
});

describe("Sidebar sensitive folders", () => {
  const list: Folder[] = [
    { id: "s", parent_id: null, name: "Pacientes", sort: 0, icon: null, color: null, sensitive: true },
    { id: "a", parent_id: null, name: "Aulas", sort: 1, icon: null, color: null, sensitive: false },
  ];
  const draw = (onFolderSensitive = vi.fn()) =>
    render(<Sidebar folders={list} place={{ kind: "all" }} onPlace={vi.fn()} onNewFolder={vi.fn()} onRenameFolder={vi.fn()} onDeleteFolder={vi.fn()} onFolderSensitive={onFolderSensitive} onLock={vi.fn()} />);
  const row = (name: string) => screen.getByRole("button", { name: new RegExp(name) });

  it("puts a lock on a marked folder only", () => {
    draw();
    expect(row("Pacientes").querySelector('[aria-label="Pasta sensível"]')).not.toBeNull();
    expect(row("Aulas").querySelector('[aria-label="Pasta sensível"]')).toBeNull();
  });

  it("marks a folder from the folder's menu", async () => {
    const onFolderSensitive = vi.fn();
    draw(onFolderSensitive);
    fireEvent.contextMenu(row("Aulas"));
    fireEvent.click(await screen.findByShadowText("Marcar como sensível"));
    expect(onFolderSensitive).toHaveBeenCalledWith(list[1]);
  });

  it("takes a folder's mark off from its menu", async () => {
    const onFolderSensitive = vi.fn();
    draw(onFolderSensitive);
    fireEvent.contextMenu(row("Pacientes"));
    fireEvent.click(await screen.findByShadowText("Desmarcar como sensível"));
    expect(onFolderSensitive).toHaveBeenCalledWith(list[0]);
  });
});

function hexToRgb(hex: string): string {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return `rgb(${r}, ${g}, ${b})`;
}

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

  it("shows the time left on the Pomodoro beside its item", async () => {
    const onPlace = vi.fn();
    render(<Sidebar folders={[]} place={{ kind: "all" }} onPlace={onPlace} onNewFolder={vi.fn()} onRenameFolder={vi.fn()} onDeleteFolder={vi.fn()} onLock={vi.fn()} pomodoro={{ pausedLeft: 90_000 }} />);
    expect(await screen.findByLabelText("Pomodoro pausado: faltam 01:30")).toBeTruthy();
    fireEvent.click(screen.getByShadowText("Pomodoro"));
    expect(onPlace).toHaveBeenCalledWith({ kind: "pomodoro" });
  });
});
