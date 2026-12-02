import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import { vaultLocks } from "../lib/session";
import type { AskStatus, BoardOutcome } from "../lib/types";
import { t } from "../i18n";
import { ArrangeDialog, actionsProblemText, MAX_SHAPES, type ListedShape, type ListedUnit } from "./ArrangeDialog";
import type { InsertResult } from "./DiagramDialog";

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

const two: ListedShape[] = [
  { id: "a", kind: "box", label: "Coleta", members: ["a", "a-t"] },
  { id: "b", kind: "box", label: "Análise", members: ["b"] },
];

function show(
  boardArrange: Api["boardArrange"],
  {
    onApply = () => ({ ok: true, count: 2 }),
    status = ready,
    list = () => ({ shapes: two, picked: false }),
  }: {
    onApply?: (actions: string, shapes: ListedUnit[]) => InsertResult;
    status?: AskStatus;
    list?: () => { shapes: ListedShape[]; picked: boolean };
  } = {},
) {
  const onDone = vi.fn();
  const apply = vi.fn(onApply);
  const listed = vi.fn(list);
  const api = {
    askStatus: () => Promise.resolve(status),
    boardArrange,
    askCancel: vi.fn().mockResolvedValue(undefined),
    onAsk: () => Promise.resolve(() => {}),
  } as unknown as Api;
  const view = render(
    <ApiContext.Provider value={api}>
      <ArrangeDialog open list={listed} onClose={() => {}} onApply={apply} onDone={onDone} />
    </ApiContext.Provider>,
  );
  return { api, onDone, apply, listed, view };
}

async function ask(request = "ligue a coleta à análise") {
  fireEvent.input(await screen.findByShadowLabelText("O que fazer"), { target: { value: request } });
  const go = await screen.findByShadowRole("button", { name: "Organizar" });
  await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
  fireEvent.click(go);
}

describe("arrange dialog", () => {
  it("names the board's complaint and its line in the window's language", () => {
    expect(actionsProblemText(t, "actions_unknown_shape", 2)).toBe(
      "Linha 2: a linha cita uma forma que não está na lista.",
    );
    // The two codes whose keys would read as plural forms still find their words.
    expect(actionsProblemText(t, "actions_too_many", null)).toBe("ações demais de uma vez; peça menos coisas.");
    expect(actionsProblemText(t, "actions_too_few", 1)).toMatch(/^Linha 1: faltam formas/);
    expect(actionsProblemText(t, "something_new", null)).toBe("não foi possível ler as ações.");
  });

  it("arranges through the cloud when no model is chosen here", async () => {
    const boardArrange = vi.fn().mockResolvedValue({ actions: "connect 1 2" } satisfies BoardOutcome);
    show(boardArrange, { status: { ...ready, chosen: null, server_found: false, cloud: true } });
    await ask();
    await waitFor(() => expect(boardArrange).toHaveBeenCalled());
    expect(screen.queryByShadowText(/ou ligue a nuvem/)).toBeNull();
  });

  it("points to the models or the cloud when neither is ready", async () => {
    show(vi.fn(), { status: { ...ready, chosen: null } });
    expect(
      await screen.findByShadowText(
        "Para organizar o quadro, escolha e baixe um modelo, ou ligue a nuvem, em Pergunte às notas.",
      ),
    ).toBeTruthy();
  });

  it("says which shapes the request covers", async () => {
    show(vi.fn());
    expect(await screen.findByShadowText("Nada selecionado: vale para as 2 formas do quadro.")).toBeTruthy();
  });

  it("says so when the picked items hold no shape the actions can name", async () => {
    show(vi.fn(), { list: () => ({ shapes: [], picked: true }) });
    expect(await screen.findByShadowText(/Nada do que está selecionado pode ser organizado/)).toBeTruthy();
  });

  it("sends only what each shape is and says, then applies to the same shapes in the same order", async () => {
    const boardArrange = vi.fn((): Promise<BoardOutcome> => Promise.resolve({ actions: "connect 1 2" }));
    const { apply, onDone } = show(boardArrange, { list: () => ({ shapes: two, picked: true }) });
    expect(await screen.findByShadowText("Vale para as 2 formas selecionadas.")).toBeTruthy();
    await ask("  ligue a coleta à análise  ");
    await waitFor(() => expect(onDone).toHaveBeenCalledWith(2));
    expect(boardArrange).toHaveBeenCalledWith(
      [
        { kind: "box", label: "Coleta" },
        { kind: "box", label: "Análise" },
      ],
      "ligue a coleta à análise",
      expect.any(Number),
    );
    // Each shape goes back with what it was made of when listed.
    expect(apply).toHaveBeenCalledWith("connect 1 2", [
      { id: "a", members: ["a", "a-t"] },
      { id: "b", members: ["b"] },
    ]);
  });

  it("takes the list again when asked, so the numbers point into what is on the board now", async () => {
    let shapes = two;
    const boardArrange = vi.fn((): Promise<BoardOutcome> => Promise.resolve({ actions: "connect 2 1" }));
    const { apply } = show(boardArrange, { list: () => ({ shapes, picked: false }) });
    await screen.findByShadowText(/2 formas do quadro/);
    shapes = [two[1], two[0]];
    await ask();
    await waitFor(() => expect(apply).toHaveBeenCalledWith("connect 2 1", [
        { id: "b", members: ["b"] },
        { id: "a", members: ["a", "a-t"] },
      ]),
    );
  });

  it("shows why the board turned the actions down and calls nothing done", async () => {
    const boardArrange = vi.fn((): Promise<BoardOutcome> => Promise.resolve({ actions: "align left 1 2" }));
    const { onDone } = show(boardArrange, { onApply: () => ({ ok: false, code: "actions_gone", line: null }) });
    await ask();
    expect(await screen.findByShadowText("o quadro mudou enquanto o modelo pensava; peça de novo.")).toBeTruthy();
    expect(onDone).not.toHaveBeenCalled();
  });

  it("can be stopped, puts nothing on the board after, and a stop is not an error", async () => {
    let finish: (o: BoardOutcome) => void = () => {};
    let fail: (e: unknown) => void = () => {};
    const boardArrange = vi.fn(
      () =>
        new Promise<BoardOutcome>((ok, no) => {
          finish = ok;
          fail = no;
        }),
    );
    const { api, apply } = show(boardArrange);
    await ask();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Parar" }));
    const tag = (boardArrange.mock.calls[0] as unknown[])[2];
    expect(typeof tag).toBe("number");
    expect(api.askCancel).toHaveBeenCalledWith(tag);
    // The answer was already on its way: it is dropped.
    await act(async () => finish({ actions: "connect 1 2" }));
    expect(apply).not.toHaveBeenCalled();
    await ask();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Parar" }));
    await act(async () => fail({ code: "question_cancelled", params: {} }));
    expect(screen.queryByShadowText("Pergunta cancelada.")).toBeNull();
    // A real failure is shown in the app's words.
    await ask();
    await act(async () => fail({ code: "board_failed", params: {} }));
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    expect(apply).not.toHaveBeenCalled();
  });

  it("puts nothing on the board when the vault was locked while the model worked", async () => {
    let fail: (e: unknown) => void = () => {};
    const boardArrange = vi.fn(() => new Promise<BoardOutcome>((_, no) => (fail = no)));
    const { apply, onDone, view } = show(boardArrange);
    await ask();
    // The vault locks with the window still open: the backend hands back
    // no actions, and the window says why.
    await act(async () => fail({ code: "vault_was_locked", params: {} }));
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    expect(apply).not.toHaveBeenCalled();
    expect(onDone).not.toHaveBeenCalled();
    // Then the screen goes, as it does on a lock: nothing more happens.
    view.unmount();
    expect(apply).not.toHaveBeenCalled();
  });

  it("stops a request when it leaves the screen", async () => {
    let finish: (o: BoardOutcome) => void = () => {};
    const boardArrange = vi.fn(() => new Promise<BoardOutcome>((r) => (finish = r)));
    const { api, apply, view } = show(boardArrange);
    await ask();
    view.unmount();
    expect(api.askCancel).toHaveBeenCalledWith((boardArrange.mock.calls[0] as unknown[])[2]);
    await act(async () => finish({ actions: "connect 1 2" }));
    expect(apply).not.toHaveBeenCalled();
  });

  it("puts nothing on the board when the answer arrives after a lock was asked for", async () => {
    let finish: (o: BoardOutcome) => void = () => {};
    const boardArrange = vi.fn(() => new Promise<BoardOutcome>((r) => (finish = r)));
    const { apply, onDone } = show(boardArrange);
    await ask();
    // The backend answered before the lock; the answer reaches the window
    // after the lock was asked for and before the screen goes away.
    vaultLocks.mark();
    await act(async () => finish({ actions: "connect 1 2" }));
    expect(apply).not.toHaveBeenCalled();
    expect(onDone).not.toHaveBeenCalled();
  });

  it("asks nothing without a model, with too many shapes or with a request too long", async () => {
    const boardArrange = vi.fn();
    const off = { ...ready, chosen: null, ready: false } as unknown as AskStatus;
    const first = show(boardArrange as unknown as Api["boardArrange"], { status: off });
    expect(await screen.findByShadowText(/escolha e baixe um modelo/)).toBeTruthy();
    fireEvent.input(screen.getByShadowLabelText("O que fazer"), { target: { value: "alinhe" } });
    expect(screen.getByShadowRole("button", { name: "Organizar" }).hasAttribute("disabled")).toBe(true);
    first.view.unmount();

    const many = Array.from({ length: MAX_SHAPES + 1 }, (_, i) => ({
      id: `s${i}`,
      kind: "box",
      label: `${i}`,
      members: [`s${i}`],
    }));
    const second = show(boardArrange as unknown as Api["boardArrange"], {
      list: () => ({ shapes: many, picked: true }),
    });
    expect(await screen.findByShadowText(/Formas demais de uma vez/)).toBeTruthy();
    fireEvent.input(screen.getByShadowLabelText("O que fazer"), { target: { value: "alinhe" } });
    expect(screen.getByShadowRole("button", { name: "Organizar" }).hasAttribute("disabled")).toBe(true);
    second.view.unmount();

    show(boardArrange as unknown as Api["boardArrange"]);
    fireEvent.input(await screen.findByShadowLabelText("O que fazer"), { target: { value: "a".repeat(501) } });
    expect(await screen.findByShadowText("Use até 500 caracteres.")).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Organizar" }).hasAttribute("disabled")).toBe(true);
    expect(boardArrange).not.toHaveBeenCalled();
  });
});
