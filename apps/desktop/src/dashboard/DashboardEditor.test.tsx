// Checks the dashboard editor as a person uses it: blocks show the notes,
// tasks and numbers they point to; blocks are added from the menu, moved,
// resized and removed from the keyboard; a block's options change what it
// reads; a read-only dashboard changes nothing.
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { DashboardEditor } from "./DashboardEditor";
import { fakeApi } from "../test/app";
import { pickSelect } from "../test/select";
import { task } from "../test/tasks";
import { todayIso } from "../lib/tasks";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { DashboardOp, DashboardView, NoteSummary, TaskList } from "../lib/types";

const today = todayIso();

/** A note block on "Capítulo 2", a counter of notes and the week's tasks. */
const BOARD: DashboardView = {
  title: "Semana",
  blocks: [
    { id: "n", kind: "note", w: 4, h: 2, title: "", source: { note: "cap2" } },
    { id: "c", kind: "counter", w: 3, h: 1, title: "", source: { count: "notes" } },
    { id: "t", kind: "tasks", w: 6, h: 3, title: "A fazer", source: {} },
  ],
};

const NOTES = [
  { id: "cap2", title: "Capítulo 2", excerpt: "Métodos mistos", folder_id: null, updated_at: 2 },
  { id: "refs", title: "Referências", excerpt: "", folder_id: null, updated_at: 1 },
] as NoteSummary[];

const LIST = {
  tasks: [task("Revisar resumo", { due: today }), task("Sem data")],
  projects: [],
  day: { start: "08:00", end: "18:00" },
  focus_min: {},
} as unknown as TaskList;

const summary = { id: "d1", title: "Semana", kind: "dashboard" } as NoteSummary;

/** Shows dashboard note "d1". */
function show(extra: Partial<Api> = {}, readOnly = false, board: DashboardView = BOARD) {
  const dashboardApply = vi.fn((_id: string, _ops: DashboardOp[]) => Promise.resolve(summary));
  const api = fakeApi({
    dashboardRead: vi.fn(() => Promise.resolve(board)),
    dashboardApply,
    notes: vi.fn(() => Promise.resolve(NOTES)),
    folders: vi.fn(() => Promise.resolve([])),
    tasksList: vi.fn(() => Promise.resolve(LIST)),
    ...extra,
  });
  const onOpenNote = vi.fn();
  render(
    <ApiContext.Provider value={api}>
      <DashboardEditor noteId="d1" onSummary={vi.fn()} readOnly={readOnly} onOpenNote={onOpenNote} />
    </ApiContext.Provider>,
  );
  return { dashboardApply, onOpenNote };
}

/** Every change sent to the vault so far, in order, whatever the batches. */
const sent = (apply: ReturnType<typeof vi.fn>) => apply.mock.calls.flatMap((c) => c[1] as DashboardOp[]);
const block = (name: string) => screen.getByShadowRole("listitem", { name });
const order = () => Array.from(document.querySelectorAll(".qn-dash-block"), (el) => el.getAttribute("aria-label"));

describe("dashboard note editor", () => {
  it("shows what each block points to and opens a note from it", async () => {
    const { onOpenNote } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir Capítulo 2" }));
    expect(onOpenNote).toHaveBeenCalledWith("cap2");
    expect(screen.getByShadowText("Métodos mistos")).toBeTruthy();
    expect(screen.getByShadowText("Notas no cofre")).toBeTruthy();
    expect(await screen.findByShadowText("Revisar resumo")).toBeTruthy();
    // A task with no day is not this week's.
    expect(screen.queryByShadowText("Sem data")).toBeNull();
    expect(order()).toEqual(["Nota", "Número", "A fazer"]);
    expect(screen.getByShadowText("3 blocos")).toBeTruthy();
  });

  it("adds a block from the menu at the end and opens its options", async () => {
    const { dashboardApply } = show();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Adicionar bloco" }));
    fireEvent.click(await screen.findByShadowRole("menuitem", { name: /Notas recentes/ }));
    await waitFor(() => expect(sent(dashboardApply)).toHaveLength(1));
    expect(sent(dashboardApply)[0]).toMatchObject({ op: "addBlock", kind: "list", after: "t" });
    expect(order()).toEqual(["Nota", "Número", "A fazer", "Notas recentes"]);
    expect(screen.getByShadowRole("textbox", { name: "Nome do bloco" })).toBeTruthy();
  });

  it("moves, resizes and removes a block from the keyboard", async () => {
    const { dashboardApply } = show();
    await screen.findByShadowRole("listitem", { name: "Nota" });
    fireEvent.keyDown(block("Nota"), { key: "ArrowRight", altKey: true });
    await waitFor(() => expect(order()).toEqual(["Número", "Nota", "A fazer"]));
    fireEvent.keyDown(block("Nota"), { key: "ArrowRight", altKey: true, shiftKey: true });
    fireEvent.keyDown(block("Nota"), { key: "ArrowDown", altKey: true, shiftKey: true });
    // The first block can go no earlier: nothing is sent for it.
    fireEvent.keyDown(block("Número"), { key: "ArrowLeft", altKey: true });
    fireEvent.keyDown(block("A fazer"), { key: "Delete" });
    await waitFor(() => expect(sent(dashboardApply)).toHaveLength(4));
    expect(sent(dashboardApply)).toEqual([
      { op: "moveBlock", id: "n", after: "c" },
      { op: "resize", id: "n", w: 5, h: 2 },
      { op: "resize", id: "n", w: 5, h: 3 },
      { op: "removeBlock", id: "t" },
    ]);
    expect(order()).toEqual(["Número", "Nota"]);
  });

  it("changes what a block reads and its name from its options", async () => {
    const { dashboardApply } = show();
    await screen.findByShadowRole("listitem", { name: "Número" });
    const gears = screen.getAllByShadowRole("button", { name: "Opções do bloco" });
    fireEvent.click(gears[1]);
    await pickSelect(block("Número"), "openTasks");
    const name = screen.getByShadowRole("textbox", { name: "Nome do bloco" });
    fireEvent.focus(name);
    fireEvent.change(name, { target: { value: "Pendências" } });
    fireEvent.keyDown(name, { key: "Enter" });
    fireEvent.blur(name);
    await waitFor(() => expect(sent(dashboardApply)).toHaveLength(2));
    expect(sent(dashboardApply)).toEqual([
      { op: "setSource", id: "c", source: { count: "openTasks" } },
      { op: "setBlockTitle", id: "c", title: "Pendências" },
    ]);
    // The gear turns into a close button once the label is drawn.
    fireEvent.click(await screen.findByShadowRole("button", { name: "Fechar opções do bloco" }));
    expect(await screen.findByShadowText("Tarefas abertas")).toBeTruthy();
  });

  it("says when a note block's note is gone and an empty board how to start", async () => {
    show({ notes: vi.fn(() => Promise.resolve([])) });
    expect(await screen.findByShadowText(/não está mais no cofre/)).toBeTruthy();
  });

  it("starts empty with a hint, and a read-only board offers no changes", async () => {
    show({}, true, { title: "", blocks: [] });
    expect(await screen.findByShadowText("Painel vazio. Adicione um bloco para começar.")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Adicionar bloco" })).toBeNull();
  });

  it("changes nothing from the keyboard when read-only", async () => {
    const { dashboardApply } = show({}, true);
    await screen.findByShadowRole("listitem", { name: "Nota" });
    expect(screen.queryByShadowRole("button", { name: "Opções do bloco" })).toBeNull();
    fireEvent.keyDown(block("Nota"), { key: "Delete" });
    fireEvent.keyDown(block("Nota"), { key: "ArrowRight", altKey: true });
    await new Promise((r) => setTimeout(r, 20));
    expect(dashboardApply).not.toHaveBeenCalled();
  });
});
