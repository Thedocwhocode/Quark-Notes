import { describe, expect, it, vi, beforeEach } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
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
  busy() {
    return busyNow;
  }
  reload_stored(json: string) {
    if (busyNow) return false;
    calls.push(`reload ${json}`);
    return true;
  }
}

let busyNow = false;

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
  busyNow = false;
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
  const view = (remoteVersion: number) => (
    <ApiContext.Provider value={api as unknown as Api}>
      <CanvasEditor noteId="n1" onSummary={onSummary} remoteVersion={remoteVersion} />
    </ApiContext.Provider>
  );
  const r = render(view(0));
  await screen.findByShadowRole("toolbar", { name: "Ferramentas" });
  screen.getByShadowRole("application", { name: "Quadro" });
  return { api, onSummary, bump: (v: number) => r.rerender(view(v)) };
}

describe("CanvasEditor", () => {
  it("takes the merged drawing from the vault when another device changed it, once the user is idle", async () => {
    const { api, bump } = await setup();
    api.canvasElements.mockResolvedValue([{ id: "b", json: '{"id":"b","type":"rectangle"}' }]);
    busyNow = true;
    bump(1);
    await new Promise((r) => setTimeout(r, 50));
    expect(calls.some((c) => c.startsWith("reload"))).toBe(false);
    busyNow = false;
    await waitFor(() => expect(calls).toContain('reload [{"id":"b","type":"rectangle"}]'), { timeout: 2000 });
  });

  it("loads stored elements, skipping unreadable ones", async () => {
    await setup();
    expect(calls[0]).toBe('load [{"id":"a","type":"ellipse"}]');
  });

  it("switches tools from the toolbar and shows the style panel for shapes", async () => {
    await setup();
    expect(screen.queryByShadowLabelText("Estilo")).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Retângulo" }));
    expect(calls).toContain("tool rectangle");
    expect(await screen.findByShadowLabelText("Estilo")).toBeTruthy();
    expect(screen.getByShadowRole("radiogroup", { name: "Cor de fundo" })).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("radio", { name: "Azul" }));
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
    const board = screen.getByShadowLabelText("Quadro");
    fireEvent.keyDown(board, { key: "r" });
    expect(calls).toContain("key r");
    fireEvent.click(screen.getByShadowRole("button", { name: "Mais zoom" }));
    fireEvent.click(screen.getByShadowRole("button", { name: "Desfazer" }));
    expect(calls).toEqual(expect.arrayContaining(["zoom true", "undo"]));
    expect(screen.getByShadowRole("button", { name: "Refazer" })).toHaveProperty("disabled", true);
    await act(async () => {});
  });
});
