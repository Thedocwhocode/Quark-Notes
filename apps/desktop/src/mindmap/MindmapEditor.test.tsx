// Checks the mind map editor as a person uses it: the keyboard adds, edits,
// walks, folds and moves ideas; a read-only map can still be walked; the
// map becomes an outline on the clipboard or a text note.
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { MindmapEditor } from "./MindmapEditor";
import { fakeApi } from "../test/app";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { MindmapOp, MindmapView, NoteSummary } from "../lib/types";

/** Tese → (Método → Entrevistas), Dados. */
const MAP: MindmapView = {
  nodes: [
    { id: "root", parent: null, text: "Tese", fold: false },
    { id: "m", parent: "root", text: "Método", fold: false },
    { id: "e", parent: "m", text: "Entrevistas", fold: false },
    { id: "d", parent: "root", text: "Dados", fold: false },
  ],
};

const summary = { id: "mm1", title: "Tese", kind: "mindmap" } as NoteSummary;

/** Shows mind map note "mm1"; `mindmapRead` answers with `map` unless overridden. */
function show(extra: Partial<Api> = {}, readOnly = false, map: MindmapView = MAP, onCreated?: (n: NoteSummary) => void) {
  const mindmapApply = vi.fn((_id: string, _ops: MindmapOp[]) => Promise.resolve(summary));
  const api = fakeApi({ mindmapRead: vi.fn(() => Promise.resolve(map)), mindmapApply, ...extra });
  const onSummary = vi.fn();
  const { unmount } = render(
    <ApiContext.Provider value={api}>
      <MindmapEditor
        noteId="mm1"
        onSummary={onSummary}
        readOnly={readOnly}
        makeNote={onCreated && ((make) => make().then((n) => void (n && onCreated(n))))}
      />
    </ApiContext.Provider>,
  );
  return { api, mindmapApply, onSummary, unmount };
}

/** Every change sent to the vault so far, in order, whatever the batches. */
const sent = (apply: ReturnType<typeof vi.fn>) => apply.mock.calls.flatMap((c) => c[1] as MindmapOp[]);
const item = (name: string) => screen.getByShadowRole("treeitem", { name });

describe("mind map note editor", () => {
  it("draws the ideas as a tree and walks it with the arrows", async () => {
    show();
    expect(await screen.findByShadowRole("tree", { name: "Tese" })).toBeTruthy();
    const root = item("Tese");
    expect(root.getAttribute("aria-level")).toBe("1");
    expect(item("Entrevistas").getAttribute("aria-level")).toBe("3");
    expect(item("Método").getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByShadowText("4 ideias")).toBeTruthy();
    root.focus();
    fireEvent.keyDown(root, { key: "ArrowRight" });
    await waitFor(() => expect(item("Método").getAttribute("aria-selected")).toBe("true"));
    const focused = item("Método");
    await waitFor(() => expect((focused.getRootNode() as Document | ShadowRoot).activeElement?.getAttribute("aria-label")).toBe("Método"));
    fireEvent.keyDown(item("Método"), { key: "ArrowDown" });
    await waitFor(() => expect(item("Dados").getAttribute("aria-selected")).toBe("true"));
    expect(item("Dados").tabIndex).toBe(0);
    expect(item("Método").tabIndex).toBe(-1);
  });

  it("adds a child with Tab, names it and keeps it", async () => {
    const { mindmapApply } = show();
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Dados" }), { key: "Tab" });
    const field = screen.getByShadowRole("textbox", { name: "Texto da ideia" });
    fireEvent.change(field, { target: { value: "Survey 2025" } });
    fireEvent.blur(field);
    expect(await screen.findByShadowRole("treeitem", { name: "Survey 2025" })).toBeTruthy();
    await waitFor(() => expect(sent(mindmapApply)).toHaveLength(2));
    const [add, text] = sent(mindmapApply);
    expect(add).toMatchObject({ op: "addNode", parent: "d", text: "" });
    expect(text).toEqual({ op: "setText", id: (add as { id: string }).id, text: "Survey 2025" });
    // Saving once is enough: another blur on the way out saves nothing more.
    fireEvent.blur(field);
    await new Promise((r) => setTimeout(r, 20));
    expect(sent(mindmapApply)).toHaveLength(2);
  });

  it("keeps the name being typed when the map leaves the screen", async () => {
    const { mindmapApply, unmount } = show();
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Dados" }), { key: "F2" });
    fireEvent.change(screen.getByShadowRole("textbox", { name: "Texto da ideia" }), { target: { value: "Dados abertos" } });
    // Closed with no blur, as a sensitive drawer shutting does.
    unmount();
    await waitFor(() => expect(sent(mindmapApply)).toEqual([{ op: "setText", id: "d", text: "Dados abertos" }]));
  });

  it("adds a sibling right after the chosen idea with Enter, and a child under the central idea", async () => {
    const { mindmapApply } = show();
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Método" }), { key: "Enter" });
    fireEvent.keyDown(screen.getByShadowRole("textbox", { name: "Texto da ideia" }), { key: "Escape" });
    await waitFor(() => expect(sent(mindmapApply)[0]).toMatchObject({ op: "addNode", parent: "root", after: "m" }));
    fireEvent.keyDown(item("Tese"), { key: "Enter" });
    fireEvent.keyDown(screen.getByShadowRole("textbox", { name: "Texto da ideia" }), { key: "Escape" });
    await waitFor(() => expect(sent(mindmapApply)).toHaveLength(4));
    const [one, dropped, two, droppedToo] = sent(mindmapApply);
    expect(two).toMatchObject({ op: "addNode", parent: "root", after: "d" });
    // Escape drops the edit, and the idea never named goes with it.
    expect(dropped).toEqual({ op: "removeBlank", id: one.id });
    expect(droppedToo).toEqual({ op: "removeBlank", id: two.id });
    expect(screen.getByShadowText("4 ideias")).toBeTruthy();
  });

  it("renames with F2, cancels with Escape and removes with Delete", async () => {
    const { mindmapApply } = show();
    const dados = await screen.findByShadowRole("treeitem", { name: "Dados" });
    fireEvent.keyDown(dados, { key: "F2" });
    const field = screen.getByShadowRole("textbox", { name: "Texto da ideia" });
    expect((field as HTMLInputElement).value).toBe("Dados");
    fireEvent.change(field, { target: { value: "Achados" } });
    fireEvent.keyDown(field, { key: "Escape" });
    fireEvent.blur(field);
    expect(item("Dados")).toBeTruthy();
    // Backspace takes only a leaf, never a whole branch.
    fireEvent.keyDown(item("Método"), { key: "Backspace" });
    expect(sent(mindmapApply)).toEqual([]);
    fireEvent.keyDown(item("Método"), { key: "Delete" });
    await waitFor(() => expect(sent(mindmapApply)).toEqual([{ op: "removeNode", id: "m" }]));
    expect(screen.queryByShadowRole("treeitem", { name: "Entrevistas" })).toBeNull();
    // The choice moves to the next sibling.
    await waitFor(() => expect(item("Dados").getAttribute("aria-selected")).toBe("true"));
  });

  it("turns a pasted tab into a space and saves on Enter only after composing", async () => {
    const { mindmapApply } = show();
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Dados" }), { key: "F2" });
    const field = screen.getByShadowRole("textbox", { name: "Texto da ideia" });
    fireEvent.change(field, { target: { value: "a\tb" } });
    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    expect(screen.getByShadowRole("textbox", { name: "Texto da ideia" })).toBe(field);
    fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() => expect(sent(mindmapApply)).toEqual([{ op: "setText", id: "d", text: "a b" }]));
  });

  it("never removes the central idea", async () => {
    const { mindmapApply } = show();
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Tese" }), { key: "Delete" });
    expect((screen.getByShadowRole("button", { name: "Excluir ideia e seus ramos" }) as HTMLButtonElement).disabled).toBe(true);
    expect(mindmapApply).not.toHaveBeenCalled();
  });

  it("folds a branch with Space and opens it when a child is added", async () => {
    const { mindmapApply } = show();
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Método" }), { key: " " });
    await waitFor(() => expect(screen.queryByShadowRole("treeitem", { name: "Entrevistas" })).toBeNull());
    expect(item("Método").getAttribute("aria-expanded")).toBe("false");
    expect(screen.getByShadowRole("button", { name: "Abrir ramo (1 ideia escondida)" })).toBeTruthy();
    fireEvent.keyDown(item("Método"), { key: "Tab" });
    fireEvent.keyDown(screen.getByShadowRole("textbox", { name: "Texto da ideia" }), { key: "Escape" });
    await waitFor(() => expect(sent(mindmapApply)).toHaveLength(4));
    const ops = sent(mindmapApply);
    expect(ops[0]).toEqual({ op: "setFold", id: "m", fold: true });
    expect(ops[1]).toEqual({ op: "setFold", id: "m", fold: false });
    expect(ops[2]).toMatchObject({ op: "addNode", parent: "m", after: "e" });
    expect(screen.getByShadowRole("treeitem", { name: "Entrevistas" })).toBeTruthy();
  });

  it("moves an idea among its siblings with Alt and the arrows", async () => {
    const { mindmapApply } = show();
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Método" }), { key: "ArrowDown", altKey: true });
    await waitFor(() => expect(sent(mindmapApply)).toEqual([{ op: "moveNode", id: "m", parent: "root", after: "d" }]));
    expect(item("Dados").getAttribute("aria-posinset")).toBe("1");
    expect(item("Método").getAttribute("aria-posinset")).toBe("2");
  });

  it("lets a read-only map be walked and folded on screen, saving nothing", async () => {
    const { mindmapApply } = show({}, true);
    const metodo = await screen.findByShadowRole("treeitem", { name: "Método" });
    expect(screen.queryByShadowRole("button", { name: "Adicionar ideia filha" })).toBeNull();
    expect(metodo.getAttribute("draggable")).toBe("false");
    for (const key of ["Tab", "Enter", "Delete", "F2"]) fireEvent.keyDown(metodo, { key });
    expect(screen.queryByShadowRole("textbox")).toBeNull();
    fireEvent.keyDown(metodo, { key: " " });
    await waitFor(() => expect(screen.queryByShadowRole("treeitem", { name: "Entrevistas" })).toBeNull());
    expect(mindmapApply).not.toHaveBeenCalled();
  });

  it("moves a dropped idea under the one it lands on", async () => {
    const { mindmapApply } = show();
    const dados = await screen.findByShadowRole("treeitem", { name: "Dados" });
    const metodo = item("Método");
    // jsdom has no layout, so every node reads as having no height: a child drop.
    const dataTransfer = { setData: vi.fn(), effectAllowed: "", dropEffect: "" };
    fireEvent.dragStart(dados, { dataTransfer });
    fireEvent.dragOver(metodo, { dataTransfer, clientY: 0 });
    fireEvent.drop(metodo, { dataTransfer, clientY: 0 });
    await waitFor(() => expect(sent(mindmapApply)).toEqual([{ op: "moveNode", id: "d", parent: "m", after: "e" }]));
    // An idea dropped onto its own branch goes nowhere.
    fireEvent.dragStart(item("Método"), { dataTransfer });
    fireEvent.drop(item("Entrevistas"), { dataTransfer, clientY: 0 });
    await new Promise((r) => setTimeout(r, 20));
    expect(sent(mindmapApply)).toHaveLength(1);
  });

  it("opens a folded idea that another one is dropped into", async () => {
    const folded = { nodes: MAP.nodes.map((n) => (n.id === "m" ? { ...n, fold: true } : n)) };
    const { mindmapApply } = show({}, false, folded);
    const dados = await screen.findByShadowRole("treeitem", { name: "Dados" });
    const dataTransfer = { setData: vi.fn(), effectAllowed: "", dropEffect: "" };
    fireEvent.dragStart(dados, { dataTransfer });
    fireEvent.drop(item("Método"), { dataTransfer, clientY: 0 });
    await waitFor(() =>
      expect(sent(mindmapApply)).toEqual([
        { op: "setFold", id: "m", fold: false },
        { op: "moveNode", id: "d", parent: "m", after: "e" },
      ]),
    );
    await waitFor(() => expect(item("Dados")).toBeTruthy());
  });

  it("copies the outline once every change is stored", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const mindmapOutline = vi.fn(() => Promise.resolve("# Tese\n\n- Método\n"));
    show({ mindmapOutline });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Copiar como tópicos" }));
    expect(await screen.findByShadowText(/Tópicos copiados/)).toBeTruthy();
    expect(mindmapOutline).toHaveBeenCalledWith("mm1");
    expect(writeText).toHaveBeenCalledWith("# Tese\n\n- Método\n");
  });

  it("copies nothing when a change waiting to be stored is refused", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const mindmapOutline = vi.fn(() => Promise.resolve("# Tese\n"));
    show({ mindmapOutline, mindmapApply: vi.fn(() => Promise.reject(new Error("disk full"))) });
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Dados" }), { key: "F2" });
    const field = screen.getByShadowRole("textbox", { name: "Texto da ideia" });
    fireEvent.change(field, { target: { value: "Achados" } });
    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.click(screen.getByShadowRole("button", { name: "Copiar como tópicos" }));
    expect(await screen.findByShadowText(/disk full/)).toBeTruthy();
    await new Promise((r) => setTimeout(r, 20));
    expect(mindmapOutline).not.toHaveBeenCalled();
    expect(writeText).not.toHaveBeenCalled();
  });

  /** A clipboard to watch, an outline to copy, a note to make, and a vault
   * that refuses the first save and keeps the rest. */
  function refusingVault() {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const mindmapOutline = vi.fn(() => Promise.resolve("# Tese\n"));
    const mindmapRead = vi.fn(() => Promise.resolve(MAP));
    const mindmapApply = vi.fn().mockRejectedValueOnce(new Error("disk full")).mockResolvedValue(summary);
    const made = { id: "n9", title: "Tese", kind: "doc" } as NoteSummary;
    const mindmapToNote = vi.fn(() => Promise.resolve(made));
    const onCreated = vi.fn();
    return { writeText, onCreated, made, api: { mindmapOutline, mindmapRead, mindmapApply, mindmapToNote } };
  }

  /** Shows the map over `vault`, with the button that makes a text note. */
  const showOver = (vault: ReturnType<typeof refusingVault>) => show(vault.api, false, MAP, vault.onCreated);

  /** Renames "Dados" to "Achados", a change the vault refuses; returns the
   * refusal notice. */
  async function refusedRename() {
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Dados" }), { key: "F2" });
    const field = screen.getByShadowRole("textbox", { name: "Texto da ideia" });
    fireEvent.change(field, { target: { value: "Achados" } });
    fireEvent.keyDown(field, { key: "Enter" });
    return screen.findByShadowText(/Uma mudança não foi salva/);
  }

  /** Copying and making a text note do nothing while the notice `held`
   * shows; closing it discards the refused change and both go out. */
  async function heldUntilClosed(held: HTMLElement, { writeText, onCreated, made, api }: ReturnType<typeof refusingVault>) {
    const copy = () => fireEvent.click(screen.getByShadowRole("button", { name: "Copiar como tópicos" }));
    const toNote = () => fireEvent.click(screen.getByShadowRole("button", { name: "Criar nota de texto com os tópicos" }));
    copy();
    toNote();
    await new Promise((r) => setTimeout(r, 20));
    expect(api.mindmapOutline).not.toHaveBeenCalled();
    expect(api.mindmapToNote).not.toHaveBeenCalled();
    fireEvent.click(within(held.closest("[role=alert]") as HTMLElement).getByShadowRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByShadowText(/Uma mudança não foi salva/)).toBeNull());
    copy();
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("# Tese\n"));
    toNote();
    await waitFor(() => expect(onCreated).toHaveBeenCalledWith(made));
  }

  it("holds the exports after a refusal until its notice is closed, whatever else is saved", async () => {
    const vault = refusingVault();
    showOver(vault);
    const held = await refusedRename();
    await waitFor(() => expect(vault.api.mindmapRead).toHaveBeenCalledTimes(2));
    // Another change is stored, which also clears the refusal's own error:
    // the refused name is still missing, so the notice stays and nothing
    // goes out.
    fireEvent.keyDown(item("Método"), { key: " " });
    await waitFor(() => expect(vault.api.mindmapApply).toHaveBeenCalledTimes(2));
    expect(screen.queryByShadowText(/disk full/)).toBeNull();
    expect(screen.getByShadowText(/Uma mudança não foi salva/)).toBe(held);
    await heldUntilClosed(held, vault);
  });

  it("keeps the refusal notice and holds the exports when the map is closed and opened again", async () => {
    const vault = refusingVault();
    const { unmount } = showOver(vault);
    await refusedRename();
    // The person picks another note, then opens the map again.
    unmount();
    showOver(vault);
    await heldUntilClosed(await screen.findByShadowText(/Uma mudança não foi salva/), vault);
  });

  it("drops the edit under way when the map turns read-only", async () => {
    const mindmapApply = vi.fn((_id: string, _ops: MindmapOp[]) => Promise.resolve(summary));
    const api = fakeApi({ mindmapRead: vi.fn(() => Promise.resolve(MAP)), mindmapApply });
    const view = (readOnly: boolean) => (
      <ApiContext.Provider value={api}>
        <MindmapEditor noteId="mm1" onSummary={vi.fn()} readOnly={readOnly} />
      </ApiContext.Provider>
    );
    const { rerender } = render(view(false));
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Dados" }), { key: "F2" });
    fireEvent.change(screen.getByShadowRole("textbox", { name: "Texto da ideia" }), { target: { value: "Achados" } });
    rerender(view(true));
    await waitFor(() => expect(screen.queryByShadowRole("textbox", { name: "Texto da ideia" })).toBeNull());
    expect(item("Dados")).toBeTruthy();
    expect(mindmapApply).not.toHaveBeenCalled();
  });

  it("makes a text note from the map and hands it over", async () => {
    const note = { id: "n9", title: "Tese", kind: "doc" } as NoteSummary;
    const mindmapToNote = vi.fn(() => Promise.resolve(note));
    const onCreated = vi.fn();
    show({ mindmapToNote }, false, MAP, onCreated);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Criar nota de texto com os tópicos" }));
    await waitFor(() => expect(onCreated).toHaveBeenCalledWith(note));
  });

  it("hands the screen the note job before the pending save ends, and makes nothing if it is refused", async () => {
    let refuse: (e: Error) => void = () => undefined;
    const mindmapApply = vi.fn(() => new Promise<NoteSummary>((_ok, no) => (refuse = no)));
    const mindmapToNote = vi.fn(() => Promise.resolve({ id: "n9" } as NoteSummary));
    const results: (NoteSummary | null)[] = [];
    // The screen's side: it is called at once (and takes its stamp there),
    // then waits for the whole job.
    const makeNote = vi.fn((make: () => Promise<NoteSummary | null>) => make().then((made) => void results.push(made)));
    const api = fakeApi({ mindmapRead: vi.fn(() => Promise.resolve(MAP)), mindmapApply, mindmapToNote });
    render(
      <ApiContext.Provider value={api}>
        <MindmapEditor noteId="mm1" onSummary={vi.fn()} makeNote={makeNote} />
      </ApiContext.Provider>,
    );
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Dados" }), { key: "F2" });
    const field = screen.getByShadowRole("textbox", { name: "Texto da ideia" });
    fireEvent.change(field, { target: { value: "Achados" } });
    fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() => expect(mindmapApply).toHaveBeenCalled());
    fireEvent.click(screen.getByShadowRole("button", { name: "Criar nota de texto com os tópicos" }));
    // The save is still pending, yet the screen already has the job.
    await waitFor(() => expect(makeNote).toHaveBeenCalledTimes(1));
    expect(results).toEqual([]);
    refuse(new Error("disk full"));
    await waitFor(() => expect(results).toEqual([null]));
    expect(mindmapToNote).not.toHaveBeenCalled();
  });

  it("shows why a change was refused and the map as the vault keeps it", async () => {
    const mindmapRead = vi.fn(() => Promise.resolve(MAP));
    const mindmapApply = vi.fn(() => Promise.reject(new Error("unknown node")));
    show({ mindmapRead, mindmapApply });
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Método" }), { key: "Delete" });
    expect(await screen.findByShadowText(/unknown node/)).toBeTruthy();
    expect(await screen.findByShadowRole("treeitem", { name: "Entrevistas" })).toBeTruthy();
    expect(mindmapRead).toHaveBeenCalledTimes(2);
  });

  it("refuses a new idea once the map is full", async () => {
    const full: MindmapView = {
      nodes: [
        { id: "root", parent: null, text: "Tese", fold: false },
        ...Array.from({ length: 1999 }, (_, i) => ({ id: `n${i}`, parent: "root", text: `I${i}`, fold: false })),
      ],
    };
    const { mindmapApply } = show({}, false, full);
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Tese" }), { key: "Tab" });
    expect(await screen.findByShadowText("O mapa já tem 2.000 ideias, o máximo.")).toBeTruthy();
    expect(mindmapApply).not.toHaveBeenCalled();
  });

  /** The field of the idea being named; types `text` in it and presses `key`. */
  const type = (text: string, key: string) => {
    const field = screen.getByShadowRole("textbox", { name: "Texto da ideia" });
    expect(document.activeElement).toBe(field);
    fireEvent.change(field, { target: { value: text } });
    fireEvent.keyDown(field, { key });
  };

  it("goes on from one idea to the next while they are typed, losing none", async () => {
    const empty: MindmapView = { nodes: [{ id: "root", parent: null, text: "", fold: false }] };
    const { mindmapApply } = show({}, false, empty);
    fireEvent.keyDown(await screen.findByShadowRole("treeitem"), { key: "F2" });
    type("Choque", "Enter");
    type("Cardiogênico", "Enter");
    type("Distributivo", "Tab");
    type("Séptico", "Enter");
    // Nothing more to say: Enter on an empty idea ends it and leaves none behind.
    type("", "Enter");
    expect(screen.queryByShadowRole("textbox")).toBeNull();
    const levels = ["Choque", "Cardiogênico", "Distributivo", "Séptico"].map((n) => [n, item(n).getAttribute("aria-level")]);
    expect(levels).toEqual([["Choque", "1"], ["Cardiogênico", "2"], ["Distributivo", "2"], ["Séptico", "3"]]);
    expect(screen.getByShadowText("4 ideias")).toBeTruthy();
    expect(item("Séptico").getAttribute("aria-selected")).toBe("true");
    await waitFor(() => expect(sent(mindmapApply).filter((op) => op.op === "setText")).toHaveLength(4));
  });

  it("only ends the edit when an idea that had a name gets another", async () => {
    const { mindmapApply } = show();
    fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Dados" }), { key: "F2" });
    type("Achados", "Enter");
    expect(screen.queryByShadowRole("textbox")).toBeNull();
    await waitFor(() => expect(sent(mindmapApply)).toEqual([{ op: "setText", id: "d", text: "Achados" }]));
  });

  it("puts letters typed on a chosen idea in its name, and leaves shortcuts alone", async () => {
    show();
    const dados = await screen.findByShadowRole("treeitem", { name: "Dados" });
    fireEvent.keyDown(dados, { key: "c", ctrlKey: true });
    expect(screen.queryByShadowRole("textbox")).toBeNull();
    fireEvent.keyDown(dados, { key: "2" });
    const field = screen.getByShadowRole("textbox", { name: "Texto da ideia" }) as HTMLInputElement;
    expect([field.value, field.selectionStart]).toEqual(["Dados2", 6]);
    fireEvent.keyDown(field, { key: "Escape" });
    // An accent under way opens the field and is not written twice.
    fireEvent.keyDown(item("Dados"), { key: "Dead" });
    expect((screen.getByShadowRole("textbox", { name: "Texto da ideia" }) as HTMLInputElement).value).toBe("Dados");
  });

  for (const [way, leave] of [
    ["Escape", (field: HTMLElement) => fireEvent.keyDown(field, { key: "Escape" })],
    ["leaving the field", (field: HTMLElement) => fireEvent.blur(field)],
  ] as const)
    it(`keeps the name another device gave to an idea still open here, on ${way}`, async () => {
      let map = MAP;
      const mindmapApply = vi.fn((_id: string, _ops: MindmapOp[]) => Promise.resolve(summary));
      const api = fakeApi({ mindmapRead: vi.fn(() => Promise.resolve(map)), mindmapApply });
      const at = (remoteVersion: number) => (
        <ApiContext.Provider value={api}>
          <MindmapEditor noteId="mm1" onSummary={() => undefined} remoteVersion={remoteVersion} />
        </ApiContext.Provider>
      );
      const { rerender } = render(at(0));
      fireEvent.keyDown(await screen.findByShadowRole("treeitem", { name: "Dados" }), { key: "Enter" });
      await waitFor(() => expect(sent(mindmapApply)).toHaveLength(1));
      const added = sent(mindmapApply)[0] as { id: string };
      map = { nodes: [...MAP.nodes, { id: added.id, parent: "root", text: "Vindo de fora", fold: false }] };
      const reads = vi.mocked(api.mindmapRead).mock.calls.length;
      rerender(at(1));
      await waitFor(() => expect(vi.mocked(api.mindmapRead).mock.calls.length).toBeGreaterThan(reads));
      await new Promise((r) => setTimeout(r, 20));
      leave(screen.getByShadowRole("textbox", { name: "Texto da ideia" }));
      expect(item("Vindo de fora")).toBeTruthy();
      expect(sent(mindmapApply)).toHaveLength(1);
    });
});
