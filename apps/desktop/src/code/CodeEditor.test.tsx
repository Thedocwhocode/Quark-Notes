// Checks the code note's editor as a person uses it: it opens with the
// note's name, language and code; typing goes to the vault as text edits on
// the version shown; picking a language colors the code and is saved;
// copying puts the code on the clipboard; a read-only note changes nothing.
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { EditorView } from "@codemirror/view";
import { language } from "@codemirror/language";
import { CodeEditor } from "./CodeEditor";
import { LANGUAGES, keepable } from "./languages";
import { fakeApi } from "../test/app";
import { pickSelect } from "../test/select";
import { ApiContext } from "../lib/context";
import type { CodeOp, CodeView, NoteSummary, TextEdit } from "../lib/types";

const NOTE: CodeView = { title: "Média", lang: "Python", body: "def media(xs):\n    return sum(xs) / len(xs)\n", version: "v0" };
const summary = { id: "c1", title: "Média", kind: "code" } as NoteSummary;

/** Shows code note "c1" as `note` holds it. */
function show(note: CodeView = NOTE, readOnly = false) {
  const codeApply = vi.fn((_id: string, _ops: CodeOp[]) => Promise.resolve(summary));
  const editNote = vi.fn((_id: string, _base: string, _edits: TextEdit[]) =>
    Promise.resolve({ note: summary, version: `local${editNote.mock.calls.length}` }),
  );
  const api = fakeApi({
    codeRead: vi.fn(() => Promise.resolve(note)),
    codeApply,
    editNote,
    readNote: vi.fn(() => Promise.resolve({ note: summary, body: note.body, version: note.version })),
  });
  const r = render(
    <ApiContext.Provider value={api}>
      <CodeEditor noteId="c1" onSummary={vi.fn()} readOnly={readOnly} />
    </ApiContext.Provider>,
  );
  return { codeApply, editNote, container: r.container };
}

/** The CodeMirror editor on screen, once it is built. */
async function cm(): Promise<EditorView> {
  await waitFor(() => expect(document.querySelector(".cm-editor")).toBeTruthy());
  return EditorView.findFromDOM(document.querySelector(".cm-editor") as HTMLElement)!;
}

describe("code note editor", () => {
  it("opens with the name, language and code, and counts the lines", async () => {
    show();
    const editor = await cm();
    expect(editor.state.doc.toString()).toBe(NOTE.body);
    expect(screen.getByShadowRole("textbox", { name: "Nome da nota de código" })).toBeTruthy();
    expect(await screen.findByShadowText("3 linhas · O Quark Notes guarda e colore o código, mas não o executa.")).toBeTruthy();
    // Python's grammar is fetched on its own and then colors the code.
    await waitFor(() => expect(editor.state.facet(language)?.name).toBe("python"));
  });

  it("sends each edit with the version of the code it was made on", async () => {
    const { editNote } = show();
    const editor = await cm();
    act(() => editor.dispatch({ changes: { from: 0, insert: "# média\n" } }));
    await waitFor(() => expect(editNote).toHaveBeenCalledTimes(1));
    expect(editNote.mock.calls[0]).toEqual(["c1", "v0", [{ from: 0, to: 0, insert: "# média\n" }]]);
    act(() => editor.dispatch({ changes: { from: 0, insert: "x" } }));
    await waitFor(() => expect(editNote).toHaveBeenCalledTimes(2));
    expect(editNote.mock.calls[1][1]).toBe("local1");
  });

  it("saves a picked language and plain text as no language", async () => {
    const { codeApply, container } = show();
    const editor = await cm();
    await pickSelect(container, "SQL");
    await waitFor(() => expect(codeApply).toHaveBeenCalledWith("c1", [{ op: "setLang", lang: "SQL" }]));
    await waitFor(() => expect(editor.state.facet(language)?.name).toBe("sql"));
    await pickSelect(container, "plain:");
    await waitFor(() => expect(codeApply).toHaveBeenLastCalledWith("c1", [{ op: "setLang", lang: "" }]));
  });

  it("saves a new name", async () => {
    const { codeApply } = show();
    await cm();
    const name = screen.getByShadowRole("textbox", { name: "Nome da nota de código" });
    fireEvent.change(name, { target: { value: "Média simples" } });
    fireEvent.blur(name);
    await waitFor(() => expect(codeApply).toHaveBeenCalledWith("c1", [{ op: "setTitle", title: "Média simples" }]));
  });

  it("copies the code to the clipboard", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    show();
    await cm();
    fireEvent.click(screen.getByShadowRole("button", { name: "Copiar código" }));
    expect(writeText).toHaveBeenCalledWith(NOTE.body);
    expect(await screen.findByShadowText("Código copiado")).toBeTruthy();
  });

  it("keeps a language set elsewhere that this list lacks", async () => {
    show({ ...NOTE, lang: "Brainfuck++" });
    await cm();
    const values = Array.from(document.querySelectorAll("md-select-option"), (o) => (o as HTMLElement & { value: string }).value);
    expect(values.slice(0, 2)).toEqual(["plain:", "Brainfuck++"]);
  });

  it("changes nothing on a note you may only read", async () => {
    const { codeApply, editNote, container } = show(NOTE, true);
    const editor = await cm();
    expect(editor.state.readOnly).toBe(true);
    expect(container.querySelector("md-outlined-select")?.hasAttribute("disabled")).toBe(true);
    expect(codeApply).not.toHaveBeenCalled();
    expect(editNote).not.toHaveBeenCalled();
  });

  it("offers only languages the vault keeps, the common ones first", () => {
    expect(LANGUAGES.slice(0, 4)).toEqual(["Python", "R", "Julia", "SQL"]);
    expect(LANGUAGES.every(keepable)).toBe(true);
    expect(new Set(LANGUAGES).size).toBe(LANGUAGES.length);
    expect(keepable("Xù")).toBe(false);
  });
});
