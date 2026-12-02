import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { AskEvent, AskStatus, NoteSummary, TranslateOutcome } from "../lib/types";
import { t } from "../i18n";
import { TranslateDialog, defaultTarget, doneNotice } from "./TranslateDialog";

const note: NoteSummary = {
  id: "n1",
  folder_id: null,
  kind: "doc",
  title: "Cardiologia",
  excerpt: "",
  pinned: false,
  created_at: 0,
  updated_at: 0,
  trashed: false,
};

const ready = {
  models: [],
  recommended: "qwen3-4b",
  ram: 0,
  cpus: 1,
  chosen: "qwen3-4b",
  server_found: true,
  cpu_ok: true,
  ready: true,
  starting: false,
  downloading: null,
  asking: false,
  error: null,
  cloud: false,
} as AskStatus;

function show(status: AskStatus, noteTranslate: Api["noteTranslate"], extra: Partial<Api> = {}) {
  let emit: (e: AskEvent) => void = () => {};
  const onDone = vi.fn();
  const api = {
    askStatus: () => Promise.resolve(status),
    noteTranslate,
    askCancel: vi.fn().mockResolvedValue(undefined),
    onAsk: (cb: (e: AskEvent) => void) => {
      emit = cb;
      return Promise.resolve(() => {});
    },
    ...extra,
  } as unknown as Api;
  const view = render(
    <ApiContext.Provider value={api}>
      <TranslateDialog note={note} onClose={() => {}} onDone={onDone} />
    </ApiContext.Provider>,
  );
  return { api, onDone, view, emit: (e: AskEvent) => act(() => emit(e)) };
}

describe("translate dialog", () => {
  it("says the new note is open only when it was opened", () => {
    expect(doneNotice(t, 0, true)).toBe("Tradução pronta: abri a nota nova.");
    expect(doneNotice(t, 0, false)).toBe("Tradução pronta: a nota nova está na lista de notas.");
    expect(doneNotice(t, 2, false)).toBe(
      "Tradução pronta: a nota nova está na lista de notas. 2 linhas ficaram iguais ao original.",
    );
  });

  it("offers a language other than the app's own first", () => {
    expect(defaultTarget("pt-BR")).toBe("en");
    expect(defaultTarget("en")).toBe("pt-BR");
  });

  it("translates, shows how far it got, and hands back the new note", async () => {
    let finish: (o: TranslateOutcome) => void = () => {};
    const noteTranslate = vi.fn(() => new Promise<TranslateOutcome>((r) => (finish = r)));
    const { onDone, emit } = show(ready, noteTranslate);
    const go = await screen.findByShadowRole("button", { name: "Traduzir" });
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
    fireEvent.click(go);
    expect(noteTranslate).toHaveBeenCalledWith("n1", "en", expect.any(Number));
    emit({ tipo: "carregando" });
    expect(await screen.findByShadowText("Carregando o modelo…")).toBeTruthy();
    // The part being worked on is named, from the first: none done yet is
    // part 1, and the last one done never reads as a part past the end.
    emit({ tipo: "traduzindo", feito: 0, total: 3 });
    expect(await screen.findByShadowText("Traduzindo: parte 1 de 3")).toBeTruthy();
    emit({ tipo: "traduzindo", feito: 1, total: 3 });
    expect(await screen.findByShadowText("Traduzindo: parte 2 de 3")).toBeTruthy();
    emit({ tipo: "traduzindo", feito: 3, total: 3 });
    expect(await screen.findByShadowText("Traduzindo: parte 3 de 3")).toBeTruthy();
    await act(async () => finish({ note_id: "n2", kept: 1 }));
    expect(onDone).toHaveBeenCalledWith("n2", 1);
  });

  it("can be stopped, and stopping is not reported as an error", async () => {
    let fail: (e: unknown) => void = () => {};
    const noteTranslate = vi.fn(
      (_id: string, _target: string, _job?: number) => new Promise<TranslateOutcome>((_, r) => (fail = r)),
    );
    const { api, onDone } = show(ready, noteTranslate);
    const go = await screen.findByShadowRole("button", { name: "Traduzir" });
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
    fireEvent.click(go);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Parar" }));
    // The stop names this translation, so it cannot reach a question that
    // took the model after the translation ended.
    const job = noteTranslate.mock.calls[0][2];
    expect(typeof job).toBe("number");
    expect(api.askCancel).toHaveBeenCalledWith(job);
    await act(async () => fail({ code: "question_cancelled", params: {} }));
    expect(onDone).not.toHaveBeenCalled();
    expect(screen.queryByShadowText("Pergunta cancelada.")).toBeNull();
    // A real failure is shown in the app's words.
    const again = await screen.findByShadowRole("button", { name: "Traduzir" });
    fireEvent.click(again);
    // Each translation has a tag of its own.
    expect(noteTranslate.mock.calls[1][2]).not.toBe(job);
    await act(async () => fail({ code: "translate_failed", params: {} }));
    expect(await screen.findByShadowText(/Nenhuma nota nova foi criada/)).toBeTruthy();
  });

  it("stops the translation when it leaves the screen, and reports nothing after", async () => {
    let finish: (o: TranslateOutcome) => void = () => {};
    const noteTranslate = vi.fn(
      (_id: string, _target: string, _job?: number) => new Promise<TranslateOutcome>((r) => (finish = r)),
    );
    const { api, onDone, view } = show(ready, noteTranslate);
    const go = await screen.findByShadowRole("button", { name: "Traduzir" });
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
    fireEvent.click(go);
    expect(api.askCancel).not.toHaveBeenCalled();
    view.unmount();
    expect(api.askCancel).toHaveBeenCalledTimes(1);
    expect(api.askCancel).toHaveBeenCalledWith(noteTranslate.mock.calls[0][2]);
    await act(async () => finish({ note_id: "n2", kept: 0 }));
    expect(onDone).not.toHaveBeenCalled();
  });

  it("does not stop anything when it leaves the screen with nothing running", async () => {
    const { api, view } = show(ready, vi.fn());
    await screen.findByShadowRole("button", { name: "Traduzir" });
    view.unmount();
    expect(api.askCancel).not.toHaveBeenCalled();
  });

  it("points to the model download when none is chosen", async () => {
    show({ ...ready, chosen: null }, vi.fn());
    expect(await screen.findByShadowText(/escolha e baixe um modelo, ou ligue a nuvem, em Pergunte às notas/)).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Traduzir" }).hasAttribute("disabled")).toBe(true);
  });
});
