import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { AskAnswer, AskEvent, AskStatus } from "../lib/types";
import { AskDialog } from "./AskDialog";

const GiB = 1024 ** 3;
const models = [
  { id: "qwen3-1.7b", label: "Mínimo", note: "Rápido", bytes: 1_834_426_016, min_ram: 4 * GiB, installed: false },
  { id: "qwen3-4b", label: "Leve", note: "Equilibrado", bytes: 2_497_280_256, min_ram: 8 * GiB, installed: false },
  { id: "qwen3-8b", label: "Completo", note: "Melhor", bytes: 5_027_783_488, min_ram: 16 * GiB, installed: false },
];

const base: AskStatus = {
  models,
  recommended: "qwen3-4b",
  ram: 8 * GiB,
  cpus: 8,
  chosen: null,
  server_found: true,
  cpu_ok: true,
  ready: false,
  starting: false,
  downloading: null,
  asking: false,
  error: null,
};

const ready: AskStatus = {
  ...base,
  models: models.map((m) => ({ ...m, installed: m.id === "qwen3-4b" })),
  chosen: "qwen3-4b",
};

function show(status: AskStatus, extra: Partial<Api> = {}, onOpenNote = vi.fn()) {
  let emit: (e: AskEvent) => void = () => {};
  const api = {
    askStatus: () => Promise.resolve(status),
    askPrepare: vi.fn().mockResolvedValue(undefined),
    onAsk: (cb: (e: AskEvent) => void) => {
      emit = cb;
      return Promise.resolve(() => {});
    },
    ...extra,
  } as unknown as Api;
  const view = (open: boolean) => (
    <ApiContext.Provider value={api}>
      <AskDialog open={open} onClose={() => {}} onOpenNote={onOpenNote} />
    </ApiContext.Provider>
  );
  const { rerender } = render(view(true));
  return { api, emit: (e: AskEvent) => act(() => emit(e)), close: () => rerender(view(false)) };
}

describe("ask dialog", () => {
  it("first offers the models, marking the one this computer suits", async () => {
    const askDownload = vi.fn().mockResolvedValue(undefined);
    show(base, { askDownload });
    const row = await screen.findByRole("group", { name: "Leve" });
    expect(within(row).getByText("Recomendado")).toBeTruthy();
    expect(screen.getByText(/Este computador tem 8 GB de memória e 8 processadores/)).toBeTruthy();
    // The 16 GB model warns on an 8 GB computer.
    within(screen.getByRole("group", { name: "Completo" })).getByText(/deve ficar lento/);
    fireEvent.click(within(row).getByRole("button", { name: "Baixar" }));
    await waitFor(() => expect(askDownload).toHaveBeenCalledWith("qwen3-4b"));
    expect(screen.queryByLabelText("Sua pergunta")).toBeNull();
  });

  it("shows the download and lets it be cancelled", async () => {
    const askCancelDownload = vi.fn().mockResolvedValue(undefined);
    show({ ...base, downloading: ["qwen3-4b", 1_000_000_000, 2_497_280_256] }, { askCancelDownload });
    await screen.findByText("Baixando: 1.000 MB de 2.497 MB");
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(askCancelDownload).toHaveBeenCalled());
  });

  it("streams the answer, links each citation and opens the note it names", async () => {
    let finish: (a: AskAnswer) => void = () => {};
    const askQuestion = vi.fn(() => new Promise<AskAnswer>((r) => (finish = r)));
    const onOpenNote = vi.fn();
    const { api, emit } = show(ready, { askQuestion }, onOpenNote);
    await waitFor(() => expect(api.askPrepare).toHaveBeenCalled());

    fireEvent.change(await screen.findByLabelText("Sua pergunta"), {
      target: { value: "Quando volto ao cardiologista?" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenCalledWith("Quando volto ao cardiologista?"));

    emit({ tipo: "carregando" });
    await screen.findByText(/Carregando o modelo na memória/);
    const sources = [
      { n: 1, note_id: "n-cardio", title: "Consulta", seq: 0, text: "Voltar ao cardiologista em março" },
      { n: 2, note_id: "n-bolo", title: "Bolo", seq: 0, text: "Receita de bolo" },
    ];
    emit({ tipo: "fontes", fontes: sources });
    emit({ tipo: "texto", texto: "Em março " });
    emit({ tipo: "texto", texto: "[1]." });
    const chip = await screen.findByRole("button", { name: "Fonte 1: Consulta" });
    expect(screen.queryByText(/Carregando o modelo/)).toBeNull();
    expect(screen.getByRole("button", { name: "Parar" })).toBeTruthy();

    await act(async () => finish({ text: "Em março [1].", sources, cited: [1], not_found: false }));
    await screen.findByRole("button", { name: "Perguntar" });
    const list = screen.getByRole("list", { name: "Trechos lidos" });
    expect(within(list).getByText("[2] Bolo")).toBeTruthy();

    fireEvent.click(chip);
    expect(onOpenNote).toHaveBeenCalledWith("n-cardio");
  });

  it("stops an answer without calling it an error", async () => {
    let fail: (e: unknown) => void = () => {};
    const askQuestion = vi.fn(() => new Promise<AskAnswer>((_, r) => (fail = r)));
    const askCancel = vi.fn().mockResolvedValue(undefined);
    show(ready, { askQuestion, askCancel });
    fireEvent.change(await screen.findByLabelText("Sua pergunta"), { target: { value: "senha?" } });
    fireEvent.click(screen.getByRole("button", { name: "Perguntar" }));
    fireEvent.click(await screen.findByRole("button", { name: "Parar" }));
    expect(askCancel).toHaveBeenCalled();
    await act(async () => fail("Pergunta cancelada."));
    await screen.findByRole("button", { name: "Perguntar" });
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("stops a running question when the dialog closes", async () => {
    const askQuestion = vi.fn(() => new Promise<never>(() => {}));
    const askCancel = vi.fn().mockResolvedValue(undefined);
    const { close } = show(ready, { askQuestion, askCancel });
    fireEvent.change(await screen.findByLabelText("Sua pergunta"), { target: { value: "senha?" } });
    fireEvent.click(screen.getByRole("button", { name: "Perguntar" }));
    await screen.findByRole("button", { name: "Parar" });
    close();
    await waitFor(() => expect(askCancel).toHaveBeenCalled());
  });

  it("says when the processor cannot run the model", async () => {
    show({ ...ready, cpu_ok: false });
    await screen.findByText(/não tem as instruções \(AVX2\)/);
    expect((screen.getByRole("button", { name: "Perguntar" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("says when this installation has no server to run the model", async () => {
    show({ ...ready, server_found: false });
    await screen.findByText(/não trouxe o llama-server/);
    expect((screen.getByRole("button", { name: "Perguntar" }) as HTMLButtonElement).disabled).toBe(true);
  });
});
