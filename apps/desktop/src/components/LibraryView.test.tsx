import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import { SensitiveOpenContext } from "../lib/sensitive";
import type { Api } from "../lib/api";
import type { Folder, LibraryRow, PdfHit, ReferenceView, StudyType } from "../lib/types";
import { t } from "../i18n";
import { pickSelect } from "../test/select";
import { LIBRARY_TITLE_MIN, LibraryView, authorsText, filterRows, fold, sortRows, type LibraryFilter } from "./LibraryView";

function row(id: string, r: Partial<ReferenceView>, extra: { folder?: string | null; pdfs?: number } = {}): LibraryRow {
  return {
    note: {
      id,
      folder_id: extra.folder ?? null,
      kind: "doc",
      title: r.title ?? id,
      excerpt: "",
      pinned: false,
      created_at: 0,
      updated_at: 0,
      trashed: false, sensitive: false, guarded: false,
    },
    reference: {
      title: "",
      title_from_file: false,
      authors: [],
      journal: "",
      year: null,
      doi: "",
      doi_invalid: false,
      study: null,
      volume: "",
      issue: "",
      pages: "",
      publisher: "",
      ...r,
    },
    pdfs: extra.pdfs ?? 0,
    held: false,
  };
}

const ROWS: LibraryRow[] = [
  row("a", { title: "Vasopressina precoce no choque", authors: ["Ana Silva", "Bruno Costa", "Caio Lima"], journal: "Critical Care", year: 2021, study: "intervention", doi: "10.1/vaso" }, { pdfs: 1 }),
  row("b", { title: "Ação da telessaúde rural", authors: ["Dora Reis"], journal: "BMJ", year: 2019, study: "qualitative" }),
  row("c", { title: "Biomarcadores na sepse", authors: ["Eva Nunes", "Fábio Rocha"], journal: "", year: null, study: null }, { pdfs: 2 }),
];

const FILTER = "Filtrar por título, autor, periódico, DOI ou texto dos PDFs";
const ALL: LibraryFilter = { text: "", study: "all", from: "", to: "" };
const label = (s: StudyType) => s;
const ids = (rows: LibraryRow[]) => rows.map((r) => r.note.id);

describe("library helpers", () => {
  it("folds accents and case", () => {
    expect(fold("Ação TELESSAÚDE")).toBe("acao telessaude");
  });

  it("filters by every word, the kind of study and the years", () => {
    expect(ids(filterRows(ROWS, ALL))).toEqual(["a", "b", "c"]);
    expect(ids(filterRows(ROWS, { ...ALL, text: "acao rural" }))).toEqual(["b"]);
    expect(ids(filterRows(ROWS, { ...ALL, text: "silva care" }))).toEqual(["a"]);
    expect(ids(filterRows(ROWS, { ...ALL, text: "10.1/vaso" }))).toEqual(["a"]);
    expect(ids(filterRows(ROWS, { ...ALL, text: "silva bmj" }))).toEqual([]);
    expect(ids(filterRows(ROWS, { ...ALL, study: "qualitative" }))).toEqual(["b"]);
    expect(ids(filterRows(ROWS, { ...ALL, study: "none" }))).toEqual(["c"]);
    // A year bound leaves out the articles without a year.
    expect(ids(filterRows(ROWS, { ...ALL, from: "2020" }))).toEqual(["a"]);
    expect(ids(filterRows(ROWS, { ...ALL, to: "2020" }))).toEqual(["b"]);
    expect(ids(filterRows(ROWS, { ...ALL, from: "2019", to: "2021" }))).toEqual(["a", "b"]);
    // A year that does not read as one sets no bound.
    expect(ids(filterRows(ROWS, { ...ALL, from: "abc" }))).toEqual(["a", "b", "c"]);
  });

  it("lets an article through by the words its PDFs hold, still within the kind and the years", () => {
    const inPdfs = new Set(["c", "b"]);
    expect(ids(filterRows(ROWS, { ...ALL, text: "lactato" }))).toEqual([]);
    expect(ids(filterRows(ROWS, { ...ALL, text: "lactato" }, inPdfs))).toEqual(["b", "c"]);
    // The words on the reference still count beside the PDFs.
    expect(ids(filterRows(ROWS, { ...ALL, text: "vasopressina" }, new Set(["c"])))).toEqual(["a", "c"]);
    expect(ids(filterRows(ROWS, { ...ALL, text: "lactato", study: "qualitative" }, inPdfs))).toEqual(["b"]);
    expect(ids(filterRows(ROWS, { ...ALL, text: "lactato", from: "2020" }, inPdfs))).toEqual([]);
  });

  it("sorts with the missing values last, whichever way", () => {
    expect(ids(sortRows(ROWS, { key: "year", dir: -1 }, "pt-BR", label))).toEqual(["a", "b", "c"]);
    expect(ids(sortRows(ROWS, { key: "year", dir: 1 }, "pt-BR", label))).toEqual(["b", "a", "c"]);
    expect(ids(sortRows(ROWS, { key: "journal", dir: 1 }, "pt-BR", label))).toEqual(["b", "a", "c"]);
    expect(ids(sortRows(ROWS, { key: "journal", dir: -1 }, "pt-BR", label))).toEqual(["a", "b", "c"]);
    expect(ids(sortRows(ROWS, { key: "title", dir: 1 }, "pt-BR", label))).toEqual(["b", "c", "a"]);
    expect(ids(sortRows(ROWS, { key: "authors", dir: -1 }, "pt-BR", label))).toEqual(["c", "b", "a"]);
    expect(ids(sortRows(ROWS, { key: "study", dir: 1 }, "pt-BR", label))).toEqual(["a", "b", "c"]);
  });

  it("leaves an invalid DOI out of the words it searches", () => {
    const bad = [row("x", { title: "Um", doi: "nao-e-doi", doi_invalid: true }), row("y", { title: "Dois", doi: "10.2/ok" })];
    expect(ids(filterRows(bad, { ...ALL, text: "nao-e-doi" }))).toEqual([]);
    expect(ids(filterRows(bad, { ...ALL, text: "10.2/ok" }))).toEqual(["y"]);
  });

  it("sorts by the PDF count, 0 included, and by the folder's name", () => {
    const names: Record<string, string> = { f1: "Sepse", f2: "Choque" };
    const folderLabel = (id: string | null) => (id ? (names[id] ?? "") : "Sem pasta");
    const rows = [
      row("a", { title: "Um" }, { folder: "f1", pdfs: 1 }),
      row("b", { title: "Dois" }, { folder: "f2", pdfs: 0 }),
      row("c", { title: "Três" }, { folder: null, pdfs: 3 }),
      // A folder no longer listed has no name, so it goes last.
      row("d", { title: "Quatro" }, { folder: "gone", pdfs: 0 }),
    ];
    expect(ids(sortRows(rows, { key: "pdfs", dir: -1 }, "pt-BR", label, folderLabel))).toEqual(["c", "a", "b", "d"]);
    expect(ids(sortRows(rows, { key: "pdfs", dir: 1 }, "pt-BR", label, folderLabel))).toEqual(["b", "d", "a", "c"]);
    expect(ids(sortRows(rows, { key: "folder", dir: 1 }, "pt-BR", label, folderLabel))).toEqual(["b", "c", "a", "d"]);
    expect(ids(sortRows(rows, { key: "folder", dir: -1 }, "pt-BR", label, folderLabel))).toEqual(["a", "c", "b", "d"]);
  });

  it("breaks ties by the title", () => {
    const tie = [row("z", { title: "Zeta", year: 2020 }), row("y", { title: "Alfa", year: 2020 })];
    expect(ids(sortRows(tie, { key: "year", dir: -1 }, "pt-BR", label))).toEqual(["y", "z"]);
    expect(ids(sortRows(tie, { key: "year", dir: 1 }, "pt-BR", label))).toEqual(["y", "z"]);
  });

  it("shortens long author lists", () => {
    expect(authorsText([], t)).toBe("");
    expect(authorsText(["Ana Silva"], t)).toBe("Ana Silva");
    expect(authorsText(["Ana Silva", "Bruno Costa"], t)).toBe("Ana Silva e Bruno Costa");
    expect(authorsText(["Ana Silva", "Bruno Costa", "Caio Lima"], t)).toBe("Ana Silva et al.");
  });
});

const FOLDERS: Folder[] = [{ id: "f1", name: "Sepse", parent_id: null } as Folder, { id: "f2", name: "Choque", parent_id: "f1" } as Folder];

function view(
  libraryList: Api["libraryList"],
  { folder = "f1" as string | null, version = 0, pdfSearch = vi.fn().mockResolvedValue([]) as Api["pdfSearch"], semanticOn = true } = {},
) {
  const onOpen = vi.fn();
  const onClose = vi.fn();
  const onSemantic = vi.fn();
  const semanticStatus = vi.fn().mockResolvedValue({ installed: semanticOn, enabled: semanticOn });
  const api = { libraryList, pdfSearch, semanticStatus } as unknown as Api;
  const props = { title: "Sepse", folders: FOLDERS, onOpen, onClose, semantic: false, onSemantic };
  // The drawer of sensitive notes is open unless a test closes it.
  const shown = (f: string | null, ver: number, drawer: boolean) => (
    <ApiContext.Provider value={api}>
      <SensitiveOpenContext.Provider value={drawer}>
        <LibraryView {...props} folder={f} version={ver} />
      </SensitiveOpenContext.Provider>
    </ApiContext.Provider>
  );
  const v = render(shown(folder, version, true));
  const again = (next: { folder?: string | null; version?: number; drawer?: boolean }) =>
    v.rerender(shown(next.folder === undefined ? folder : next.folder, next.version ?? version, next.drawer ?? true));
  return { ...v, onOpen, onClose, onSemantic, again };
}

const titles = () => screen.queryAllByTestId("library-row").map((tr) => tr.querySelector("button")?.textContent);


/** Shows the library, types "lactato" and waits for its one PDF passage;
 * gives back how to show it again with other props. */
async function searchLactato(libraryList: Api["libraryList"], pdfSearch: Api["pdfSearch"]) {
  const { again } = view(libraryList, { pdfSearch });
  await waitFor(() => expect(titles()).toHaveLength(3));
  fireEvent.input(await screen.findByShadowLabelText(FILTER), { target: { value: "lactato" } });
  await waitFor(() => expect(screen.getAllByTestId("library-pdf-hit")).toHaveLength(1));
  return again;
}

describe("library view", () => {
  it("says the PDFs' text is not searched while the search by meaning is off", async () => {
    const { onSemantic } = view(vi.fn().mockResolvedValue(ROWS), { semanticOn: false });
    await waitFor(() => expect(titles()).toHaveLength(3));
    const field = await screen.findByShadowLabelText(t("library:filter_no_pdfs"));
    expect(screen.queryByTestId("library-pdfs-unread")).toBeNull();
    fireEvent.input(field, { target: { value: "lactato" } });
    expect((await screen.findByTestId("library-pdfs-unread")).textContent).toContain("só entra nesta procura o texto dos PDFs que ela já leu");
    fireEvent.click(screen.getByShadowText(t("library:open_semantic")));
    expect(onSemantic).toHaveBeenCalled();
  });

  it("promises the PDFs' text, and says nothing of it, while that search is on", async () => {
    view(vi.fn().mockResolvedValue(ROWS));
    await waitFor(() => expect(titles()).toHaveLength(3));
    fireEvent.input(await screen.findByShadowLabelText(FILTER), { target: { value: "zzz" } });
    await waitFor(() => expect(titles()).toHaveLength(0));
    expect(screen.queryByTestId("library-pdfs-unread")).toBeNull();
  });

  it("lists the folder's articles, newest first, and opens one by its title", async () => {
    const libraryList = vi.fn().mockResolvedValue(ROWS);
    const v = view(libraryList);
    await waitFor(() => expect(titles()).toHaveLength(3));
    expect(libraryList).toHaveBeenCalledWith("f1", false);
    expect(titles()).toEqual(["Vasopressina precoce no choque", "Ação da telessaúde rural", "Biomarcadores na sepse"]);
    expect(screen.getByRole("heading").textContent).toBe("Biblioteca: Sepse");
    expect(screen.getByRole("status").textContent).toBe("3 artigos");
    const first = screen.getAllByTestId("library-row")[0];
    expect(first.textContent).toContain("Ana Silva et al.");
    expect(first.textContent).toContain("Intervenção (ensaio)");
    expect(screen.getByRole("img", { name: "1 PDF" })).toBeTruthy();
    expect(screen.getByRole("img", { name: "2 PDFs" })).toBeTruthy();
    // One folder only: no folder column.
    expect(screen.queryByRole("columnheader", { name: "Pasta" })).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Ação da telessaúde rural" }));
    expect(v.onOpen).toHaveBeenCalledWith(ROWS[1].note);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Fechar a biblioteca" }));
    expect(v.onClose).toHaveBeenCalled();
  });

  it("sorts by a column, and turns the order round on a second click", async () => {
    view(vi.fn().mockResolvedValue(ROWS));
    await waitFor(() => expect(titles()).toHaveLength(3));
    const header = (name: string) => screen.getByRole("columnheader", { name });
    expect(header("Ano").getAttribute("aria-sort")).toBe("descending");
    fireEvent.click(screen.getByRole("button", { name: "Título" }));
    expect(header("Título").getAttribute("aria-sort")).toBe("ascending");
    expect(header("Ano").getAttribute("aria-sort")).toBe("none");
    expect(titles()).toEqual(["Ação da telessaúde rural", "Biomarcadores na sepse", "Vasopressina precoce no choque"]);
    fireEvent.click(screen.getByRole("button", { name: "Título" }));
    expect(header("Título").getAttribute("aria-sort")).toBe("descending");
    expect(titles()).toEqual(["Vasopressina precoce no choque", "Biomarcadores na sepse", "Ação da telessaúde rural"]);
  });

  it("filters by words, kind of study and years, and says how many pass", async () => {
    const v = view(vi.fn().mockResolvedValue(ROWS));
    await waitFor(() => expect(titles()).toHaveLength(3));
    fireEvent.input(await screen.findByShadowLabelText(FILTER), { target: { value: "sepse" } });
    await waitFor(() => expect(titles()).toEqual(["Biomarcadores na sepse"]));
    expect(screen.getByRole("status").textContent).toBe("1 de 3 artigos");

    fireEvent.input(await screen.findByShadowLabelText(FILTER), { target: { value: "" } });
    await pickSelect(v.container, "qualitative");
    await waitFor(() => expect(titles()).toEqual(["Ação da telessaúde rural"]));

    await pickSelect(v.container, "all");
    fireEvent.input(await screen.findByShadowLabelText("Ano, de"), { target: { value: "2020" } });
    await waitFor(() => expect(titles()).toEqual(["Vasopressina precoce no choque"]));
    fireEvent.input(await screen.findByShadowLabelText("Ano, até"), { target: { value: "2019" } });
    await waitFor(() => expect(titles()).toEqual([]));
    expect(screen.getByText("Nenhum artigo passa por esses filtros.")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toBe("0 de 3 artigos");
  });

  it("shows the folder column when the articles sit in more than one folder", async () => {
    const rows = [row("a", { title: "Um" }, { folder: "f1" }), row("b", { title: "Dois" }, { folder: "f2" }), row("c", { title: "Três" })];
    view(vi.fn().mockResolvedValue(rows), { folder: null });
    await waitFor(() => expect(titles()).toHaveLength(3));
    expect(screen.getByRole("columnheader", { name: "Pasta" })).toBeTruthy();
    const cells = screen.getAllByTestId("library-row").map((tr) => tr.textContent ?? "");
    expect(cells.find((c) => c.startsWith("Um"))).toContain("Sepse");
    expect(cells.find((c) => c.startsWith("Dois"))).toContain("Choque");
    expect(cells.find((c) => c.startsWith("Três"))).toContain("Sem pasta");

    // The folder and PDF columns sort too.
    const header = (name: string) => screen.getByRole("columnheader", { name });
    fireEvent.click(screen.getByRole("button", { name: "Pasta" }));
    expect(header("Pasta").getAttribute("aria-sort")).toBe("ascending");
    expect(titles()).toEqual(["Dois", "Três", "Um"]);
  });

  it("keeps room for the title at the table's least width, with and without the folder column", async () => {
    // jsdom lays nothing out, so the title's width is worked out from the
    // headers: the table's least width, less the fixed columns and the
    // shares of the others.
    const titleAtLeast = () => {
      const table = screen.getByRole("table");
      const least = parseFloat(table.style.minWidth);
      expect(least).toBeGreaterThan(0);
      let left = least;
      for (const th of screen.getAllByRole("columnheader").slice(1)) {
        const w = th.style.width;
        left -= w.endsWith("%") ? (least * parseFloat(w)) / 100 : parseFloat(w);
      }
      expect(screen.getAllByRole("columnheader")[0].style.width).toBe("");
      return left;
    };
    const one = view(vi.fn().mockResolvedValue(ROWS));
    await waitFor(() => expect(titles()).toHaveLength(3));
    expect(titleAtLeast()).toBeGreaterThanOrEqual(LIBRARY_TITLE_MIN);
    one.unmount();
    const rows = [row("a", { title: "Um" }, { folder: "f1" }), row("b", { title: "Dois" }, { folder: "f2" })];
    view(vi.fn().mockResolvedValue(rows), { folder: null });
    await waitFor(() => expect(titles()).toHaveLength(2));
    expect(screen.getByRole("columnheader", { name: "Pasta" })).toBeTruthy();
    expect(titleAtLeast()).toBeGreaterThanOrEqual(LIBRARY_TITLE_MIN);
  });

  it("lines the kind of study up with the fields beside it, with a label of its own", async () => {
    const v = view(vi.fn().mockResolvedValue(ROWS));
    await waitFor(() => expect(titles()).toHaveLength(3));
    const select = v.container.querySelector("md-outlined-select") as HTMLElement & { label: string };
    expect(select.classList.contains("qn-select-dense")).toBe(false);
    expect(select.label).toBe("Tipo de estudo");
  });

  it("goes back to the newest first when the folder it was sorted by has no column", async () => {
    const many = [row("a", { title: "Um", year: 2019 }, { folder: "f1" }), row("b", { title: "Dois", year: 2020 }, { folder: "f2" })];
    const one = [row("c", { title: "Antigo", year: 2010 }, { folder: "f2" }), row("d", { title: "Novo", year: 2024 }, { folder: "f2" })];
    const libraryList = vi.fn((folder: string | null) => Promise.resolve(folder === null ? many : one));
    const v = view(libraryList, { folder: null });
    await waitFor(() => expect(titles()).toHaveLength(2));
    fireEvent.click(screen.getByRole("button", { name: "Pasta" }));
    expect(titles()).toEqual(["Dois", "Um"]);
    v.again({ folder: "f2" });
    await waitFor(() => expect(titles()).toEqual(["Novo", "Antigo"]));
    expect(screen.getByRole("columnheader", { name: "Ano" }).getAttribute("aria-sort")).toBe("descending");
  });

  it("sorts by the number of PDFs, most first", async () => {
    view(vi.fn().mockResolvedValue(ROWS));
    await waitFor(() => expect(titles()).toHaveLength(3));
    fireEvent.click(screen.getByRole("button", { name: "PDF" }));
    expect(screen.getByRole("columnheader", { name: "PDF" }).getAttribute("aria-sort")).toBe("descending");
    expect(titles()).toEqual(["Biomarcadores na sepse", "Vasopressina precoce no choque", "Ação da telessaúde rural"]);
    fireEvent.click(screen.getByRole("button", { name: "PDF" }));
    expect(titles()).toEqual(["Ação da telessaúde rural", "Vasopressina precoce no choque", "Biomarcadores na sepse"]);
  });

  it("says when the place has no articles, and shows a failure", async () => {
    const v = view(vi.fn().mockResolvedValue([]));
    expect(await screen.findByText(/Nenhum artigo aqui ainda/)).toBeTruthy();
    v.unmount();
    view(vi.fn().mockRejectedValue({ code: "locked", message: "x" }));
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
  });

  it("reads the table again when the notes change, and never shows a late read over a newer one", async () => {
    let first!: (rows: LibraryRow[]) => void;
    const libraryList = vi
      .fn()
      .mockImplementationOnce(() => new Promise<LibraryRow[]>((r) => (first = r)))
      .mockResolvedValueOnce([ROWS[1]]);
    const v = view(libraryList);
    v.again({ version: 1 });
    await waitFor(() => expect(titles()).toEqual(["Ação da telessaúde rural"]));
    await act(async () => first(ROWS));
    expect(titles()).toEqual(["Ação da telessaúde rural"]);
    expect(libraryList).toHaveBeenCalledTimes(2);
  });

  it("starts another folder with the whole table, not the filter of the last one", async () => {
    const libraryList = vi.fn().mockResolvedValue(ROWS);
    const v = view(libraryList);
    await waitFor(() => expect(titles()).toHaveLength(3));
    fireEvent.input(await screen.findByShadowLabelText(FILTER), { target: { value: "sepse" } });
    await waitFor(() => expect(titles()).toHaveLength(1));
    v.again({ folder: "f2" });
    await waitFor(() => expect(libraryList).toHaveBeenLastCalledWith("f2", false));
    await waitFor(() => expect(titles()).toHaveLength(3));
  });

  it("drops the last folder's failure while another one is read", async () => {
    const libraryList = vi
      .fn()
      .mockRejectedValueOnce({ code: "locked", message: "x" })
      .mockImplementationOnce(() => new Promise<LibraryRow[]>(() => undefined));
    const v = view(libraryList);
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    v.again({ folder: "f2" });
    await waitFor(() => expect(screen.queryByShadowRole("alert")).toBeNull());
    expect(screen.getAllByShadowLabelText("Lendo os artigos…").length).toBeGreaterThan(0);
  });

  it("ignores a read that ends after the table was closed", async () => {
    let finish!: (rows: LibraryRow[]) => void;
    const libraryList = vi.fn(() => new Promise<LibraryRow[]>((r) => (finish = r)));
    const errors = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const v = view(libraryList);
    v.unmount();
    await act(async () => finish(ROWS));
    expect(errors).not.toHaveBeenCalled();
    errors.mockRestore();
  });
});

const hit = (note_id: string, page: number, snippet: string, meaning = false): PdfHit => ({ note_id, attachment_id: `pdf-${note_id}`, page, snippet, meaning });

describe("library view, inside the PDFs", () => {
  it("finds an article by the words in its PDF and shows the passage and its page", async () => {
    const pdfSearch = vi.fn((q: string) =>
      Promise.resolve(q === "lactato" ? [hit("c", 3, "o [lactato] caiu em seis horas"), hit("b", 1, "Introdução ao estudo", true), hit("fora", 2, "outra pasta")] : []),
    );
    view(vi.fn().mockResolvedValue(ROWS), { pdfSearch });
    await waitFor(() => expect(titles()).toHaveLength(3));
    fireEvent.input(await screen.findByShadowLabelText(FILTER), { target: { value: " lactato " } });
    // No reference holds the word; a PDF does. What only means the same
    // stays out while something holds the words, and a note outside this
    // folder adds no row.
    await waitFor(() => expect(titles()).toEqual(["Biomarcadores na sepse"]));
    expect(pdfSearch).toHaveBeenCalledWith("lactato", false);
    expect(screen.getByRole("status").textContent).toBe("1 de 3 artigos");
    const lines = screen.getAllByTestId("library-pdf-hit").map((el) => el.textContent);
    expect(lines).toEqual(["no PDF, p. 3o lactato caiu em seis horas"]);
    expect(screen.getAllByTestId("library-pdf-hit")[0].querySelector("mark")?.textContent).toBe("lactato");

    // Clearing the words clears the passages too.
    fireEvent.input(await screen.findByShadowLabelText(FILTER), { target: { value: "" } });
    await waitFor(() => expect(titles()).toHaveLength(3));
    expect(screen.queryAllByTestId("library-pdf-hit")).toEqual([]);
  });

  it("drops the PDFs' passages when the drawer closes, and asks again as closed", async () => {
    const pdfSearch = vi.fn((_q: string, shut?: boolean) =>
      Promise.resolve(shut ? [] : [hit("c", 3, "o [lactato] caiu em seis horas")]),
    );
    const again = await searchLactato(vi.fn().mockResolvedValue(ROWS), pdfSearch);

    again({ drawer: false });
    expect(screen.queryAllByTestId("library-pdf-hit")).toEqual([]);
    await waitFor(() => expect(pdfSearch).toHaveBeenLastCalledWith("lactato", true));
    await act(() => new Promise((r) => setTimeout(r, 50)));
    expect(screen.queryAllByTestId("library-pdf-hit")).toEqual([]);
  });

  it("drops a PDF's passage once its article is held, before the next search lands", async () => {
    // The first search finds the passage; the one after the mark never ends.
    const pdfSearch = vi
      .fn()
      .mockResolvedValueOnce([hit("c", 3, "o [lactato] caiu em seis horas")])
      .mockReturnValue(new Promise(() => {}));
    const held = ROWS.map((r) => (r.note.id === "c" ? { ...r, held: true } : r));
    const libraryList = vi.fn().mockResolvedValueOnce(ROWS).mockResolvedValue(held);
    const again = await searchLactato(libraryList, pdfSearch);
    // The article is marked: the notes change, and the list now holds it.
    again({ version: 1 });
    await waitFor(() => expect(libraryList).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryAllByTestId("library-pdf-hit")).toEqual([]));
    expect(titles()).toEqual([]);
  });

  it("stays exact when a reference holds the words, though a PDF means something else", async () => {
    const pdfSearch = vi.fn().mockResolvedValue([hit("c", 2, "choque refratário", true)]);
    view(vi.fn().mockResolvedValue(ROWS), { pdfSearch });
    await waitFor(() => expect(titles()).toHaveLength(3));
    fireEvent.input(await screen.findByShadowLabelText(FILTER), { target: { value: "vasopressina" } });
    await waitFor(() => expect(pdfSearch).toHaveBeenCalledWith("vasopressina", false));
    await act(() => new Promise((r) => setTimeout(r, 50)));
    expect(titles()).toEqual(["Vasopressina precoce no choque"]);
    expect(screen.queryAllByTestId("library-pdf-hit")).toEqual([]);
    expect(screen.getByRole("status").textContent).toBe("1 de 3 artigos");
  });

  it("shows what the PDFs mean only when nothing holds the words, and says so", async () => {
    const pdfSearch = vi.fn().mockResolvedValue([hit("a", 4, "pressão arterial baixa", true), hit("b", 1, "hipotensão no idoso", true)]);
    view(vi.fn().mockResolvedValue(ROWS), { pdfSearch });
    await waitFor(() => expect(titles()).toHaveLength(3));
    fireEvent.input(await screen.findByShadowLabelText(FILTER), { target: { value: "hipotensão" } });
    await waitFor(() => expect(titles()).toEqual(["Vasopressina precoce no choque", "Ação da telessaúde rural"]));
    expect(screen.getByRole("status").textContent).toBe("2 de 3 artigos · nenhum tem essas palavras; estes falam do assunto nos PDFs");
    expect(screen.getAllByTestId("library-pdf-hit").map((el) => el.textContent)).toEqual([
      "no PDF, p. 4 · por sentidopressão arterial baixa",
      "no PDF, p. 1 · por sentidohipotensão no idoso",
    ]);
  });

  it("searches once typing stops, and never shows the passages of words no longer typed", async () => {
    let finish!: (hits: PdfHit[]) => void;
    const pdfSearch = vi.fn((q: string) => (q === "lac" ? new Promise<PdfHit[]>((r) => (finish = r)) : Promise.resolve([])));
    view(vi.fn().mockResolvedValue(ROWS), { pdfSearch });
    await waitFor(() => expect(titles()).toHaveLength(3));
    const field = await screen.findByShadowLabelText(FILTER);
    // Keys a little apart, each well within the pause.
    const key = async (value: string) => {
      fireEvent.input(field, { target: { value } });
      await act(() => new Promise((r) => setTimeout(r, 40)));
    };
    await key("l");
    await key("la");
    await key("lac");
    await waitFor(() => expect(pdfSearch).toHaveBeenCalledTimes(1));
    expect(pdfSearch).toHaveBeenCalledWith("lac", false);
    // The search for "lac" ends after other words were typed.
    fireEvent.input(field, { target: { value: "sepse" } });
    await act(async () => finish([hit("a", 2, "[lac]tato")]));
    await waitFor(() => expect(pdfSearch).toHaveBeenLastCalledWith("sepse", false));
    expect(titles()).toEqual(["Biomarcadores na sepse"]);
    expect(screen.queryAllByTestId("library-pdf-hit")).toEqual([]);
  });

  it("keeps the table filtered by the references when the PDFs cannot be searched", async () => {
    const pdfSearch = vi.fn().mockRejectedValue({ code: "locked", message: "x" });
    view(vi.fn().mockResolvedValue(ROWS), { pdfSearch });
    await waitFor(() => expect(titles()).toHaveLength(3));
    fireEvent.input(await screen.findByShadowLabelText(FILTER), { target: { value: "sepse" } });
    await waitFor(() => expect(pdfSearch).toHaveBeenCalled());
    await waitFor(() => expect(titles()).toEqual(["Biomarcadores na sepse"]));
    expect(screen.queryByShadowRole("alert")).toBeNull();
  });
});
