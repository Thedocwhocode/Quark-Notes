import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { TasksView } from "./TasksView";
import { todayIso } from "../lib/tasks";
import { fakeApi } from "../test/app";
import { drag, task } from "../test/tasks";
import { pickSelect } from "../test/select";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { NoteSummary, QuickTask, Task, TaskList } from "../lib/types";

/** What the planner would read from a line, with nothing but the title. */
const quick = (title: string, more: Partial<QuickTask> = {}): QuickTask => ({
  title,
  project: null,
  labels: [],
  priority: "p4",
  due: null,
  at: null,
  repeat: null,
  estimate_min: null,
  issues: [],
  ...more,
});

/** Shows the tab over a list that the given calls can change. */
function show(start: TaskList, extra: Partial<Api> = {}, onOpenNote?: (id: string) => void) {
  let list = start;
  const api = fakeApi({
    tasksList: vi.fn(() => Promise.resolve(list)),
    tasksParse: vi.fn((line: string) => Promise.resolve(quick(line))),
    ...extra,
  });
  const view = render(
    <ApiContext.Provider value={api}>
      <TasksView version={0} onOpenNote={onOpenNote} />
    </ApiContext.Provider>,
  );
  const rerender = (version: number) =>
    view.rerender(
      <ApiContext.Provider value={api}>
        <TasksView version={version} onOpenNote={onOpenNote} />
      </ApiContext.Provider>,
    );
  return { api, set: (l: TaskList) => (list = l), rerender };
}

/** The planned hours every fixture list carries. */
const DAY = { start: "09:00", end: "17:00" };
const empty: TaskList = { tasks: [], projects: [], focus_min: {}, day: DAY };


describe("tasks tab", () => {
  it("shows what the quick entry understood and adds the task to the inbox", async () => {
    const tasksParse = vi.fn(() =>
      Promise.resolve(quick("Ler o artigo", { project: "Tese", labels: ["leitura"], priority: "p2" })),
    );
    const tasksAdd = vi.fn(() => Promise.resolve(task("a", { title: "Ler o artigo" })));
    const { set } = show(empty, { tasksParse, tasksAdd });
    await screen.findByShadowText("Nada na entrada. Escreva uma tarefa acima.");
    fireEvent.input(screen.getByShadowLabelText("Nova tarefa"), { target: { value: "Ler o artigo #Tese @leitura p2" } });
    const preview = await screen.findByLabelText("O que foi entendido");
    expect(within(preview).getByShadowText("#Tese")).toBeTruthy();
    expect(within(preview).getByShadowText("@leitura")).toBeTruthy();
    expect(within(preview).getByShadowText("P2")).toBeTruthy();
    set({ tasks: [task("a", { title: "Ler o artigo" })], projects: [], focus_min: {}, day: DAY });
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar" }));
    await waitFor(() =>
      expect(tasksAdd).toHaveBeenCalledWith("Ler o artigo #Tese @leitura p2", todayIso(), "pt-BR", { project: null }),
    );
    expect(await screen.findByShadowText("Ler o artigo")).toBeTruthy();
  });

  it("says where a task went when it is not the list on screen, with a way there", async () => {
    const tasksAdd = vi
      .fn<Api["tasksAdd"]>()
      .mockResolvedValueOnce(task("a", { title: "Ler", project: "Estudos" }))
      .mockResolvedValueOnce(task("b", { title: "Comprar pão" }));
    show(empty, { tasksAdd });
    const add = async (line: string) => {
      fireEvent.input(await screen.findByShadowLabelText("Nova tarefa"), { target: { value: line } });
      fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar" }));
    };
    await add("Ler #Estudos");
    expect(await screen.findByShadowText("Guardada em “Estudos”.")).toBeTruthy();
    // One that stays on this list has nothing to say.
    await add("Comprar pão");
    await waitFor(() => expect(screen.queryByShadowText("Guardada em “Estudos”.")).toBeNull());
    tasksAdd.mockResolvedValueOnce(task("c", { title: "Rever", project: "Estudos" }));
    await add("Rever #Estudos");
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir projeto" }));
    expect(await screen.findByShadowRole("heading", { name: "Estudos" })).toBeTruthy();
    expect(screen.queryByShadowText("Guardada em “Estudos”.")).toBeNull();
  });

  it("says nothing of a task that went to the project opened while it was saved", async () => {
    let kept: (t: Task) => void = () => {};
    const tasksAdd = vi.fn(() => new Promise<Task>((r) => (kept = r)));
    show({ ...empty, projects: [{ path: "Estudos", board: false, columns: [] }] }, { tasksAdd });
    fireEvent.input(await screen.findByShadowLabelText("Nova tarefa"), { target: { value: "Ler #Estudos" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar" }));
    fireEvent.click(await screen.findByShadowText("Estudos"));
    expect(await screen.findByShadowRole("heading", { name: "Estudos" })).toBeTruthy();
    await act(async () => kept(task("a", { title: "Ler", project: "Estudos" })));
    await waitFor(() => expect((screen.getByShadowLabelText("Nova tarefa") as HTMLInputElement).value).toBe(""));
    expect(screen.queryByShadowText("Guardada em “Estudos”.")).toBeNull();
  });

  it("says where a task typed in a board column went too", async () => {
    const tasksAdd = vi.fn(() => Promise.resolve(task("a", { title: "Ler", project: "Estudos" })));
    show({ ...empty, projects: [{ path: "Tese", board: true, columns: [] }] }, { tasksAdd });
    fireEvent.click(await screen.findByShadowText("Tese"));
    const first = await screen.findByRole("region", { name: "A fazer" });
    fireEvent.input(within(first).getByShadowLabelText("Nova tarefa"), { target: { value: "Ler #Estudos" } });
    fireEvent.click(within(first).getByShadowRole("button", { name: "Adicionar" }));
    expect(await within(first).findByShadowText("Guardada em “Estudos”.")).toBeTruthy();
    fireEvent.click(within(first).getByShadowRole("button", { name: "Abrir projeto" }));
    expect(await screen.findByShadowRole("heading", { name: "Estudos" })).toBeTruthy();
  });

  it("keeps the line and shows the warning when the planner finds no title", async () => {
    const tasksParse = vi.fn(() => Promise.resolve(quick("", { issues: [{ kind: "no_title" }] })));
    const tasksAdd = vi.fn();
    show(empty, { tasksParse, tasksAdd });
    const field = await screen.findByShadowLabelText("Nova tarefa");
    fireEvent.input(field, { target: { value: "amanhã p1" } });
    expect(await screen.findByShadowText("Falta o título da tarefa.")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar" }));
    expect(tasksAdd).not.toHaveBeenCalled();
  });

  it("shows a failed save and keeps what was typed", async () => {
    const tasksAdd = vi.fn().mockRejectedValue("o cofre está trancado");
    show(empty, { tasksAdd });
    const field = await screen.findByShadowLabelText("Nova tarefa");
    fireEvent.input(field, { target: { value: "Revisar" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar" }));
    expect(await screen.findByShadowText(/trancado/)).toBeTruthy();
    expect((screen.getByShadowLabelText("Nova tarefa") as HTMLInputElement).value).toBe("Revisar");
  });

  it("completes, steps down, sends to the trash and shows subtask progress", async () => {
    const tasks = [task("m", { title: "Capítulo" }), task("x", { title: "Figuras", parent: "m", done_on: "2026-12-06" }), task("b", { title: "Outra" })];
    const tasksComplete = vi.fn(() => Promise.resolve({ kind: "done" as const }));
    const tasksMove = vi.fn(() => Promise.resolve(tasks[0]));
    const tasksTrash = vi.fn(() => Promise.resolve());
    show({ tasks, projects: [], focus_min: {}, day: DAY }, { tasksComplete, tasksMove, tasksTrash });
    expect(await screen.findByShadowText("1 de 1")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("checkbox", { name: "Concluir \"Capítulo\"" }));
    await waitFor(() => expect(tasksComplete).toHaveBeenCalledWith("m", todayIso()));
    fireEvent.click(screen.getByShadowRole("button", { name: "Descer \"Capítulo\"" }));
    await waitFor(() => expect(tasksMove).toHaveBeenCalledWith("m", { after: "b", before: null }));
    // The first one cannot go up.
    expect(screen.getByShadowRole("button", { name: "Subir \"Capítulo\"" }).hasAttribute("disabled")).toBe(true);
    fireEvent.click(screen.getByShadowRole("button", { name: "Mandar \"Outra\" para a lixeira" }));
    await waitFor(() => expect(tasksTrash).toHaveBeenCalledWith("b", todayIso()));
  });

  it("edits a task and sends only a time that has a day", async () => {
    const t = task("a", { title: "Ler", at: "09:00" });
    const tasksUpdate = vi.fn((_shown: Task, x: Task) => Promise.resolve(x));
    show({ tasks: [t], projects: [], focus_min: {}, day: DAY }, { tasksUpdate });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ler" }));
    const form = await screen.findByRole("form", { name: "Editar \"Ler\"" });
    fireEvent.input(within(form).getByShadowLabelText("Título"), { target: { value: "Ler o capítulo" } });
    fireEvent.input(within(form).getByShadowLabelText("Etiquetas (separadas por vírgula)"), { target: { value: "leitura, tese ," } });
    fireEvent.click(within(form).getByShadowRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(tasksUpdate).toHaveBeenCalledWith(t, expect.objectContaining({ id: "a", title: "Ler o capítulo", labels: ["leitura", "tese"], at: null })),
    );
  });

  it("keeps the task as the editor opened it as the base of the edit", async () => {
    const t = task("a", { title: "Ler" });
    const tasksUpdate = vi.fn((_shown: Task, x: Task) => Promise.resolve(x));
    const { api, set, rerender } = show({ tasks: [t], projects: [], focus_min: {}, day: DAY }, { tasksUpdate });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ler" }));
    const form = await screen.findByRole("form", { name: "Editar \"Ler\"" });
    // Another device raises the priority while the editor is open.
    set({ tasks: [task("a", { title: "Ler", priority: "p1" })], projects: [], focus_min: {}, day: DAY });
    rerender(1);
    await waitFor(() => expect(api.tasksList).toHaveBeenCalledTimes(2));
    fireEvent.input(within(form).getByShadowLabelText("Título"), { target: { value: "Ler tudo" } });
    fireEvent.click(within(form).getByShadowRole("button", { name: "Salvar" }));
    await waitFor(() => expect(tasksUpdate).toHaveBeenCalledWith(t, expect.objectContaining({ title: "Ler tudo", priority: "p4" })));
  });

  it("sets a reminder fit for the task and shows it with a bell", async () => {
    const t = task("a", { title: "Banca", due: "2026-12-20", at: "14:00" });
    const tasksUpdate = vi.fn((_shown: Task, x: Task) => Promise.resolve(x));
    show({ tasks: [t], projects: [], focus_min: {}, day: DAY }, { tasksUpdate });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Banca" }));
    const form = await screen.findByRole("form", { name: "Editar \"Banca\"" });
    // A task with a time is offered minutes before it.
    await waitFor(() => expect(form.querySelectorAll('md-outlined-select[aria-label="Lembrete"] md-select-option')).toHaveLength(8));
    await pickSelect(form, "b15", 'md-outlined-select[aria-label="Lembrete"]');
    fireEvent.click(within(form).getByShadowRole("button", { name: "Salvar" }));
    await waitFor(() => expect(tasksUpdate).toHaveBeenCalledWith(t, expect.objectContaining({ remind: { before: 15 } })));
  });

  it("offers a day reminder at a time for a task with only a day, and warns when it cannot fire", async () => {
    const t = task("a", { title: "Prova", due: "2026-12-20" });
    const tasksUpdate = vi.fn((_shown: Task, x: Task) => Promise.resolve(x));
    show({ tasks: [t], projects: [], focus_min: {}, day: DAY }, { tasksUpdate });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Prova" }));
    const form = await screen.findByRole("form", { name: "Editar \"Prova\"" });
    await waitFor(() => expect(form.querySelectorAll('md-outlined-select[aria-label="Lembrete"] md-select-option')).toHaveLength(5));
    await pickSelect(form, "d1", 'md-outlined-select[aria-label="Lembrete"]');
    // A cleared time is not saved as some other time: the editor waits for one.
    fireEvent.input(await within(form).findByLabelText("Hora do lembrete"), { target: { value: "" } });
    expect(await within(form).findByShadowText("Escolha a hora do lembrete.")).toBeTruthy();
    await waitFor(() => expect((within(form).getByShadowRole("button", { name: "Salvar" }).getRootNode() as ShadowRoot).host).toHaveProperty("disabled", true));
    // An empty field says so, since a webview may draw the time now in it.
    const empty = (label: string) => within(form).getByLabelText(label).parentElement?.getAttribute("data-empty");
    expect(empty("Hora do lembrete")).toBe("Sem hora");
    expect(empty("Data")).toBeNull();
    fireEvent.input(within(form).getByLabelText("Hora do lembrete"), { target: { value: "07:30" } });
    expect(empty("Hora do lembrete")).toBeNull();
    // Clearing the day leaves the reminder nothing to count from.
    fireEvent.input(within(form).getByLabelText("Data"), { target: { value: "" } });
    expect(empty("Data")).toBe("Sem data");
    expect(await within(form).findByShadowText("O lembrete só vale com uma data.")).toBeTruthy();
    fireEvent.input(within(form).getByLabelText("Data"), { target: { value: "2026-12-20" } });
    fireEvent.click(within(form).getByShadowRole("button", { name: "Salvar" }));
    await waitFor(() => expect(tasksUpdate).toHaveBeenCalledWith(t, expect.objectContaining({ remind: { at: "07:30", days: 1 } })));
  });

  it("keeps a reminder set elsewhere and sends it unchanged", async () => {
    const remind = { before: 45 };
    const t = task("a", { title: "Ler", due: "2026-12-20", remind });
    const tasksUpdate = vi.fn((_shown: Task, x: Task) => Promise.resolve(x));
    show({ tasks: [t], projects: [], focus_min: {}, day: DAY }, { tasksUpdate });
    // Minutes before a time the task lacks: no bell, since it cannot fire.
    await screen.findByShadowRole("button", { name: "Ler" });
    expect(screen.queryByShadowLabelText("Lembrete: 45 minutos antes")).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Ler" }));
    const form = await screen.findByRole("form", { name: "Editar \"Ler\"" });
    expect(await within(form).findByShadowText("Este lembrete conta a partir da hora da tarefa: escolha uma hora para ele valer.")).toBeTruthy();
    fireEvent.input(within(form).getByShadowLabelText("Título"), { target: { value: "Ler mais" } });
    fireEvent.click(within(form).getByShadowRole("button", { name: "Salvar" }));
    await waitFor(() => expect(tasksUpdate).toHaveBeenCalledWith(t, expect.objectContaining({ title: "Ler mais" })));
    expect(tasksUpdate.mock.calls[0][1].remind).toBe(remind);
  });

  it("shows a reminder that can fire as a bell chip and opens the notice choices", async () => {
    const noticesPrefs = vi.fn(() => Promise.resolve({ on: true, private: false }));
    show({ tasks: [task("a", { title: "Banca", due: "2026-12-20", at: "14:00", remind: { before: 120 } }), task("b", { title: "Prova", due: "2026-12-21", remind: { at: "09:00", days: 1 } })], projects: [], focus_min: {}, day: DAY }, { noticesPrefs });
    expect(await screen.findByShadowText("2 horas antes")).toBeTruthy();
    expect(screen.getByShadowText("1 dia antes, às 09:00")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Avisos do sistema" }));
    expect(await screen.findByShadowRole("switch", { name: "Mostrar avisos do sistema" })).toBeTruthy();
  });

  it("restores and deletes for good from the trash", async () => {
    const tasks = [task("old", { title: "Velha", trashed_on: todayIso() })];
    const tasksRestore = vi.fn(() => Promise.resolve());
    const tasksPurge = vi.fn(() => Promise.resolve());
    show({ tasks, projects: [], focus_min: {}, day: DAY }, { tasksRestore, tasksPurge });
    fireEvent.click(await screen.findByShadowText("Lixeira"));
    expect(await screen.findByShadowText("30 dias até apagar")).toBeTruthy();
    // No quick entry in the trash.
    expect(screen.queryByShadowLabelText("Nova tarefa")).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Restaurar" }));
    await waitFor(() => expect(tasksRestore).toHaveBeenCalledWith("old"));
    fireEvent.click(screen.getByShadowRole("button", { name: "Apagar de vez" }));
    await waitFor(() => expect(tasksPurge).toHaveBeenCalledWith("old"));
  });

  it("adds once on a double click and keeps what was typed after pressing Add", async () => {
    let finish: (t: Task) => void = () => undefined;
    const tasksAdd = vi.fn(() => new Promise<Task>((resolve) => (finish = resolve)));
    show(empty, { tasksAdd });
    const field = await screen.findByShadowLabelText("Nova tarefa");
    fireEvent.input(field, { target: { value: "Primeira" } });
    const button = screen.getByShadowRole("button", { name: "Adicionar" });
    fireEvent.click(button);
    fireEvent.click(button);
    fireEvent.input(field, { target: { value: "Segunda" } });
    finish(task("a", { title: "Primeira" }));
    await waitFor(() => expect(tasksAdd).toHaveBeenCalledTimes(1));
    await waitFor(() => expect((screen.getByShadowLabelText("Nova tarefa") as HTMLInputElement).value).toBe("Segunda"));
  });

  it("does not let the preview of an older line stop a save", async () => {
    const tasksParse = vi.fn((line: string) =>
      Promise.resolve(line.startsWith("#") ? quick("", { issues: [{ kind: "no_title" }] }) : quick(line)),
    );
    const tasksAdd = vi.fn(() => Promise.resolve(task("a", { title: "Ler" })));
    show(empty, { tasksParse, tasksAdd });
    const field = await screen.findByShadowLabelText("Nova tarefa");
    fireEvent.input(field, { target: { value: "#Tese" } });
    expect(await screen.findByShadowText("Falta o título da tarefa.")).toBeTruthy();
    // Saved before the new line's preview comes back.
    fireEvent.input(field, { target: { value: "Ler #Tese" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar" }));
    await waitFor(() => expect(tasksAdd).toHaveBeenCalledWith("Ler #Tese", todayIso(), "pt-BR", { project: null }));
  });

  it("shows subtasks on a board card and adds one there", async () => {
    const list: TaskList = {
      tasks: [task("m", { title: "Capítulo", project: "Tese" }), task("k", { title: "Figuras", project: "Tese", parent: "m" })],
      projects: [{ path: "Tese", board: true, columns: [] }],
      focus_min: {},
      day: DAY,
    };
    const tasksAdd = vi.fn(() => Promise.resolve(task("n", { title: "Tabelas", parent: "m" })));
    show(list, { tasksAdd });
    fireEvent.click(await screen.findByShadowText("Tese"));
    const first = await screen.findByRole("region", { name: "A fazer" });
    expect(within(first).getByShadowText("Figuras")).toBeTruthy();
    fireEvent.click(within(first).getByShadowRole("button", { name: "Adicionar subtarefa a \"Capítulo\"" }));
    fireEvent.input(await within(first).findByShadowLabelText("Nova subtarefa"), { target: { value: "Tabelas" } });
    fireEvent.click(within(first).getAllByShadowRole("button", { name: "Adicionar" })[0]);
    await waitFor(() => expect(tasksAdd).toHaveBeenCalledWith("Tabelas", todayIso(), "pt-BR", { parent: "m" }));
  });

  it("shows a project as a board with its columns and adds one", async () => {
    const list: TaskList = {
      tasks: [task("a", { title: "Ler", project: "Tese" }), task("b", { title: "Fichar", project: "Tese", column: "Lendo" })],
      projects: [{ path: "Tese", board: true, columns: ["Lendo"] }],
      focus_min: {},
      day: DAY,
    };
    const tasksSetColumns = vi.fn(() => Promise.resolve());
    show(list, { tasksSetColumns });
    fireEvent.click(await screen.findByShadowText("Tese"));
    const first = await screen.findByRole("region", { name: "A fazer" });
    expect(within(first).getByShadowText("Ler")).toBeTruthy();
    expect(within(screen.getByRole("region", { name: "Lendo" })).getByShadowText("Fichar")).toBeTruthy();
    expect(screen.getByRole("region", { name: "Feitas" })).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Nova coluna" }));
    fireEvent.input(await screen.findByShadowLabelText("Nome da coluna"), { target: { value: "Revisando" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Criar" }));
    await waitFor(() => expect(tasksSetColumns).toHaveBeenCalledWith("Tese", ["Lendo", "Revisando"]));
  });

  it("drags a subtask among its siblings without the parent taking the drag", async () => {
    const tasks = [task("m", { title: "Mãe" }), task("c1", { title: "Primeira", parent: "m" }), task("c2", { title: "Segunda", parent: "m" })];
    const tasksMove = vi.fn(() => Promise.resolve(tasks[2]));
    show({ tasks, projects: [], focus_min: {}, day: DAY }, { tasksMove });
    const row = (title: string) => (screen.getByShadowText(title).closest("li") as HTMLElement);
    await screen.findByShadowText("Segunda");
    const dataTransfer = drag();
    fireEvent.dragStart(row("Segunda"), { dataTransfer });
    fireEvent.dragOver(row("Primeira"), { dataTransfer });
    fireEvent.drop(row("Primeira"), { dataTransfer });
    await waitFor(() => expect(tasksMove).toHaveBeenCalledTimes(1));
    expect(tasksMove).toHaveBeenCalledWith("c2", { after: null, before: "c1" });
  });

  it("moves a card to another board column, before the card it lands on", async () => {
    const list: TaskList = {
      tasks: [task("a", { title: "Ler", project: "P" }), task("b", { title: "Fichar", project: "P", column: "Lendo" })],
      projects: [{ path: "P", board: true, columns: ["Lendo"] }],
      focus_min: {},
      day: DAY,
    };
    const tasksMove = vi.fn(() => Promise.resolve(list.tasks[0]));
    const tasksComplete = vi.fn(() => Promise.resolve({ kind: "done" as const }));
    show(list, { tasksMove, tasksComplete });
    fireEvent.click(await screen.findByShadowText("P"));
    const card = (await screen.findByShadowText("Ler")).closest("[draggable]") as HTMLElement;
    const target = screen.getByShadowText("Fichar").closest("[draggable]") as HTMLElement;
    const dataTransfer = drag();
    fireEvent.dragStart(card, { dataTransfer });
    fireEvent.drop(target, { dataTransfer });
    await waitFor(() =>
      expect(tasksMove).toHaveBeenCalledWith("a", { after: null, before: "b", set_column: true, column: "Lendo" }),
    );
    fireEvent.dragStart(card, { dataTransfer });
    fireEvent.drop(screen.getByRole("region", { name: "Feitas" }), { dataTransfer });
    await waitFor(() => expect(tasksComplete).toHaveBeenCalledWith("a", todayIso()));
  });

  it("drops a task on the strip after the list to send it to the end", async () => {
    const tasks = [task("a", { title: "Primeira" }), task("b", { title: "Segunda" })];
    const tasksMove = vi.fn(() => Promise.resolve(tasks[0]));
    show({ tasks, projects: [], focus_min: {}, day: DAY }, { tasksMove });
    const first = (await screen.findByShadowText("Primeira")).closest("li") as HTMLElement;
    const strip = document.querySelector("[data-end-drop]") as HTMLElement;
    const dataTransfer = drag();
    fireEvent.dragStart(first, { dataTransfer });
    fireEvent.drop(strip, { dataTransfer });
    await waitFor(() => expect(tasksMove).toHaveBeenCalledWith("a", { after: "b", before: null }));
  });

  it("draws a loop of parents once instead of forever", async () => {
    show({ tasks: [task("x", { title: "Xis", parent: "y" }), task("y", { title: "Ípsilon", parent: "x" })], projects: [], focus_min: {}, day: DAY });
    expect(await screen.findAllByShadowText("Xis")).toHaveLength(1);
    expect(screen.getAllByShadowText("Ípsilon")).toHaveLength(1);
  });

  it("reads the list again when sync brought changes", async () => {
    const { api, set, rerender } = show(empty);
    await screen.findByShadowText("Nada na entrada. Escreva uma tarefa acima.");
    set({ tasks: [task("s", { title: "Vinda do celular" })], projects: [], focus_min: {}, day: DAY });
    rerender(1);
    expect(await screen.findByShadowText("Vinda do celular")).toBeTruthy();
    expect(api.tasksList).toHaveBeenCalledTimes(2);
  });

  it("adds the Pomodoro's focus to the time spent, against the estimate", async () => {
    show({
      tasks: [task("a", { title: "Ler", spent_min: 5, estimate_min: 30 }), task("b", { title: "Escrever" }), task("c", { title: "Revisar", estimate_min: 10 })],
      projects: [],
      focus_min: { b: 25, c: 15 },
      day: DAY,
    });
    expect(await screen.findByShadowText("5 de 30 min")).toBeTruthy();
    expect(screen.getByShadowText("25 minutos gastos")).toBeTruthy();
    // Over the estimate.
    expect(screen.getByShadowText("15 de 10 min")).toBeTruthy();
  });

  it("names a task's linked note, opens it and unlinks it", async () => {
    const t = task("a", { title: "Ler", link: "n1" });
    const gone = task("b", { title: "Outra", link: "n9" });
    const tasksUpdate = vi.fn((_shown: Task, x: Task) => Promise.resolve(x));
    const notes = vi.fn(() => Promise.resolve([{ id: "n1", title: "Capítulo 2" } as NoteSummary]));
    const onOpenNote = vi.fn();
    show({ tasks: [t, gone], projects: [], focus_min: {}, day: DAY }, { tasksUpdate, notes }, onOpenNote);
    // The click lands on the chip's inner button, as a real one does.
    const chip = await screen.findByShadowRole("button", { name: "Capítulo 2" });
    chip.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, composed: true }));
    expect(onOpenNote).toHaveBeenCalledWith("n1");
    expect(notes).toHaveBeenCalledWith(null);
    // A note that is not in the vault is named as such, with nothing to open.
    expect(screen.getByShadowText("Nota fora do cofre")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Ler" }));
    const form = await screen.findByRole("form", { name: "Editar \"Ler\"" });
    fireEvent.click(within(form).getByShadowRole("button", { name: "Desligar" }));
    await waitFor(() => expect(tasksUpdate).toHaveBeenCalledWith(t, { ...t, link: null }));
  });

  it("calls no link missing when the note titles could not be read", async () => {
    const notes = vi.fn(() => Promise.reject(new Error("offline")));
    show({ tasks: [task("a", { title: "Ler", link: "n1" })], projects: [], focus_min: {}, day: DAY }, { notes });
    await screen.findByShadowText("Ler");
    await waitFor(() => expect(notes).toHaveBeenCalled());
    expect(screen.queryByShadowText("Nota fora do cofre")).toBeNull();
  });

  it("does not read the notes while no task is linked", async () => {
    const notes = vi.fn(() => Promise.resolve([] as NoteSummary[]));
    show({ tasks: [task("a", { title: "Ler" })], projects: [], focus_min: {}, day: DAY }, { notes });
    await screen.findByShadowText("Ler");
    expect(notes).not.toHaveBeenCalled();
  });
});
