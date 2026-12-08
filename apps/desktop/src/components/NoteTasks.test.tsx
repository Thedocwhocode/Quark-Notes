import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { NoteTasks } from "./NoteTasks";
import { todayIso } from "../lib/tasks";
import { fakeApi } from "../test/app";
import { task } from "../test/tasks";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { NoteTasksAdded, TaskList } from "../lib/types";

const DAY = { start: "09:00", end: "17:00" };
const listOf = (tasks: TaskList["tasks"]): TaskList => ({ tasks, projects: [], focus_min: {}, day: DAY });

/** Shows the panel for note "n1" over a list the given calls can change. */
function show(start: TaskList, extra: Partial<Api> = {}, text = "- [ ] Ler") {
  let list = start;
  const api = fakeApi({ tasksList: vi.fn(() => Promise.resolve(list)), ...extra });
  // The editor's flush runs the step at once here.
  const flush = vi.fn((then: () => void) => then());
  render(
    <ApiContext.Provider value={api}>
      <NoteTasks noteId="n1" version={0} readText={() => text} flush={flush} />
    </ApiContext.Provider>,
  );
  return { api, flush, set: (l: TaskList) => (list = l) };
}

describe("note tasks panel", () => {
  it("counts only this note's tasks, leaving the trash out", async () => {
    show(
      listOf([
        task("a", { title: "Ler", link: "n1" }),
        task("b", { title: "Feita", link: "n1", done_on: "2026-12-01" }),
        task("c", { title: "Na lixeira", link: "n1", trashed_on: "2026-12-01" }),
        task("d", { title: "De outra nota", link: "n2" }),
      ]),
    );
    expect(await screen.findByShadowText("1 de 2 feitas")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Mostrar as tarefas da nota" }));
    expect(screen.getByShadowText("Ler")).toBeTruthy();
    expect(screen.queryByShadowText("Na lixeira")).toBeNull();
    expect(screen.queryByShadowText("De outra nota")).toBeNull();
  });

  it("makes tasks from the boxes on the screen and says what it did", async () => {
    const made: NoteTasksAdded = { added: [task("x", { title: "Ler", link: "n1" })], skipped: 2, over: 0 };
    const tasksFromNote = vi.fn(() => Promise.resolve(made));
    const { flush, set } = show(listOf([]), { tasksFromNote }, "- [ ] Ler\n- [ ] Já era");
    expect(await screen.findByShadowText("Nenhuma tarefa ligada ainda")).toBeTruthy();
    set(listOf([task("x", { title: "Ler", link: "n1" })]));
    fireEvent.click(screen.getByShadowRole("button", { name: "Criar das caixas" }));
    await waitFor(() => expect(tasksFromNote).toHaveBeenCalledWith("n1", "- [ ] Ler\n- [ ] Já era", todayIso(), "pt-BR"));
    expect(flush).toHaveBeenCalled();
    expect(
      await screen.findByShadowText("1 tarefa criada. 2 caixas puladas: já eram tarefas desta nota, não tinham título próprio ou o título era longo demais."),
    ).toBeTruthy();
    // The new task shows at once: the list opens when something was made.
    expect(await screen.findByShadowText("Ler")).toBeTruthy();
  });

  it("adds a task typed under the note, linked to it, and ticks one done", async () => {
    const tasksAdd = vi.fn(() => Promise.resolve(task("y", { title: "Revisar", link: "n1" })));
    const tasksComplete = vi.fn(() => Promise.resolve({ kind: "done" as const }));
    show(listOf([task("a", { title: "Ler", link: "n1" })]), { tasksAdd, tasksComplete });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as tarefas da nota" }));
    fireEvent.input(await screen.findByShadowLabelText("Nova tarefa desta nota"), { target: { value: "Revisar amanhã" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar" }));
    await waitFor(() => expect(tasksAdd).toHaveBeenCalledWith("Revisar amanhã", todayIso(), "pt-BR", { note: "n1" }));
    fireEvent.click(screen.getByShadowRole("checkbox", { name: "Concluir \"Ler\"" }));
    await waitFor(() => expect(tasksComplete).toHaveBeenCalledWith("a", todayIso()));
  });

  it("sends one new task at a time and keeps what was typed meanwhile", async () => {
    let finish: (t: ReturnType<typeof task>) => void = () => {};
    const tasksAdd = vi.fn(() => new Promise<ReturnType<typeof task>>((done) => (finish = done)));
    show(listOf([]), { tasksAdd });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as tarefas da nota" }));
    const field = await screen.findByShadowLabelText("Nova tarefa desta nota");
    fireEvent.input(field, { target: { value: "Revisar" } });
    const form = document.querySelector("form")!;
    fireEvent.submit(form);
    fireEvent.submit(form);
    await waitFor(() => expect(tasksAdd).toHaveBeenCalledTimes(1));
    // The person goes on typing while the first one is saved.
    fireEvent.input(field, { target: { value: "Enviar" } });
    finish(task("y", { title: "Revisar", link: "n1" }));
    await waitFor(() => expect(screen.getByShadowRole("button", { name: "Adicionar" }).hasAttribute("disabled")).toBe(false));
    expect((field as HTMLInputElement).value).toBe("Enviar");
    expect(tasksAdd).toHaveBeenCalledTimes(1);
  });

  it("shows why the boxes could not become tasks", async () => {
    const tasksFromNote = vi.fn(() => Promise.reject({ code: "invalid_input", vars: { detail: "x" } }));
    show(listOf([]), { tasksFromNote });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Criar das caixas" }));
    await waitFor(() => expect(tasksFromNote).toHaveBeenCalled());
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
  });
});
