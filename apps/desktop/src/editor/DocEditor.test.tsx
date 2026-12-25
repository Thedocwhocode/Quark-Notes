import { describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { screen as shadow } from "shadow-dom-testing-library";
import { EditorView } from "@codemirror/view";
import { undo } from "@codemirror/commands";
import { closeSearchPanel, gotoLine, openSearchPanel } from "@codemirror/search";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { TextEdit } from "../lib/types";
import { setLocale } from "../i18n";
import { DocEditor } from "./DocEditor";

function cm(): EditorView {
  const dom = screen.getByTestId("editor").querySelector(".cm-editor") as HTMLElement;
  return EditorView.findFromDOM(dom)!;
}

function setup(initial: string, onTranslate?: () => void, onNoteMade?: () => void, tasksVersion?: number, onOpenNote?: (id: string) => void) {
  const store = { body: initial, version: "v0", n: 0 };
  const api = {
    readNote: vi.fn(async () => ({ note: { id: "n1", title: store.body.split("\n")[0] }, body: store.body, version: store.version })),
    editNote: vi.fn(async (_id: string, _base: string, _edits: TextEdit[]) => ({
      note: { id: "n1", title: "Pauta" },
      version: `local${++store.n}`,
    })),
    render: vi.fn(async () => ({ html: "", css: "", diagnostics: [] })),
    askStatus: vi.fn(async () => ({ chosen: "qwen3-4b", server_found: true, cpu_ok: true })),
    noteTool: vi.fn(async () => ({ text: "- Ana envia o relatório.", cut: false })),
    askCancel: vi.fn(async () => undefined),
    onAsk: vi.fn(async () => () => undefined),
    tasksList: vi.fn(async () => ({ tasks: [], projects: [], focus_min: {}, day: { start: "09:00", end: "17:00" } })),
    tasksFromNote: vi.fn(async () => ({ added: [], skipped: 1, over: 0 })),
    commentsRead: vi.fn(async (_id: string, at: string) => ({ my_name: "", threads: [], suggestions: [] as unknown[], version: at, unread: false, text_changed: false })),
    commentsApply: vi.fn(async (_id: string, _ops: unknown[], at: string) => ({ my_name: "", threads: [], suggestions: [], version: at, unread: false, text_changed: false })),
    noteReferences: vi.fn(async () => ({ notes: [], total: 0 })),
    noteMentions: vi.fn(async () => ({ notes: [], total: 0 })),
    noteRelated: vi.fn(async () => null),
    noteRelatedDismiss: vi.fn(async () => undefined),
    folders: vi.fn(async () => []),
    graphNote: vi.fn(async () => ({ nodes: [], edges: [], total: 0, center: null })),
  };
  const onSummary = vi.fn();
  const view = (remoteVersion: number, noteId = "n1") => (
    <ApiContext.Provider value={api as unknown as Api}>
      <DocEditor noteId={noteId} catalog={[]} onSummary={onSummary} initialMode="edit" remoteVersion={remoteVersion} onTranslate={onTranslate} onNoteMade={onNoteMade} tasksVersion={tasksVersion} onOpenNote={onOpenNote} />
    </ApiContext.Provider>
  );
  const r = render(view(0));
  return { api, store, onSummary, bump: (v: number) => r.rerender(view(v)), open: (id: string) => r.rerender(view(0, id)) };
}

/** Bia's suggestion of "2" for "dois" in "um dois". */
const offeredSuggestion = {
  id: "s",
  from: 3,
  to: 7,
  place: "here",
  quote: "dois",
  text: "2",
  by: "bia",
  name: "",
  at: 0,
  mine: false,
  state: "open",
  decided_by: "",
  decided_name: "",
  decided_mine: false,
};

/** Offers `offeredSuggestion` while the note reads "um dois"; accepting
 * it swaps the words in the vault and answers that the text changed. */
function offerSuggestion(api: ReturnType<typeof setup>["api"], store: ReturnType<typeof setup>["store"]) {
  api.commentsRead.mockImplementation(async (_id: string, at: string) => ({
    my_name: "",
    threads: [],
    suggestions: store.body === "um dois" ? [offeredSuggestion] : [],
    version: at,
    unread: false,
    text_changed: false,
  }));
  api.commentsApply.mockImplementation(async (_id: string, _ops: unknown[], at: string) => {
    store.body = "um 2";
    store.version = "v1";
    return { my_name: "", threads: [], suggestions: [], version: at, unread: false, text_changed: true };
  });
}

/** Note `text`, with a way to open notes, whose panel suggests the note
 * "Diuréticos" (n9) as a link. */
function withSuggestion(text: string) {
  const r = setup(text, undefined, undefined, undefined, () => undefined);
  r.api.noteRelated.mockResolvedValue({
    notes: [{ note: { id: "n9", title: "Diuréticos" }, excerpt: "Tiazídicos e alça." }],
    indexed: true,
  } as never);
  return r;
}

describe("DocEditor", () => {
  it("keeps room for the text when the panels around it are open", async () => {
    setup("# Pauta");
    const row = (await screen.findByTestId("editor")).parentElement!;
    expect(row.style.minHeight).toBe("240px");
    // From 0px: starting from the text's length, a long note would push the window.
    expect(row.style.flex).toBe("1 1 0px");
  });

  it("applies another device's change without sending it back", async () => {
    const { api, store, bump } = setup("# Pauta\nitem 1");
    await waitFor(() => expect(cm().state.doc.toString()).toContain("item 1"));
    expect(screen.getByRole("textbox", { name: "Texto da nota" })).toBeTruthy();
    store.body = "# Pauta\nitem 1\nitem 2 de outro aparelho";
    store.version = "v1";
    bump(1);
    await waitFor(() => expect(cm().state.doc.toString()).toContain("item 2 de outro aparelho"));
    expect(api.editNote).not.toHaveBeenCalled();
  });

  it("sends each edit with the version of the text it was made on", async () => {
    const { api, store, bump } = setup("abc");
    await waitFor(() => expect(cm().state.doc.toString()).toBe("abc"));
    act(() => cm().dispatch({ changes: { from: 3, insert: "d" } }));
    await waitFor(() => expect(api.editNote).toHaveBeenCalledTimes(1));
    expect(api.editNote.mock.calls[0].slice(1)).toEqual(["v0", [{ from: 3, to: 3, insert: "d" }]]);
    act(() => cm().dispatch({ changes: { from: 0, insert: "X" } }));
    await waitFor(() => expect(api.editNote).toHaveBeenCalledTimes(2));
    expect(api.editNote.mock.calls[1][1]).toBe("local1");

    // After a remote refresh the editor works from the merged version.
    store.body = "# t\nXabcd";
    store.version = "merged";
    bump(1);
    await waitFor(() => expect(cm().state.doc.toString()).toBe("# t\nXabcd"));
    act(() => cm().dispatch({ changes: { from: 9, insert: "!" } }));
    await waitFor(() => expect(api.editNote).toHaveBeenCalledTimes(3));
    expect(api.editNote.mock.calls[2][1]).toBe("merged");
  });

  it("sends what was just typed before translating", async () => {
    const onTranslate = vi.fn();
    const { api } = setup("abc", onTranslate);
    await waitFor(() => expect(cm().state.doc.toString()).toBe("abc"));
    // The store answers only when told to.
    let answer: () => void = () => undefined;
    api.editNote.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = () => resolve({ note: { id: "n1", title: "Pauta" }, version: "local1" });
        }),
    );
    act(() => cm().dispatch({ changes: { from: 3, insert: "d" } }));
    await waitFor(() => expect(api.editNote).toHaveBeenCalledTimes(1));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Traduzir nota" }));
    await act(async () => {
      await Promise.resolve();
    });
    expect(onTranslate).not.toHaveBeenCalled();
    await act(async () => answer());
    await waitFor(() => expect(onTranslate).toHaveBeenCalledTimes(1));
  });

  it("puts an assistant draft in as one edit that reaches the store and one undo takes out", async () => {
    const { api } = setup("# Pauta\nitem 1\nitem 2", undefined, () => undefined);
    await waitFor(() => expect(cm().state.doc.toString()).toContain("item 2"));
    act(() => cm().dispatch({ selection: { anchor: 10 } }));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Assistente" }));
    const go = await shadow.findByShadowRole("button", { name: "Escrever" });
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
    fireEvent.click(go);
    expect(api.noteTool).toHaveBeenCalledWith("n1", "summary", null, expect.any(Number));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Inserir na nota" }));
    const withDraft = "# Pauta\nitem 1\n\n- Ana envia o relatório.\n\nitem 2";
    await waitFor(() => expect(cm().state.doc.toString()).toBe(withDraft));
    await waitFor(() => expect(api.editNote).toHaveBeenCalledTimes(1));
    expect(api.editNote.mock.calls[0][2]).toEqual([{ from: 14, to: 14, insert: "\n\n- Ana envia o relatório.\n" }]);
    expect(await shadow.findByShadowText("Rascunho inserido na nota. Ctrl+Z desfaz.")).toBeTruthy();
    // One undo takes the whole draft out, and the store hears of that too.
    act(() => void undo(cm()));
    expect(cm().state.doc.toString()).toBe("# Pauta\nitem 1\nitem 2");
    await waitFor(() => expect(api.editNote).toHaveBeenCalledTimes(2));
  });

  it("keeps the task-list draft open when it makes no new task", async () => {
    const { api } = setup("# Pauta", undefined, () => undefined, 0);
    await waitFor(() => expect(cm().state.doc.toString()).toBe("# Pauta"));
    api.noteTool.mockResolvedValueOnce({ text: "- [ ] Ana envia o relatório.", cut: false });
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Assistente" }));
    const go = await shadow.findByShadowRole("button", { name: "Escrever" });
    // The toolbar has a "Lista de tarefas" block button too: pick the dialog's.
    const kinds = await shadow.findAllByShadowRole("button", { name: "Lista de tarefas" });
    fireEvent.click(kinds.find((b) => !b.closest('[role="toolbar"]'))!);
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
    fireEvent.click(go);
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Criar tarefas" }));
    await waitFor(() => expect(api.tasksFromNote).toHaveBeenCalledTimes(1));
    // The dialog says why and keeps the draft to fix or insert.
    expect((await shadow.findByShadowRole("alert")).textContent).toContain("Nenhuma tarefa nova.");
    expect(shadow.getByShadowRole("button", { name: "Criar tarefas" })).toBeTruthy();
  });

  it("a click made while the last edit is on its way is dropped if another note opens first", async () => {
    const onTranslate = vi.fn();
    const { api, open } = setup("abc", onTranslate, () => undefined);
    await waitFor(() => expect(cm().state.doc.toString()).toBe("abc"));
    let answer: () => void = () => undefined;
    api.editNote.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = () => resolve({ note: { id: "n1", title: "Pauta" }, version: "local1" });
        }),
    );
    act(() => cm().dispatch({ changes: { from: 3, insert: "d" } }));
    await waitFor(() => expect(api.editNote).toHaveBeenCalledTimes(1));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Assistente" }));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Traduzir nota" }));
    // Another note opens before the store answers.
    open("n2");
    await waitFor(() => expect(api.readNote).toHaveBeenCalledTimes(2));
    await act(async () => answer());
    await act(async () => {
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(onTranslate).not.toHaveBeenCalled();
    expect(shadow.queryByShadowRole("button", { name: "Escrever" })).toBeNull();
  });

  it("checks the text as typed and opens a cited reference from the result", async () => {
    const { api } = setup("Ver .cite {silva2021}.");
    const opened: string[] = [];
    const checkCitations = vi.fn(async () => ({
      uses: 1,
      keys: 1,
      unknown: [],
      shared: [],
      incomplete: [{ note: "ref1", key: "silva2021", title: "Sono", missing: ["pages"], bad_doi: false }],
      uncited: [],
      formatted: [],
      format_error: null,
      retracted: [],
      retraction_base: null,
      retraction_revision: null,
    }));
    const retractionStatus = vi.fn(async () => ({ base: null, revision: 0, downloading: null, error: null }));
    const full = { ...api, checkCitations, retractionStatus, folders: vi.fn(async () => []) };
    render(
      <ApiContext.Provider value={full as unknown as Api}>
        <DocEditor noteId="n2" catalog={[]} onSummary={() => undefined} initialMode="edit" onOpenNote={(id) => opened.push(id)} />
      </ApiContext.Provider>,
    );
    // The button waits for the note to load, so the text checked is the note's.
    await waitFor(() => {
      fireEvent.click(shadow.getByShadowRole("button", { name: "Conferir referências" }));
      // No drawer above the editor: the check is asked as a closed drawer reads it.
      expect(checkCitations).toHaveBeenCalledWith("Ver .cite {silva2021}.", null, true);
    });
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Abrir Sono" }));
    expect(opened).toEqual(["ref1"]);
  });

  it("puts a suggested note's link at the cursor as its own paragraph, saved like any edit", async () => {
    const { api } = withSuggestion("# Pauta\nitem 1\nitem 2");
    // The title stays as it was: only the save can make the panel read again.
    api.editNote.mockImplementation(async () => ({ note: { id: "n1", title: "# Pauta" }, version: "local1" }));
    await waitFor(() => expect(cm().state.doc.toString()).toContain("item 2"));
    act(() => cm().dispatch({ selection: { anchor: 14 } }));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Mostrar as referências" }));
    fireEvent.click(await shadow.findByShadowRole("button", { name: 'Ligar: pôr um link para "Diuréticos" no cursor' }));
    await waitFor(() => expect(cm().state.doc.toString()).toBe("# Pauta\nitem 1\n\n[[qn:n9]]\n\nitem 2"));
    await waitFor(() => expect(api.editNote).toHaveBeenCalledTimes(1));
    expect(api.editNote.mock.calls[0][2]).toEqual([{ from: 14, to: 14, insert: "\n\n[[qn:n9]]\n" }]);
    // The edit re-renders the note: its references panel stays one panel.
    expect(document.querySelectorAll('section[aria-label="Referências a esta nota"]')).toHaveLength(1);
    // Saved, the suggestions are read again; the note linked on the
    // screen stays off the list even if the reading still names it.
    await waitFor(() => expect(api.noteRelated).toHaveBeenCalledTimes(2));
    expect(await shadow.findByShadowText("Nenhuma nota parecida sem link.")).toBeTruthy();
  });

  it("puts no suggested link in while the editor is locked after a refused save", async () => {
    const { api } = withSuggestion("# Pauta\nitem 1");
    await waitFor(() => expect(cm().state.doc.toString()).toContain("item 1"));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Mostrar as referências" }));
    const ligar = await shadow.findByShadowRole("button", { name: 'Ligar: pôr um link para "Diuréticos" no cursor' });
    // The vault refuses what was typed, and reading the note again fails:
    // the editor stays locked, though the note itself can be edited.
    api.editNote.mockRejectedValueOnce({ code: "conflict", vars: {} });
    api.readNote.mockRejectedValueOnce(new Error("disco ocupado"));
    act(() => cm().dispatch({ changes: { from: 14, insert: "!" } }));
    await waitFor(() => expect(cm().state.readOnly).toBe(true));
    fireEvent.click(ligar);
    expect(cm().state.doc.toString()).toBe("# Pauta\nitem 1!");
    // Nothing went in: the suggestion stays, and nothing says it did.
    expect(shadow.getByShadowText("Tiazídicos e alça.")).toBeTruthy();
    expect(shadow.queryByShadowText('O link para "Diuréticos" entrou no cursor.')).toBeNull();
  });

  it("has no reference check without a way to open notes", async () => {
    setup("texto");
    await waitFor(() => expect(cm().state.doc.toString()).toBe("texto"));
    expect(shadow.queryByShadowRole("button", { name: "Conferir referências" })).toBeNull();
  });

  it("opens the comments on the toolbar and on Ctrl+Alt+M, placed in the text it shows", async () => {
    const { api } = setup("abc");
    await waitFor(() => expect(cm().state.doc.toString()).toBe("abc"));
    // Typed text reaches the vault first: the comments are read on its version.
    act(() => cm().dispatch({ changes: { from: 3, insert: "d" } }));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Comentários" }));
    await waitFor(() => expect(api.commentsRead).toHaveBeenCalledWith("n1", "local1"));
    expect(screen.getByTestId("comments-panel")).toBeTruthy();
    // With nothing selected, the toolbar button closes it again.
    fireEvent.click(shadow.getByShadowRole("button", { name: "Comentários" }));
    expect(screen.queryByTestId("comments-panel")).toBeNull();
    act(() => cm().dispatch({ selection: { anchor: 0, head: 2 } }));
    fireEvent.keyDown(cm().contentDOM, { key: "m", code: "KeyM", ctrlKey: true, altKey: true });
    expect(await shadow.findByShadowLabelText("Seu comentário sobre o trecho")).toBeTruthy();
  });

  it("shows the text an accepted suggestion changed", async () => {
    const { api, store, onSummary } = setup("um dois");
    await waitFor(() => expect(cm().state.doc.toString()).toBe("um dois"));
    offerSuggestion(api, store);
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Comentários" }));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Aceitar" }));
    await waitFor(() => expect(cm().state.doc.toString()).toBe("um 2"));
    expect(api.commentsApply).toHaveBeenCalledWith("n1", [{ op: "accept", id: "s" }], "v0");
    // Read as the vault's text, not typed: nothing sent back.
    expect(api.editNote).not.toHaveBeenCalled();
    // The words were the note's title: the list gets the new one.
    expect(onSummary).toHaveBeenLastCalledWith(expect.objectContaining({ title: "um 2" }));
  });

  it("offers to read again when the read after an accepted suggestion fails", async () => {
    const { api, store } = setup("um dois");
    await waitFor(() => expect(cm().state.doc.toString()).toBe("um dois"));
    offerSuggestion(api, store);
    api.readNote.mockRejectedValueOnce(new Error("disco ocupado"));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Comentários" }));
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Aceitar" }));
    // Accepted, but the text on screen is still the old one: said so, with a way to read again.
    fireEvent.click(await shadow.findByShadowRole("button", { name: "Reler a nota" }));
    await waitFor(() => expect(cm().state.doc.toString()).toBe("um 2"));
    await waitFor(() => expect(shadow.queryByShadowRole("button", { name: "Reler a nota" })).toBeNull());
  });

  it("takes the cursor when it opens, but not from a field being typed in", async () => {
    setup("um");
    await waitFor(() => expect(cm().hasFocus).toBe(true));
    cleanup();
    const search = document.body.appendChild(document.createElement("input"));
    search.focus();
    setup("um");
    await waitFor(() => expect(cm().state.doc.toString()).toBe("um"));
    expect(document.activeElement).toBe(search);
    search.remove();
  });

  it("shows the find panel in the app's language", async () => {
    setup("um dois");
    await waitFor(() => expect(cm().state.doc.toString()).toBe("um dois"));
    // The effects that follow the first read are done before the panel opens.
    await act(async () => undefined);
    act(() => void openSearchPanel(cm()));
    const panel = cm().dom.querySelector(".cm-search")!;
    expect(panel.querySelector<HTMLInputElement>("[name=search]")!.placeholder).toBe("Buscar na nota");
    expect(panel.querySelector<HTMLInputElement>("[name=replace]")!.placeholder).toBe("Trocar por");
    expect([...panel.querySelectorAll("button, label")].map((e) => e.getAttribute("aria-label") ?? e.textContent)).toEqual([
      "Próxima", "Anterior", "Todas", "Diferenciar maiúsculas", "Expressão regular", "Palavra inteira", "Trocar", "Trocar todas", "Fechar a busca",
    ]);
    // The panel writes its words once: in another language it opens anew.
    act(() => setLocale("en"));
    await waitFor(() => expect(cm().dom.querySelector(".cm-search")).toBeNull());
    act(() => void openSearchPanel(cm()));
    expect(cm().dom.querySelector<HTMLInputElement>(".cm-search [name=search]")!.placeholder).toBe("Find in the note");
    // The "Go to line" box needs no help: the new words close it.
    act(() => void closeSearchPanel(cm()));
    act(() => void gotoLine(cm()));
    expect(cm().dom.querySelector(".cm-goto-line label")!.textContent).toContain("Go to line");
    act(() => setLocale("pt-BR"));
    await waitFor(() => expect(cm().dom.querySelector(".cm-goto-line")).toBeNull());
    act(() => void gotoLine(cm()));
    expect(cm().dom.querySelector(".cm-goto-line label")!.textContent).toContain("Ir para a linha");
  });
});
