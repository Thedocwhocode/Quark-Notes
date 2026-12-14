import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { NoteGraph } from "./NoteGraph";
import { fakeApi } from "../test/app";
import { fakeCanvas } from "../test/canvas";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { Graph, GraphNode } from "../lib/types";

const dot = (id: string, title: string, x: number, links: number): GraphNode => ({
  id,
  title,
  folder_id: null,
  kind: "doc",
  links,
  x,
  y: 0,
});

/** Note "alvo" in the middle, linked to two others. */
const star: Graph = {
  nodes: [dot("alvo", "Alvo", 0, 2), dot("a", "Glicólise", -80, 1), dot("b", "Krebs", 80, 1)],
  edges: [
    [0, 1],
    [0, 2],
  ],
  total: 3,
  center: 0,
};

let canvas: ReturnType<typeof fakeCanvas>;
beforeEach(() => {
  canvas = fakeCanvas();
});
afterEach(() => canvas.restore());

function show(graphNote: Api["graphNote"], version = 0) {
  const api = fakeApi({ graphNote });
  const view = (v: number) => (
    <ApiContext.Provider value={api}>
      <NoteGraph noteId="alvo" version={v} folders={[]} onOpenNote={vi.fn()} />
    </ApiContext.Provider>
  );
  const { rerender } = render(view(version));
  return { rerender: (v: number) => rerender(view(v)) };
}

describe("graph of one note", () => {
  it("reads nothing until opened, then shows the note and its neighbours", async () => {
    const graphNote = vi.fn(() => Promise.resolve(star));
    show(graphNote);
    expect(graphNote).not.toHaveBeenCalled();
    expect(screen.queryByShadowRole("application")).toBeNull();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar o grafo desta nota" }));
    expect(await screen.findByShadowRole("application", { name: "Esta nota e 2 notas ligadas a ela" })).toBeTruthy();
    expect(graphNote).toHaveBeenCalledWith("alvo", 2);
    expect(screen.getByShadowText("3 notas · 2 ligações")).toBeTruthy();
  });

  it("changes how many steps away it reaches, and reads again when the vault changes", async () => {
    const graphNote = vi.fn(() => Promise.resolve(star));
    const { rerender } = show(graphNote);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar o grafo desta nota" }));
    await screen.findByShadowRole("application");
    fireEvent.click(await screen.findByShadowRole("button", { name: "1 passo" }));
    expect(graphNote).toHaveBeenLastCalledWith("alvo", 1);
    const calls = graphNote.mock.calls.length;
    rerender(1);
    expect(graphNote.mock.calls.length).toBe(calls + 1);
  });

  it("says when the note has no links yet, and shows a failed reading", async () => {
    show(
      vi
        .fn<Api["graphNote"]>()
        .mockResolvedValueOnce({ nodes: [dot("alvo", "Alvo", 0, 0)], edges: [], total: 1, center: 0 })
        .mockRejectedValue(new Error("nota na lixeira")),
    );
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar o grafo desta nota" }));
    expect(await screen.findByShadowText("Esta nota ainda não tem ligações.")).toBeTruthy();
    expect(screen.queryByShadowRole("application")).toBeNull();
    fireEvent.click(await screen.findByShadowRole("button", { name: "1 passo" }));
    expect(await screen.findByShadowText(/nota na lixeira/)).toBeTruthy();
  });

  it("names each choice of steps in words, and drops the other choice's graph when this one fails", async () => {
    const graphNote = vi.fn<Api["graphNote"]>().mockResolvedValueOnce(star).mockRejectedValue(new Error("índice ocupado"));
    show(graphNote);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar o grafo desta nota" }));
    await screen.findByShadowRole("application");
    expect(screen.getByShadowText("1 passo")).toBeTruthy();
    expect(screen.getByShadowText("2 passos")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "1 passo" }));
    expect(await screen.findByShadowText(/índice ocupado/)).toBeTruthy();
    expect(screen.queryByShadowRole("application")).toBeNull();
  });

  it("says a note's capped graph keeps the nearest notes, and counts one link as one", async () => {
    const one: Graph = { nodes: star.nodes.slice(0, 2), edges: [[0, 1]], total: 5_000, center: 0 };
    show(vi.fn(() => Promise.resolve(one)));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar o grafo desta nota" }));
    expect(await screen.findByShadowText("2 de 5.000 notas (as mais próximas) · 1 ligação")).toBeTruthy();
  });
});
