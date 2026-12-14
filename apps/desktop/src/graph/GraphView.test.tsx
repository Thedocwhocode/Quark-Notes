import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { GraphView } from "./GraphView";
import { fakeApi } from "../test/app";
import { fakeCanvas } from "../test/canvas";
import { pickSelect } from "../test/select";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { Folder, Graph, GraphNode } from "../lib/types";

const folders: Folder[] = [
  { id: "f1", parent_id: null, name: "Bioquímica", sort: 0, icon: null, color: null },
  { id: "f2", parent_id: "f1", name: "Ciclos", sort: 0, icon: null, color: "teal" },
];

const dot = (id: string, title: string, x: number, y: number, links: number): GraphNode => ({
  id,
  title,
  folder_id: "f1",
  kind: "doc",
  links,
  x,
  y,
});

/** Two linked notes, laid out apart. */
const pair: Graph = { nodes: [dot("a", "Glicólise", 0, 0, 1), dot("b", "Krebs", 100, 0, 1)], edges: [[0, 1]], total: 2, center: null };

const NOW = 1_000 * 24 * 60 * 60 * 1000;

let canvas: ReturnType<typeof fakeCanvas>;
beforeEach(() => {
  canvas = fakeCanvas();
});
afterEach(() => canvas.restore());

function show(graphVault: Api["graphVault"], onOpenNote = vi.fn()) {
  const api = fakeApi({ graphVault });
  const view = render(
    <ApiContext.Provider value={api}>
      <GraphView folders={folders} version={0} onOpenNote={onOpenNote} now={() => NOW} />
    </ApiContext.Provider>,
  );
  return { ...view, onOpenNote };
}

describe("vault graph", () => {
  it("reads the whole vault, counts it and draws the titles", async () => {
    const graphVault = vi.fn(() => Promise.resolve(pair));
    show(graphVault);
    expect(await screen.findByShadowText("2 notas · 1 ligações")).toBeTruthy();
    expect(graphVault).toHaveBeenCalledWith(null, [], null);
    expect(screen.getByShadowRole("application", { name: "2 notas · 1 ligações" })).toBeTruthy();
  });

  it("asks again with each filter", async () => {
    const graphVault = vi.fn(() => Promise.resolve(pair));
    const { container } = show(graphVault);
    await screen.findByShadowText("2 notas · 1 ligações");
    await pickSelect(container, "f1", "md-outlined-select:nth-of-type(1)");
    await waitFor(() => expect(graphVault).toHaveBeenLastCalledWith("f1", [], null));
    await pickSelect(container, "canvas", "md-outlined-select:nth-of-type(2)");
    await waitFor(() => expect(graphVault).toHaveBeenLastCalledWith("f1", ["canvas"], null));
    await pickSelect(container, "7", "md-outlined-select:nth-of-type(3)");
    await waitFor(() => expect(graphVault).toHaveBeenLastCalledWith("f1", ["canvas"], NOW - 7 * 24 * 60 * 60 * 1000));
  });

  it("says when it shows only the most linked notes, and when none match", async () => {
    const graphVault = vi
      .fn<Api["graphVault"]>()
      .mockResolvedValueOnce({ ...pair, total: 25_000 })
      .mockResolvedValue({ nodes: [], edges: [], total: 0, center: null });
    const { container } = show(graphVault);
    expect(await screen.findByShadowText("2 de 25.000 notas (as mais ligadas) · 1 ligações")).toBeTruthy();
    await pickSelect(container, "");
    expect(await screen.findByShadowText("Nenhuma nota com esses filtros.")).toBeTruthy();
    expect(graphVault).toHaveBeenLastCalledWith("", [], null);
  });

  it("shows a failed reading", async () => {
    show(vi.fn(() => Promise.reject(new Error("cofre trancado"))));
    expect(await screen.findByShadowText(/cofre trancado/)).toBeTruthy();
  });

  it("finds a note by its title, brings it to view and opens it", async () => {
    const { onOpenNote } = show(vi.fn(() => Promise.resolve(pair)));
    await screen.findByShadowText("2 notas · 1 ligações");
    const find = screen.getByShadowLabelText("Encontrar no grafo");
    fireEvent.input(find, { target: { value: "krebs" } });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Krebs" }));
    expect(await screen.findByShadowText("1 ligação")).toBeTruthy();
    // A note found is always titled in the drawing.
    await waitFor(() => expect(canvas.texts).toContain("Krebs"));
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir a nota" }));
    expect(onOpenNote).toHaveBeenCalledWith("b");
    // Enter on the drawing opens the note found, too.
    onOpenNote.mockClear();
    fireEvent.keyDown(screen.getByShadowRole("application"), { key: "Enter" });
    expect(onOpenNote).toHaveBeenCalledWith("b");
    fireEvent.input(find, { target: { value: "nada" } });
    expect(await screen.findByShadowText("Nenhuma nota do grafo tem esse título.")).toBeTruthy();
  });

  it("opens the note of a clicked dot, but not after a drag", async () => {
    const { onOpenNote } = show(vi.fn(() => Promise.resolve(pair)));
    await screen.findByShadowText("2 notas · 1 ligações");
    const drawing = screen.getByShadowRole("application");
    // The test window has no layout, so the drawing is 0 × 0 at scale 1 and
    // a screen point is the drawing point.
    fireEvent.pointerDown(drawing, { clientX: 100, clientY: 0, pointerId: 1 });
    fireEvent.pointerUp(drawing, { clientX: 100, clientY: 0, pointerId: 1 });
    expect(onOpenNote).toHaveBeenCalledWith("b");
    onOpenNote.mockClear();
    fireEvent.pointerDown(drawing, { clientX: 0, clientY: 0, pointerId: 1 });
    fireEvent.pointerMove(drawing, { clientX: 40, clientY: 0, pointerId: 1 });
    fireEvent.pointerUp(drawing, { clientX: 40, clientY: 0, pointerId: 1 });
    expect(onOpenNote).not.toHaveBeenCalled();
  });

  it("keeps the wheel for zooming, so the page behind does not scroll", async () => {
    show(vi.fn(() => Promise.resolve(pair)));
    await screen.findByShadowText("2 notas · 1 ligações");
    // The listener is added once the drawing has settled, after its first paint.
    await waitFor(() => {
      const wheel = new WheelEvent("wheel", { deltaY: -100, bubbles: true, cancelable: true });
      screen.getByShadowRole("application").dispatchEvent(wheel);
      expect(wheel.defaultPrevented).toBe(true);
    });
  });
});
