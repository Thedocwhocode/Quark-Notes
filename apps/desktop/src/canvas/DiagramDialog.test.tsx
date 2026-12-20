import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { AskStatus, DiagramOutcome, NoteKind, NoteSummary } from "../lib/types";
import { t } from "../i18n";
import { DiagramDialog, problemText, type InsertResult } from "./DiagramDialog";
import { ready } from "../test/askStatus";

function summary(id: string, kind: NoteKind, title: string): NoteSummary {
  return { id, folder_id: null, kind, title, excerpt: "", pinned: false, created_at: 0, updated_at: 0, trashed: false, sensitive: false, guarded: false };
}

const notes = [summary("board", "canvas", "Quadro"), summary("q2", "canvas", "Outro quadro"), summary("n1", "doc", "Consulta")];

const FLOW = "flowchart TD\n  A[Consulta] --> B[Alta]";

function show(
  noteDiagram: Api["noteDiagram"],
  onInsert: (m: string) => InsertResult = () => ({ ok: true, count: 3 }),
  status: AskStatus = ready,
) {
  const onDone = vi.fn();
  const onBoard = vi.fn();
  const insert = vi.fn(onInsert);
  const api = {
    notes: () => Promise.resolve(notes),
    askStatus: () => Promise.resolve(status),
    noteDiagram,
    askCancel: vi.fn().mockResolvedValue(undefined),
    onAsk: () => Promise.resolve(() => {}),
  } as unknown as Api;
  const view = render(
    <ApiContext.Provider value={api}>
      <DiagramDialog open boardId="board" onClose={() => {}} onInsert={insert} onDone={onDone} onBoard={onBoard} />
    </ApiContext.Provider>,
  );
  return { api, onDone, onBoard, insert, view };
}

async function drawButton() {
  const go = await screen.findByShadowRole("button", { name: "Desenhar" });
  await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
  return go;
}

describe("diagram dialog", () => {
  it("names the reader's complaint and its line in the window's language", () => {
    expect(problemText(t, "diagram_syntax", 3)).toBe("Linha 3: não entendi esta linha do Mermaid.");
    expect(problemText(t, "diagram_empty", null)).toBe("o texto não tem nenhuma caixa.");
    expect(problemText(t, "something_new", null)).toBe("não foi possível ler este diagrama.");
  });

  it("sketches a text note, never a board, and puts the result on the board", async () => {
    const noteDiagram = vi.fn((): Promise<DiagramOutcome> => Promise.resolve({ mermaid: FLOW, cut: true }));
    const { insert, onDone } = show(noteDiagram);
    fireEvent.click(await drawButton());
    await waitFor(() => expect(onDone).toHaveBeenCalledWith(3, true));
    expect(noteDiagram).toHaveBeenCalledWith("n1", "board", expect.any(Number));
    expect(insert).toHaveBeenCalledWith(FLOW);
  });

  it("tells the board's new mark before the sketch goes on it", async () => {
    const marked = { ...summary("board", "canvas", "Quadro"), sensitive: true, guarded: true };
    const noteDiagram = vi.fn((): Promise<DiagramOutcome> => Promise.resolve({ mermaid: FLOW, cut: false, board: marked }));
    const { insert, onBoard, onDone } = show(noteDiagram);
    fireEvent.click(await drawButton());
    await waitFor(() => expect(onDone).toHaveBeenCalled());
    expect(onBoard).toHaveBeenCalledWith(marked);
    expect(onBoard.mock.invocationCallOrder[0]).toBeLessThan(insert.mock.invocationCallOrder[0]);
  });

  it("hands a sketch the board turns down back as text, with the reason", async () => {
    const noteDiagram = vi.fn((): Promise<DiagramOutcome> => Promise.resolve({ mermaid: FLOW, cut: false }));
    const { onDone } = show(noteDiagram, () => ({ ok: false, code: "diagram_syntax", line: 2 }));
    fireEvent.click(await drawButton());
    expect(await screen.findByShadowText("Linha 2: não entendi esta linha do Mermaid.")).toBeTruthy();
    expect(onDone).not.toHaveBeenCalled();
    const field = screen.getByShadowLabelText("Texto Mermaid") as HTMLTextAreaElement;
    expect(field.value).toBe(FLOW);
    expect(screen.getByRole("button", { name: "Colar Mermaid" }).getAttribute("aria-pressed")).toBe("true");
  });

  it("takes pasted Mermaid without any model", async () => {
    const noteDiagram = vi.fn();
    const off = { ...ready, chosen: null, ready: false } as unknown as AskStatus;
    const { insert, onDone } = show(noteDiagram as unknown as Api["noteDiagram"], undefined, off);
    expect(await screen.findByShadowText(/Colar Mermaid funciona sem modelo/)).toBeTruthy();
    const go = await screen.findByShadowRole("button", { name: "Desenhar" });
    expect(go.hasAttribute("disabled")).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Colar Mermaid" }));
    const insertButton = await screen.findByShadowRole("button", { name: "Inserir" });
    expect(insertButton.hasAttribute("disabled")).toBe(true);
    fireEvent.input(screen.getByShadowLabelText("Texto Mermaid"), { target: { value: FLOW } });
    await waitFor(() => expect(insertButton.hasAttribute("disabled")).toBe(false));
    fireEvent.click(insertButton);
    expect(insert).toHaveBeenCalledWith(FLOW);
    expect(onDone).toHaveBeenCalledWith(3, false);
    expect(noteDiagram).not.toHaveBeenCalled();
  });

  it("can be stopped, and stopping is not reported as an error", async () => {
    let fail: (e: unknown) => void = () => {};
    const noteDiagram = vi.fn(() => new Promise<DiagramOutcome>((_, r) => (fail = r)));
    const { api, insert } = show(noteDiagram);
    fireEvent.click(await drawButton());
    fireEvent.click(await screen.findByShadowRole("button", { name: "Parar" }));
    // The stop names this sketch, so it cannot end a job started after it.
    const tag = (noteDiagram.mock.calls[0] as unknown[])[2];
    expect(typeof tag).toBe("number");
    expect(api.askCancel).toHaveBeenCalledWith(tag);
    await act(async () => fail({ code: "question_cancelled", params: {} }));
    expect(insert).not.toHaveBeenCalled();
    expect(screen.queryByShadowText("Pergunta cancelada.")).toBeNull();
    // A real failure is shown in the app's words.
    fireEvent.click(await drawButton());
    await act(async () => fail({ code: "diagram_failed", params: {} }));
    expect(await screen.findByShadowText(/não conseguiu desenhar um fluxograma válido/)).toBeTruthy();
  });

  it("puts nothing on the board when the diagram arrives after Parar", async () => {
    let finish: (o: DiagramOutcome) => void = () => {};
    const noteDiagram = vi.fn(() => new Promise<DiagramOutcome>((r) => (finish = r)));
    const { insert, onDone } = show(noteDiagram);
    fireEvent.click(await drawButton());
    fireEvent.click(await screen.findByShadowRole("button", { name: "Parar" }));
    // The model had already finished: its answer still comes back Ok.
    await act(async () => finish({ mermaid: FLOW, cut: false }));
    expect(insert).not.toHaveBeenCalled();
    expect(onDone).not.toHaveBeenCalled();
    // A new sketch after that is placed as usual.
    fireEvent.click(await drawButton());
    await act(async () => finish({ mermaid: FLOW, cut: false }));
    expect(insert).toHaveBeenCalledWith(FLOW);
  });

  it("names a busy board and an unclosed subgraph in the window's words", () => {
    expect(problemText(t, "diagram_busy", null)).toMatch(/ocupado/);
    expect(problemText(t, "diagram_unclosed", 2)).toMatch(/^Linha 2: .*end/);
  });

  it("keeps the cut-note notice when a turned-down sketch is placed on a second try", async () => {
    const noteDiagram = vi.fn((): Promise<DiagramOutcome> => Promise.resolve({ mermaid: FLOW, cut: true }));
    let busy = true;
    const { onDone } = show(noteDiagram, () =>
      busy ? { ok: false, code: "diagram_busy", line: null } : { ok: true, count: 3 },
    );
    fireEvent.click(await drawButton());
    expect(await screen.findByShadowText(/ocupado/)).toBeTruthy();
    busy = false;
    fireEvent.click(await screen.findByShadowRole("button", { name: "Inserir" }));
    expect(onDone).toHaveBeenCalledWith(3, true);
    // Text pasted in fresh, after the field was emptied, says nothing of a note.
    const field = screen.getByShadowLabelText("Texto Mermaid");
    fireEvent.input(field, { target: { value: "" } });
    fireEvent.input(field, { target: { value: FLOW } });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Inserir" }));
    expect(onDone).toHaveBeenLastCalledWith(3, false);
  });

  it("stops a sketch when it leaves the screen, and puts nothing on the board after", async () => {
    let finish: (o: DiagramOutcome) => void = () => {};
    const noteDiagram = vi.fn(() => new Promise<DiagramOutcome>((r) => (finish = r)));
    const { api, insert, view } = show(noteDiagram);
    fireEvent.click(await drawButton());
    view.unmount();
    expect(api.askCancel).toHaveBeenCalledWith((noteDiagram.mock.calls[0] as unknown[])[2]);
    await act(async () => finish({ mermaid: FLOW, cut: false }));
    expect(insert).not.toHaveBeenCalled();
  });
});
