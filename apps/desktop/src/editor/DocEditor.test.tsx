import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { screen as shadow } from "shadow-dom-testing-library";
import { EditorView } from "@codemirror/view";
import { undo } from "@codemirror/commands";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { TextEdit } from "../lib/types";
import { DocEditor } from "./DocEditor";

function cm(): EditorView {
  const dom = screen.getByTestId("editor").querySelector(".cm-editor") as HTMLElement;
  return EditorView.findFromDOM(dom)!;
}

function setup(initial: string, onTranslate?: () => void, onNoteMade?: () => void) {
  const store = { body: initial, version: "v0", n: 0 };
  const api = {
    readNote: vi.fn(async () => ({ note: { id: "n1" }, body: store.body, version: store.version })),
    editNote: vi.fn(async (_id: string, _base: string, _edits: TextEdit[]) => ({
      note: { id: "n1", title: "Pauta" },
      version: `local${++store.n}`,
    })),
    render: vi.fn(async () => ({ html: "", css: "", diagnostics: [] })),
    askStatus: vi.fn(async () => ({ chosen: "qwen3-4b", server_found: true, cpu_ok: true })),
    noteTool: vi.fn(async () => ({ text: "- Ana envia o relatório.", cut: false })),
    askCancel: vi.fn(async () => undefined),
    onAsk: vi.fn(async () => () => undefined),
  };
  const view = (remoteVersion: number, noteId = "n1") => (
    <ApiContext.Provider value={api as unknown as Api}>
      <DocEditor noteId={noteId} catalog={[]} onSummary={() => undefined} initialMode="edit" remoteVersion={remoteVersion} onTranslate={onTranslate} onNoteMade={onNoteMade} />
    </ApiContext.Provider>
  );
  const r = render(view(0));
  return { api, store, bump: (v: number) => r.rerender(view(v)), open: (id: string) => r.rerender(view(0, id)) };
}

describe("DocEditor", () => {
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
});
