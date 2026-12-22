import { StrictMode } from "react";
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
  { id: "f1", parent_id: null, name: "Bioquímica", sort: 0, icon: null, color: null, sensitive: false },
  { id: "f2", parent_id: "f1", name: "Ciclos", sort: 0, icon: null, color: "teal", sensitive: false },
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

function show(graphVault: Api["graphVault"], onOpenNote = vi.fn(), strict = false) {
  const api = fakeApi({ graphVault });
  const tree = (
    <ApiContext.Provider value={api}>
      <GraphView folders={folders} version={0} onOpenNote={onOpenNote} now={() => NOW} />
    </ApiContext.Provider>
  );
  const view = render(strict ? <StrictMode>{tree}</StrictMode> : tree);
  return { ...view, onOpenNote };
}

/** Shows the two-note graph and presses the "Krebs" dot (at 100, 0): the
 * test window has no layout, so the drawing is 0 × 0 at scale 1 and a screen
 * point is the drawing point. */
async function pressKrebs() {
  const { onOpenNote } = show(vi.fn(() => Promise.resolve(pair)));
  await screen.findByShadowText("2 notas · 1 ligação");
  const drawing = screen.getByShadowRole("application");
  fireEvent.pointerDown(drawing, { clientX: 100, clientY: 0, pointerId: 1 });
  return { onOpenNote, drawing };
}

describe("vault graph", () => {
  it("reads the whole vault, counts it and draws the titles", async () => {
    const graphVault = vi.fn(() => Promise.resolve(pair));
    show(graphVault);
    expect(await screen.findByShadowText("2 notas · 1 ligação")).toBeTruthy();
    expect(graphVault).toHaveBeenCalledWith(null, [], null);
    expect(screen.getByShadowRole("application", { name: "2 notas · 1 ligação" })).toBeTruthy();
  });

  it("cuts a long title so it stays readable, ending in an ellipsis", async () => {
    // The stand-in canvas measures 7 pixels per character, so the 220-pixel
    // room for a title holds 31 characters with the "…".
    const long = "Uma revisão sistemática muito longa sobre metformina em idosos";
    const graph: Graph = { nodes: [dot("a", long, 0, 0, 1), dot("b", "Krebs", 100, 0, 1)], edges: [[0, 1]], total: 2, center: null };
    show(vi.fn(() => Promise.resolve(graph)));
    await screen.findByShadowText("2 notas · 1 ligação");
    // A note found is always titled in the drawing.
    fireEvent.input(screen.getByShadowLabelText("Encontrar no grafo"), { target: { value: "metformina" } });
    fireEvent.click(await screen.findByShadowRole("button", { name: long }));
    await waitFor(() => expect(canvas.texts).toContain("Uma revisão sistemática muito…"));
    expect(canvas.texts).not.toContain(long);
  });

  it("asks again with each filter", async () => {
    const graphVault = vi.fn(() => Promise.resolve(pair));
    const { container } = show(graphVault);
    await screen.findByShadowText("2 notas · 1 ligação");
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
    expect(await screen.findByShadowText("2 de 25.000 notas (as mais ligadas) · 1 ligação")).toBeTruthy();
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
    await screen.findByShadowText("2 notas · 1 ligação");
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
    const { onOpenNote, drawing } = await pressKrebs();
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
    await screen.findByShadowText("2 notas · 1 ligação");
    // The listener is added once the drawing has settled, after its first paint.
    await waitFor(() => {
      const wheel = new WheelEvent("wheel", { deltaY: -100, bubbles: true, cancelable: true });
      screen.getByShadowRole("application").dispatchEvent(wheel);
      expect(wheel.defaultPrevented).toBe(true);
    });
  });

  it("drops the note picked when a filter brings a graph without its place", async () => {
    // "Krebs" is the third dot; the folder filter then brings two notes, so
    // the third place no longer exists (and must not title anything).
    const three: Graph = { ...pair, nodes: [...pair.nodes.slice(0, 1), dot("c", "Ureia", 50, 50, 0), pair.nodes[1]], total: 3 };
    const graphVault = vi.fn<Api["graphVault"]>().mockResolvedValueOnce(three).mockResolvedValue(pair);
    const { container } = show(graphVault);
    await screen.findByShadowText("3 notas · 1 ligação");
    fireEvent.input(screen.getByShadowLabelText("Encontrar no grafo"), { target: { value: "krebs" } });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Krebs" }));
    expect(await screen.findByShadowRole("button", { name: "Abrir a nota" })).toBeTruthy();
    expect(container.querySelector('[aria-pressed="true"]')).not.toBeNull();
    await pickSelect(container, "f1", "md-outlined-select:nth-of-type(1)");
    expect(await screen.findByShadowText("2 notas · 1 ligação")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Abrir a nota" })).toBeNull();
    // Krebs is in the new graph too, but at another place: it is not picked.
    expect(screen.getByShadowRole("button", { name: "Krebs" })).toBeTruthy();
    expect(container.querySelector('[aria-pressed="true"]')).toBeNull();
  });

  it("shows no old graph as the answer of a filter whose reading failed", async () => {
    const graphVault = vi.fn<Api["graphVault"]>().mockResolvedValueOnce(pair).mockRejectedValue(new Error("pasta ilegível"));
    const { container } = show(graphVault);
    await screen.findByShadowText("2 notas · 1 ligação");
    await pickSelect(container, "f1", "md-outlined-select:nth-of-type(1)");
    expect(await screen.findByShadowText(/pasta ilegível/)).toBeTruthy();
    expect(screen.queryByShadowRole("application")).toBeNull();
    expect(screen.queryByShadowText("2 notas · 1 ligação")).toBeNull();
  });

  it("opens nothing when the system takes a gesture over", async () => {
    const { onOpenNote, drawing } = await pressKrebs();
    fireEvent.pointerCancel(drawing, { clientX: 100, clientY: 0, pointerId: 1 });
    fireEvent.pointerUp(drawing, { clientX: 100, clientY: 0, pointerId: 1 });
    expect(onOpenNote).not.toHaveBeenCalled();
    // The next move points again, rather than dragging from the old press.
    fireEvent.pointerMove(drawing, { clientX: 100, clientY: 0, pointerId: 1 });
    expect(await screen.findByShadowTitle("Krebs")).toBeTruthy();
  });

  it("still draws when React runs its effects twice, as it does in development", async () => {
    show(vi.fn(() => Promise.resolve(pair)), vi.fn(), true);
    await screen.findByShadowText("2 notas · 1 ligação");
    fireEvent.input(screen.getByShadowLabelText("Encontrar no grafo"), { target: { value: "krebs" } });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Krebs" }));
    await waitFor(() => expect(canvas.texts).toContain("Krebs"));
  });
});
