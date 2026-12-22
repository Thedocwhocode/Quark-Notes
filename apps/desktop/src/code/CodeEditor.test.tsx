// Checks the code note's editor as a person uses it: it opens with the
// note's name, language and code; typing goes to the vault as text edits on
// the version shown; picking a language colors the code and is saved;
// copying puts the code on the clipboard; a read-only note changes nothing;
// a refused edit locks the code until the note is read again; a grammar
// that fails to load leaves the code plain; a Mermaid note shows its
// diagram beside the text, redrawn as it changes, with a starter example
// when empty.
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import { act, configure, fireEvent, getConfig, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { EditorView } from "@codemirror/view";
import { language } from "@codemirror/language";
import { CodeEditor } from "./CodeEditor";
import { grammar, LANGUAGES, keepable, MERMAID } from "./languages";
import { fakeApi } from "../test/app";
import { pickSelect } from "../test/select";
import { ApiContext } from "../lib/context";
import type { CodeOp, CodeView, NoteSummary, TextEdit } from "../lib/types";

// Mermaid can't draw in the test window: this stand-in "draws" the text it
// gets, so a test can see which text reached the drawing. It draws here,
// in place of the app's hidden drawing room (mermaidRoom.ts).
const mermaid = vi.hoisted(() => ({
  initialize: vi.fn(),
  render: vi.fn((_id: string, text: string) => Promise.resolve({ svg: `<svg><text>${text.length}</text></svg>` })),
}));
vi.mock("./mermaidRoom", async (original) => {
  const { drawer } = await import("./mermaidDraw");
  return { ...(await original<typeof import("./mermaidRoom")>()), drawInRoom: drawer(() => Promise.resolve(mermaid)) };
});

// The real grammars, with a way for one test to make a load fail.
vi.mock("./languages", async (original) => {
  const real = await original<typeof import("./languages")>();
  return { ...real, grammar: vi.fn(real.grammar) };
});

const NOTE: CodeView = { title: "Média", lang: "Python", body: "def media(xs):\n    return sum(xs) / len(xs)\n", version: "v0" };
const summary = { id: "c1", title: "Média", kind: "code" } as NoteSummary;

type StoredRead = () => Promise<{ note: NoteSummary; body: string; version: string }>;

/** Shows code note "c1" as `note` holds it; `edit` and `read` replace the
 * vault's answers to code edits and to reading the code. */
function show(
  note: CodeView = NOTE,
  readOnly = false,
  edit?: (base: string) => Promise<{ note: NoteSummary; version: string }>,
  read?: StoredRead,
) {
  const codeApply = vi.fn((_id: string, _ops: CodeOp[]) => Promise.resolve(summary));
  const editNote = vi.fn((_id: string, base: string, _edits: TextEdit[]) =>
    edit ? edit(base) : Promise.resolve({ note: summary, version: `local${editNote.mock.calls.length}` }),
  );
  const readNote = vi.fn(read ?? (() => Promise.resolve({ note: summary, body: note.body, version: note.version })));
  const api = fakeApi({
    codeRead: vi.fn(() => Promise.resolve(note)),
    codeApply,
    editNote,
    readNote,
  });
  const r = render(
    <ApiContext.Provider value={api}>
      <CodeEditor noteId="c1" onSummary={vi.fn()} readOnly={readOnly} />
    </ApiContext.Provider>,
  );
  return { codeApply, editNote, readNote, container: r.container };
}

/** The CodeMirror editor on screen, once it is built. */
async function cm(): Promise<EditorView> {
  await waitFor(() => expect(document.querySelector(".cm-editor")).toBeTruthy());
  return EditorView.findFromDOM(document.querySelector(".cm-editor") as HTMLElement)!;
}

// Every note here shows the language picker, whose ~150 options each have
// a shadow root, so one shadow-DOM query costs about a quarter of a second
// (more on a busy CI machine). The default one-second wait then gets only
// a few looks: give each wait, and each test, room for the slow machine.
// The conditions waited on are the same; only the patience grows.
let asyncUtilTimeout = 1000;
beforeAll(() => {
  asyncUtilTimeout = getConfig().asyncUtilTimeout;
  configure({ asyncUtilTimeout: 5000 });
});
afterAll(() => configure({ asyncUtilTimeout }));

describe("code note editor", { timeout: 20_000 }, () => {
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
    expect(LANGUAGES).toContain(MERMAID);
    expect(LANGUAGES.every(keepable)).toBe(true);
    expect(new Set(LANGUAGES).size).toBe(LANGUAGES.length);
    expect(keepable("Xù")).toBe(false);
  });

  it("locks the code while a refused edit is read again", async () => {
    let answer: (v: { note: NoteSummary; body: string; version: string }) => void = () => {};
    const { readNote } = show(
      NOTE,
      false,
      () => Promise.reject(new Error("recusado")),
      () => new Promise((resolve) => (answer = resolve)),
    );
    const editor = await cm();
    act(() => editor.dispatch({ changes: { from: 0, insert: "X" } }));
    // Nothing more can be typed until the vault's code is back on screen.
    await waitFor(() => expect(editor.state.readOnly).toBe(true));
    expect(await screen.findByShadowText(/O código não foi salvo \(recusado\)/)).toBeTruthy();
    expect(readNote).toHaveBeenCalledTimes(1);
    act(() => answer({ note: summary, body: "guardado\n", version: "v9" }));
    await waitFor(() => expect(editor.state.readOnly).toBe(false));
    expect(editor.state.doc.toString()).toBe("guardado\n");
  });

  it("stays locked when that read fails, until reading again works", async () => {
    let tries = 0;
    const read: StoredRead = () =>
      ++tries === 1
        ? Promise.reject(new Error("sem disco"))
        : Promise.resolve({ note: summary, body: "guardado\n", version: "v9" });
    show(NOTE, false, () => Promise.reject(new Error("recusado")), read);
    const editor = await cm();
    act(() => editor.dispatch({ changes: { from: 0, insert: "X" } }));
    const again = await screen.findByShadowRole("button", { name: "Reler a nota" });
    expect(editor.state.readOnly).toBe(true);
    fireEvent.click(again);
    await waitFor(() => expect(editor.state.doc.toString()).toBe("guardado\n"));
    await waitFor(() => expect(editor.state.readOnly).toBe(false));
    expect(screen.queryByShadowRole("button", { name: "Reler a nota" })).toBeNull();
  });

  it("reads the code again with the note after another device's change, and warns until the code is back", async () => {
    // After the change, the note's details and its code both fail to read.
    let detailsFail = true;
    let codeFails = true;
    const codeRead = vi
      .fn()
      .mockResolvedValueOnce(NOTE)
      .mockImplementation(() => (detailsFail ? Promise.reject(new Error("sem disco")) : Promise.resolve(NOTE)));
    const readNote = vi.fn(() =>
      codeFails ? Promise.reject(new Error("sem disco")) : Promise.resolve({ note: summary, body: "novo\n", version: "v2" }),
    );
    const api = fakeApi({ codeRead, codeApply: vi.fn(() => Promise.resolve(summary)), readNote });
    const onSummary = vi.fn();
    const at = (remote: number) => (
      <ApiContext.Provider value={api}>
        <CodeEditor noteId="c1" onSummary={onSummary} remoteVersion={remote} />
      </ApiContext.Provider>
    );
    const r = render(at(0));
    const editor = await cm();
    r.rerender(at(1));
    const again = () => screen.findByShadowRole("button", { name: "Reler a nota" });
    // Only the details read now: the code is still behind, so the warning stays.
    detailsFail = false;
    fireEvent.click(await again());
    await waitFor(() => expect(readNote).toHaveBeenCalledTimes(2));
    expect(await again()).toBeTruthy();
    expect(await screen.findByShadowText(/sem disco/)).toBeTruthy();
    // Both read: the other device's code is on screen, and the warning and
    // the failed read's error both go.
    codeFails = false;
    fireEvent.click(await again());
    await waitFor(() => expect(editor.state.doc.toString()).toBe("novo\n"));
    await waitFor(() => expect(screen.queryByShadowRole("button", { name: "Reler a nota" })).toBeNull());
    await waitFor(() => expect(screen.queryByShadowText(/sem disco/)).toBeNull());
  });

  it("keeps a message shown after the code's read failed when that read works again", async () => {
    let codeFails = true;
    const readNote = vi.fn(() =>
      codeFails ? Promise.reject(new Error("sem disco")) : Promise.resolve({ note: summary, body: "novo\n", version: "v2" }),
    );
    const api = fakeApi({ codeRead: vi.fn(() => Promise.resolve(NOTE)), codeApply: vi.fn(() => Promise.resolve(summary)), readNote });
    const at = (remote: number) => (
      <ApiContext.Provider value={api}>
        <CodeEditor noteId="c1" onSummary={vi.fn()} remoteVersion={remote} />
      </ApiContext.Provider>
    );
    const r = render(at(0));
    const editor = await cm();
    r.rerender(at(1));
    expect(await screen.findByShadowText(/sem disco/)).toBeTruthy();
    // A failed copy puts its own message in the read error's place.
    const writeText = vi.fn(() => Promise.reject(new Error("negado")));
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    fireEvent.click(screen.getByShadowRole("button", { name: "Copiar código" }));
    expect(await screen.findByShadowText(/Não deu para copiar: negado/)).toBeTruthy();
    // The code reads now: the warning goes, the copy's message stays.
    codeFails = false;
    fireEvent.click(await screen.findByShadowRole("button", { name: "Reler a nota" }));
    await waitFor(() => expect(editor.state.doc.toString()).toBe("novo\n"));
    await waitFor(() => expect(screen.queryByShadowRole("button", { name: "Reler a nota" })).toBeNull());
    expect(screen.getByShadowText(/Não deu para copiar: negado/)).toBeTruthy();
  });

  it("leaves the code plain when the picked language's grammar fails to load", async () => {
    const { container } = show();
    const editor = await cm();
    await waitFor(() => expect(editor.state.facet(language)?.name).toBe("python"));
    vi.mocked(grammar).mockImplementationOnce(() => Promise.reject(new Error("offline")));
    await pickSelect(container, "SQL");
    // Not still colored as Python, which the picker no longer shows.
    await waitFor(() => expect(editor.state.facet(language)).toBeNull());
  });

  it("draws a Mermaid note beside its text and redraws what is typed", async () => {
    show({ ...NOTE, lang: MERMAID, body: "flowchart TD\n  A --> B\n" });
    const editor = await cm();
    await waitFor(() => expect(mermaid.render).toHaveBeenLastCalledWith(expect.any(String), "flowchart TD\n  A --> B\n"));
    expect(await screen.findByShadowRole("img", { name: "Diagrama desenhado a partir do texto da nota" })).toBeTruthy();
    act(() => editor.dispatch({ changes: { from: editor.state.doc.length, insert: "  B --> C\n" } }));
    await waitFor(() => expect(mermaid.render).toHaveBeenLastCalledWith(expect.any(String), "flowchart TD\n  A --> B\n  B --> C\n"));
    // Strict mode, labels as plain SVG text.
    expect(mermaid.initialize).toHaveBeenLastCalledWith(expect.objectContaining({ securityLevel: "strict", htmlLabels: false }));
  });

  it("shows the drawing once Mermaid is picked, and none for other languages", async () => {
    const { container } = show();
    await cm();
    expect(container.querySelector(".qn-mermaid")).toBeNull();
    await pickSelect(container, MERMAID);
    await waitFor(() => expect(container.querySelector(".qn-mermaid")).toBeTruthy());
    await waitFor(() => expect(mermaid.render).toHaveBeenLastCalledWith(expect.any(String), NOTE.body));
  });

  it("puts a starter diagram in an empty Mermaid note, saved like typing", async () => {
    const { editNote } = show({ ...NOTE, lang: MERMAID, body: "" });
    const editor = await cm();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Começar com um exemplo" }));
    expect(editor.state.doc.toString()).toMatch(/^flowchart TD\n/);
    await waitFor(() => expect(editNote).toHaveBeenCalledTimes(1));
    expect(editNote.mock.calls[0][2]).toEqual([{ from: 0, to: 0, insert: editor.state.doc.toString() }]);
  });

  it("puts the starter in place of a Mermaid note that holds only blank space", async () => {
    show({ ...NOTE, lang: MERMAID, body: "  \n\n" });
    const editor = await cm();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Começar com um exemplo" }));
    expect(editor.state.doc.toString()).toMatch(/^flowchart TD\n/);
  });

  it("offers no starter on a Mermaid note you may only read", async () => {
    const { container } = show({ ...NOTE, lang: MERMAID, body: "" }, true);
    await cm();
    await waitFor(() => expect(container.querySelector(".qn-mermaid-empty")).toBeTruthy());
    expect(screen.queryByShadowRole("button", { name: "Começar com um exemplo" })).toBeNull();
  });
});
