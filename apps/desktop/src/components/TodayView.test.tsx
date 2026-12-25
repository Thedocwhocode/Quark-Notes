import { describe, expect, it, vi } from "vitest";
import { createEvent, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { TodayView } from "./TodayView";
import { DRAG_TYPE, todayIso } from "../lib/tasks";
import { addDays } from "../lib/today";
import { fakeApi } from "../test/app";
import { pickSelect } from "../test/select";
import { drag, task } from "../test/tasks";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { Task, TaskList } from "../lib/types";

const DAY = { start: "09:00", end: "17:00" };
const TODAY = todayIso();
/** The grid's scale: pixels per minute, as in the screen. */
const PX = 0.8;

/** Shows the tab over a list; `set` changes what the next read returns. */
function show(start: TaskList, extra: Partial<Api> = {}) {
  let list = start;
  const api = fakeApi({
    tasksList: vi.fn(() => Promise.resolve(list)),
    tasksUpdate: vi.fn((_shown: Task, edited: Task) => Promise.resolve(edited)),
    ...extra,
  });
  /** The tab as sync shows it: `version` changes when sync brought changes. */
  const tab = (version: number) => (
    <ApiContext.Provider value={api}>
      <TodayView version={version} />
    </ApiContext.Provider>
  );
  const view = render(tab(0));
  return { api, view, set: (l: TaskList) => (list = l), synced: () => view.rerender(tab(1)) };
}

const listOf = (...tasks: Task[]): TaskList => ({ tasks, projects: [], focus_min: {}, day: DAY });


/** Types a time in the field with this name and leaves it, which saves it. */
function setTime(name: string, value: string, leave: "blur" | "enter" = "blur") {
  const field = screen.getByLabelText(name) as HTMLInputElement;
  fireEvent.change(field, { target: { value } });
  if (leave === "enter") fireEvent.keyDown(field, { key: "Enter" });
  else fireEvent.blur(field);
  return field;
}


/** Fires an event that carries a pointer height (the test window drops
 * `clientY` from drag and pointer events it does not know). */
function fireAt(el: Element, make: (el: Element, init: object) => Event, clientY: number, init: object = {}) {
  const event = make(el, init);
  Object.defineProperty(event, "clientY", { value: clientY });
  fireEvent(el, event);
}

/** Shows a one-hour block at 09:00 and grabs it at `minute` of the day;
 * `dropAt` lets it go over today's grid at another minute. */
async function grabBlock(minute: number) {
  const a = task("Ler", { due: TODAY, at: "09:00", estimate_min: 60 });
  const { api } = show(listOf(a));
  const block = (await screen.findByShadowText("09:00–10:00")).closest("[draggable]") as HTMLElement;
  const dataTransfer = drag();
  fireAt(block, (el, init) => createEvent.dragStart(el, init), minute * PX, { dataTransfer });
  const [grid] = screen.getAllByShadowRole("group", { name: /^Grade de/ });
  const dropAt = (at: number) => fireAt(grid, (el, init) => createEvent.drop(el, init), at * PX, { dataTransfer });
  return { a, api, dropAt };
}

describe("today tab", () => {
  it("shows the planned hours only once the vault has given them", async () => {
    let answer: (l: TaskList) => void = () => {};
    const tasksList = vi.fn(() => new Promise<TaskList>((ok) => (answer = ok)));
    show(listOf(), { tasksList });
    expect(screen.queryByLabelText("Início do dia planejado")).toBeNull();
    answer({ tasks: [], projects: [], focus_min: {}, day: { start: "06:00", end: "14:00" } });
    expect(((await screen.findByLabelText("Início do dia planejado")) as HTMLInputElement).value).toBe("06:00");
  });

  it("says when the day has nothing open and shows nothing booked", async () => {
    show(listOf());
    expect(await screen.findByShadowText(/Nenhuma tarefa aberta para este dia/)).toBeTruthy();
    expect(screen.getByShadowText("Hoje")).toBeTruthy();
    expect(screen.getByShadowText("Planejado 0min de 8h")).toBeTruthy();
  });

  it("lists late tasks first, marked, and leaves done and binned ones out", async () => {
    show(
      listOf(
        task("Revisar", { due: TODAY }),
        task("Atrasada de ontem", { due: addDays(TODAY, -1) }),
        task("Feita", { due: TODAY, done_on: TODAY }),
        task("Na lixeira", { due: TODAY, trashed_on: TODAY }),
      ),
    );
    const list = await screen.findByShadowRole("region", { name: "Tarefas do dia" });
    await waitFor(() => expect(list.querySelectorAll("li").length).toBe(2));
    const rows = [...list.querySelectorAll("li")].map((li) => li.textContent);
    expect(rows[0]).toContain("Atrasada de ontem");
    expect(rows[0]).toContain("Atrasada");
    expect(rows[1]).toContain("Revisar");
  });

  it("books a time from the keyboard and draws the block with its estimate", async () => {
    const a = task("Escrever", { due: TODAY });
    const { api, set } = show(listOf(a));
    await screen.findByShadowText("Escrever");
    set(listOf({ ...a, at: "10:00", estimate_min: 90 }));
    // 10:07 is kept to its slot, 10:00; Enter saves it as leaving the field does.
    const field = setTime('Hora de "Escrever" na grade', "10:07", "enter");
    expect(field.value).toBe("10:00");
    await waitFor(() => expect(api.tasksUpdate).toHaveBeenCalledWith(a, { ...a, due: TODAY, at: "10:00" }));
    // Leaving the field after Enter writes nothing more.
    fireEvent.blur(field);
    expect(await screen.findByShadowText("10:00–11:30")).toBeTruthy();
    expect(screen.getByShadowText("Planejado 1h30 de 8h")).toBeTruthy();
    expect(api.tasksUpdate).toHaveBeenCalledTimes(1);
  });

  it("clears the time with the empty choice and sets the length from the list", async () => {
    const a = task("Escrever", { due: TODAY, at: "10:00" });
    const { api, view, set } = show(listOf(a));
    await screen.findByShadowText("10:00–10:30");
    const longer = { ...a, estimate_min: 60 };
    set(listOf(longer));
    await pickSelect(view.container, "60", `md-outlined-select[aria-label='Duração de "Escrever"']`);
    await waitFor(() => expect(api.tasksUpdate).toHaveBeenCalledWith(a, longer));
    await screen.findByShadowText("10:00–11:00");
    set(listOf({ ...longer, at: null }));
    // An empty field says so, since a webview may draw the time now in it.
    const empty = () => screen.getByLabelText('Hora de "Escrever" na grade').parentElement?.getAttribute("data-empty");
    expect(empty()).toBeNull();
    setTime('Hora de "Escrever" na grade', "");
    expect(empty()).toBe("Sem hora");
    await waitFor(() => expect(api.tasksUpdate).toHaveBeenCalledWith(longer, { ...longer, at: null }));
    await waitFor(() => expect(screen.queryByShadowText("10:00–11:00")).toBeNull());
    // Leaving the field unchanged writes nothing more.
    const calls = vi.mocked(api.tasksUpdate).mock.calls.length;
    fireEvent.blur(screen.getByLabelText('Hora de "Escrever" na grade'));
    expect(vi.mocked(api.tasksUpdate).mock.calls.length).toBe(calls);
  });

  it("books the slot under the pointer when a task is dropped on the grid", async () => {
    const a = task("Ler", { due: TODAY });
    const { api } = show(listOf(a));
    const row = (await screen.findByShadowText("Ler")).closest("li") as HTMLElement;
    const dataTransfer = drag();
    fireEvent.dragStart(row, { dataTransfer });
    const [grid] = screen.getAllByShadowRole("group", { name: /^Grade de/ });
    // 10:07 lands in the 10:00 slot.
    fireAt(grid, (el, init) => createEvent.drop(el, init), 607 * PX, { dataTransfer });
    await waitFor(() => expect(api.tasksUpdate).toHaveBeenCalledWith(a, { ...a, due: TODAY, at: "10:00" }));
  });

  it("keeps where a block was grabbed when it is moved to another slot", async () => {
    const { a, api, dropAt } = await grabBlock(570);
    // Grabbed 30 minutes into the block, let go at 14:30: it starts at 14:00.
    dropAt(870);
    await waitFor(() => expect(api.tasksUpdate).toHaveBeenCalledWith(a, { ...a, due: TODAY, at: "14:00" }));
  });

  it("writes nothing when a block slips less than half a slot", async () => {
    // Grabbed at 09:07 and let go a few minutes higher: still 09:00, nothing to save.
    const { a, api, dropAt } = await grabBlock(547);
    dropAt(543);
    // Let go lower down, past half a slot: the block moves one slot, not two.
    dropAt(557);
    await waitFor(() => expect(api.tasksUpdate).toHaveBeenCalledWith(a, { ...a, due: TODAY, at: "09:15" }));
    expect(api.tasksUpdate).toHaveBeenCalledTimes(1);
  });

  it("ignores a drop that carries no task", async () => {
    const { api } = show(listOf(task("Ler", { due: TODAY })));
    await screen.findByShadowText("Ler");
    const dataTransfer = drag();
    dataTransfer.setData("text/plain", "outra coisa");
    const [grid] = screen.getAllByShadowRole("group", { name: /^Grade de/ });
    fireAt(grid, (el, init) => createEvent.drop(el, init), 600 * PX, { dataTransfer });
    expect(api.tasksUpdate).not.toHaveBeenCalled();
    expect(dataTransfer.getData(DRAG_TYPE)).toBe("");
  });

  it("changes the length by dragging the block's lower edge", async () => {
    const a = task("Ler", { due: TODAY, at: "10:00" });
    const { api } = show(listOf(a));
    await screen.findByShadowText("10:00–10:30");
    const edge = screen.getByTestId("resize-handle");
    edge.setPointerCapture = vi.fn();
    fireAt(edge, (el, init) => createEvent.pointerDown(el, init), 630 * PX, { pointerId: 1 });
    fireAt(edge, (el, init) => createEvent.pointerMove(el, init), 700 * PX, { pointerId: 1 });
    expect(await screen.findByShadowText("10:00–11:45")).toBeTruthy();
    fireAt(edge, (el, init) => createEvent.pointerUp(el, init), 700 * PX, { pointerId: 1 });
    await waitFor(() => expect(api.tasksUpdate).toHaveBeenCalledWith(a, { ...a, estimate_min: 105 }));
  });

  it("takes a block off the grid and ticks tasks done from the list and the grid", async () => {
    const booked = task("Reunião", { due: TODAY, at: "11:00" });
    const free = task("Email", { due: TODAY });
    const tasksComplete = vi.fn(() => Promise.resolve({ kind: "done" } as const));
    const { api } = show(listOf(booked, free), { tasksComplete });
    // A half-hour block is one line: Enter on it opens its actions.
    const line = await screen.findByShadowRole("button", { name: /^Reunião 11:00–11:30/ });
    expect(screen.queryByShadowRole("button", { name: 'Tirar "Reunião" da grade' })).toBeNull();
    fireEvent.keyDown(line, { key: "Enter" });
    expect(line.getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(await screen.findByShadowRole("button", { name: 'Tirar "Reunião" da grade' }));
    await waitFor(() => expect(api.tasksUpdate).toHaveBeenCalledWith(booked, { ...booked, at: null }));
    expect(screen.queryByShadowRole("dialog", { name: "Reunião" })).toBeNull();
    fireEvent.click(screen.getByShadowRole("checkbox", { name: 'Concluir "Email"' }));
    await waitFor(() => expect(tasksComplete).toHaveBeenCalledWith("Email", TODAY));
  });

  it("keeps a few-minute block open to the mouse and inside the day", async () => {
    const five = task("Remédio", { due: TODAY, at: "10:00", estimate_min: 5 });
    const late = task("Fechar", { due: TODAY, at: "23:59", estimate_min: 30 });
    show(listOf(five, late));
    // Five minutes are 2 px: no resize edge over them, and a click opens the panel.
    const line = await screen.findByShadowRole("button", { name: /^Remédio 10:00–10:05/ });
    const block = line.closest("[draggable]") as HTMLElement;
    expect(block.querySelector('[data-testid="resize-handle"]')).toBeNull();
    fireEvent.click(line);
    expect(await screen.findByShadowRole("button", { name: 'Tirar "Remédio" da grade' })).toBeTruthy();
    // A block at 23:59 is cut at midnight and drawn no lower than the grid.
    const lastLine = screen.getByShadowRole("button", { name: /^Fechar 23:59–24:00/ });
    const lastBlock = lastLine.closest("[draggable]") as HTMLElement;
    expect(parseFloat(lastBlock.style.top) + parseFloat(lastBlock.style.height)).toBeLessThanOrEqual(24 * 60 * PX);
  });

  it("draws back-to-back one-minute blocks without one covering the next", async () => {
    show(listOf(task("Um", { due: TODAY, at: "09:00", estimate_min: 1 }), task("Dois", { due: TODAY, at: "09:01", estimate_min: 1 })));
    const first = (await screen.findByShadowRole("button", { name: /^Um 09:00–09:01/ })).closest("[draggable]") as HTMLElement;
    const second = screen.getByShadowRole("button", { name: /^Dois 09:01–09:02/ }).closest("[draggable]") as HTMLElement;
    // Back to back, so they share a lane: the first ends where the second starts.
    expect(first.style.left).toBe(second.style.left);
    expect(parseFloat(first.style.top) + parseFloat(first.style.height)).toBeLessThanOrEqual(parseFloat(second.style.top) + 1e-9);
  });

  it("reopens a done block, which stays on the grid greyed out", async () => {
    // An hour-long block has room for its own checkbox; a short one opens a panel.
    const done = task("Feita", { due: TODAY, at: "08:00", estimate_min: 60, done_on: TODAY });
    const short = task("Curta", { due: TODAY, at: "13:00", done_on: TODAY });
    const tasksReopen = vi.fn(() => Promise.resolve());
    show(listOf(done, short), { tasksReopen });
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: 'Reabrir "Feita"' }));
    await waitFor(() => expect(tasksReopen).toHaveBeenCalledWith("Feita"));
    fireEvent.click(screen.getByShadowRole("button", { name: /^Curta 13:00–13:30/ }));
    fireEvent.click(await screen.findByShadowRole("button", { name: 'Reabrir "Curta"' }));
    await waitFor(() => expect(tasksReopen).toHaveBeenCalledWith("Curta"));
  });

  it("writes two quick changes of the same task in order, each over the one before", async () => {
    const a = task("Escrever", { due: TODAY, at: "09:00" });
    const { api } = show(listOf(a));
    await screen.findByShadowText("09:00–09:30");
    // 10:00, then back to 09:00 before the list is read again: the second
    // change is made over the first, so putting 09:00 back is written too.
    setTime('Hora de "Escrever" na grade', "10:00", "enter");
    setTime('Hora de "Escrever" na grade', "09:00", "enter");
    await waitFor(() => expect(api.tasksUpdate).toHaveBeenCalledTimes(2));
    const ten = { ...a, at: "10:00" };
    expect(vi.mocked(api.tasksUpdate).mock.calls).toEqual([
      [a, ten],
      [ten, { ...a, at: "09:00" }],
    ]);
  });

  it("shows a time changed by sync once a field left untouched is left", async () => {
    const a = task("Escrever", { due: TODAY, at: "10:00" });
    const { set, synced } = show(listOf(a));
    await screen.findByShadowText("10:00–10:30");
    const field = screen.getByLabelText('Hora de "Escrever" na grade') as HTMLInputElement;
    field.focus();
    set(listOf({ ...a, at: "11:00" }));
    synced();
    await screen.findByShadowText("11:00–11:30");
    // In use, the field is not redrawn under the person; left, it shows the new time.
    expect(field.value).toBe("10:00");
    fireEvent.blur(field);
    expect(field.value).toBe("11:00");
  });

  it("keeps what was typed after a save that is refused later", async () => {
    const a = task("Escrever", { due: TODAY });
    let fail: (e: Error) => void = () => {};
    const tasksUpdate = vi.fn(() => new Promise<Task>((_, no) => (fail = no)));
    show(listOf(a), { tasksUpdate });
    await screen.findByShadowText("Escrever");
    const field = setTime('Hora de "Escrever" na grade', "10:00", "enter");
    await waitFor(() => expect(tasksUpdate).toHaveBeenCalledTimes(1));
    fireEvent.change(field, { target: { value: "11:00" } });
    fail(new Error("cofre ocupado"));
    expect(await screen.findByShadowText(/cofre ocupado/)).toBeTruthy();
    expect(field.value).toBe("11:00");
  });

  it("keeps the planned hours of the day and warns when the grid holds more", async () => {
    const tasksSetDay = vi.fn(() => Promise.resolve());
    const long = task("Maratona", { due: TODAY, at: "08:00", estimate_min: 600 });
    show({ tasks: [long], projects: [], focus_min: {}, day: DAY }, { tasksSetDay });
    expect(await screen.findByShadowText("Planejado 10h de 8h")).toBeTruthy();
    // An end before the start is refused and the field goes back.
    const end = setTime("Fim do dia planejado", "08:30");
    await waitFor(() => expect(end.value).toBe("17:00"));
    // A time that snaps back to the saved one shows the saved one.
    expect(setTime("Fim do dia planejado", "17:05").value).toBe("17:00");
    expect(tasksSetDay).not.toHaveBeenCalled();
    setTime("Início do dia planejado", "08:00");
    // The end changed before the list is read again goes over the new start.
    setTime("Fim do dia planejado", "18:00");
    await waitFor(() => expect(tasksSetDay).toHaveBeenCalledTimes(2));
    expect(tasksSetDay.mock.calls).toEqual([[{ start: "08:00", end: "17:00" }], [{ start: "08:00", end: "18:00" }]]);
  });

  it("keeps a queued end when the start changes again after a read", async () => {
    let release: () => void = () => {};
    const tasksSetDay = vi
      .fn((_hours: { start: string; end: string }) => Promise.resolve())
      .mockImplementationOnce(() => Promise.resolve())
      .mockImplementationOnce(() => new Promise<void>((resolve) => (release = resolve)));
    const { set } = show(listOf(), { tasksSetDay });
    expect(await screen.findByShadowText("Planejado 0min de 8h")).toBeTruthy();
    set({ tasks: [], projects: [], focus_min: {}, day: { start: "08:00", end: "17:00" } });
    setTime("Início do dia planejado", "08:00");
    setTime("Fim do dia planejado", "18:00");
    // The first save comes back and the list is read while the end still waits.
    expect(await screen.findByShadowText("Planejado 0min de 9h")).toBeTruthy();
    setTime("Início do dia planejado", "07:00");
    set({ tasks: [], projects: [], focus_min: {}, day: { start: "07:00", end: "18:00" } });
    release();
    await waitFor(() => expect(tasksSetDay).toHaveBeenCalledTimes(3));
    expect(tasksSetDay.mock.calls[2]).toEqual([{ start: "07:00", end: "18:00" }]);
  });

  it("moves through days and weeks and comes back to today", async () => {
    const tomorrow = addDays(TODAY, 1);
    show(listOf(task("Amanhã", { due: tomorrow }), task("Hoje mesmo", { due: TODAY })));
    await screen.findByShadowText("Hoje mesmo");
    fireEvent.click(await screen.findByShadowRole("button", { name: "Próximo dia" }));
    expect(await screen.findByShadowText("Amanhã")).toBeTruthy();
    expect(screen.queryByShadowText("Hoje mesmo")).toBeNull();
    expect(screen.queryByShadowText("Hoje")).toBeNull();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Voltar para hoje" }));
    expect(await screen.findByShadowText("Hoje mesmo")).toBeTruthy();

    fireEvent.click(await screen.findByShadowRole("button", { name: "Semana" }));
    await waitFor(() => expect(screen.getAllByShadowRole("group", { name: /^Grade de/ }).length).toBe(7));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Próxima semana" }));
    expect(screen.queryByShadowText("Hoje")).toBeNull();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Voltar para hoje" }));
    expect(await screen.findByShadowText("Hoje")).toBeTruthy();
  });
});
