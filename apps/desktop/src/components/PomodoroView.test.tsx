// The Pomodoro tab: it shows the vault's clock and sends what was pressed.
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { PomodoroView, settingsOf } from "./PomodoroView";
import { usePomodoro } from "../lib/pomodoro";
import { ApiContext } from "../lib/context";
import { fakeApi } from "../test/app";
import { pickSelect } from "../test/select";
import { task } from "../test/tasks";
import { pomodoroView } from "../test/pomodoro";
import type { Api } from "../lib/api";
import type { PomodoroView as View, TaskList } from "../lib/types";

const list: TaskList = {
  tasks: [task("a", { title: "Ler o artigo" }), task("b", { title: "Feita", done_on: "2026-12-01" })],
  projects: [],
  focus_min: {},
  day: { start: "09:00", end: "17:00" },
};

/** The tab as the workspace holds it, over a vault that answers `first`. */
function Tab() {
  const pomodoro = usePomodoro(0, () => undefined);
  return <PomodoroView pomodoro={pomodoro} version={0} />;
}

function show(first: View, extra: Partial<Api> = {}) {
  const api = fakeApi({
    pomodoro: vi.fn(() => Promise.resolve(first)),
    tasksList: vi.fn(() => Promise.resolve(list)),
    ...extra,
  });
  const view = render(
    <ApiContext.Provider value={api}>
      <Tab />
    </ApiContext.Provider>,
  );
  return { api, view };
}

const focusOn = (task: string | null, paused = false): View =>
  pomodoroView({ timer: { phase: "focus", task, left_ms: 10 * 60_000, length_min: 25, paused } });

describe("PomodoroView", () => {
  it("starts a focus on an open task, with the suggested phase first", async () => {
    const pomodoroStart = vi.fn(() => Promise.resolve(focusOn("a")));
    const { view } = show(pomodoroView({ next: "short" }), { pomodoroStart });
    await screen.findByShadowText("05:00");
    // Only open tasks can take a focus.
    await waitFor(() => expect(view.container.querySelectorAll("md-select-option")).toHaveLength(2));
    await pickSelect(view.container, "a");
    fireEvent.click(await screen.findByShadowRole("button", { name: "Focar 25 minutos" }));
    await waitFor(() => expect(pomodoroStart).toHaveBeenCalledWith("focus", "a"));
    expect(await screen.findByShadowText("Focando em \"Ler o artigo\"")).toBeTruthy();
    expect(screen.getByShadowText("10:00")).toBeTruthy();
  });

  it("a break takes no task", async () => {
    const pomodoroStart = vi.fn(() => Promise.resolve(pomodoroView()));
    const { view } = show(pomodoroView(), { pomodoroStart });
    await waitFor(() => expect(view.container.querySelectorAll("md-select-option")).toHaveLength(2));
    await pickSelect(view.container, "a");
    fireEvent.click(await screen.findByShadowRole("button", { name: "Pausa de 5 minutos" }));
    await waitFor(() => expect(pomodoroStart).toHaveBeenCalledWith("short", null));
  });

  it("pauses, resumes and stops the phase on the clock", async () => {
    const pomodoroPause = vi.fn(() => Promise.resolve(focusOn(null, true)));
    const pomodoroResume = vi.fn(() => Promise.resolve(focusOn(null)));
    const pomodoroStop = vi.fn(() => Promise.resolve(pomodoroView({ today: { count: 0, minutes: 15 } })));
    show(focusOn(null), { pomodoroPause, pomodoroResume, pomodoroStop });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Pausar" }));
    await waitFor(() => expect(pomodoroPause).toHaveBeenCalled());
    expect(await screen.findByShadowText(/pausado/)).toBeTruthy();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Retomar" }));
    await waitFor(() => expect(pomodoroResume).toHaveBeenCalled());
    fireEvent.click(await screen.findByShadowRole("button", { name: "Parar" }));
    await waitFor(() => expect(pomodoroStop).toHaveBeenCalled());
    expect(await screen.findByShadowText("Hoje: nenhum pomodoro completo, 15 min de foco")).toBeTruthy();
  });

  it("says when the task of a focus is no longer open", async () => {
    show(focusOn("b"));
    expect(await screen.findByShadowText(/não está mais aberta/)).toBeTruthy();
  });

  it("saves the times only when they are whole numbers in range", async () => {
    const pomodoroSet = vi.fn(() => Promise.resolve());
    show(pomodoroView(), { pomodoroSet });
    const focus = (await screen.findByShadowLabelText("Foco (min)")) as HTMLInputElement;
    const save = () => screen.getByShadowRole("button", { name: "Salvar tempos" }) as HTMLButtonElement;
    expect(save().disabled).toBe(true);
    fireEvent.input(focus, { target: { value: "500" } });
    expect(await screen.findByShadowText("Use números inteiros dentro de cada faixa.")).toBeTruthy();
    expect(save().disabled).toBe(true);
    fireEvent.input(focus, { target: { value: "50" } });
    await waitFor(() => expect(save().disabled).toBe(false));
    fireEvent.click(save());
    await waitFor(() => expect(pomodoroSet).toHaveBeenCalledWith({ focus_min: 50, short_min: 5, long_min: 15, long_every: 4 }));
  });

  it("says apart when the tasks could not be read, and reads them again", async () => {
    const tasksList = vi.fn().mockRejectedValueOnce(new Error("locked")).mockResolvedValue(list);
    const { view } = show(pomodoroView(), { tasksList });
    expect(await screen.findByShadowText(/Não deu para ler suas tarefas/)).toBeTruthy();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(view.container.querySelectorAll("md-select-option")).toHaveLength(2));
    expect(screen.queryByShadowText(/Não deu para ler suas tarefas/)).toBeNull();
  });

  it("locks the times while a save is on its way", async () => {
    let done: () => void = () => {};
    const pomodoroSet = vi.fn(() => new Promise<void>((r) => (done = r)));
    show(pomodoroView(), { pomodoroSet });
    const focus = (await screen.findByShadowLabelText("Foco (min)")) as HTMLInputElement;
    fireEvent.input(focus, { target: { value: "50" } });
    const save = () => screen.getByShadowRole("button", { name: "Salvar tempos" }) as HTMLButtonElement;
    await waitFor(() => expect(save().disabled).toBe(false));
    fireEvent.click(save());
    await waitFor(() => expect(pomodoroSet).toHaveBeenCalled());
    const field = focus.closest("md-outlined-text-field") ?? focus;
    await waitFor(() => expect((field as HTMLInputElement).disabled).toBe(true));
    await act(async () => done());
  });

  it("reads the times from the fields", () => {
    const draft = { focus_min: "25", short_min: "5", long_min: "15", long_every: "4" };
    expect(settingsOf(draft)).toEqual({ focus_min: 25, short_min: 5, long_min: 15, long_every: 4 });
    expect(settingsOf({ ...draft, long_every: "1" })).toBeNull();
    expect(settingsOf({ ...draft, short_min: "2.5" })).toBeNull();
    expect(settingsOf({ ...draft, focus_min: "" })).toBeNull();
  });
});
