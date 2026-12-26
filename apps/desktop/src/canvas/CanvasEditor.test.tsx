import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { act, cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { findDialog } from "../test/dialog";
import { ApiContext } from "../lib/context";
import { SensitiveOpenContext, SensitiveUnlockContext } from "../lib/sensitive";
import type { Api } from "../lib/api";
import type { CanvasState, CardText } from "./wasm";
import type { NoteSummary } from "../lib/types";
import { NOTE_DRAG_TYPE } from "../lib/noteDrag";
import { noteSaves } from "../lib/noteSaves";

// A stand-in for the WebAssembly CanvasApp: it records calls and reports a
// state the toolbar can render, so the host's wiring is tested without wasm.
const calls: string[] = [];
let changes = "[]";
let state: CanvasState;

class FakeApp {
  constructor(public canvas: HTMLCanvasElement, public seed: number) {}
  static max_cards_at_once() {
    return maxCards;
  }
  free() {}
  load(json: string) {
    calls.push(`load ${json}`);
  }
  resize() {}
  // True once after the cards changed, like a frame that moved them.
  render() {
    const drew = redraw;
    redraw = false;
    return drew;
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
  take_card_request() {
    const r = cardRequest;
    cardRequest = undefined;
    return r;
  }
  insert_cards(notes: string, x?: number) {
    calls.push(`cards ${notes} ${x ?? "-"}`);
    if (busyNow) return 0;
    // Notes the board already shows add nothing.
    const ids = (JSON.parse(notes) as string[]).filter((id) => !shown.has(id));
    if (ids.length === 0) return 0;
    ids.forEach((id) => shown.add(id));
    changes = JSON.stringify(ids.map((_, i) => ({ op: "put", id: `c${i}`, element: { id: `c${i}`, type: "rectangle" } })));
    cardsNow = JSON.stringify([...shown].map((note, i) => ({ id: `c${i}`, note })));
    cardsKey += 1;
    redraw = true;
    return ids.length;
  }
  cards() {
    cardsRead += 1;
    return cardsNow;
  }
  cards_key() {
    return cardsKey;
  }
  set_card_texts(json: string) {
    texts = JSON.parse(json) as Record<string, CardText>;
  }
  can_insert() {
    return !busyNow;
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
  insert_mermaid(src: string) {
    calls.push(`mermaid ${src}`);
    if (!src.startsWith("flowchart")) throw JSON.stringify({ code: "diagram_not_flowchart", line: 1 });
    changes = JSON.stringify([
      { op: "put", id: "m1", element: { id: "m1", type: "rectangle" } },
      { op: "put", id: "m2", element: { id: "m2", type: "arrow" } },
    ]);
    return 2;
  }
  shapes() {
    return JSON.stringify([
      { id: "a", kind: "ellipse", label: "Coleta", members: ["a", "a-t"] },
      { id: "b", kind: "box", label: "Análise", members: ["b"] },
    ]);
  }
  apply_actions(src: string, listed: string) {
    calls.push(`actions ${src} ${listed}`);
    changes = JSON.stringify([{ op: "put", id: "x1", element: { id: "x1", type: "arrow" } }]);
    return 1;
  }
  reload_stored(json: string) {
    if (busyNow) return false;
    calls.push(`reload ${json}`);
    return true;
  }
}

let busyNow = false;
let cardsNow = "[]";
// The notes with a card on the board, and the text the board was handed for them.
let shown = new Set<string>();
let cardsKey = 0;
// How often the list was built, and the board's limit on one addition.
let cardsRead = 0;
let maxCards = 50;
let texts: Record<string, CardText> = {};
let cardRequest: string | undefined;
let redraw = false;

vi.mock("./wasm", async (orig) => ({
  ...(await orig<typeof import("./wasm")>()),
  loadCanvasModule: async () => ({ CanvasApp: FakeApp }),
}));

const { CanvasEditor } = await import("./CanvasEditor");

// Notes of the vault for the cards: a text note, another board, one in
// the trash, and the board being edited.
const DOC = "11111111-1111-4111-8111-111111111111";
const OTHER = "22222222-2222-4222-8222-222222222222";
const GONE = "33333333-3333-4333-8333-333333333333";
const TRASHED = "44444444-4444-4444-8444-444444444444";
function summary(id: string, title: string, kind: NoteSummary["kind"], trashed = false): NoteSummary {
  return { id, folder_id: null, kind, title, excerpt: `Começo de ${title}`, pinned: false, created_at: 1, updated_at: 1, trashed, sensitive: false, guarded: false };
}
const vault = [
  summary(DOC, "Introdução", "doc"),
  summary(OTHER, "Outro quadro", "canvas"),
  summary(TRASHED, "Rascunho velho", "doc", true),
  summary("n1", "Quadro", "canvas"),
];

function fakeApi() {
  return {
    // GONE is a note this device does not have.
    noteLinkTitles: vi.fn(async (ids: string[]) => vault.filter((n) => ids.includes(n.id))),
    noteWritable: vi.fn(async () => true),
    canvasElements: vi.fn(async () => [
      { id: "a", json: '{"id":"a","type":"ellipse"}' },
      { id: "bad", json: "{oops" },
    ]),
    canvasApply: vi.fn(async () => ({ id: "n1", title: "Quadro" })),
    notes: vi.fn(async () => vault),
    askStatus: vi.fn(async (): Promise<{ chosen: string | null; server_found: boolean; cpu_ok: boolean }> => ({
      chosen: null,
      server_found: false,
      cpu_ok: true,
    })),
    boardArrange: vi.fn(async () => ({ actions: "connect 1 2" })),
    askCancel: vi.fn(async () => undefined),
    onAsk: vi.fn(async () => () => {}),
  };
}

beforeEach(() => {
  calls.length = 0;
  changes = "[]";
  busyNow = false;
  cardsNow = "[]";
  shown = new Set();
  cardsKey = 0;
  cardsRead = 0;
  maxCards = 50;
  texts = {};
  cardRequest = undefined;
  redraw = false;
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

/** The board in the window, with the drawer of sensitive notes `drawer`
 * (closed unless asked) and its password check. */
async function setup(drawerOpen = false) {
  const api = fakeApi();
  let drawer = drawerOpen;
  const unlock = vi.fn(async () => {});
  const onSummary = vi.fn();
  const onOpenNote = vi.fn();
  // The note's editor: its text, and a button standing for a save that
  // renames the note.
  const noteEditor = (id: string, readOnly: boolean, saved: (note: NoteSummary) => void) => (
    <>
      <p>{`editor ${id} ${readOnly ? "ro" : "rw"}`}</p>
      <button onClick={() => saved({ ...vault.find((n) => n.id === id)!, title: "Introdução revista", excerpt: "Texto novo" })}>salvar</button>
    </>
  );
  const view = (remoteVersion: number, vaultVersion = 0) => (
    <ApiContext.Provider value={api as unknown as Api}>
      <SensitiveOpenContext.Provider value={drawer}>
        <SensitiveUnlockContext.Provider value={unlock}>
          <CanvasEditor
            noteId="n1"
            onSummary={onSummary}
            remoteVersion={remoteVersion}
            vaultVersion={vaultVersion}
            onOpenNote={onOpenNote}
            noteEditor={noteEditor}
          />
        </SensitiveUnlockContext.Provider>
      </SensitiveOpenContext.Provider>
    </ApiContext.Provider>
  );
  const r = render(view(0));
  await screen.findByShadowRole("toolbar", { name: "Ferramentas" });
  const board = screen.getByShadowRole("application", { name: "Quadro" });
  return {
    api,
    onSummary,
    onOpenNote,
    board,
    bump: (v: number) => r.rerender(view(v)),
    synced: (v: number) => r.rerender(view(0, v)),
    /** Opens or closes the drawer of sensitive notes. */
    drawerTo: (open: boolean) => {
      drawer = open;
      r.rerender(view(0));
    },
  };
}

// Drags note `id` over the board and drops it at (x, y).
function dropNote(board: HTMLElement, id: string, x = 30, y = 40) {
  const dataTransfer = { types: [NOTE_DRAG_TYPE], getData: (t: string) => (t === NOTE_DRAG_TYPE ? id : ""), dropEffect: "none" };
  const over = fireEvent.dragOver(board, { dataTransfer });
  fireEvent.drop(board, { dataTransfer, clientX: x, clientY: y });
  return { overAccepted: !over, dataTransfer };
}

// Asks the board to open the card of note `id`, as a double click on it would.
function openCardOf(board: HTMLElement, id: string) {
  cardRequest = id;
  fireEvent.keyDown(board, { key: "Enter" });
}

// A board with the card of DOC on it, open beside the drawing.
async function withCardOpen() {
  const ready = await setup();
  dropNote(ready.board, DOC);
  await waitFor(() => expect(texts[DOC]?.title).toBe("Introdução"));
  openCardOf(ready.board, DOC);
  return { ...ready, panel: await screen.findByShadowRole("dialog", { name: "Nota Introdução ao lado do quadro" }) };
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

  it("calls a board with a lost change saved only once it was read again", async () => {
    const lose = () => {
      noteSaves.pushed("n1");
      noteSaves.miss("n1");
    };
    lose();
    const api = fakeApi();
    api.canvasElements.mockRejectedValue(new Error("disco cheio"));
    const { unmount } = render(
      <ApiContext.Provider value={api as unknown as Api}>
        <CanvasEditor noteId="n1" onSummary={() => {}} remoteVersion={0} />
      </ApiContext.Provider>,
    );
    await waitFor(() => expect(api.canvasElements).toHaveBeenCalled());
    await act(async () => undefined);
    expect(noteSaves.state("n1")).toBe("refused");
    unmount();
    // Read, but it could not be drawn: the loss is still to be told.
    const draw = vi.spyOn(FakeApp.prototype, "render").mockImplementation(() => {
      throw new Error("sem tela");
    });
    onTestFinished(() => draw.mockRestore());
    const broken = render(
      <ApiContext.Provider value={fakeApi() as unknown as Api}>
        <CanvasEditor noteId="n1" onSummary={() => {}} remoteVersion={0} />
      </ApiContext.Provider>,
    );
    await waitFor(() => expect(draw).toHaveBeenCalled());
    await act(async () => undefined);
    expect(noteSaves.state("n1")).toBe("refused");
    broken.unmount();
    draw.mockRestore();
    await setup();
    await waitFor(() => expect(noteSaves.state("n1")).toBe("saved"));
  });

  it("takes the cursor when it opens, but not from a search being typed", async () => {
    const first = await setup();
    await waitFor(() => expect(document.activeElement).toBe(first.board));
    cleanup();
    calls.length = 0;
    const search = document.body.appendChild(document.createElement("input"));
    search.focus();
    await setup();
    await waitFor(() => expect(calls.some((c) => c.startsWith("load"))).toBe(true));
    await act(async () => undefined);
    expect(document.activeElement).toBe(search);
    search.remove();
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

  it("puts a pasted diagram on the board as one stored batch, and says why one is refused", async () => {
    const { api } = await setup();
    fireEvent.click(screen.getByShadowRole("button", { name: "Diagrama" }));
    fireEvent.click(await screen.findByRole("button", { name: "Colar Mermaid" }));
    const field = await screen.findByShadowLabelText("Texto Mermaid");
    fireEvent.input(field, { target: { value: "sequenceDiagram" } });
    const insert = await screen.findByShadowRole("button", { name: "Inserir" });
    await waitFor(() => expect(insert.hasAttribute("disabled")).toBe(false));
    fireEvent.click(insert);
    expect(
      await screen.findByShadowText("Linha 1: só fluxogramas (flowchart ou graph) viram formas no quadro."),
    ).toBeTruthy();
    expect(api.canvasApply).not.toHaveBeenCalled();
    fireEvent.input(field, { target: { value: "flowchart TD\n  A --> B" } });
    fireEvent.click(insert);
    await waitFor(() => expect(api.canvasApply).toHaveBeenCalledTimes(1));
    expect(api.canvasApply).toHaveBeenCalledWith(
      "n1",
      [
        { id: "m1", json: '{"id":"m1","type":"rectangle"}' },
        { id: "m2", json: '{"id":"m2","type":"arrow"}' },
      ],
      [],
    );
    expect(await screen.findByShadowText("Diagrama no quadro. Ctrl+Z desfaz tudo de uma vez.")).toBeTruthy();
  });

  it("carries the model's actions out on the listed shapes as one stored batch", async () => {
    const { api } = await setup();
    api.askStatus.mockResolvedValue({ chosen: "qwen3-4b", server_found: true, cpu_ok: true });
    fireEvent.click(screen.getByShadowRole("button", { name: "Organizar" }));
    expect(await screen.findByShadowText("Nada selecionado: vale para as 2 formas do quadro.")).toBeTruthy();
    fireEvent.input(await screen.findByShadowLabelText("O que fazer"), { target: { value: "ligue as duas" } });
    const go = (await screen.findAllByShadowRole("button", { name: "Organizar" })).at(-1)!;
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
    fireEvent.click(go);
    await waitFor(() => expect(api.canvasApply).toHaveBeenCalledTimes(1));
    expect(api.boardArrange).toHaveBeenCalledWith(
      "n1",
      [
        { kind: "ellipse", label: "Coleta" },
        { kind: "box", label: "Análise" },
      ],
      "ligue as duas",
      expect.any(Number),
    );
    expect(calls).toContain('actions connect 1 2 [{"id":"a","members":["a","a-t"]},{"id":"b","members":["b"]}]');
    expect(api.canvasApply).toHaveBeenCalledWith("n1", [{ id: "x1", json: '{"id":"x1","type":"arrow"}' }], []);
    expect(await screen.findByShadowText("1 ação no quadro. Ctrl+Z desfaz.")).toBeTruthy();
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

  it("pins a dragged note as a card where it lands, and the card shows the note as it is now", async () => {
    const { api, board } = await setup();
    const { overAccepted, dataTransfer } = dropNote(board, DOC);
    expect(overAccepted).toBe(true);
    expect(dataTransfer.dropEffect).toBe("copy");
    // (The test DOM gives a drop no position: it counts as none.)
    expect(calls).toContain(`cards ["${DOC}"] -`);
    await waitFor(() => expect(api.canvasApply).toHaveBeenCalledTimes(1));
    expect(await screen.findByShadowText("1 cartão no quadro. Ctrl+Z desfaz.")).toBeTruthy();
    // The board writes the note's title and first lines inside the card;
    // a screen reader hears the title from the list.
    await waitFor(() => expect(texts[DOC]).toEqual({ title: "Introdução", tag: "", body: "Começo de Introdução", missing: false }));
    const cards = await screen.findByShadowRole("list", { name: "Cartões de notas" });
    expect(await within(cards).findByShadowRole("button", { name: "Abrir: Introdução" })).toBeTruthy();
    // The board itself never becomes a card of itself; a drag of anything
    // else is left alone.
    calls.length = 0;
    dropNote(board, "n1");
    const plain = fireEvent.dragOver(board, { dataTransfer: { types: ["text/plain"], getData: () => "x" } });
    expect(plain).toBe(true);
    expect(calls.filter((c) => c.startsWith("cards"))).toEqual([]);
  });

  it("says a card's note is missing on this device, and reads the notes again after a sync", async () => {
    const { api, board, synced } = await setup();
    dropNote(board, GONE);
    const cards = await screen.findByShadowRole("list", { name: "Cartões de notas" });
    expect(await within(cards).findByShadowRole("button", { name: "Abrir: Nota que você não tem" })).toBeTruthy();
    // The list and the text the board draws in the card are written by
    // separate effects, so the card's text is awaited like the others.
    await waitFor(() => expect(texts[GONE]).toEqual({ title: "Nota que você não tem", tag: "", body: "", missing: true }));
    const reads = api.noteLinkTitles.mock.calls.length;
    synced(1);
    await waitFor(() => expect(api.noteLinkTitles.mock.calls.length).toBe(reads + 1));
    openCardOf(board, GONE);
    expect(await screen.findByShadowText("Este cartão é de uma nota que não está neste aparelho.")).toBeTruthy();
  });

  it("adds the ticked notes as cards, listing neither the board nor the trash", async () => {
    await setup();
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar notas" }));
    const dialog = await findDialog("Adicionar notas ao quadro");
    await within(dialog).findByShadowRole("checkbox", { name: "Introdução" });
    expect(within(dialog).queryByShadowRole("checkbox", { name: "Quadro" })).toBeNull();
    expect(within(dialog).queryByShadowRole("checkbox", { name: "Rascunho velho" })).toBeNull();
    fireEvent.click(within(dialog).getByShadowRole("checkbox", { name: "Outro quadro" }));
    fireEvent.click(within(dialog).getByShadowRole("checkbox", { name: "Introdução" }));
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Adicionar 2 notas" }));
    await waitFor(() => expect(calls).toContain(`cards ["${OTHER}","${DOC}"] -`));
    expect(await screen.findByShadowText("2 cartões no quadro. Ctrl+Z desfaz tudo de uma vez.")).toBeTruthy();
  });

  it("lists neither a note already pinned nor more than the board takes at once", async () => {
    maxCards = 1;
    const { board } = await setup();
    dropNote(board, DOC);
    await waitFor(() => expect(texts[DOC]?.title).toBe("Introdução"));
    // Frames that change no card build no list.
    const built = cardsRead;
    redraw = true;
    await waitFor(() => expect(redraw).toBe(false));
    expect(cardsRead).toBe(built);
    fireEvent.click(screen.getByShadowRole("button", { name: "Adicionar notas" }));
    const dialog = await findDialog("Adicionar notas ao quadro");
    await within(dialog).findByShadowRole("checkbox", { name: "Outro quadro" });
    expect(within(dialog).queryByShadowRole("checkbox", { name: "Introdução" })).toBeNull();
    fireEvent.click(within(dialog).getByShadowRole("checkbox", { name: "Outro quadro" }));
    expect(await within(dialog).findByShadowText("Entram no máximo 1 notas de uma vez.")).toBeTruthy();
  });

  it("closes the note beside the board when it goes to the trash", async () => {
    const { api, board, synced } = await setup();
    dropNote(board, DOC);
    await waitFor(() => expect(texts[DOC]?.title).toBe("Introdução"));
    openCardOf(board, DOC);
    await screen.findByShadowRole("dialog", { name: "Nota Introdução ao lado do quadro" });
    api.noteLinkTitles.mockImplementation(async (ids: string[]) =>
      vault.filter((n) => ids.includes(n.id)).map((n) => (n.id === DOC ? { ...n, trashed: true } : n)),
    );
    synced(1);
    await waitFor(() => expect(screen.queryByShadowRole("dialog")).toBeNull());
    expect(await screen.findByShadowText("A nota aberta ao lado do quadro foi para a lixeira ou saiu deste aparelho, e o painel dela fechou.")).toBeTruthy();
    await waitFor(() => expect(texts[DOC]?.tag).toBe("Na lixeira"));
  });

  it("asks to finish first when the board is busy and takes no card", async () => {
    const { api, board } = await setup();
    busyNow = true;
    dropNote(board, DOC);
    expect(await screen.findByShadowText("Termine o que está fazendo no quadro e tente de novo.")).toBeTruthy();
    expect(api.canvasApply).not.toHaveBeenCalled();
    expect(calls.filter((c) => c.startsWith("cards"))).toEqual([]);
  });

  it("says nothing when every note dropped is already on the board", async () => {
    const { api, board } = await setup();
    dropNote(board, DOC);
    expect(await screen.findByShadowText("1 cartão no quadro. Ctrl+Z desfaz.")).toBeTruthy();
    await waitFor(() => expect(api.canvasApply).toHaveBeenCalledTimes(1));
    dropNote(board, DOC);
    await act(async () => {});
    expect(calls.filter((c) => c.startsWith("cards"))).toHaveLength(2);
    expect(screen.queryByShadowText("Termine o que está fazendo no quadro e tente de novo.")).toBeNull();
    expect(api.canvasApply).toHaveBeenCalledTimes(1);
  });

  it("shows a trashed note's card with its tag", async () => {
    const { board } = await setup();
    dropNote(board, TRASHED);
    await waitFor(() => expect(texts[TRASHED]?.tag).toBe("Na lixeira"));
    const cards = await screen.findByShadowRole("list", { name: "Cartões de notas" });
    expect(within(cards).getByShadowRole("button", { name: "Abrir: Rascunho velho, Na lixeira" })).toBeTruthy();
  });

  it("opens a card from the keyboard, through its button in the list", async () => {
    const { board } = await setup();
    dropNote(board, DOC);
    const cards = await screen.findByShadowRole("list", { name: "Cartões de notas" });
    const button = await within(cards).findByShadowRole("button", { name: "Abrir: Introdução" });
    button.focus();
    fireEvent.click(button);
    expect(await screen.findByShadowRole("dialog", { name: "Nota Introdução ao lado do quadro" })).toBeTruthy();
  });

  it("opens a card under the tools, not at a fixed height over them", async () => {
    const { panel } = await withCardOpen();
    expect(panel.parentElement!.previousElementSibling).toBe(screen.getByShadowRole("toolbar", { name: "Ferramentas" }).parentElement);
    expect(panel.style.top).toBe("");
  });

  it("drops a card opening that the vault changed under, so a trashed note never opens beside the board", async () => {
    const { api, board, synced } = await setup();
    dropNote(board, DOC);
    await waitFor(() => expect(texts[DOC]?.title).toBe("Introdução"));
    let answer: (writable: boolean) => void = () => {};
    api.noteWritable.mockImplementationOnce(() => new Promise<boolean>((done) => (answer = done)));
    openCardOf(board, DOC);
    await waitFor(() => expect(api.noteWritable).toHaveBeenCalled());
    // The note goes to the trash while the opening waits.
    synced(1);
    await act(async () => answer(true));
    await act(async () => {});
    expect(screen.queryByShadowRole("dialog")).toBeNull();
  });

  it("keeps a save from the panel on its card when an older read of the vault comes back later", async () => {
    const { api, board, panel } = await withCardOpen();
    // A second card's read waits on the vault, holding DOC as it was.
    let release: () => void = () => {};
    const gate = new Promise<void>((done) => (release = done));
    api.noteLinkTitles.mockImplementationOnce(async (ids: string[]) => {
      await gate;
      return vault.filter((n) => ids.includes(n.id));
    });
    dropNote(board, OTHER);
    await waitFor(() => expect(api.noteLinkTitles).toHaveBeenLastCalledWith([OTHER]));
    fireEvent.click(within(panel).getByShadowRole("button", { name: "salvar" }));
    await waitFor(() => expect(texts[DOC]?.title).toBe("Introdução revista"));
    await act(async () => release());
    await waitFor(() => expect(texts[OTHER]?.title).toBe("Outro quadro"));
    expect(texts[DOC]).toMatchObject({ title: "Introdução revista", body: "Texto novo" });
  });

  it("opens a card's text note beside the board and another kind in its own place", async () => {
    const { api, board, onOpenNote } = await setup();
    dropNote(board, DOC);
    await waitFor(() => expect(texts[DOC]?.title).toBe("Introdução"));
    api.noteWritable.mockResolvedValueOnce(false);
    openCardOf(board, DOC);
    const panel = await screen.findByShadowRole("dialog", { name: "Nota Introdução ao lado do quadro" });
    expect(within(panel).getByShadowText(`editor ${DOC} ro`)).toBeTruthy();
    fireEvent.click(within(panel).getByShadowRole("button", { name: "Abrir a nota" }));
    expect(onOpenNote).toHaveBeenCalledWith(DOC);
    // A save there renames the note: the panel and the card follow at once,
    // without asking the vault again.
    const reads = api.noteLinkTitles.mock.calls.length;
    fireEvent.click(within(panel).getByShadowRole("button", { name: "salvar" }));
    expect(await screen.findByShadowRole("dialog", { name: "Nota Introdução revista ao lado do quadro" })).toBeTruthy();
    await waitFor(() => expect(texts[DOC]).toMatchObject({ title: "Introdução revista", body: "Texto novo" }));
    expect(api.noteLinkTitles.mock.calls.length).toBe(reads);
    fireEvent.keyDown(screen.getByShadowRole("dialog"), { key: "Escape" });
    await waitFor(() => expect(screen.queryByShadowRole("dialog")).toBeNull());
    openCardOf(board, OTHER);
    await waitFor(() => expect(onOpenNote).toHaveBeenCalledWith(OTHER));
    expect(screen.queryByShadowRole("dialog")).toBeNull();
  });

  /** Drops DOC on the board and opens its card: the panel beside the board. */
  async function docPanel(board: HTMLElement) {
    dropNote(board, DOC);
    await waitFor(() => expect(texts[DOC]?.title).toBe("Introdução"));
    openCardOf(board, DOC);
    return screen.findByShadowRole("dialog", { name: "Nota Introdução ao lado do quadro" });
  }

  /** From now on the vault reads DOC as marked sensitive. */
  function markDoc(api: ReturnType<typeof fakeApi>) {
    api.noteLinkTitles.mockImplementation(async (ids: string[]) =>
      vault.filter((n) => ids.includes(n.id)).map((n) => (n.id === DOC ? { ...n, excerpt: "", sensitive: true, guarded: true } : n)),
    );
  }

  /** Waits for the panel to show the password box in place of DOC's editor. */
  async function locked(panel: HTMLElement) {
    expect(await within(panel).findByShadowRole("form", { name: "Abrir nota sensível" })).toBeTruthy();
    expect(within(panel).queryByShadowText(`editor ${DOC} rw`)).toBeNull();
  }

  it("locks a card's note beside the board when the drawer closes and the note was marked since it opened", async () => {
    const { api, board, drawerTo } = await setup(true);
    const panel = await docPanel(board);
    expect(within(panel).getByShadowText(`editor ${DOC} rw`)).toBeTruthy();
    // Marked on another device while it was open: the close reads it again.
    markDoc(api);
    drawerTo(false);
    await locked(panel);
    // The drawer opens again: the note's editor comes back.
    drawerTo(true);
    expect(await within(panel).findByShadowText(`editor ${DOC} rw`)).toBeTruthy();
  });

  it("shows a sensitive card's note beside the board only while the drawer is open", async () => {
    const { api, board, drawerTo } = await setup(false);
    markDoc(api);
    const panel = await docPanel(board);
    await locked(panel);
    drawerTo(true);
    expect(await within(panel).findByShadowText(`editor ${DOC} rw`)).toBeTruthy();
    drawerTo(false);
    await locked(panel);
  });

  it("keeps a card's note locked after the drawer closes until a fresh read says it is open", async () => {
    const { api, board, drawerTo } = await setup(true);
    const panel = await docPanel(board);
    // The read on the close fails: the note stays locked.
    api.noteLinkTitles.mockRejectedValueOnce(new Error("vault busy"));
    drawerTo(false);
    await locked(panel);
    drawerTo(true);
    expect(await within(panel).findByShadowText(`editor ${DOC} rw`)).toBeTruthy();
    // It reads as open, under a title from before a save: the editor comes
    // back and the panel keeps the title it has.
    api.noteLinkTitles.mockImplementationOnce(async (ids: string[]) =>
      vault.filter((n) => ids.includes(n.id)).map((n) => ({ ...n, title: "Título antigo" })),
    );
    drawerTo(false);
    await waitFor(() => expect(within(panel).getByShadowText(`editor ${DOC} rw`)).toBeTruthy());
    expect(screen.getByShadowRole("dialog", { name: "Nota Introdução ao lado do quadro" })).toBeTruthy();
  });

  it("locks a card's note beside the board when a sync marks it while the drawer is closed", async () => {
    const { api, board, synced } = await setup(false);
    const panel = await docPanel(board);
    expect(within(panel).getByShadowText(`editor ${DOC} rw`)).toBeTruthy();
    // Another device marks it: the vault changed, the drawer stays closed.
    markDoc(api);
    synced(1);
    await locked(panel);
  });

  it("keeps a card's note locked when an older read lands after a sync marked it", async () => {
    const { api, board, drawerTo, synced } = await setup(true);
    const panel = await docPanel(board);
    // The read on the close waits; it holds the note as it was, open.
    let answer: (notes: NoteSummary[]) => void = () => {};
    api.noteLinkTitles.mockImplementationOnce(() => new Promise<NoteSummary[]>((done) => (answer = done)));
    drawerTo(false);
    await locked(panel);
    // A sync marks it meanwhile: the newer read says so.
    markDoc(api);
    synced(1);
    await locked(panel);
    // The older read lands now: it changes nothing.
    await act(async () => answer(vault.filter((n) => n.id === DOC)));
    await locked(panel);
  });
});
