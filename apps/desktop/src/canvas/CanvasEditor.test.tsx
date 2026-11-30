import { describe, expect, it, vi, beforeEach } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { CanvasState } from "./wasm";

// A stand-in for the WebAssembly CanvasApp: it records calls and reports a
// state the toolbar can render, so the host's wiring is tested without wasm.
const calls: string[] = [];
let changes = "[]";
let state: CanvasState;

class FakeApp {
  constructor(public canvas: HTMLCanvasElement, public seed: number) {}
  free() {}
  load(json: string) {
    calls.push(`load ${json}`);
  }
  resize() {}
  render() {
    return false;
  }
  zoom_to_fit() {}
  state() {
    return JSON.stringify(state);
  }
  take_changes() {
    const c = changes;
    changes = "[]";
    return c;
  }
  take_text_request() {
    return undefined;
  }
  set_tool(t: string) {
    calls.push(`tool ${t}`);
    state = { ...state, tool: t as CanvasState["tool"] };
    return true;
  }
  set_style(json: string) {
    calls.push(`style ${JSON.parse(json).strokeColor}`);
  }
  pointer_down() {
    calls.push("down");
  }
  pointer_move() {}
  pointer_up() {
    calls.push("up");
    changes = JSON.stringify([{ op: "put", id: "r1", element: { id: "r1", type: "rectangle" } }]);
  }
  cursor() {
    return "default";
  }
  key_down(key: string) {
    calls.push(`key ${key}`);
    return true;
  }
  set_space() {}
  undo() {
    calls.push("undo");
  }
  zoom_step(up: boolean) {
    calls.push(`zoom ${up}`);
  }
}

vi.mock("./wasm", async (orig) => ({
  ...(await orig<typeof import("./wasm")>()),
  loadCanvasModule: async () => ({ CanvasApp: FakeApp }),
}));

const { CanvasEditor } = await import("./CanvasEditor");

function fakeApi() {
  return {
    canvasElements: vi.fn(async () => [
      { id: "a", json: '{"id":"a","type":"ellipse"}' },
      { id: "bad", json: "{oops" },
    ]),
    canvasApply: vi.fn(async () => ({ id: "n1", title: "Quadro" })),
  };
}

beforeEach(() => {
  calls.length = 0;
  changes = "[]";
  state = {
    tool: "select",
    toolLocked: false,
    zoom: 1,
    canUndo: true,
    canRedo: false,
    selection: 0,
    kinds: [],
    style: {
      strokeColor: "#1e1e1e",
      backgroundColor: "transparent",
      fillStyle: "hachure",
      strokeWidth: 2,
      strokeStyle: "solid",
      roughness: 1,
      opacity: 100,
      fontSize: 20,
      fontFamily: 1,
      textAlign: "left",
      endArrowhead: "arrow",
      startArrowhead: null,
    },
    editing: null,
    empty: false,
  };
  globalThis.ResizeObserver ??= class {
    observe() {}
    disconnect() {}
    unobserve() {}
  } as unknown as typeof ResizeObserver;
});

async function setup() {
  const api = fakeApi();
  const onSummary = vi.fn();
  render(
    <ApiContext.Provider value={api as unknown as Api}>
      <CanvasEditor noteId="n1" onSummary={onSummary} />
    </ApiContext.Provider>,
  );
  await screen.findByRole("toolbar", { name: "Ferramentas" });
  return { api, onSummary };
}

describe("CanvasEditor", () => {
  it("loads stored elements, skipping unreadable ones", async () => {
    await setup();
    expect(calls[0]).toBe('load [{"id":"a","type":"ellipse"}]');
  });

  it("switches tools from the toolbar and shows the style panel for shapes", async () => {
    await setup();
    expect(screen.queryByLabelText("Estilo")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Retângulo" }));
    expect(calls).toContain("tool rectangle");
    expect(await screen.findByLabelText("Estilo")).toBeTruthy();
    expect(screen.getByRole("radiogroup", { name: "Cor de fundo" })).toBeTruthy();
    fireEvent.click(screen.getByRole("radio", { name: "Azul" }));
    expect(calls).toContain("style #1971c2");
  });

  it("stores what a gesture changed in one batch", async () => {
    const { api, onSummary } = await setup();
    const canvas = document.querySelector("canvas")!;
    canvas.setPointerCapture = () => {};
    fireEvent.pointerDown(canvas, { clientX: 10, clientY: 10, button: 0 });
    fireEvent.pointerUp(canvas, { clientX: 90, clientY: 60, button: 0 });
    await waitFor(() => expect(api.canvasApply).toHaveBeenCalledTimes(1));
    expect(api.canvasApply).toHaveBeenCalledWith("n1", [{ id: "r1", json: '{"id":"r1","type":"rectangle"}' }], []);
    await waitFor(() => expect(onSummary).toHaveBeenCalled());
  });

  it("forwards shortcuts and the zoom and undo buttons", async () => {
    await setup();
    const board = screen.getByLabelText("Quadro");
    fireEvent.keyDown(board, { key: "r" });
    expect(calls).toContain("key r");
    fireEvent.click(screen.getByRole("button", { name: "Mais zoom" }));
    fireEvent.click(screen.getByRole("button", { name: "Desfazer" }));
    expect(calls).toEqual(expect.arrayContaining(["zoom true", "undo"]));
    expect(screen.getByRole("button", { name: "Refazer" })).toHaveProperty("disabled", true);
    await act(async () => {});
  });
});
