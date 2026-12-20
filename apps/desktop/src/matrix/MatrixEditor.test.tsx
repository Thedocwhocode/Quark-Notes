// Checks the extraction matrix as a person uses it: the grid shows each
// article with its answers and pages; a cell is filled with its page and
// words, or marked "not in the article"; variables are added and moved;
// articles come from the library once each, and leave asking first when
// they have answers; a draft survives a move, and another device's twin
// row for the same article; the export goes with the
// headings in the window's language; a read-only matrix changes nothing.
// The model fills only the articles with empty cells, one at a time; it
// stops on "Parar", says what the page did not back up, and is not
// offered without a model.
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { MatrixEditor } from "./MatrixEditor";
import { fakeApi } from "../test/app";
import { findDialog } from "../test/dialog";
import { ready } from "../test/askStatus";
import { ApiContext } from "../lib/context";
import { SensitiveOpenContext } from "../lib/sensitive";
import type { Api } from "../lib/api";
import type { AskStatus, LibraryRow, MatrixFilled, MatrixOp, MatrixView, NoteSummary, ReferenceView } from "../lib/types";

const article = (title: string, key: string, year: number) => ({ title, key, year, doi: "", missing: false, guarded: false, held: false });

/** Two variables and two articles: one answer typed with its page, one a
 * reading filled, one "not in the article". */
const MATRIX: MatrixView = {
  title: "Revisão do sono",
  columns: [
    { id: "a", name: "Amostra", ask: "Quem foi estudado e quantos" },
    { id: "d", name: "Desfecho", ask: "" },
  ],
  rows: [
    {
      id: "r1",
      note: "n1",
      article: article("Caminhada e glicemia", "lima2023", 2023),
      cells: {
        a: { text: "84 adultos", page: 2, quote: "foram incluídos 84 adultos", by_person: true, has_reading: false },
        d: { text: "glicemia menor", page: 5, quote: "", by_person: false, has_reading: true },
      },
    },
    {
      id: "r2",
      note: "n2",
      article: article("Sono e pressão", "rocha2025", 2025),
      cells: { a: { text: "", page: null, quote: "", by_person: true, has_reading: false } },
    },
  ],
};

const ref = (title: string, year: number) =>
  ({ title, authors: ["Ana Souza"], year, doi: "", journal: "" }) as unknown as ReferenceView;
const lib = (id: string, title: string, year: number): LibraryRow => ({
  note: { id, title, kind: "doc", trashed: false } as NoteSummary,
  reference: ref(title, year),
  pdfs: 0,
  held: false,
});
const LIBRARY = [lib("n1", "Caminhada e glicemia", 2023), lib("n3", "Café e atenção", 2024), lib("n4", "Ansiedade e sono", 2022)];

const summary = { id: "m1", title: "Revisão do sono", kind: "matrix" } as NoteSummary;

/** Shows matrix note "m1". */
function show(extra: Partial<Api> = {}, readOnly = false, matrix: MatrixView = MATRIX) {
  const matrixApply = vi.fn((_id: string, _ops: MatrixOp[]) => Promise.resolve(summary));
  const matrixRead = vi.fn(() => Promise.resolve(matrix));
  const matrixSave = vi.fn(() => Promise.resolve({ path: "/home/ana/Downloads/Revisão do sono.xlsx", leftOut: 0 }));
  const api = fakeApi({
    matrixRead,
    matrixApply,
    matrixSave,
    libraryList: vi.fn(() => Promise.resolve(LIBRARY)),
    ...extra,
  });
  const onOpenNote = vi.fn();
  const onSummary = vi.fn();
  let remoteVersion = 0;
  let models = 0;
  const ui = () => (
    <ApiContext.Provider value={api}>
      <MatrixEditor noteId="m1" onSummary={onSummary} readOnly={readOnly} onOpenNote={onOpenNote} remoteVersion={remoteVersion} models={models} />
    </ApiContext.Provider>
  );
  const { rerender } = render(ui());
  // Another device's change arrives: the matrix reads the vault again.
  const synced = (version: number) => {
    remoteVersion = version;
    rerender(ui());
  };
  // The assistant's settings closed: a model may have been chosen.
  const modelsChanged = () => {
    models += 1;
    rerender(ui());
  };
  return { matrixApply, matrixRead, matrixSave, onOpenNote, synced, modelsChanged };
}

/** The calls a fill needs: a model ready to answer, its events, and Parar. */
const withModel = (extra: Partial<Api> = {}): Partial<Api> => ({
  askStatus: vi.fn(() => Promise.resolve(ready)),
  onAsk: vi.fn(() => Promise.resolve(() => undefined)),
  askCancel: vi.fn(() => Promise.resolve()),
  ...extra,
});

/** The bar's "Preencher pelo modelo", once the model's state turned it on. */
async function fillAll() {
  const all = await screen.findByShadowRole("button", { name: "Preencher pelo modelo" });
  await waitFor(() => expect(all.hasAttribute("disabled")).toBe(false));
  return all;
}

/** A `matrixFill` that waits; `cancel` ends it as Rust ends a stopped job. */
function stoppable() {
  let fail: (e: unknown) => void = () => undefined;
  const call = (_id: string, _row: string, _job?: number) => new Promise<MatrixFilled>((_, reject) => (fail = reject));
  const cancel = () => act(async () => fail({ code: "question_cancelled", params: {} }));
  return { call, cancel };
}

/** Every change sent to the vault so far, in order, whatever the batches. */
const sent = (apply: ReturnType<typeof vi.fn>) => apply.mock.calls.flatMap((c) => c[1] as MatrixOp[]);
const type = (scope: HTMLElement, label: string, value: string) =>
  fireEvent.input(within(scope).getByShadowLabelText(label), { target: { value } });

/** Opens the library picker and waits for its list. */
async function openPicker() {
  fireEvent.click(await screen.findByShadowRole("button", { name: "Artigos" }));
  const dialog = await findDialog("Artigos da biblioteca");
  await within(dialog).findByShadowRole("checkbox", { name: "Café e atenção" });
  return dialog;
}

/** Ticks an article in the picker. */
const tick = (dialog: HTMLElement, title: string) => fireEvent.click(within(dialog).getByShadowRole("checkbox", { name: title }));

/** Adds the two picked articles and checks both were sent, sorted by title. */
async function addTwo(dialog: HTMLElement, apply: ReturnType<typeof vi.fn>) {
  fireEvent.click(within(dialog).getByShadowRole("button", { name: "Adicionar 2 artigos" }));
  await waitFor(() => expect(sent(apply)).toHaveLength(2));
  // Sorted by title: "Ansiedade" before "Café".
  expect(sent(apply).map((o) => ("note" in o ? o.note : null))).toEqual(["n4", "n3"]);
}

describe("matrix note editor", () => {
  it("shows each article with its answers, pages and what a reading filled", async () => {
    const { onOpenNote } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir Caminhada e glicemia" }));
    expect(onOpenNote).toHaveBeenCalledWith("n1");
    expect(screen.getByShadowText("@lima2023 · 2023")).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Amostra em Caminhada e glicemia: 84 adultos (p. 2)" })).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Amostra em Sono e pressão: Não consta" })).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Desfecho em Sono e pressão: vazia" })).toBeTruthy();
    // Only the cell the person has not checked carries the reading's mark.
    expect(screen.getAllByShadowText("leitura")).toHaveLength(1);
    expect(screen.getByShadowText("2 artigos · 2 variáveis")).toBeTruthy();
  });

  it("fills a cell with its page and words, and refuses words with no page", async () => {
    const { matrixApply } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Desfecho em Sono e pressão: vazia" }));
    const dialog = await findDialog("Desfecho");
    type(dialog, "O que o artigo diz", "  pressão   menor ");
    type(dialog, "Trecho", "a pressão caiu");
    expect(await within(dialog).findByShadowText("Diga a página onde está o trecho.")).toBeTruthy();
    expect(within(dialog).getByShadowRole("button", { name: "Salvar" }).hasAttribute("disabled")).toBe(true);
    type(dialog, "Página", "7");
    await waitFor(() => expect(within(dialog).getByShadowRole("button", { name: "Salvar" }).hasAttribute("disabled")).toBe(false));
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent(matrixApply)).toHaveLength(1));
    expect(sent(matrixApply)[0]).toEqual({ op: "setCell", row: "r2", col: "d", text: "pressão menor", page: 7, quote: "a pressão caiu" });
    expect(await screen.findByShadowRole("button", { name: "Desfecho em Sono e pressão: pressão menor (p. 7)" })).toBeTruthy();
  });

  it("marks a cell as not in the article", async () => {
    const { matrixApply } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Desfecho em Sono e pressão: vazia" }));
    fireEvent.click(within(await findDialog("Desfecho")).getByShadowRole("button", { name: "Não consta no artigo" }));
    await waitFor(() => expect(sent(matrixApply)).toHaveLength(1));
    expect(sent(matrixApply)[0]).toEqual({ op: "setCell", row: "r2", col: "d", text: "" });
  });

  it("offers to go back to the reading a person wrote over", async () => {
    const withReading: MatrixView = {
      ...MATRIX,
      rows: [{ ...MATRIX.rows[0], cells: { a: { ...MATRIX.rows[0].cells.a, has_reading: true } } }],
    };
    const { matrixApply, matrixRead } = show({}, false, withReading);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Amostra em Caminhada e glicemia: 84 adultos (p. 2)" }));
    fireEvent.click(within(await findDialog("Amostra")).getByShadowRole("button", { name: "Voltar à leitura" }));
    await waitFor(() => expect(sent(matrixApply)).toEqual([{ op: "resetCell", row: "r1", col: "a" }]));
    // The vault holds the reading's words: the matrix is read again.
    await waitFor(() => expect(matrixRead).toHaveBeenCalledTimes(2));
  });

  it("adds a variable at the end and moves it left", async () => {
    const { matrixApply } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Variável" }));
    const dialog = await findDialog("Nova variável");
    type(dialog, "Nome", "Intervenção");
    type(dialog, "O que perguntar a cada artigo", "O que foi feito\tcom quem");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Adicionar" }));
    await waitFor(() => expect(sent(matrixApply)).toHaveLength(1));
    expect(sent(matrixApply)[0]).toMatchObject({ op: "addColumn", name: "Intervenção", ask: "O que foi feito com quem", after: "d" });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Editar a variável Intervenção" }));
    fireEvent.click(within(await findDialog("Variável")).getByShadowRole("button", { name: "Mover para a esquerda" }));
    await waitFor(() => expect(sent(matrixApply)).toHaveLength(2));
    expect(sent(matrixApply)[1]).toMatchObject({ op: "moveColumn", after: "a" });
  });

  it("asks before removing a variable, which takes its cells", async () => {
    const { matrixApply } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Editar a variável Amostra" }));
    const dialog = await findDialog("Variável");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Remover variável" }));
    expect(await within(dialog).findByShadowText(/apaga o que foi preenchido/)).toBeTruthy();
    expect(matrixApply).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Remover mesmo" }));
    await waitFor(() => expect(sent(matrixApply)).toEqual([{ op: "removeColumn", id: "a" }]));
  });

  it("adds articles from the library once each, in the order listed", async () => {
    const { matrixApply, matrixRead } = show();
    const dialog = await openPicker();
    expect(within(dialog).getByShadowText("já está na matriz")).toBeTruthy();
    tick(dialog, "Café e atenção");
    tick(dialog, "Ansiedade e sono");
    await addTwo(dialog, matrixApply);
    expect(sent(matrixApply)[0]).toMatchObject({ op: "addRow", after: "r2" });
    // The vault names the new articles: the matrix is read again.
    await waitFor(() => expect(matrixRead).toHaveBeenCalledTimes(2));
  });

  it("keeps the picks the filter hides when adding articles", async () => {
    const { matrixApply } = show();
    const dialog = await openPicker();
    tick(dialog, "Café e atenção");
    // Filtering for the other one hides "Café e atenção", which stays picked.
    type(dialog, "Filtrar por título, autor ou ano", "ansiedade");
    await waitFor(() => expect(within(dialog).queryByShadowRole("checkbox", { name: "Café e atenção" })).toBeNull());
    tick(dialog, "Ansiedade e sono");
    await addTwo(dialog, matrixApply);
  });

  it("asks before removing an article with answers, which go with it", async () => {
    const { matrixApply } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Tirar Sono e pressão da matriz" }));
    const dialog = await findDialog("Tirar Sono e pressão da matriz");
    expect(within(dialog).getByShadowText(/saem junto com ele/)).toBeTruthy();
    expect(matrixApply).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Tirar mesmo assim" }));
    await waitFor(() => expect(sent(matrixApply)).toEqual([{ op: "removeRow", id: "r2" }]));
  });

  it("removes an article with no answers at once", async () => {
    const empty: MatrixView = { ...MATRIX, rows: [{ ...MATRIX.rows[1], cells: {} }] };
    const { matrixApply } = show({}, false, empty);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Tirar Sono e pressão da matriz" }));
    await waitFor(() => expect(sent(matrixApply)).toEqual([{ op: "removeRow", id: "r2" }]));
  });

  it("keeps what is being typed in a variable when it moves", async () => {
    const { matrixApply } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Editar a variável Amostra" }));
    const dialog = await findDialog("Variável");
    type(dialog, "Nome", "Tamanho da amostra");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Mover para a direita" }));
    await waitFor(() => expect(sent(matrixApply)).toEqual([{ op: "moveColumn", id: "a", after: "d" }]));
    // The matrix hands the dialog its column again, moved: the draft stays.
    expect((within(dialog).getByShadowLabelText("Nome") as HTMLInputElement).value).toBe("Tamanho da amostra");
  });

  it("keeps a cell's draft when another device's row for the article takes its place", async () => {
    // The other device added "Sono e pressão" too, as row "r0", which now
    // stands in for "r2" (the matrix shows one row per article).
    const twin: MatrixView = { ...MATRIX, rows: [MATRIX.rows[0], { ...MATRIX.rows[1], id: "r0" }] };
    const matrixRead = vi.fn().mockResolvedValueOnce(MATRIX).mockResolvedValue(twin);
    const { matrixApply, synced } = show({ matrixRead });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Desfecho em Sono e pressão: vazia" }));
    const dialog = await findDialog("Desfecho");
    type(dialog, "O que o artigo diz", "pressão menor");
    synced(1);
    await waitFor(() => expect(matrixRead).toHaveBeenCalledTimes(2));
    await screen.findByShadowRole("button", { name: "Desfecho em Sono e pressão: vazia" });
    expect((within(dialog).getByShadowLabelText("O que o artigo diz") as HTMLTextAreaElement).value).toBe("pressão menor");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Salvar" }));
    // The save goes to the row now shown.
    await waitFor(() => expect(sent(matrixApply)).toEqual([{ op: "setCell", row: "r0", col: "d", text: "pressão menor" }]));
  });

  it("exports with the headings in the window's language", async () => {
    const { matrixSave } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Exportar" }));
    fireEvent.click(await screen.findByShadowRole("menuitem", { name: /Planilha/ }));
    expect(await screen.findByShadowText("Salvo em /home/ana/Downloads/Revisão do sono.xlsx")).toBeTruthy();
    expect(matrixSave).toHaveBeenCalledWith("m1", "xlsx", {
      article: "Artigo",
      key: "Chave",
      year: "Ano",
      doi: "DOI",
      page: "página",
      quote: "trecho",
      none: "Não consta",
    }, false);
  });

  it("changes nothing when read-only, though it still exports", async () => {
    const { matrixApply } = show({}, true);
    await screen.findByShadowText("84 adultos");
    expect(screen.queryByShadowRole("button", { name: "Variável" })).toBeNull();
    expect(screen.queryByShadowRole("button", { name: /Amostra em/ })).toBeNull();
    expect(screen.queryByShadowRole("button", { name: /Editar a variável/ })).toBeNull();
    expect(screen.getByShadowRole("button", { name: "Exportar" })).toBeTruthy();
    expect(matrixApply).not.toHaveBeenCalled();
  });

  it("fills with the model only the article with empty cells, and says what the page did not back up", async () => {
    const matrixFill = vi.fn((_id: string, _row: string, _job?: number): Promise<MatrixFilled> => Promise.resolve({ summary, asked: 1, found: [], dropped: ["d"], absent: [], failed: [] }));
    const { matrixRead } = show(withModel({ matrixFill }));
    const all = await fillAll();
    // The first article has every cell: its own button is off.
    expect(screen.getByShadowRole("button", { name: "Preencher Caminhada e glicemia pelo modelo" }).hasAttribute("disabled")).toBe(true);
    fireEvent.click(all);
    expect(await screen.findByShadowText("0 de 1 células preenchidas em 1 artigo.")).toBeTruthy();
    expect(screen.getByShadowText("Sono e pressão: a página não confirmou Desfecho; essas células ficaram vazias.")).toBeTruthy();
    expect(matrixFill).toHaveBeenCalledTimes(1);
    expect(matrixFill.mock.calls[0]).toEqual(["m1", "r2", expect.any(Number)]);
    // The answers kept show at once: the matrix is read again.
    expect(matrixRead).toHaveBeenCalledTimes(2);
  });

  it("fills one article from its row", async () => {
    const matrixFill = vi.fn((_id: string, _row: string, _job?: number): Promise<MatrixFilled> => Promise.resolve({ summary, asked: 1, found: ["d"], dropped: [], absent: [], failed: [] }));
    show(withModel({ matrixFill }));
    const row = await screen.findByShadowRole("button", { name: "Preencher Sono e pressão pelo modelo" });
    await waitFor(() => expect(row.hasAttribute("disabled")).toBe(false));
    fireEvent.click(row);
    expect(await screen.findByShadowText("1 de 1 células preenchidas em 1 artigo.")).toBeTruthy();
    expect(matrixFill.mock.calls[0][1]).toBe("r2");
  });

  it("stops on Parar, and the articles after it are not sent", async () => {
    const { call, cancel } = stoppable();
    const matrixFill = vi.fn(call);
    const askCancel = vi.fn(() => Promise.resolve());
    const two: MatrixView = { ...MATRIX, rows: [MATRIX.rows[1], { ...MATRIX.rows[1], id: "r3", note: "n3", article: article("Café e atenção", "dias2024", 2024) }] };
    show(withModel({ matrixFill, askCancel }), false, two);
    const all = await fillAll();
    fireEvent.click(all);
    expect(await screen.findByShadowText("Lendo Sono e pressão…")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Parar" }));
    expect(askCancel).toHaveBeenCalledWith(matrixFill.mock.calls[0][2]);
    await cancel();
    await waitFor(() => expect(screen.queryByShadowText("Lendo Sono e pressão…")).toBeNull());
    expect(matrixFill).toHaveBeenCalledTimes(1);
    expect(screen.queryByShadowText(/células preenchidas/)).toBeNull();
  });

  it("starts a new fill after a Parar, and says what the pages do not mention", async () => {
    const { call, cancel } = stoppable();
    const matrixFill = vi
      .fn((_id: string, _row: string, _job?: number): Promise<MatrixFilled> => Promise.resolve({ summary, asked: 1, found: [], dropped: [], absent: ["d"], failed: [] }))
      .mockImplementationOnce(call);
    show(withModel({ matrixFill }));
    const all = await fillAll();
    fireEvent.click(all);
    expect(await screen.findByShadowText("Lendo Sono e pressão…")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Parar" }));
    await cancel();
    await waitFor(() => expect(all.hasAttribute("disabled")).toBe(false));
    // The earlier Parar does not stop this one.
    fireEvent.click(all);
    expect(await screen.findByShadowText("Sono e pressão: as páginas lidas não falam de Desfecho; essas células ficaram vazias.")).toBeTruthy();
    expect(matrixFill).toHaveBeenCalledTimes(2);
  });

  it("starts no second fill while one runs", async () => {
    let done: (v: MatrixFilled) => void = () => undefined;
    const matrixFill = vi.fn((_id: string, _row: string, _job?: number): Promise<MatrixFilled> => new Promise((resolve) => (done = resolve)));
    show(withModel({ matrixFill }));
    const all = await fillAll();
    const row = screen.getByShadowRole("button", { name: "Preencher Sono e pressão pelo modelo" });
    fireEvent.click(all);
    fireEvent.click(row);
    expect(await screen.findByShadowText("Lendo Sono e pressão…")).toBeTruthy();
    expect(all.hasAttribute("disabled")).toBe(true);
    expect(row.hasAttribute("disabled")).toBe(true);
    await act(async () => done({ summary, asked: 1, found: ["d"], dropped: [], absent: [], failed: [] }));
    expect(await screen.findByShadowText("1 de 1 células preenchidas em 1 artigo.")).toBeTruthy();
    expect(matrixFill).toHaveBeenCalledTimes(1);
  });

  it("offers the fill once a model is chosen in the assistant's settings", async () => {
    const askStatus = vi.fn((): Promise<AskStatus> => Promise.resolve({ ...ready, chosen: null }));
    const { modelsChanged } = show(withModel({ askStatus }));
    const all = await screen.findByShadowRole("button", { name: "Preencher pelo modelo" });
    await waitFor(() => expect(askStatus).toHaveBeenCalledTimes(1));
    expect(all.hasAttribute("disabled")).toBe(true);
    askStatus.mockImplementation(() => Promise.resolve(ready));
    modelsChanged();
    await waitFor(() => expect(all.hasAttribute("disabled")).toBe(false));
    expect(askStatus).toHaveBeenCalledTimes(2);
  });

  it("names the article whose fill went wrong", async () => {
    const matrixFill = vi.fn((_id: string, _row: string, _job?: number): Promise<MatrixFilled> => Promise.reject({ code: "matrix_no_pdf", params: {} }));
    show(withModel({ matrixFill }));
    const all = await fillAll();
    fireEvent.click(all);
    expect(await screen.findByShadowText(/^Sono e pressão: /)).toBeTruthy();
    expect(screen.queryByShadowText(/células preenchidas/)).toBeNull();
  });

  it("offers no fill without a model", async () => {
    show();
    const all = await screen.findByShadowRole("button", { name: "Preencher pelo modelo" });
    expect(all.hasAttribute("disabled")).toBe(true);
  });

  it("shows no fill buttons when read-only", async () => {
    show(withModel(), true);
    await screen.findByShadowText("84 adultos");
    expect(screen.queryByShadowRole("button", { name: "Preencher pelo modelo" })).toBeNull();
    expect(screen.queryByShadowRole("button", { name: /pelo modelo$/ })).toBeNull();
  });

  it("starts empty with a hint", async () => {
    show({}, false, { title: "", columns: [], rows: [] });
    expect(await screen.findByShadowText(/Matriz vazia\. Crie as variáveis/)).toBeTruthy();
  });
});

/** The matrix with Lima's article guarded: read open, it comes whole. */
const GUARDED: MatrixView = {
  ...MATRIX,
  rows: MATRIX.rows.map((r) => (r.id === "r1" ? { ...r, article: { ...r.article, guarded: true } } : r)),
};

/** Shows matrix "m1" with the drawer `open`; `drawer` changes it later. */
function showDrawer(open: boolean, extra: Partial<Api> = {}) {
  const matrixRead = vi.fn((_id: string, _shut?: boolean) => Promise.resolve(GUARDED));
  const matrixSave = vi.fn(() => Promise.resolve({ path: "/home/ana/Downloads/Revisão do sono.csv", leftOut: 0 }));
  const api = fakeApi({ matrixRead, matrixSave, libraryList: vi.fn(() => Promise.resolve(LIBRARY)), ...extra });
  const ui = (now: boolean) => (
    <ApiContext.Provider value={api}>
      <SensitiveOpenContext.Provider value={now}>
        <MatrixEditor noteId="m1" onSummary={() => {}} readOnly={false} onOpenNote={() => {}} remoteVersion={0} models={0} />
      </SensitiveOpenContext.Provider>
    </ApiContext.Provider>
  );
  const { rerender } = render(ui(open));
  return { matrixRead, matrixSave, drawer: (now: boolean) => rerender(ui(now)) };
}

/** The matrix with "Sono e pressão" guarded too. */
const guardedSleep: MatrixView = {
  ...MATRIX,
  rows: MATRIX.rows.map((r) => (r.id === "r2" ? { ...r, article: { ...r.article, guarded: true } } : r)),
};

describe("matrix with a sensitive article", () => {
  it("holds the row back the moment the drawer closes, and reads it again", async () => {
    const { matrixRead, drawer } = showDrawer(true);
    expect(await screen.findByShadowText("84 adultos")).toBeTruthy();
    expect(matrixRead).toHaveBeenLastCalledWith("m1", false);
    drawer(false);
    // At once, before the vault answers again, every row: a mark made while
    // the drawer was open would not be in this view.
    expect(screen.queryByShadowText("84 adultos")).toBeNull();
    expect(screen.getAllByShadowText("Sensível: abra a gaveta para ver")).toHaveLength(2);
    expect(screen.queryByShadowText("@lima2023 · 2023")).toBeNull();
    expect(screen.queryByShadowRole("button", { name: "Abrir Sono e pressão" })).toBeNull();
    await waitFor(() => expect(matrixRead).toHaveBeenLastCalledWith("m1", true));
    // The vault's closed answer: the other article comes back as it was.
    expect(await screen.findByShadowRole("button", { name: "Abrir Sono e pressão" })).toBeTruthy();
    expect(screen.getAllByShadowText("Sensível: abra a gaveta para ver")).toHaveLength(1);
    expect(screen.queryByShadowText("84 adultos")).toBeNull();
  });

  it("puts the left-out articles in the file only when asked", async () => {
    const matrixSave = vi
      .fn()
      .mockResolvedValueOnce({ path: "/home/ana/Downloads/Revisão do sono.csv", leftOut: 1 })
      .mockResolvedValueOnce({ path: "/home/ana/Downloads/Revisão do sono (2).csv", leftOut: 0 });
    showDrawer(true, { matrixSave });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Exportar" }));
    fireEvent.click(await screen.findByShadowRole("menuitem", { name: /CSV/ }));
    expect(await screen.findByShadowText(/1 artigo de nota sensível ficou de fora do arquivo\./)).toBeTruthy();
    expect(matrixSave).toHaveBeenLastCalledWith("m1", "csv", expect.anything(), false);
    fireEvent.click(screen.getByShadowText("Incluir mesmo assim"));
    await waitFor(() => expect(matrixSave).toHaveBeenLastCalledWith("m1", "csv", expect.anything(), true));
    expect(await screen.findByShadowText("Salvo em /home/ana/Downloads/Revisão do sono (2).csv")).toBeTruthy();
    expect(screen.queryByShadowText(/ficou de fora/)).toBeNull();
  });

  it("asks before removing a held row, whose answers are not on screen", async () => {
    const matrixApply = vi.fn((_id: string, _ops: MatrixOp[]) => Promise.resolve(summary));
    showDrawer(false, { matrixApply });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Tirar Artigo sensível da matriz" }));
    expect(await screen.findByShadowText(/saem junto com ele/)).toBeTruthy();
    expect(matrixApply).not.toHaveBeenCalled();
  });

  it("closes a sensitive article's open cell when the drawer closes, for good", async () => {
    const { drawer } = showDrawer(true);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Amostra em Caminhada e glicemia: 84 adultos (p. 2)" }));
    await findDialog("Amostra");
    const openDialogs = () => document.querySelectorAll("md-dialog[open]").length;
    drawer(false);
    // Gone in the render the drawer closes in, before any effect runs.
    expect(openDialogs()).toBe(0);
    // Opening the drawer again does not bring the dialog back.
    drawer(true);
    await screen.findByShadowText("84 adultos");
    expect(openDialogs()).toBe(0);
  });

  it("hides a fill notice naming a sensitive article while the drawer is closed", async () => {
    const matrixFill = vi.fn((): Promise<MatrixFilled> => Promise.reject({ code: "matrix_no_pdf", params: {} }));
    const { drawer } = showDrawer(true, withModel({ matrixFill, matrixRead: vi.fn(() => Promise.resolve(guardedSleep)) }));
    fireEvent.click(await fillAll());
    expect(await screen.findByShadowText(/^Sono e pressão: /)).toBeTruthy();
    drawer(false);
    expect(screen.queryByShadowText(/^Sono e pressão: /)).toBeNull();
    drawer(true);
    expect(await screen.findByShadowText(/^Sono e pressão: /)).toBeTruthy();
  });

  it("hides a fill notice once its article is marked after the fill", async () => {
    // Public when filled; its folder is marked afterwards, which the next
    // read of the matrix shows.
    let marked = false;
    const matrixRead = vi.fn(() => Promise.resolve(marked ? guardedSleep : MATRIX));
    const matrixFill = vi.fn((): Promise<MatrixFilled> => Promise.reject({ code: "matrix_no_pdf", params: {} }));
    const { drawer } = showDrawer(true, withModel({ matrixFill, matrixRead }));
    fireEvent.click(await fillAll());
    expect(await screen.findByShadowText(/^Sono e pressão: /)).toBeTruthy();
    marked = true;
    drawer(false);
    await waitFor(() => expect(screen.queryByShadowText(/^Sono e pressão: /)).toBeNull());
    drawer(true);
    expect(await screen.findByShadowText(/^Sono e pressão: /)).toBeTruthy();
  });
});
