import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { AskEvent, AskStatus, NoteSummary, ToolOutcome } from "../lib/types";
import { ToolsDialog, REQUEST_CHARS } from "./ToolsDialog";
import { ready } from "../test/askStatus";

const made: NoteSummary = {
  id: "n2",
  folder_id: null,
  kind: "doc",
  title: "Resumo: Reunião",
  excerpt: "",
  pinned: false,
  created_at: 0,
  updated_at: 0,
  trashed: false, sensitive: false, guarded: false,
};

function show(
  noteTool: Api["noteTool"],
  { canInsert = true, status = ready, extra = {} as Partial<Api>, onTasks = undefined as ((text: string) => Promise<void>) | undefined } = {},
) {
  let emit: (e: AskEvent) => void = () => {};
  const onInsert = vi.fn();
  const onNoteMade = vi.fn();
  const onClose = vi.fn();
  const api = {
    askStatus: () => Promise.resolve(status),
    noteTool,
    noteToolSave: vi.fn().mockResolvedValue(made),
    askCancel: vi.fn().mockResolvedValue(undefined),
    onAsk: (cb: (e: AskEvent) => void) => {
      emit = cb;
      return Promise.resolve(() => {});
    },
    ...extra,
  } as unknown as Api;
  render(
    <ApiContext.Provider value={api}>
      <ToolsDialog noteId="n1" canInsert={canInsert} onClose={onClose} onInsert={onInsert} onNoteMade={onNoteMade} onTasks={onTasks} />
    </ApiContext.Provider>,
  );
  return { api, onInsert, onNoteMade, onClose, emit: (e: AskEvent) => act(() => emit(e)) };
}

async function writeButton() {
  const go = await screen.findByShadowRole("button", { name: "Escrever" });
  await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
  return go;
}

describe("assistant dialog", () => {
  it("shows the draft first and puts it in the note only when asked", async () => {
    let finish: (o: ToolOutcome) => void = () => {};
    const noteTool = vi.fn(() => new Promise<ToolOutcome>((r) => (finish = r)));
    const { onInsert, emit } = show(noteTool);
    fireEvent.click(await writeButton());
    expect(noteTool).toHaveBeenCalledWith("n1", "summary", null, expect.any(Number));
    emit({ tipo: "carregando" });
    expect(await screen.findByShadowText("Carregando o modelo…")).toBeTruthy();
    await act(async () => finish({ text: "- Ana envia o relatório.", cut: true }));
    expect(await screen.findByShadowText("- Ana envia o relatório.")).toBeTruthy();
    expect(screen.getByShadowText("A nota é longa: o modelo leu só o começo.")).toBeTruthy();
    // Nothing is inserted until the person presses the button.
    expect(onInsert).not.toHaveBeenCalled();
    fireEvent.click(screen.getByShadowRole("button", { name: "Inserir na nota" }));
    expect(onInsert).toHaveBeenCalledWith("- Ana envia o relatório.");
  });

  it("keeps a draft apart as a new note, in the window's language", async () => {
    const noteTool = vi.fn(() => Promise.resolve({ text: "- [ ] Enviar", cut: false }));
    const { api, onNoteMade, onInsert } = show(noteTool);
    fireEvent.click(screen.getByShadowRole("button", { name: "Lista de tarefas" }));
    fireEvent.click(await writeButton());
    expect(noteTool).toHaveBeenCalledWith("n1", "tasks", null, expect.any(Number));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Nota nova" }));
    await waitFor(() => expect(onNoteMade).toHaveBeenCalledWith(made));
    expect(api.noteToolSave).toHaveBeenCalledWith("n1", "tasks", "- [ ] Enviar", "pt-BR");
    expect(onInsert).not.toHaveBeenCalled();
  });

  it("turns a task list into tasks only from a task-list draft", async () => {
    const noteTool = vi.fn((_id: string, tool: string) =>
      Promise.resolve({ text: tool === "tasks" ? "- [ ] Enviar\n- [x] Feito" : "Um resumo.", cut: false }),
    );
    const onTasks = vi.fn(() => Promise.resolve());
    show(noteTool, { onTasks });
    // A summary draft has no such button.
    fireEvent.click(await writeButton());
    await screen.findByShadowText("Um resumo.");
    expect(screen.queryByShadowRole("button", { name: "Criar tarefas" })).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Refazer" }));
    fireEvent.click(screen.getByShadowRole("button", { name: "Lista de tarefas" }));
    fireEvent.click(await writeButton());
    fireEvent.click(await screen.findByShadowRole("button", { name: "Criar tarefas" }));
    expect(onTasks).toHaveBeenCalledWith("- [ ] Enviar\n- [x] Feito");
  });

  it("keeps the task-list draft when its tasks could not be made", async () => {
    const noteTool = vi.fn(() => Promise.resolve({ text: "- [ ] Enviar", cut: false }));
    const onTasks = vi.fn(() => Promise.reject({ code: "invalid_input", vars: { detail: "x" } }));
    show(noteTool, { onTasks });
    fireEvent.click(screen.getByShadowRole("button", { name: "Lista de tarefas" }));
    fireEvent.click(await writeButton());
    fireEvent.click(await screen.findByShadowRole("button", { name: "Criar tarefas" }));
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    // The draft is still there to try again.
    expect(screen.getByShadowText("- [ ] Enviar")).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Criar tarefas" }).hasAttribute("disabled")).toBe(false);
  });

  it("a passage waits for a request of the right size, sent on one go", async () => {
    const noteTool = vi.fn(() => Promise.resolve({ text: "O prazo é sexta.", cut: false }));
    show(noteTool);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Escrever trecho" }));
    const go = screen.getByShadowRole("button", { name: "Escrever" });
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(true));
    const field = screen.getByShadowLabelText("O que escrever?");
    fireEvent.input(field, { target: { value: "x".repeat(REQUEST_CHARS + 1) } });
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(true));
    fireEvent.input(field, { target: { value: "  explique o prazo  " } });
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
    fireEvent.click(go);
    expect(noteTool).toHaveBeenCalledWith("n1", "passage", "explique o prazo", expect.any(Number));
  });

  it("a note you may only read can still keep the draft as a new note", async () => {
    const noteTool = vi.fn(() => Promise.resolve({ text: "- Ponto", cut: false }));
    show(noteTool, { canInsert: false });
    fireEvent.click(await writeButton());
    const insert = await screen.findByShadowRole("button", { name: "Inserir na nota" });
    expect(insert.hasAttribute("disabled")).toBe(true);
    expect(screen.getByShadowRole("button", { name: "Nota nova" }).hasAttribute("disabled")).toBe(false);
  });

  it("can be stopped, and what comes back after the stop is dropped", async () => {
    let finish: (o: ToolOutcome) => void = () => {};
    const noteTool = vi.fn(
      (_id: string, _tool: string, _request: string | null, _job?: number) =>
        new Promise<ToolOutcome>((r) => (finish = r)),
    );
    const { api, onInsert } = show(noteTool);
    fireEvent.click(await writeButton());
    fireEvent.click(await screen.findByShadowRole("button", { name: "Parar" }));
    const job = noteTool.mock.calls[0][3];
    expect(api.askCancel).toHaveBeenCalledWith(job);
    // The reply was already on its way: it is not shown.
    await act(async () => finish({ text: "- Tarde demais", cut: false }));
    expect(screen.queryByShadowText("- Tarde demais")).toBeNull();
    expect(onInsert).not.toHaveBeenCalled();
    expect(await screen.findByShadowRole("button", { name: "Escrever" })).toBeTruthy();
  });

  it("says why nothing came back, in the app's words", async () => {
    const noteTool = vi.fn(() => Promise.reject({ code: "tools_no_tasks", params: {} }));
    show(noteTool);
    fireEvent.click(await writeButton());
    expect(await screen.findByShadowText(/não pede nenhuma ação/)).toBeTruthy();
  });

  it("without a model, says where to get one and writes nothing", async () => {
    const noteTool = vi.fn();
    show(noteTool, { status: { ...ready, chosen: null } as AskStatus });
    expect(await screen.findByShadowText(/escolha e baixe um modelo/)).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Escrever" }).hasAttribute("disabled")).toBe(true);
  });
});
