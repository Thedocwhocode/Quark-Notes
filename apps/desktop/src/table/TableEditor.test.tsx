import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { TableEditor } from "./TableEditor";
import { fakeApi } from "../test/app";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import { setLocale } from "../i18n";
import type { NoteSummary, TableOp, TableView } from "../lib/types";

const TABLE: TableView = {
  title: "Leituras",
  columns: [
    { id: "a", name: "Autor", type: "text", options: [] },
    { id: "y", name: "Ano", type: "number", options: [] },
    { id: "k", name: "Lido", type: "check", options: [] },
  ],
  rows: [
    { id: "r1", cells: { a: "Popper", y: 1959 } },
    { id: "r2", cells: { a: "Kuhn", y: 1962, k: true } },
  ],
};

const summary = { id: "t1", title: "Leituras", kind: "table" } as NoteSummary;

/** Shows table note "t1"; `tableRead` answers with `table` unless overridden. */
function show(extra: Partial<Api> = {}, readOnly = false, table: TableView = TABLE) {
  const tableApply = vi.fn((_id: string, _ops: TableOp[]) => Promise.resolve(summary));
  const api = fakeApi({ tableRead: vi.fn(() => Promise.resolve(table)), tableApply, ...extra });
  const onSummary = vi.fn();
  const at = (ro: boolean, remoteVersion = 0) => (
    <ApiContext.Provider value={api}>
      <TableEditor noteId="t1" onSummary={onSummary} readOnly={ro} remoteVersion={remoteVersion} />
    </ApiContext.Provider>
  );
  const { unmount, rerender } = render(at(readOnly));
  /** Draws it again, read-only or not, after `remoteVersion` changes from other devices. */
  const redraw = (ro: boolean, remoteVersion = 0) => rerender(at(ro, remoteVersion));
  return { api, tableApply, onSummary, unmount, redraw };
}

/** The text shown in the first column, row by row. */
const authors = () => screen.getAllByShadowRole("button", { name: /^Célula da coluna Autor/ }).map((b) => b.textContent);

/** Opens Popper's author cell and types "Karl Popper" in it, not sent yet. */
async function typeKarlPopper() {
  fireEvent.click(await screen.findByShadowRole("button", { name: "Célula da coluna Autor: Popper" }));
  const field = screen.getByShadowRole("textbox", { name: "Célula da coluna Autor" });
  fireEvent.change(field, { target: { value: "Karl Popper" } });
}

describe("table note editor", () => {
  it("shows the cells by type and saves an edited cell", async () => {
    const { tableApply, onSummary } = show();
    expect(await screen.findByShadowText("Popper")).toBeTruthy();
    expect(screen.getByShadowText("1.962")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Célula da coluna Autor: Popper" }));
    const field = screen.getByShadowRole("textbox", { name: "Célula da coluna Autor" });
    fireEvent.change(field, { target: { value: "Karl Popper" } });
    fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() =>
      expect(tableApply).toHaveBeenCalledWith("t1", [{ op: "setCell", row: "r1", col: "a", value: "Karl Popper" }]),
    );
    expect(screen.getByShadowText("Karl Popper")).toBeTruthy();
    await waitFor(() => expect(onSummary).toHaveBeenCalledWith(summary));
  });

  it("keeps the cell being typed when the table leaves the screen", async () => {
    const { tableApply, unmount } = show();
    await typeKarlPopper();
    // Closed with no blur, as a sensitive drawer shutting does.
    unmount();
    await waitFor(() =>
      expect(tableApply).toHaveBeenCalledWith("t1", [{ op: "setCell", row: "r1", col: "a", value: "Karl Popper" }]),
    );
  });

  it("drops the cell being typed when its row goes or the note turns read-only", async () => {
    /** Starts typing in Popper's cell, lets `change` take the field off, and
     * checks nothing is sent. */
    const typedThen = async (change: (redraw: (ro: boolean, v?: number) => void) => Promise<unknown>, extra: Partial<Api> = {}) => {
      const { tableApply, redraw, unmount } = show(extra);
      await typeKarlPopper();
      await change(redraw);
      expect(screen.queryByShadowRole("textbox", { name: "Célula da coluna Autor" })).toBeNull();
      await new Promise((ok) => setTimeout(ok, 0));
      expect(tableApply).not.toHaveBeenCalled();
      unmount();
    };
    // Another device took the row out.
    const without = { ...TABLE, rows: TABLE.rows.filter((r) => r.id !== "r1") };
    await typedThen(
      async (redraw) => {
        redraw(false, 1);
        await waitFor(() => expect(screen.queryByShadowText("Popper")).toBeNull());
      },
      { tableRead: vi.fn().mockResolvedValueOnce(TABLE).mockResolvedValue(without) },
    );
    // Shared with this vault to read only now.
    await typedThen(async (redraw) => redraw(true));
  });

  it("keeps a value that does not fit open, and saves nothing", async () => {
    const { tableApply } = show();
    await screen.findByShadowText("Popper");
    fireEvent.click(screen.getByShadowRole("button", { name: /Célula da coluna Ano: 1\.959/ }));
    const field = screen.getByShadowRole("textbox", { name: "Célula da coluna Ano" });
    fireEvent.change(field, { target: { value: "mil" } });
    fireEvent.keyDown(field, { key: "Enter" });
    expect(await screen.findByShadowText("“mil” não cabe numa coluna do tipo Número.")).toBeTruthy();
    expect(screen.getByShadowRole("textbox", { name: "Célula da coluna Ano" })).toBeTruthy();
    expect(tableApply).not.toHaveBeenCalled();
  });

  it("goes on to the next cell with Tab, never to the row's delete button", async () => {
    const { tableApply } = show();
    await typeKarlPopper();
    fireEvent.keyDown(screen.getByShadowRole("textbox", { name: "Célula da coluna Autor" }), { key: "Tab" });
    const year = screen.getByShadowRole("textbox", { name: "Célula da coluna Ano" });
    // The field shows the number as typing it would write it.
    expect((year as HTMLInputElement).value).toBe("1959");
    fireEvent.change(year, { target: { value: "1.500" } });
    fireEvent.keyDown(year, { key: "Tab" });
    // The check box is ticked, not typed in: it takes the focus.
    const [box] = screen.getAllByShadowRole("checkbox");
    expect(document.activeElement).toBe(box);
    await waitFor(() => expect(tableApply).toHaveBeenCalledTimes(2));
    expect(tableApply.mock.calls.map((c) => c[1])).toEqual([
      [{ op: "setCell", row: "r1", col: "a", value: "Karl Popper" }],
      [{ op: "setCell", row: "r1", col: "y", value: 1500 }],
    ]);
  });

  it("goes from the end of a row to the next one, back with Shift+Tab, and rests on the last cell", async () => {
    const two = { ...TABLE, columns: TABLE.columns.slice(0, 2) };
    const { tableApply } = show({}, false, two);
    fireEvent.click(await screen.findByShadowRole("button", { name: /Célula da coluna Ano: 1\.959/ }));
    fireEvent.keyDown(screen.getByShadowRole("textbox", { name: "Célula da coluna Ano" }), { key: "Tab" });
    const author = screen.getByShadowRole("textbox", { name: "Célula da coluna Autor" }) as HTMLInputElement;
    expect(author.value).toBe("Kuhn");
    fireEvent.keyDown(author, { key: "Tab", shiftKey: true });
    const back = screen.getByShadowRole("textbox", { name: "Célula da coluna Ano" }) as HTMLInputElement;
    expect(back.value).toBe("1959");
    fireEvent.keyDown(back, { key: "Escape" });
    fireEvent.click(screen.getByShadowRole("button", { name: /Célula da coluna Ano: 1\.962/ }));
    fireEvent.keyDown(screen.getByShadowRole("textbox", { name: "Célula da coluna Ano" }), { key: "Tab" });
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Célula da coluna Ano: 1.962");
    expect(tableApply).not.toHaveBeenCalled();
  });

  it("reads a number in the language its field was opened in, if the language changes meanwhile", async () => {
    const { tableApply } = show({}, false, { ...TABLE, rows: [{ id: "r1", cells: { a: "Popper", y: 1.234 } }] });
    fireEvent.click(await screen.findByShadowRole("button", { name: /Célula da coluna Ano: 1,234/ }));
    const field = screen.getByShadowRole("textbox", { name: "Célula da coluna Ano" }) as HTMLInputElement;
    expect(field.value).toBe("1,234");
    // The saved language is read as the app starts, and may arrive late.
    act(() => setLocale("en"));
    try {
      fireEvent.blur(field);
      expect(await screen.findByShadowText("1.234")).toBeTruthy();
      expect(tableApply).not.toHaveBeenCalled();
    } finally {
      act(() => setLocale("pt-BR"));
    }
  });

  it("leaves Tab to a date's own field, where it goes from the day to the month", async () => {
    const [author, year] = TABLE.columns;
    const { tableApply } = show({}, false, { ...TABLE, columns: [{ ...year, type: "date" }, author], rows: [{ id: "r1", cells: {} }] });
    fireEvent.click(await screen.findByShadowRole("button", { name: /Célula da coluna Ano/ }));
    const field = screen.getByShadowLabelText("Célula da coluna Ano");
    expect(field.getAttribute("type")).toBe("date");
    // Not taken over: a date half typed would be dropped on the way out.
    expect(fireEvent.keyDown(field, { key: "Tab" })).toBe(true);
    expect(field.isConnected).toBe(true);
    expect(tableApply).not.toHaveBeenCalled();
  });

  it("asks twice before removing a row with something in it, and not for an empty one", async () => {
    const { tableApply } = show({}, false, { ...TABLE, rows: [...TABLE.rows, { id: "r3", cells: {} }] });
    await screen.findByShadowText("Popper");
    const remove = () => screen.getAllByShadowRole("button", { name: "Excluir linha" });
    fireEvent.click(remove()[0]);
    expect(tableApply).not.toHaveBeenCalled();
    // Leaving the button takes the question back.
    const asks = () => screen.queryByShadowText("Clique de novo para excluir a linha");
    expect(asks()?.getAttribute("role")).toBe("status");
    fireEvent.blur(asks()?.previousElementSibling as Element);
    expect(asks()).toBeNull();
    fireEvent.click(remove()[2]);
    await waitFor(() => expect(tableApply).toHaveBeenCalledWith("t1", [{ op: "removeRow", id: "r3" }]));
    fireEvent.click(remove()[0]);
    expect(asks()).toBeTruthy();
    fireEvent.click(remove()[0]);
    await waitFor(() => expect(tableApply).toHaveBeenCalledWith("t1", [{ op: "removeRow", id: "r1" }]));
  });

  it("ticks a box at once", async () => {
    const { tableApply } = show();
    await screen.findByShadowText("Popper");
    const boxes = screen.getAllByShadowRole("checkbox", { name: "Célula da coluna Lido" });
    fireEvent.click(boxes[0]);
    await waitFor(() => expect(tableApply).toHaveBeenCalledWith("t1", [{ op: "setCell", row: "r1", col: "k", value: true }]));
  });

  it("sorts and filters what is shown without saving anything", async () => {
    const { tableApply } = show();
    await screen.findByShadowText("Popper");
    expect(authors()).toEqual(["Popper", "Kuhn"]);
    fireEvent.click(screen.getByShadowRole("button", { name: "Opções da coluna Autor" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ordenar crescente" }));
    expect(authors()).toEqual(["Kuhn", "Popper"]);
    fireEvent.change(screen.getByShadowRole("searchbox", { name: "Filtrar linhas" }), { target: { value: "pop" } });
    expect(authors()).toEqual(["Popper"]);
    fireEvent.change(screen.getByShadowRole("searchbox", { name: "Filtrar linhas" }), { target: { value: "zzz" } });
    expect(screen.getByShadowText("Nenhuma linha com esse texto.")).toBeTruthy();
    expect(tableApply).not.toHaveBeenCalled();
  });

  it("adds a row after the last one and a column after the last one", async () => {
    const { tableApply } = show();
    await screen.findByShadowText("Popper");
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar linha" }));
    await waitFor(() => expect(tableApply).toHaveBeenCalledTimes(1));
    const [row] = tableApply.mock.calls[0][1];
    expect(row).toMatchObject({ op: "addRow", after: "r2" });
    fireEvent.click(screen.getAllByShadowRole("button", { name: "Adicionar coluna" })[0]);
    await waitFor(() => expect(tableApply).toHaveBeenCalledTimes(2));
    expect(tableApply.mock.calls[1][1][0]).toMatchObject({ op: "addColumn", name: "Coluna", type: "text", after: "k" });
  });

  it("keeps the old title when Escape is pressed", async () => {
    const { tableApply } = show();
    await screen.findByShadowText("Popper");
    const title = screen.getByShadowRole("textbox", { name: "Título da tabela" });
    fireEvent.focus(title);
    fireEvent.change(title, { target: { value: "Rascunho" } });
    fireEvent.keyDown(title, { key: "Escape" });
    fireEvent.blur(title);
    expect((title as HTMLInputElement).value).toBe("Leituras");
    expect(tableApply).not.toHaveBeenCalled();
  });

  it("saves only the column name the person typed", async () => {
    const { tableApply } = show();
    await screen.findByShadowText("Popper");
    fireEvent.click(screen.getByShadowRole("button", { name: "Opções da coluna Autor" }));
    const name = await screen.findByShadowRole("textbox", { name: "Nome da coluna" });
    fireEvent.change(name, { target: { value: "Autora" } });
    fireEvent.keyDown(name, { key: "Escape" });
    await waitFor(() =>
      expect(tableApply).toHaveBeenCalledWith("t1", [{ op: "setColumn", id: "a", name: "Autora" }]),
    );
  });

  it("brings a newly added row into sight at the end of a long table", async () => {
    // 250 rows: only the first 200 are drawn until the new row widens the page.
    const long: TableView = {
      ...TABLE,
      rows: Array.from({ length: 250 }, (_, i) => ({ id: `r${i + 1}`, cells: { a: `Autor ${i + 1}` } })),
    };
    const scroll = vi.fn();
    const before = HTMLElement.prototype.scrollIntoView;
    HTMLElement.prototype.scrollIntoView = scroll;
    try {
      const { tableApply } = show({}, false, long);
      await screen.findByShadowText("Autor 1");
      expect(screen.queryByShadowText("Autor 250")).toBeNull();
      fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar linha" }));
      await waitFor(() => expect(scroll).toHaveBeenCalledWith({ block: "nearest" }));
      const [added] = tableApply.mock.calls[0][1];
      expect(added).toMatchObject({ op: "addRow", after: "r250" });
      const row = scroll.mock.contexts[0] as HTMLElement;
      expect(row.tagName).toBe("TR");
      expect(row.dataset.row).toBe((added as { id: string }).id);
      expect(screen.getByShadowText("Autor 250")).toBeTruthy();
    } finally {
      HTMLElement.prototype.scrollIntoView = before;
    }
  });

  /** Opens the menu of column `name`, lets another device's change land, closes the
   * menu with Escape without typing, and checks that nothing was saved. */
  async function remoteChangeWithMenuOpen(table: TableView, changed: TableView, name: string, landed: () => Promise<unknown>) {
    const tableRead = vi.fn().mockResolvedValueOnce(table).mockResolvedValue(changed);
    const tableApply = vi.fn((_id: string, _ops: TableOp[]) => Promise.resolve(summary));
    const api = fakeApi({ tableRead, tableApply });
    const onSummary = vi.fn();
    const view = (remoteVersion: number) => (
      <ApiContext.Provider value={api}>
        <TableEditor noteId="t1" onSummary={onSummary} readOnly={false} remoteVersion={remoteVersion} />
      </ApiContext.Provider>
    );
    const { rerender } = render(view(0));
    fireEvent.click(await screen.findByShadowRole("button", { name: `Opções da coluna ${name}` }));
    const field = await screen.findByShadowRole("textbox", { name: "Nome da coluna" });
    // The other device's change arrives while the menu is still open.
    rerender(view(1));
    await landed();
    fireEvent.keyDown(field, { key: "Escape" });
    await waitFor(() => expect(screen.queryByShadowRole("textbox", { name: "Nome da coluna" })).toBeNull());
    expect(tableApply).not.toHaveBeenCalled();
  }

  it("saves nothing when another device renames a column while its menu is open", async () => {
    const renamed: TableView = {
      ...TABLE,
      columns: TABLE.columns.map((c) => (c.id === "a" ? { ...c, name: "Autor(a)" } : c)),
    };
    await remoteChangeWithMenuOpen(TABLE, renamed, "Autor", () =>
      screen.findByShadowRole("button", { name: "Opções da coluna Autor(a)" }),
    );
  });

  it("saves nothing when another device changes a select's options while its menu is open", async () => {
    const phase = (options: string[]): TableView => ({
      ...TABLE,
      columns: [...TABLE.columns, { id: "s", name: "Fase", type: "select", options }],
    });
    await remoteChangeWithMenuOpen(phase(["lida", "a ler"]), phase(["lida", "a ler", "citada"]), "Fase", () =>
      waitFor(() => expect(screen.getByShadowRole("textbox", { name: "Opções (uma por linha)" })).toHaveProperty(
        "value",
        "lida\na ler\ncitada",
      )),
    );
  });

  it("asks twice before removing a column for good", async () => {
    const { tableApply } = show();
    await screen.findByShadowText("Popper");
    fireEvent.click(screen.getByShadowRole("button", { name: "Opções da coluna Ano" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Excluir coluna" }));
    expect(tableApply).not.toHaveBeenCalled();
    fireEvent.click(screen.getByShadowRole("button", { name: "Excluir de vez, com as células" }));
    await waitFor(() => expect(tableApply).toHaveBeenCalledWith("t1", [{ op: "removeColumn", id: "y" }]));
    expect(screen.queryByShadowText("1.962")).toBeNull();
  });

  it("brings the table back as the vault has it when a save fails", async () => {
    const tableRead = vi.fn(() => Promise.resolve(TABLE));
    const tableApply = vi.fn(() => Promise.reject(new Error("recusado")));
    show({ tableRead, tableApply });
    await screen.findByShadowText("Popper");
    fireEvent.click(screen.getAllByShadowRole("button", { name: "Excluir linha" })[0]);
    fireEvent.click(screen.getAllByShadowRole("button", { name: "Excluir linha" })[0]);
    await waitFor(() => expect(tableRead).toHaveBeenCalledTimes(2));
    expect(await screen.findByShadowText("Popper")).toBeTruthy();
    expect(screen.getByShadowText(/recusado/)).toBeTruthy();
  });

  it("shows a table shared to read without anything to change it", async () => {
    show({}, true);
    expect(await screen.findByShadowText("Popper")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Adicionar linha" })).toBeNull();
    expect(screen.queryByShadowRole("button", { name: /^Célula da coluna/ })).toBeNull();
    expect(screen.getAllByShadowRole("checkbox", { name: "Célula da coluna Lido" })[1]).toHaveProperty("disabled", true);
  });

  it("starts an empty table from its first column", async () => {
    const { tableApply } = show({}, false, { title: "", columns: [], rows: [] });
    expect(await screen.findByShadowText("Tabela vazia. Adicione uma coluna para começar.")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar coluna" }));
    await waitFor(() => expect(tableApply).toHaveBeenCalledTimes(1));
    expect(tableApply.mock.calls[0][1][0]).toMatchObject({ op: "addColumn", name: "Coluna" });
  });
});
