import { describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { AskAnswer, AskEvent, AskStatus, ChatMessage } from "../lib/types";
import { AskDialog, answerShown, turnsOf } from "./AskDialog";
import { SensitiveOpenContext } from "../lib/sensitive";
import { t } from "../i18n";

const GiB = 1024 ** 3;
const models = [
  { id: "qwen3-1.7b", label: "Mínimo", note: "Rápido", bytes: 1_834_426_016, min_ram: 4 * GiB, fits: true, installed: false },
  { id: "qwen3-4b", label: "Leve", note: "Equilibrado", bytes: 2_497_280_256, min_ram: 8 * GiB, fits: true, installed: false },
  { id: "qwen3-8b", label: "Completo", note: "Melhor", bytes: 5_027_783_488, min_ram: 16 * GiB, fits: false, installed: false },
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
  cloud: false,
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
    askConversations: vi.fn().mockResolvedValue([]),
    askConversation: vi.fn().mockResolvedValue([]),
    cloudStatus: vi.fn().mockResolvedValue({ has_key: false, on: false, model: "claude-opus-5-5" }),
    onAsk: (cb: (e: AskEvent) => void) => {
      emit = cb;
      return Promise.resolve(() => {});
    },
    ...extra,
  } as unknown as Api;
  const view = (open: boolean, drawer = true) => (
    <ApiContext.Provider value={api}>
      <SensitiveOpenContext.Provider value={drawer}>
        <AskDialog open={open} onClose={() => {}} onOpenNote={onOpenNote} />
      </SensitiveOpenContext.Provider>
    </ApiContext.Provider>
  );
  const { rerender } = render(view(true));
  return {
    api,
    emit: (e: AskEvent) => act(() => emit(e)),
    close: () => rerender(view(false)),
    reopen: () => rerender(view(true)),
    /** The drawer of sensitive notes closes with the dialog open. */
    shut: () => rerender(view(true, false)),
    /** The dialog shown or hidden, with the drawer open or closed. */
    set: (open: boolean, drawer: boolean) => rerender(view(open, drawer)),
  };
}

/** Asks when the follow-up is and waits for an answer the conversation
 * could not keep. */
async function askNotKept(emit: (e: AskEvent) => unknown) {
  fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), { target: { value: "Quando é o retorno?" } });
  fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
  emit({ tipo: "texto", texto: "Em março." });
  expect(await screen.findByShadowText(t("ask:not_kept"))).toBeTruthy();
}

/** Shows the dialog on a kept conversation "c1", whose questions get `answer`. */
function showOnConversation(answer: AskAnswer) {
  const askConversation = vi.fn().mockResolvedValue([]);
  const shown = show(ready, {
    askConversations: vi.fn().mockResolvedValue([{ id: "c1", title: "", excerpt: "", created_at: 1, updated_at: 1 }]),
    askConversation,
    askQuestion: vi.fn().mockResolvedValue(answer),
    memoryList: vi.fn().mockResolvedValue([]),
  });
  return { ...shown, askConversation };
}

/** Goes to the memories and back, and waits for the conversation to be read
 * again. */
async function throughTheMemories(askConversation: ReturnType<typeof vi.fn>) {
  fireEvent.click(screen.getByShadowRole("button", { name: "Lembranças" }));
  fireEvent.click(await screen.findByShadowRole("button", { name: "Voltar às perguntas" }));
  await waitFor(() => expect(askConversation).toHaveBeenCalledTimes(2));
  expect(askConversation).toHaveBeenLastCalledWith("c1", false);
}

/** A conversation whose answer came from a guarded note, as Rust shows it
 * while the drawer is open. */
const guardedTurn: ChatMessage[] = [
  { id: "1", role: "user", text: "E a pressão?", at: 1 },
  { id: "2", role: "assistant", text: "180 por 110 [1].", at: 2 },
];

/**
 * The dialog showing a guarded answer, ready for the drawer to close: the
 * conversation is read once, and every read after it never comes back.
 */
async function showGuarded() {
  const askConversation = vi
    .fn()
    .mockResolvedValueOnce(guardedTurn)
    .mockReturnValue(new Promise<never>(() => {}));
  const askConversations = vi
    .fn()
    .mockResolvedValue([{ id: "c1", title: "E a pressão?", excerpt: "", created_at: 1, updated_at: 2 }]);
  const shown = show(ready, { askConversations, askConversation });
  const log = await screen.findByShadowRole("log", { name: "Conversa" });
  expect(within(log).getByShadowText("180 por 110", { exact: false })).toBeTruthy();
  return { ...shown, askConversation };
}

describe("ask dialog", () => {
  it("first offers the models, marking the one this computer suits", async () => {
    const askDownload = vi.fn().mockResolvedValue(undefined);
    show(base, { askDownload });
    const row = await screen.findByShadowRole("group", { name: "Leve" });
    expect(within(row).getByShadowText("Recomendado")).toBeTruthy();
    expect(screen.getByShadowText(/Este computador tem 8 GB de memória e 8 processadores/)).toBeTruthy();
    // The 16 GB model warns on an 8 GB computer; the warning follows what
    // Rust says fits, not a comparison made here.
    within(screen.getByShadowRole("group", { name: "Completo" })).getByShadowText(/deve ficar lento/);
    expect(within(row).queryByShadowText(/deve ficar lento/)).toBeNull();
    fireEvent.click(within(row).getByShadowRole("button", { name: "Baixar" }));
    await waitFor(() => expect(askDownload).toHaveBeenCalledWith("qwen3-4b"));
    expect(screen.queryByShadowLabelText("Sua pergunta")).toBeNull();
  });

  it("does not call a model slow when Rust says it fits, though the memory shown is below its minimum", async () => {
    // A 16 GB laptop shows about 14 GiB. Comparing ram with min_ram here
    // would warn on the 16 GB model; the backend's fits says it is fine.
    show({
      ...base,
      ram: 14 * GiB,
      models: models.map((m) => ({ ...m, fits: true })),
      recommended: "qwen3-8b",
    });
    const row = await screen.findByShadowRole("group", { name: "Completo" });
    expect(within(row).getByShadowText("Recomendado")).toBeTruthy();
    expect(within(row).queryByShadowText(/deve ficar lento/)).toBeNull();
  });

  it("shows the download and lets it be cancelled", async () => {
    const askCancelDownload = vi.fn().mockResolvedValue(undefined);
    show({ ...base, downloading: ["qwen3-4b", 1_000_000_000, 2_497_280_256] }, { askCancelDownload });
    await screen.findByShadowText("Baixando: 1.000 MB de 2.497 MB");
    fireEvent.click(screen.getByShadowRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(askCancelDownload).toHaveBeenCalled());
  });

  it("streams the answer, links each citation and opens the note it names", async () => {
    let finish: (a: AskAnswer) => void = () => {};
    const askQuestion = vi.fn(() => new Promise<AskAnswer>((r) => (finish = r)));
    const onOpenNote = vi.fn();
    const { api, emit } = show(ready, { askQuestion }, onOpenNote);
    await waitFor(() => expect(api.askPrepare).toHaveBeenCalled());

    fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), {
      target: { value: "Quando volto ao cardiologista?" },
    });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenCalledWith("Quando volto ao cardiologista?", null));

    emit({ tipo: "carregando" });
    await screen.findByShadowText(/Carregando o modelo na memória/);
    const sources = [
      { n: 1, note_id: "n-cardio", title: "Consulta", seq: 0, text: "Voltar ao cardiologista em março" },
      { n: 2, note_id: "n-bolo", title: "Bolo", seq: 0, text: "Receita de bolo" },
    ];
    emit({ tipo: "fontes", fontes: sources });
    emit({ tipo: "texto", texto: "Em março " });
    emit({ tipo: "texto", texto: "[1]." });
    const chip = await screen.findByShadowRole("button", { name: "Fonte 1: Consulta" });
    expect(screen.queryByShadowText(/Carregando o modelo/)).toBeNull();
    expect(screen.getByShadowRole("button", { name: "Parar" })).toBeTruthy();

    await act(async () => finish({ cited: [1], not_found: false, conversation: "c1", remembered: false }));
    await screen.findByShadowRole("button", { name: "Perguntar" });
    const list = screen.getByShadowRole("list", { name: "Trechos lidos" });
    expect(within(list).getByShadowText("[2] Bolo")).toBeTruthy();

    fireEvent.click(chip);
    expect(onOpenNote).toHaveBeenCalledWith("n-cardio");
  });

  it("stops an answer without calling it an error", async () => {
    let fail: (e: unknown) => void = () => {};
    const askQuestion = vi.fn(() => new Promise<AskAnswer>((_, r) => (fail = r)));
    const askCancel = vi.fn().mockResolvedValue(undefined);
    show(ready, { askQuestion, askCancel });
    fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), { target: { value: "senha?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Parar" }));
    expect(askCancel).toHaveBeenCalled();
    await act(async () => fail({ code: "question_cancelled" }));
    await screen.findByShadowRole("button", { name: "Perguntar" });
    expect(screen.queryByShadowRole("alert")).toBeNull();
  });

  it("stops a running question when the dialog closes", async () => {
    const askQuestion = vi.fn(() => new Promise<never>(() => {}));
    const askCancel = vi.fn().mockResolvedValue(undefined);
    const { close } = show(ready, { askQuestion, askCancel });
    fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), { target: { value: "senha?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await screen.findByShadowRole("button", { name: "Parar" });
    close();
    await waitFor(() => expect(askCancel).toHaveBeenCalled());
  });

  it("stops a running question and reads the conversation again when the drawer closes", async () => {
    const held: ChatMessage[] = [
      { id: "1", role: "user", text: "E a pressão?", at: 1 },
      { id: "2", role: "assistant", text: "", held: true, at: 2 },
    ];
    const askConversation = vi.fn().mockResolvedValueOnce(guardedTurn).mockResolvedValue(held);
    const askConversations = vi
      .fn()
      .mockResolvedValue([{ id: "c1", title: "E a pressão?", excerpt: "", created_at: 1, updated_at: 2 }]);
    const askQuestion = vi.fn(() => new Promise<never>(() => {}));
    const askCancel = vi.fn().mockResolvedValue(undefined);
    const { emit, shut } = show(ready, { askConversations, askConversation, askQuestion, askCancel });
    const log = await screen.findByShadowRole("log", { name: "Conversa" });
    expect(within(log).getByShadowText("180 por 110", { exact: false })).toBeTruthy();

    fireEvent.input(screen.getByShadowLabelText("Sua pergunta"), { target: { value: "E o exame?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await screen.findByShadowRole("button", { name: "Parar" });
    emit({ tipo: "texto", texto: "Silva tem" });
    expect(await screen.findByShadowText("Silva tem", { exact: false })).toBeTruthy();

    shut();
    await waitFor(() => expect(askCancel).toHaveBeenCalled());
    await waitFor(() => expect(askConversation).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByShadowText("180 por 110", { exact: false })).toBeNull());
    expect(screen.queryByShadowText("Silva tem", { exact: false })).toBeNull();
    expect(await screen.findByShadowText(t("ask:held"))).toBeTruthy();
    // A piece still on its way is dropped.
    emit({ tipo: "texto", texto: "Silva tem 180" });
    expect(screen.queryByShadowText("Silva tem 180", { exact: false })).toBeNull();
  });

  it("takes a guarded answer off the screen when the drawer closes, before the conversation is read again", async () => {
    // The second read never comes back: what was shown goes all the same.
    const { askConversation, shut } = await showGuarded();

    shut();
    await waitFor(() => expect(askConversation).toHaveBeenCalledTimes(2));
    expect(screen.queryByShadowText("180 por 110", { exact: false })).toBeNull();
  });

  it("asks through the cloud without a model on this computer, and says so", async () => {
    const askQuestion = vi.fn().mockResolvedValue({ conversation: "c1", cited: [], not_found: true, remembered: false });
    const askPrepare = vi.fn().mockResolvedValue(undefined);
    // No model, no server, an old processor: the cloud needs none of them.
    show({ ...base, server_found: false, cpu_ok: false, cloud: true, ready: true }, { askQuestion, askPrepare });
    const field = await screen.findByShadowLabelText("Sua pergunta");
    expect(screen.getByShadowText("As respostas vêm da nuvem da Anthropic, com a sua chave.")).toBeTruthy();
    expect(screen.queryByShadowText(/llama-server/)).toBeNull();
    expect(screen.queryByShadowText(/AVX2/)).toBeNull();
    fireEvent.input(field, { target: { value: "Quando é o retorno?" } });
    const go = screen.getByShadowRole("button", { name: "Perguntar" });
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
    fireEvent.click(go);
    await waitFor(() => expect(askQuestion).toHaveBeenCalled());
    // Nothing to warm up on this computer.
    expect(askPrepare).not.toHaveBeenCalled();
  });

  it("offers the cloud beside the models", async () => {
    show(base);
    expect(await screen.findByShadowRole("region", { name: "Nuvem, com a sua chave" })).toBeTruthy();
  });

  it("says when the processor cannot run the model", async () => {
    show({ ...ready, cpu_ok: false });
    await screen.findByShadowText(/não tem as instruções \(AVX2\)/);
    expect((screen.getByShadowRole("button", { name: "Perguntar" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("says when this installation has no server to run the model", async () => {
    show({ ...ready, server_found: false });
    await screen.findByShadowText(/não trouxe o llama-server/);
    expect((screen.getByShadowRole("button", { name: "Perguntar" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("picks up the latest conversation and keeps asking in it", async () => {
    const kept: ChatMessage[] = [
      { id: "1", role: "user", text: "Quando volto ao cardiologista?", at: 1 },
      {
        id: "2",
        role: "assistant",
        text: "Em março [1].",
        sources: [{ n: 1, note_id: "n-cardio", title: "Consulta", seq: 0 }],
        cited: [1],
        at: 2,
      },
    ];
    const askConversations = vi.fn().mockResolvedValue([
      { id: "c-new", title: "Quando volto ao cardiologista?", excerpt: "Em março [1].", created_at: 1, updated_at: 2 },
      { id: "c-old", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
    ]);
    const askConversation = vi.fn().mockResolvedValue(kept);
    const askQuestion = vi.fn().mockResolvedValue({ cited: [], not_found: true, conversation: "c-new", remembered: false });
    const onOpenNote = vi.fn();
    show(ready, { askConversations, askConversation, askQuestion }, onOpenNote);

    const log = await screen.findByShadowRole("log", { name: "Conversa" });
    expect(askConversation).toHaveBeenCalledWith("c-new", false);
    expect(within(log).getByShadowText("Quando volto ao cardiologista?")).toBeTruthy();
    // An old citation still opens its note.
    fireEvent.click(within(log).getByShadowRole("button", { name: "Fonte 1: Consulta" }));
    expect(onOpenNote).toHaveBeenCalledWith("n-cardio");

    fireEvent.input(screen.getByShadowLabelText("Sua pergunta"), { target: { value: "E o exame?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenCalledWith("E o exame?", "c-new"));

    // A new conversation starts empty and asks without one.
    fireEvent.click(screen.getByShadowRole("button", { name: "Nova conversa" }));
    expect(screen.queryByShadowRole("log", { name: "Conversa" })).toBeNull();
    fireEvent.input(screen.getByShadowLabelText("Sua pergunta"), { target: { value: "Receita?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenLastCalledWith("Receita?", null));
  });

  it("drops a guarded answer when the drawer closes with the dialog hidden", async () => {
    // Read again on reopening, the conversation never comes back: what the
    // dialog kept from before the close must not show meanwhile.
    const { askConversation, set } = await showGuarded();

    set(false, true);
    set(false, false);
    set(true, false);
    await waitFor(() => expect(askConversation).toHaveBeenCalledTimes(2));
    expect(screen.queryByShadowText("180 por 110", { exact: false })).toBeNull();
  });

  it("drops a list read with the drawer open that lands after it closes", async () => {
    let land: (list: unknown) => void = () => {};
    const askConversations = vi
      .fn()
      .mockReturnValueOnce(new Promise((resolve) => (land = resolve)))
      .mockReturnValue(new Promise<never>(() => {}));
    const { shut } = show(ready, { askConversations });
    await waitFor(() => expect(askConversations).toHaveBeenCalledTimes(1));

    shut();
    // The close reads the list again, held, and the first read lands late
    // with the last line of a guarded answer.
    await waitFor(() => expect(askConversations).toHaveBeenCalledTimes(2));
    await act(async () => {
      land([{ id: "c1", title: "E a pressão?", excerpt: "180 por 110", created_at: 1, updated_at: 2 }]);
    });
    fireEvent.click(screen.getByShadowRole("button", { name: "Conversas" }));
    await waitFor(() => expect(askConversations).toHaveBeenCalledTimes(3));
    expect(screen.queryByShadowText("180 por 110", { exact: false })).toBeNull();
  });

  it("reads the conversation again when the drawer closes after the list but before it", async () => {
    // The list has landed and the latest conversation is on its way: the
    // close must start over and not leave it to the stale read.
    let arrive: (messages: ChatMessage[]) => void = () => {};
    const askConversation = vi
      .fn()
      .mockReturnValueOnce(new Promise((resolve) => (arrive = resolve)))
      .mockResolvedValue([guardedTurn[0]]);
    const { shut } = show(ready, {
      askConversation,
      askConversations: vi
        .fn()
        .mockResolvedValue([{ id: "c1", title: "E a pressão?", excerpt: "", created_at: 1, updated_at: 2 }]),
    });
    await waitFor(() => expect(askConversation).toHaveBeenCalledTimes(1));

    shut();
    await waitFor(() => expect(askConversation).toHaveBeenCalledTimes(2));
    expect(askConversation).toHaveBeenLastCalledWith("c1", true);
    await act(async () => arrive(guardedTurn));
    expect(screen.queryByShadowText("180 por 110", { exact: false })).toBeNull();
  });

  it("leaves the conversation picked over a resume on its way when the drawer closes", async () => {
    // The latest conversation "c1" is still loading when the person picks
    // "c2": the close reads "c2" again, not the resume it took over from.
    const askConversation = vi
      .fn()
      .mockReturnValueOnce(new Promise<never>(() => {}))
      .mockResolvedValue([]);
    const askConversations = vi.fn().mockResolvedValue([
      { id: "c1", title: "E a pressão?", excerpt: "", created_at: 1, updated_at: 2 },
      { id: "c2", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
    ]);
    const { shut } = show(ready, { askConversation, askConversations });
    await waitFor(() => expect(askConversation).toHaveBeenCalledWith("c1", false));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Conversas" }));
    const rows = await screen.findByShadowRole("list", { name: "Conversas" });
    fireEvent.click(within(rows).getByShadowText("Bolo"));
    await waitFor(() => expect(askConversation).toHaveBeenCalledTimes(2));
    expect(askConversation).toHaveBeenLastCalledWith("c2", false);

    shut();
    await waitFor(() => expect(askConversation).toHaveBeenCalledTimes(3));
    expect(askConversation).toHaveBeenLastCalledWith("c2", true);
  });

  it("reads the conversation picked again when the drawer closes before it arrives", async () => {
    // "c1" is shown and the person picks "c2", whose read is slow: the
    // close drops that read and reads "c2" again as closed, not "c1".
    const askConversation = vi
      .fn()
      .mockResolvedValueOnce(guardedTurn)
      .mockReturnValueOnce(new Promise<never>(() => {}))
      .mockResolvedValue([{ id: "9", role: "user", text: "Receita de bolo?", at: 9 }]);
    const askConversations = vi.fn().mockResolvedValue([
      { id: "c1", title: "E a pressão?", excerpt: "", created_at: 1, updated_at: 2 },
      { id: "c2", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
    ]);
    const { shut } = show(ready, { askConversation, askConversations });
    const log = await screen.findByShadowRole("log", { name: "Conversa" });
    expect(within(log).getByShadowText("180 por 110", { exact: false })).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Conversas" }));
    const rows = await screen.findByShadowRole("list", { name: "Conversas" });
    fireEvent.click(within(rows).getByShadowText("Bolo"));
    await waitFor(() => expect(askConversation).toHaveBeenCalledTimes(2));
    expect(askConversation).toHaveBeenLastCalledWith("c2", false);

    shut();
    await waitFor(() => expect(askConversation).toHaveBeenCalledTimes(3));
    expect(askConversation).toHaveBeenLastCalledWith("c2", true);
    expect(await screen.findByShadowText("Receita de bolo?", { exact: false })).toBeTruthy();
    expect(screen.queryByShadowText("180 por 110", { exact: false })).toBeNull();
  });

  it("reads the conversations as closed while the window shows the drawer closed", async () => {
    const askConversations = vi.fn().mockResolvedValue([]);
    const { set } = show(ready, { askConversations });
    await waitFor(() => expect(askConversations).toHaveBeenCalledWith(false));
    set(false, false);
    set(true, false);
    await waitFor(() => expect(askConversations).toHaveBeenLastCalledWith(true));
  });

  it("says when a conversation could not be read, in place of its last line", async () => {
    const askConversations = vi.fn().mockResolvedValue([
      { id: "c1", title: "E a pressão?", excerpt: "", created_at: 1, updated_at: 2, unreadable: true },
    ]);
    show(ready, { askConversations });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Conversas" }));
    const rows = await screen.findByShadowRole("list", { name: "Conversas" });
    expect(within(rows).getByShadowText(t("ask:conversation_unreadable"))).toBeTruthy();
    expect(within(rows).getByShadowText("E a pressão?")).toBeTruthy();
  });

  it("lists the conversations and deletes one only after asking", async () => {
    const list = [
      { id: "c1", title: "Quando volto?", excerpt: "Em março", created_at: 1, updated_at: 2 },
      { id: "c2", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
    ];
    const askConversations = vi.fn().mockResolvedValue(list);
    const askDeleteConversation = vi.fn().mockResolvedValue(undefined);
    show(ready, { askConversations, askDeleteConversation });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Conversas" }));
    const rows = await screen.findByShadowRole("list", { name: "Conversas" });
    expect(within(rows).getByShadowText("Bolo")).toBeTruthy();

    fireEvent.click(within(rows).getByShadowRole("button", { name: "Apagar a conversa “Bolo”" }));
    expect(askDeleteConversation).not.toHaveBeenCalled();
    await screen.findByShadowText("Apagar “Bolo”?");
    askConversations.mockResolvedValue([list[0]]);
    fireEvent.click(screen.getByShadowRole("button", { name: "Apagar" }));
    await waitFor(() => expect(askDeleteConversation).toHaveBeenCalledWith("c2"));
    await waitFor(() => expect(screen.queryByShadowText("Bolo")).toBeNull());
  });

  it("keeps the conversations and memories open without a model", async () => {
    const askConversations = vi.fn().mockResolvedValue([
      { id: "c1", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
    ]);
    const memoryList = vi.fn().mockResolvedValue([{ id: "f1", text: "Me chame de Luiz", created_at: 1, updated_at: 1 }]);
    show(base, { askConversations, memoryList });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Conversas" }));
    const rows = await screen.findByShadowRole("list", { name: "Conversas" });
    expect(within(rows).getByShadowRole("button", { name: "Apagar a conversa “Bolo”" })).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Voltar às perguntas" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Lembranças" }));
    const list = await screen.findByShadowRole("list", { name: "Lembranças" });
    expect(within(list).getByShadowText("Me chame de Luiz")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Nova conversa" })).toBeNull();
  });

  it("drops a conversation that finishes loading after a new one was started", async () => {
    let finish: (m: ChatMessage[]) => void = () => {};
    const askConversations = vi.fn().mockResolvedValue([
      { id: "c-old", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
    ]);
    const askConversation = vi.fn(() => new Promise<ChatMessage[]>((r) => (finish = r)));
    const askQuestion = vi.fn().mockResolvedValue({ cited: [], not_found: true, conversation: "c-new", remembered: false });
    show(ready, { askConversations, askConversation, askQuestion });
    await waitFor(() => expect(askConversation).toHaveBeenCalledWith("c-old", false));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Nova conversa" }));
    await act(async () => {
      finish([
        { id: "1", role: "user", text: "Bolo de cenoura?", at: 1 },
        { id: "2", role: "assistant", text: "Com cobertura.", at: 2 },
      ]);
    });
    expect(screen.queryByShadowRole("log", { name: "Conversa" })).toBeNull();
    fireEvent.input(screen.getByShadowLabelText("Sua pergunta"), { target: { value: "Receita?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenCalledWith("Receita?", null));
  });

  it("shows nothing when the conversation it showed is gone on reopening", async () => {
    const askConversations = vi.fn().mockResolvedValue([
      { id: "c1", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
    ]);
    const askConversation = vi.fn().mockResolvedValue([
      { id: "1", role: "user", text: "Bolo de cenoura?", at: 1 },
      { id: "2", role: "assistant", text: "Com cobertura.", at: 2 },
    ]);
    const askQuestion = vi.fn().mockResolvedValue({ cited: [], not_found: true, conversation: "c9", remembered: false });
    const { close, reopen } = show(ready, { askConversations, askConversation, askQuestion });
    await screen.findByShadowRole("log", { name: "Conversa" });
    close();
    // Deleted on another device while the dialog was closed.
    askConversations.mockResolvedValue([]);
    reopen();
    await waitFor(() => expect(askConversations).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByShadowRole("log", { name: "Conversa" })).toBeNull());
    fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), { target: { value: "Oi?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenCalledWith("Oi?", null));
  });

  it("reads a kept conversation without a model", async () => {
    const askConversations = vi.fn().mockResolvedValue([
      { id: "c1", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
    ]);
    const askConversation = vi.fn().mockResolvedValue([
      { id: "1", role: "user", text: "Bolo de cenoura?", at: 1 },
      { id: "2", role: "assistant", text: "Com cobertura.", at: 2 },
    ]);
    show(base, { askConversations, askConversation });
    const log = await screen.findByShadowRole("log", { name: "Conversa" });
    expect(within(log).getByShadowText("Bolo de cenoura?")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Conversas" }));
    const rows = await screen.findByShadowRole("list", { name: "Conversas" });
    fireEvent.click(within(rows).getByShadowText("Bolo"));
    await screen.findByShadowRole("log", { name: "Conversa" });
    expect(screen.queryByShadowLabelText("Sua pergunta")).toBeNull();
  });

  it("keeps the conversations in reach after removing the chosen model", async () => {
    let status = ready;
    const askRemove = vi.fn(() => {
      status = base;
      return Promise.resolve();
    });
    show(ready, { askStatus: () => Promise.resolve(status), askRemove });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Modelos" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Apagar" }));
    await waitFor(() => expect(askRemove).toHaveBeenCalledWith("qwen3-4b"));
    await screen.findByShadowRole("button", { name: "Conversas" });
    expect(screen.getByShadowRole("button", { name: "Lembranças" })).toBeTruthy();
  });

  it("keeps a deleted conversation gone whichever finishes first, its load or its delete", async () => {
    for (const order of ["delete first", "load first"] as const) {
      const list = [
        { id: "c1", title: "Quando volto?", excerpt: "Em março", created_at: 1, updated_at: 2 },
        { id: "c2", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
      ];
      let finishLoad: (m: ChatMessage[]) => void = () => {};
      let finishDelete: () => void = () => {};
      const askConversations = vi.fn().mockResolvedValue(list);
      const askConversation = vi.fn((id: string) =>
        id === "c1"
          ? Promise.resolve<ChatMessage[]>([
              { id: "1", role: "user", text: "Quando volto?", at: 1 },
              { id: "2", role: "assistant", text: "Em março.", at: 2 },
            ])
          : new Promise<ChatMessage[]>((r) => (finishLoad = r)),
      );
      const askDeleteConversation = vi.fn(() => new Promise<void>((r) => (finishDelete = r)));
      const { close } = show(ready, { askConversations, askConversation, askDeleteConversation });
      await screen.findByShadowText("Em março.");
      fireEvent.click(screen.getByShadowRole("button", { name: "Conversas" }));
      const rows = await screen.findByShadowRole("list", { name: "Conversas" });
      fireEvent.click(within(rows).getByShadowText("Bolo"));
      await waitFor(() => expect(askConversation).toHaveBeenCalledWith("c2", false));
      fireEvent.click(within(rows).getByShadowRole("button", { name: "Apagar a conversa “Bolo”" }));
      askConversations.mockResolvedValue([list[0]]);
      fireEvent.click(await screen.findByShadowRole("button", { name: "Apagar" }));
      await waitFor(() => expect(askDeleteConversation).toHaveBeenCalledWith("c2"));
      const bolo: ChatMessage[] = [
        { id: "3", role: "user", text: "Bolo de cenoura?", at: 3 },
        { id: "4", role: "assistant", text: "Com cobertura.", at: 4 },
      ];
      await act(async () => {
        if (order === "delete first") {
          finishDelete();
          await Promise.resolve();
          finishLoad(bolo);
        } else {
          finishLoad(bolo);
          await Promise.resolve();
          finishDelete();
        }
      });
      await waitFor(() => expect(screen.queryByShadowText("Bolo")).toBeNull());
      fireEvent.click(screen.getByShadowRole("button", { name: "Voltar às perguntas" }));
      await screen.findByShadowText("Em março.");
      expect(screen.queryByShadowText("Com cobertura.")).toBeNull();
      close();
      cleanup();
    }
  });

  it("keeps a deleted conversation gone when an older read of the list ends last", async () => {
    const list = [
      { id: "c1", title: "Quando volto?", excerpt: "Em março", created_at: 1, updated_at: 2 },
      { id: "c2", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
    ];
    let finishOld: (l: typeof list) => void = () => {};
    const askConversations = vi
      .fn()
      .mockResolvedValueOnce(list)
      .mockImplementationOnce(() => new Promise<typeof list>((r) => (finishOld = r)))
      .mockResolvedValue([list[0]]);
    const askDeleteConversation = vi.fn().mockResolvedValue(undefined);
    show(ready, { askConversations, askDeleteConversation });
    await waitFor(() => expect(askConversations).toHaveBeenCalledTimes(1));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Conversas" }));
    const rows = await screen.findByShadowRole("list", { name: "Conversas" });
    fireEvent.click(within(rows).getByShadowRole("button", { name: "Apagar a conversa “Bolo”" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Apagar" }));
    await waitFor(() => expect(askConversations).toHaveBeenCalledTimes(3));
    await waitFor(() => expect(screen.queryByShadowText("Bolo")).toBeNull());
    // The read started before the delete arrives now, with Bolo still in it.
    await act(async () => finishOld(list));
    expect(screen.queryByShadowText("Bolo")).toBeNull();
  });

  it("leaves the reopened conversation alone when an older question replies late", async () => {
    let reply: (a: AskAnswer) => void = () => {};
    const askQuestion = vi
      .fn()
      .mockImplementationOnce(() => new Promise<AskAnswer>((r) => (reply = r)))
      .mockResolvedValue({ cited: [], not_found: true, conversation: "c-other", remembered: false });
    const askCancel = vi.fn().mockResolvedValue(undefined);
    const askConversations = vi
      .fn()
      .mockResolvedValueOnce([])
      .mockResolvedValue([{ id: "c-other", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 }]);
    const askConversation = vi.fn().mockResolvedValue([
      { id: "1", role: "user", text: "Bolo de cenoura?", at: 1 },
      { id: "2", role: "assistant", text: "Com cobertura.", at: 2 },
    ]);
    const { close, reopen } = show(ready, { askQuestion, askCancel, askConversations, askConversation });
    fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), { target: { value: "Senha do wifi?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenCalledWith("Senha do wifi?", null));
    close();
    reopen();
    await screen.findByShadowText("Com cobertura.");
    // The first question finished anyway and was kept in a conversation
    // of its own; the one shown now is still the reopened one.
    await act(async () => reply({ cited: [], not_found: true, conversation: "c-new", remembered: false }));
    fireEvent.input(screen.getByShadowLabelText("Sua pergunta"), { target: { value: "E a receita?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenLastCalledWith("E a receita?", "c-other"));
  });

  it("drops the old turns when the answer had to start a new conversation", async () => {
    const askConversations = vi.fn().mockResolvedValue([
      { id: "c-old", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 },
    ]);
    const askConversation = vi.fn().mockResolvedValue([
      { id: "1", role: "user", text: "Bolo de cenoura?", at: 1 },
      { id: "2", role: "assistant", text: "Com cobertura.", at: 2 },
    ]);
    // Deleted on another device: the backend kept the answer in a new one.
    const askQuestion = vi.fn().mockResolvedValue({ cited: [], not_found: true, conversation: "c-fresh", remembered: false });
    show(ready, { askConversations, askConversation, askQuestion });
    await screen.findByShadowText("Com cobertura.");
    fireEvent.input(screen.getByShadowLabelText("Sua pergunta"), { target: { value: "Receita?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenCalledWith("Receita?", "c-old"));
    await waitFor(() => expect(screen.queryByShadowText("Com cobertura.")).toBeNull());
    fireEvent.input(screen.getByShadowLabelText("Sua pergunta"), { target: { value: "E o forno?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenLastCalledWith("E o forno?", "c-fresh"));
  });

  it("keeps the pieces of an older question off the conversation opened since", async () => {
    const askQuestion = vi.fn(() => new Promise<never>(() => {}));
    const askCancel = vi.fn().mockResolvedValue(undefined);
    const askConversations = vi
      .fn()
      .mockResolvedValueOnce([])
      .mockResolvedValue([{ id: "c-other", title: "Bolo", excerpt: "Cenoura", created_at: 0, updated_at: 0 }]);
    const askConversation = vi.fn().mockResolvedValue([
      { id: "1", role: "user", text: "Bolo de cenoura?", at: 1 },
      { id: "2", role: "assistant", text: "Com cobertura.", at: 2 },
    ]);
    const { emit, close, reopen } = show(ready, { askQuestion, askCancel, askConversations, askConversation });
    fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), { target: { value: "Lembre que moro em Campinas" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenCalled());
    close();
    reopen();
    await screen.findByShadowText("Com cobertura.");
    // The old question goes on in the background, and its pieces still come.
    emit({ tipo: "fontes", fontes: [] });
    emit({ tipo: "texto", texto: "Senha antiga" });
    emit({ tipo: "lembrado", fato: "Moro em Campinas" });
    expect(screen.queryByShadowText(t("ask:remembered", { fact: "Moro em Campinas" }))).toBeNull();
    expect(screen.queryByShadowText(/Senha antiga/)).toBeNull();
    expect(screen.getByShadowText("Com cobertura.")).toBeTruthy();
  });

  it("shows a kept memory as one from the first moment, not as a bare answer", async () => {
    const askQuestion = vi.fn(() => new Promise<never>(() => {}));
    const { emit } = show(ready, { askQuestion });
    fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), {
      target: { value: "Lembre que moro em Campinas" },
    });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    emit({ tipo: "fontes", fontes: [] });
    emit({ tipo: "lembrado", fato: "Moro em Campinas" });
    // The reply has not come back yet, and the sentence is already whole.
    expect(await screen.findByShadowText(t("ask:remembered", { fact: "Moro em Campinas" }))).toBeTruthy();
  });

  it("says when an answer could not be kept in the conversation", async () => {
    const askQuestion = vi.fn().mockResolvedValue({ cited: [], not_found: false, conversation: "", remembered: true });
    show(ready, { askQuestion });
    fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), {
      target: { value: "Lembre que moro em Campinas" },
    });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    expect(await screen.findByShadowText(t("ask:not_kept"))).toBeTruthy();
  });

  it("keeps marking an answer that was not kept once it joins the thread", async () => {
    const askQuestion = vi
      .fn()
      .mockResolvedValueOnce({ cited: [], not_found: false, conversation: "", remembered: false })
      .mockResolvedValueOnce({ cited: [], not_found: false, conversation: "c1", remembered: false });
    const { emit } = show(ready, { askQuestion });
    await askNotKept(emit);
    fireEvent.input(screen.getByShadowLabelText("Sua pergunta"), { target: { value: "E o exame?" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    await waitFor(() => expect(askQuestion).toHaveBeenCalledTimes(2));
    const log = await screen.findByShadowRole("log", { name: "Conversa" });
    await waitFor(() => expect(within(log).getByShadowText(t("ask:not_kept"))).toBeTruthy());
    expect(within(log).getByShadowText("Quando é o retorno?")).toBeTruthy();
  });

  it("opens what the assistant remembers", async () => {
    const memoryList = vi.fn().mockResolvedValue([{ id: "f1", text: "Me chame de Luiz", created_at: 1, updated_at: 1 }]);
    show(ready, { memoryList });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Lembranças" }));
    const list = await screen.findByShadowRole("list", { name: "Lembranças" });
    expect(within(list).getByShadowText("Me chame de Luiz")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Voltar às perguntas" }));
    await screen.findByShadowLabelText("Sua pergunta");
  });

  // Back from the memories, a memory forgotten there must leave the
  // conversation too: the thread is read again, and the live answer that
  // showed the memory goes.
  it("reads the conversation again on the way back from the memories", async () => {
    const answer = { cited: [], not_found: false, conversation: "c1", remembered: true };
    const { emit, askConversation } = showOnConversation(answer);
    fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), {
      target: { value: "Lembre que moro em Campinas" },
    });
    fireEvent.click(screen.getByShadowRole("button", { name: "Perguntar" }));
    emit({ tipo: "lembrado", fato: "Moro em Campinas" });
    const said = t("ask:remembered", { fact: "Moro em Campinas" });
    expect(await screen.findByShadowText(said)).toBeTruthy();
    await throughTheMemories(askConversation);
    await waitFor(() => expect(screen.queryByShadowText(said)).toBeNull());
  });

  it("keeps an answer the conversation could not keep on the way back from the memories", async () => {
    const answer = { cited: [], not_found: false, conversation: "", remembered: false };
    const { emit, askConversation } = showOnConversation(answer);
    await askNotKept(emit);
    await throughTheMemories(askConversation);
    expect(await screen.findByShadowText("Em março.")).toBeTruthy();
  });
});

describe("turnsOf", () => {
  it("pairs each question with the answer that followed it", () => {
    const m = (role: "user" | "assistant", text: string): ChatMessage => ({ id: text, role, text, at: 0 });
    expect(turnsOf([m("user", "a"), m("assistant", "1"), m("user", "b"), m("user", "c"), m("assistant", "3")])).toEqual([
      { question: "a", text: "1", sources: [] },
      { question: "b", text: "", sources: [] },
      { question: "c", text: "3", sources: [] },
    ]);
  });

  it("marks an answer drawn from a note deleted since, and shows the word in its place", () => {
    const turns = turnsOf([
      { id: "1", role: "user", text: "E a consulta?", at: 0 },
      { id: "2", role: "assistant", text: "", forgotten: true, at: 0 },
    ]);
    expect(turns).toEqual([{ question: "E a consulta?", text: "", sources: [], forgotten: true }]);
    expect(answerShown(turns[0]!, t)).toBe(t("ask:forgotten"));
    expect(answerShown({ question: "q", text: "Em março.", sources: [] }, t)).toBe("Em março.");
  });

  it("marks an answer drawn from a sensitive note while they are closed, and says how to see it", () => {
    const turns = turnsOf([
      { id: "1", role: "user", text: "E a pressão?", at: 0 },
      { id: "2", role: "assistant", text: "", held: true, at: 0 },
    ]);
    expect(turns).toEqual([{ question: "E a pressão?", text: "", sources: [], held: true }]);
    expect(answerShown(turns[0]!, t)).toBe(t("ask:held"));
  });
});
