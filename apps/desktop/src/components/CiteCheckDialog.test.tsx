import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { CiteCheckDialog, folderPaths } from "./CiteCheckDialog";
import { fakeApi } from "../test/app";
import { pickSelect } from "../test/select";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { CitationCheck, Folder } from "../lib/types";

const folder = (id: string, name: string, parent_id: string | null = null): Folder => ({
  id,
  parent_id,
  name,
  sort: 0,
  icon: null,
  color: null,
});

const empty: CitationCheck = { uses: 0, keys: 0, unknown: [], shared: [], incomplete: [], uncited: [] };

const found: CitationCheck = {
  uses: 5,
  keys: 4,
  unknown: [{ key: "Lima2019", lines: [3, 7], uses: 4, suggestion: "lima2019" }],
  shared: [
    {
      key: "dup",
      lines: [9],
      uses: 1,
      notes: [
        { note: "n-a", key: "dup", title: "Primeiro" },
        { note: "n-b", key: "dup", title: "Segundo" },
      ],
    },
  ],
  incomplete: [
    { note: "n-c", key: "silva2021", title: "Sono e exercício", missing: ["pages", "accessed"], bad_doi: true },
  ],
  uncited: [],
};

/** The dialog over a fake library whose check answers with `answer`. */
function show(answer: (folder: string | null) => Promise<CitationCheck>, folders: Folder[] = []) {
  const checkCitations = vi.fn((_text: string, f: string | null) => answer(f));
  const api = fakeApi({ checkCitations, folders: vi.fn(() => Promise.resolve(folders)) } as Partial<Api>);
  const onClose = vi.fn();
  const onOpenNote = vi.fn();
  const view = render(
    <ApiContext.Provider value={api}>
      <CiteCheckDialog open onClose={onClose} readText={() => "texto .cite {x}"} onOpenNote={onOpenNote} />
    </ApiContext.Provider>,
  );
  return { checkCitations, onClose, onOpenNote, view };
}

describe("folder paths", () => {
  it("names each folder by its path, sorted, and stops at a cycle", () => {
    const paths = folderPaths([
      folder("b", "Capítulo 2", "a"),
      folder("a", "Tese"),
      folder("x", "Laço", "y"),
      folder("y", "Volta", "x"),
    ]);
    expect(paths).toEqual([
      { id: "y", path: "Laço / Volta" },
      { id: "a", path: "Tese" },
      { id: "b", path: "Tese / Capítulo 2" },
      { id: "x", path: "Volta / Laço" },
    ]);
  });
});

describe("check references dialog", () => {
  it("checks the editor's text against the whole library at first", async () => {
    const { checkCitations } = show(() => Promise.resolve(found));
    await waitFor(() => expect(checkCitations).toHaveBeenCalledWith("texto .cite {x}", null));
    expect(await screen.findByShadowText("5 citações, 4 chaves diferentes.")).toBeTruthy();
    expect(screen.getByShadowText("Lima2019")).toBeTruthy();
    expect(screen.getByShadowText("linhas 3, 7 e mais 2 vezes · talvez lima2019")).toBeTruthy();
    expect(screen.getByShadowText("silva2021 · falta: páginas, data de acesso · o DOI não é válido")).toBeTruthy();
    expect(screen.getByShadowText("Primeiro")).toBeTruthy();
    expect(screen.getByShadowText("Segundo")).toBeTruthy();
    expect(screen.queryByShadowText("Referências da pasta que o texto não cita")).toBeNull();
  });

  it("shows a key missing from the library as plain text, not a button", async () => {
    show(() => Promise.resolve(found));
    const row = (await screen.findByShadowText("Lima2019")).closest(".qn-list-item");
    expect(row?.classList.contains("qn-static")).toBe(true);
    expect(row?.getAttribute("role")).toBeNull();
    expect(row?.hasAttribute("tabindex")).toBe(false);
  });

  it("keeps the result when the folders fail and reads them again on request", async () => {
    const folders = vi
      .fn()
      .mockRejectedValueOnce(new Error("offline"))
      .mockResolvedValue([folder("t", "Tese")]);
    const checkCitations = vi.fn(() => Promise.resolve(found));
    const view = render(
      <ApiContext.Provider value={fakeApi({ checkCitations, folders } as Partial<Api>)}>
        <CiteCheckDialog open onClose={vi.fn()} readText={() => "texto"} onOpenNote={vi.fn()} />
      </ApiContext.Provider>,
    );
    const warning = "Não foi possível ler as pastas; a conferência do texto continua valendo.";
    expect(await screen.findByShadowText(warning)).toBeTruthy();
    expect(screen.getByShadowText("Lima2019")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(screen.queryByShadowText(warning)).toBeNull());
    await waitFor(() => expect(view.container.ownerDocument.querySelectorAll("md-select-option")).toHaveLength(3));
    expect(folders).toHaveBeenCalledTimes(2);
    expect(checkCitations).toHaveBeenCalledTimes(1);
  });

  it("opens a reference's note and closes itself", async () => {
    const { onClose, onOpenNote } = show(() => Promise.resolve(found));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir Sono e exercício" }));
    expect(onClose).toHaveBeenCalled();
    expect(onOpenNote).toHaveBeenCalledWith("n-c");
  });

  it("checks again for the folder chosen and shows only the newest answer", async () => {
    let slow: (c: CitationCheck) => void = () => undefined;
    const { checkCitations, view } = show(
      (f) =>
        f === null
          ? new Promise<CitationCheck>((resolve) => (slow = resolve))
          : Promise.resolve({ ...empty, uses: 1, keys: 1, uncited: [{ note: "n-z", key: "nunca", title: "Nunca citado" }] }),
      [folder("t", "Tese")],
    );
    await waitFor(() => expect(view.container.ownerDocument.querySelectorAll("md-select-option")).toHaveLength(3));
    await pickSelect(view.container.ownerDocument.body, "t");
    await waitFor(() => expect(checkCitations).toHaveBeenLastCalledWith("texto .cite {x}", "t"));
    expect(await screen.findByShadowText("Nunca citado")).toBeTruthy();
    // The first check, for no folder, ends late: it changes nothing shown.
    slow(found);
    await new Promise((r) => setTimeout(r, 0));
    expect(screen.queryByShadowText("Lima2019")).toBeNull();
    expect(screen.getByShadowText("Nunca citado")).toBeTruthy();
  });

  it("opens again without the last result while the new check runs", async () => {
    let answers = 0;
    const { checkCitations, view } = show(() =>
      ++answers === 1 ? Promise.resolve(found) : new Promise<CitationCheck>(() => undefined),
    );
    expect(await screen.findByShadowText("Lima2019")).toBeTruthy();
    const again = (open: boolean) => (
      <ApiContext.Provider value={fakeApi({ checkCitations, folders: vi.fn(() => Promise.resolve([])) } as Partial<Api>)}>
        <CiteCheckDialog open={open} onClose={() => undefined} readText={() => "texto"} onOpenNote={() => undefined} />
      </ApiContext.Provider>
    );
    view.rerender(again(false));
    view.rerender(again(true));
    await waitFor(() => expect(checkCitations).toHaveBeenCalledTimes(2));
    expect(screen.queryByShadowText("Lima2019")).toBeNull();
  });

  it("says when the text cites nothing, when all is right, and when the check failed", async () => {
    const none = show(() => Promise.resolve(empty));
    expect(await screen.findByShadowText("O texto não tem nenhuma citação .cite {chave}.")).toBeTruthy();
    none.view.unmount();

    const clean = show(() => Promise.resolve({ ...empty, uses: 1, keys: 1 }));
    expect(await screen.findByShadowText("1 citação, 1 chave diferente.")).toBeTruthy();
    expect(screen.getByShadowText(/Tudo certo/)).toBeTruthy();
    clean.view.unmount();

    // Each count takes its own plural: two citations of one key.
    const twice = show(() => Promise.resolve({ ...empty, uses: 2, keys: 1 }));
    expect(await screen.findByShadowText("2 citações, 1 chave diferente.")).toBeTruthy();
    twice.view.unmount();

    show(() => Promise.reject(new Error("cofre trancado")));
    expect(await screen.findByShadowText(/cofre trancado/)).toBeTruthy();
  });
});
