import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { CiteCheckDialog, copyList, folderPaths } from "./CiteCheckDialog";
import { fakeApi } from "../test/app";
import { pickSelect } from "../test/select";
import { ApiContext } from "../lib/context";
import { SensitiveOpenContext } from "../lib/sensitive";
import type { Api } from "../lib/api";
import type { CitationCheck, Folder, FormattedRef } from "../lib/types";

const folder = (id: string, name: string, parent_id: string | null = null): Folder => ({
  id,
  parent_id,
  name,
  sort: 0,
  icon: null,
  color: null,
  sensitive: false,
});

const empty: CitationCheck = {
  uses: 0,
  keys: 0,
  unknown: [],
  shared: [],
  incomplete: [],
  uncited: [],
  formatted: [],
  format_error: null,
  retracted: [],
  retraction_base: null,
  retraction_revision: null,
  held: 0,
};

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
        { note: "n-a", key: "dup", title: "Primeiro", held: false },
        { note: "n-b", key: "dup", title: "Segundo", held: false },
      ],
    },
  ],
  incomplete: [
    { note: "n-c", key: "silva2021", title: "Sono e exercício", held: false, missing: ["pages", "accessed"], bad_doi: true },
  ],
  uncited: [],
  formatted: [],
  format_error: null,
  retracted: [],
  retraction_base: null,
  retraction_revision: null,
  held: 0,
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
    await waitFor(() => expect(checkCitations).toHaveBeenCalledWith("texto .cite {x}", null, true));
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
          : Promise.resolve({ ...empty, uses: 1, keys: 1, uncited: [{ note: "n-z", key: "nunca", title: "Nunca citado", held: false }] }),
      [folder("t", "Tese")],
    );
    await waitFor(() => expect(view.container.ownerDocument.querySelectorAll("md-select-option")).toHaveLength(3));
    await pickSelect(view.container.ownerDocument.body, "t");
    await waitFor(() => expect(checkCitations).toHaveBeenLastCalledWith("texto .cite {x}", "t", true));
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

/** Two entries as the core writes them (our own invented works). */
const list: FormattedRef[] = [
  {
    note: "n-l",
    key: "lima2019",
    text: "LIMA, Pedro. Manual de pesquisa. São Paulo: Atlas, 2019.",
    html: "LIMA, Pedro. <b>Manual de pesquisa</b>. São Paulo: Atlas, 2019.",
    runs: [{ text: "LIMA, Pedro. " }, { text: "Manual de pesquisa", bold: true }, { text: ". São Paulo: Atlas, 2019." }],
  },
  {
    note: "n-s",
    key: "silva2021",
    text: "SILVA, Ana. Sono. Revista, v. 1, 2021.",
    html: "SILVA, Ana. Sono. <b>Revista</b>, v. 1, 2021.",
    runs: [{ text: "SILVA, Ana. Sono. " }, { text: "Revista", bold: true }, { text: ", v. 1, 2021." }],
  },
];

describe("ABNT reference list", () => {
  it("shows the cited works with their highlighted titles", async () => {
    show(() => Promise.resolve({ ...empty, uses: 2, keys: 2, formatted: list }));
    expect(await screen.findByShadowText("Lista de referências (ABNT)")).toBeTruthy();
    const title = screen.getByShadowText("Manual de pesquisa");
    expect((title as HTMLElement).style.fontWeight).toBe("700");
    expect(screen.getByShadowText("LIMA, Pedro.", { exact: false })).toBeTruthy();
  });

  it("shows why the list is missing without hiding the check", async () => {
    show(() => Promise.resolve({ ...found, format_error: "estilo quebrado" }));
    expect(await screen.findByShadowText("Não foi possível montar a lista: estilo quebrado")).toBeTruthy();
    expect(screen.getByShadowText("Lima2019")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Copiar lista" })).toBeNull();
  });

  it("leaves the section out when nothing cited could be listed", async () => {
    show(() => Promise.resolve(found));
    expect(await screen.findByShadowText("Lima2019")).toBeTruthy();
    expect(screen.queryByShadowText("Lista de referências (ABNT)")).toBeNull();
  });

  it("copies the list as formatted and plain text, and says so", async () => {
    const write = vi.fn(() => Promise.resolve());
    const writeText = vi.fn(() => Promise.resolve());
    vi.stubGlobal("navigator", { ...navigator, clipboard: { write, writeText } });
    const made: Record<string, Blob>[] = [];
    vi.stubGlobal(
      "ClipboardItem",
      class {
        constructor(parts: Record<string, Blob>) {
          made.push(parts);
        }
      },
    );
    try {
      show(() => Promise.resolve({ ...empty, uses: 2, keys: 2, formatted: list }));
      fireEvent.click(await screen.findByShadowRole("button", { name: "Copiar lista" }));
      expect(await screen.findByShadowText("Lista copiada. Cole no fim do texto.")).toBeTruthy();
      expect(write).toHaveBeenCalledTimes(1);
      expect(writeText).not.toHaveBeenCalled();
      expect(await made[0]["text/html"].text()).toBe(`<p>${list[0].html}</p><p>${list[1].html}</p>`);
      expect(await made[0]["text/plain"].text()).toBe(`${list[0].text}\n${list[1].text}`);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("falls back to plain text when the clipboard refuses formatted text", async () => {
    const write = vi.fn(() => Promise.reject(new Error("no html")));
    const writeText = vi.fn(() => Promise.resolve());
    vi.stubGlobal("navigator", { ...navigator, clipboard: { write, writeText } });
    vi.stubGlobal("ClipboardItem", class {});
    try {
      await copyList(list);
      expect(writeText).toHaveBeenCalledWith(`${list[0].text}\n${list[1].text}`);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("forgets the copy notice once a new check comes in", async () => {
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: vi.fn(() => Promise.resolve()) } });
    vi.stubGlobal("ClipboardItem", undefined);
    try {
      const { view } = show(
        (f) => Promise.resolve({ ...empty, uses: 2, keys: 2, formatted: f === null ? list : list.slice(1) }),
        [folder("t", "Tese")],
      );
      fireEvent.click(await screen.findByShadowRole("button", { name: "Copiar lista" }));
      expect(await screen.findByShadowText("Lista copiada. Cole no fim do texto.")).toBeTruthy();
      await waitFor(() => expect(view.container.ownerDocument.querySelectorAll("md-select-option")).toHaveLength(3));
      await pickSelect(view.container.ownerDocument.body, "t");
      await waitFor(() => expect(screen.queryByShadowText("Manual de pesquisa")).toBeNull());
      expect(screen.queryByShadowText("Lista copiada. Cole no fim do texto.")).toBeNull();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("says when the list could not be copied at all", async () => {
    const writeText = vi.fn(() => Promise.reject(new Error("denied")));
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
    vi.stubGlobal("ClipboardItem", undefined);
    try {
      show(() => Promise.resolve({ ...empty, uses: 2, keys: 2, formatted: list }));
      fireEvent.click(await screen.findByShadowRole("button", { name: "Copiar lista" }));
      expect(await screen.findByShadowText("Não foi possível copiar a lista.")).toBeTruthy();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("drops a check made open in the very render the drawer closes", async () => {
    // Open, the whole check; closed, an answer that has not come yet.
    const checkCitations = vi.fn((_t: string, _f: string | null, shut: boolean) =>
      shut ? new Promise<CitationCheck>(() => {}) : Promise.resolve(found),
    );
    const api = fakeApi({ checkCitations, folders: vi.fn(() => Promise.resolve([])) } as Partial<Api>);
    const ui = (open: boolean) => (
      <ApiContext.Provider value={api}>
        <SensitiveOpenContext.Provider value={open}>
          <CiteCheckDialog open onClose={() => {}} readText={() => "texto"} onOpenNote={() => {}} />
        </SensitiveOpenContext.Provider>
      </ApiContext.Provider>
    );
    const { rerender } = render(ui(true));
    expect(await screen.findByShadowRole("button", { name: "Abrir Sono e exercício" })).toBeTruthy();
    rerender(ui(false));
    expect(screen.queryByShadowRole("button", { name: "Abrir Sono e exercício" })).toBeNull();
    await waitFor(() => expect(checkCitations).toHaveBeenLastCalledWith("texto", null, true));
  });

  it("counts the cited references in sensitive notes without listing them", async () => {
    show(() => Promise.resolve({ ...empty, uses: 2, keys: 2, held: 2 }));
    expect(
      await screen.findByShadowText(
        "2 referências citadas estão em notas sensíveis: elas contam como conhecidas, mas não são conferidas nem entram na lista até você abrir a gaveta.",
      ),
    ).toBeTruthy();
    // Not "all right": two were not checked.
    expect(screen.queryByShadowText(/^Tudo certo/)).toBeNull();
  });
});
