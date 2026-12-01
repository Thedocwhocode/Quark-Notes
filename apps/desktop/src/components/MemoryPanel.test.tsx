import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { Fact } from "../lib/types";
import { MemoryPanel } from "./MemoryPanel";

function show(start: Fact[], extra: Partial<Api> = {}) {
  let facts = start;
  const api = {
    memoryList: vi.fn(() => Promise.resolve(facts)),
    ...extra,
  } as unknown as Api;
  render(
    <ApiContext.Provider value={api}>
      <MemoryPanel onBack={() => {}} />
    </ApiContext.Provider>,
  );
  return { api, set: (f: Fact[]) => (facts = f) };
}

const fact = (id: string, text: string): Fact => ({ id, text, created_at: 1, updated_at: 1 });

describe("memory panel", () => {
  it("says when there is nothing yet and adds a memory", async () => {
    const memoryAdd = vi.fn().mockResolvedValue(fact("f1", "Prefiro respostas curtas"));
    const { set } = show([], { memoryAdd });
    await screen.findByShadowText("Nenhuma lembrança ainda.");
    fireEvent.input(screen.getByShadowLabelText("Nova lembrança"), {
      target: { value: "  Prefiro respostas curtas " },
    });
    set([fact("f1", "Prefiro respostas curtas")]);
    fireEvent.click(screen.getByShadowRole("button", { name: "Lembrar" }));
    await waitFor(() => expect(memoryAdd).toHaveBeenCalledWith("Prefiro respostas curtas"));
    await screen.findByShadowRole("list", { name: "Lembranças" });
  });

  it("rewrites a memory", async () => {
    const memoryEdit = vi.fn().mockResolvedValue(fact("f2", "Moro em São Paulo"));
    const { set } = show([fact("f1", "Moro em Campinas")], { memoryEdit });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Editar “Moro em Campinas”" }));
    fireEvent.input(await screen.findByShadowLabelText("Lembrança"), { target: { value: "Moro em São Paulo" } });
    set([fact("f2", "Moro em São Paulo")]);
    fireEvent.click(screen.getByShadowRole("button", { name: "Salvar" }));
    await waitFor(() => expect(memoryEdit).toHaveBeenCalledWith("f1", "Moro em São Paulo"));
    await screen.findByShadowText("Moro em São Paulo");
  });

  it("forgets only after asking, and says it is for good", async () => {
    const memoryDelete = vi.fn().mockResolvedValue(undefined);
    const { set } = show([fact("f1", "Me chame de Luiz")], { memoryDelete });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Esquecer “Me chame de Luiz”" }));
    expect(memoryDelete).not.toHaveBeenCalled();
    await screen.findByShadowText(/para sempre/);
    fireEvent.click(screen.getByShadowRole("button", { name: "Cancelar" }));
    expect(memoryDelete).not.toHaveBeenCalled();

    fireEvent.click(await screen.findByShadowRole("button", { name: "Esquecer “Me chame de Luiz”" }));
    set([]);
    const list = screen.getByShadowRole("list", { name: "Lembranças" });
    fireEvent.click(await within(list).findByShadowRole("button", { name: "Esquecer" }));
    await waitFor(() => expect(memoryDelete).toHaveBeenCalledWith("f1"));
    await screen.findByShadowText("Nenhuma lembrança ainda.");
  });

  it("keeps the question open when forgetting fails, to try again", async () => {
    const memoryDelete = vi.fn().mockRejectedValue("O cofre está trancado.");
    show([fact("f1", "Me chame de Luiz")], { memoryDelete });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Esquecer “Me chame de Luiz”" }));
    const list = screen.getByShadowRole("list", { name: "Lembranças" });
    fireEvent.click(await within(list).findByShadowRole("button", { name: "Esquecer" }));
    await screen.findByShadowText("O cofre está trancado.");
    expect(screen.getByShadowText("Esquecer “Me chame de Luiz”?")).toBeTruthy();
  });

  it("ignores a list that arrives after a change was made", async () => {
    let first: (f: Fact[]) => void = () => {};
    const memoryList = vi
      .fn()
      .mockImplementationOnce(() => new Promise<Fact[]>((r) => (first = r)))
      .mockResolvedValue([fact("f1", "Prefiro respostas curtas")]);
    const memoryAdd = vi.fn().mockResolvedValue(fact("f1", "Prefiro respostas curtas"));
    show([], { memoryList, memoryAdd });
    fireEvent.input(await screen.findByShadowLabelText("Nova lembrança"), {
      target: { value: "Prefiro respostas curtas" },
    });
    fireEvent.click(screen.getByShadowRole("button", { name: "Lembrar" }));
    await screen.findByShadowText("Prefiro respostas curtas");
    // The read from before the change comes back last, and is dropped.
    await act(async () => first([]));
    expect(screen.getByShadowText("Prefiro respostas curtas")).toBeTruthy();
    expect(screen.queryByShadowText("Nenhuma lembrança ainda.")).toBeNull();
  });

  it("shows why a memory was refused", async () => {
    const memoryAdd = vi.fn().mockRejectedValue("Uma lembrança tem no máximo 500 caracteres.");
    show([], { memoryAdd });
    fireEvent.input(await screen.findByShadowLabelText("Nova lembrança"), { target: { value: "x" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Lembrar" }));
    await screen.findByShadowText("Uma lembrança tem no máximo 500 caracteres.");
  });
});
