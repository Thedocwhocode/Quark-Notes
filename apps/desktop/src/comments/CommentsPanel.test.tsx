import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { CommentsPanel, commentKeys } from "./CommentsPanel";
import { commentMarks, drawnMarks } from "./marks";
import { fakeApi } from "../test/app";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { CommentOp, CommentThread, CommentsView, NoteComment, NoteSuggestion } from "../lib/types";

const mine = (id: string, text: string): NoteComment => ({ id, by: "eu", name: "", text, at: 0, mine: true });
const theirs = (id: string, text: string): NoteComment => ({ id, by: "bia", name: "Profa. Bia", text, at: 0, mine: false });

function thread(id: string, from: number, to: number, comments: NoteComment[], extra: Partial<CommentThread> = {}): CommentThread {
  return { id, from, to, place: "here", quote: "dois", done: false, comments, ...extra };
}

const views: EditorView[] = [];
afterEach(() => views.splice(0).forEach((v) => v.destroy()));

/** The panel beside an editor holding `text`, over comments the calls can change. */
function show(text: string, start: CommentThread[], extra: Partial<Api> = {}, readOnly = false, offered: NoteSuggestion[] = []) {
  let threads = start;
  let suggestions = offered;
  let changedText = false;
  const view = new EditorView({ state: EditorState.create({ doc: text, extensions: [commentMarks] }), parent: document.body });
  views.push(view);
  const shown = (): CommentsView => ({ my_name: "", threads, suggestions, version: "v7", unread: false, text_changed: changedText });
  const api = fakeApi({
    commentsRead: vi.fn(() => Promise.resolve(shown())),
    commentsApply: vi.fn((_id: string, _ops: CommentOp[]) => Promise.resolve(shown())),
    ...extra,
  });
  const base = { current: "v7" };
  const onClose = vi.fn();
  const onError = vi.fn();
  const onWritten = vi.fn();
  const onTextChanged = vi.fn();
  // The typing's way to the vault: answered at once, or held until
  // `release` (whether the store took it).
  let holding = false;
  const held: ((ok: boolean) => void)[] = [];
  const flush = (then: (ok: boolean) => void) => (holding ? held.push(then) : then(true));
  let asked = 1;
  let read = 0;
  const panel = (ask: number, textRead = read) => (
    <ApiContext.Provider value={api}>
      <CommentsPanel
        noteId="n1"
        textRead={textRead}
        readOnly={readOnly}
        getView={() => view}
        base={base}
        flush={flush}
        ask={ask}
        onWritten={onWritten}
        onTextChanged={onTextChanged}
        onClose={onClose}
        onError={onError}
      />
    </ApiContext.Provider>
  );
  const r = render(panel(1));
  return {
    api,
    view,
    base,
    onError,
    onClose,
    onWritten,
    onTextChanged,
    /** Holds what waits for the typing to reach the vault. */
    hold: () => (holding = true),
    /** Lets it go on, the typing taken by the store or refused. */
    release: (ok: boolean) => {
      holding = false;
      act(() => held.splice(0).forEach((then) => then(ok)));
    },
    unmount: r.unmount,
    ask: (n: number) => r.rerender(panel((asked = n))),
    /** The editor took in another device's change. */
    remote: () => r.rerender(panel(asked, ++read)),
    set: (t: CommentThread[]) => (threads = t),
    /** The suggestions the next answers hold, and whether the text changed. */
    offer: (next: NoteSuggestion[], textChanged = false) => {
      suggestions = next;
      changedText = textChanged;
    },
  };
}

describe("comments panel", () => {
  it("reads the comments placed in the text the editor shows and highlights their words", async () => {
    const { api, view } = show("um dois três", [thread("a", 3, 7, [theirs("a", "Por que dois?")])]);
    expect(await screen.findByShadowText("Por que dois?")).toBeTruthy();
    expect(screen.getByShadowText("Profa. Bia")).toBeTruthy();
    expect(api.commentsRead).toHaveBeenCalledWith("n1", "v7");
    expect(drawnMarks(view.state)).toEqual([[3, 7]]);
  });

  it("comments on the selected words, counted where they are when it is sent", async () => {
    const { api, view, ask, set } = show("um dois três", []);
    expect(await screen.findByShadowText(/Ainda não há comentários/)).toBeTruthy();
    act(() => view.dispatch({ selection: { anchor: 3, head: 7 } }));
    ask(2);
    const field = await screen.findByShadowLabelText("Seu comentário sobre o trecho");
    // Text is typed before the words while the comment is written.
    act(() => view.dispatch({ changes: { from: 0, insert: "zero " } }));
    fireEvent.input(field, { target: { value: "  Troque por três.  " } });
    set([thread("c", 8, 12, [mine("c", "Troque por três.")])]);
    fireEvent.click(screen.getByShadowRole("button", { name: "Comentar" }));
    await waitFor(() => expect(api.commentsApply).toHaveBeenCalledTimes(1));
    const [id, ops, at] = (api.commentsApply as ReturnType<typeof vi.fn>).mock.calls[0];
    expect(id).toBe("n1");
    expect(at).toBe("v7");
    expect(ops).toEqual([{ op: "comment", id: expect.stringMatching(/^[a-z0-9]{12}$/), from: 8, to: 12, text: "Troque por três.", seen: "dois" }]);
    expect(await screen.findByShadowText("Troque por três.")).toBeTruthy();
    expect(screen.queryByShadowLabelText("Seu comentário sobre o trecho")).toBeNull();
  });

  it("says how to comment when pressed again with nothing selected", async () => {
    const { ask } = show("texto", []);
    await screen.findByShadowText(/Ainda não há comentários/);
    // Opening with nothing selected says nothing.
    expect(screen.queryByShadowText(/Selecione um trecho do texto/)).toBeNull();
    ask(2);
    expect(await screen.findByShadowText(/Selecione um trecho do texto/)).toBeTruthy();
  });

  it("lets only the author change a comment, and anyone answer and settle", async () => {
    const { api } = show("um dois três", [thread("a", 3, 7, [theirs("a", "Por que dois?"), mine("r", "Erro meu.")])]);
    await screen.findByShadowText("Erro meu.");
    // One comment of mine, one pair of edit and delete buttons.
    expect(screen.getAllByShadowRole("button", { name: "Editar comentário" })).toHaveLength(1);
    fireEvent.click(screen.getByShadowRole("button", { name: "Apagar comentário" }));
    await waitFor(() => expect(api.commentsApply).toHaveBeenCalledWith("n1", [{ op: "remove", id: "r" }], "v7"));
    fireEvent.click(screen.getByShadowRole("button", { name: "Resolver" }));
    await waitFor(() => expect(api.commentsApply).toHaveBeenCalledWith("n1", [{ op: "resolve", id: "a", done: true }], "v7"));
    fireEvent.click(screen.getByShadowRole("button", { name: "Responder" }));
    fireEvent.input(await screen.findByShadowLabelText("Sua resposta"), { target: { value: "Corrigido." } });
    const send = screen.getAllByShadowRole("button", { name: "Responder" }).at(-1)!;
    fireEvent.click(send);
    await waitFor(() =>
      expect(api.commentsApply).toHaveBeenCalledWith("n1", [{ op: "reply", id: expect.any(String), parent: "a", text: "Corrigido." }], "v7"),
    );
  });

  it("hides settled threads until asked, and shows where words went", async () => {
    show("abc", [
      thread("a", 0, 3, [mine("a", "Aberto")]),
      thread("b", 0, 3, [mine("b", "Fechado")], { done: true }),
      thread("c", 1, 1, [mine("c", "Sem trecho")], { place: "gone" }),
    ]);
    await screen.findByShadowText("Aberto");
    expect(screen.queryByShadowText("Fechado")).toBeNull();
    expect(screen.getByShadowText("O trecho foi apagado do texto")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("switch", { name: "Mostrar 1 resolvido" }));
    expect(await screen.findByShadowText("Fechado")).toBeTruthy();
  });

  it("shows a refused change and keeps the draft for another try", async () => {
    const commentsApply = vi.fn(() => Promise.reject(new Error("comments: too many")));
    const { view, ask, onError } = show("um dois", [], { commentsApply });
    await screen.findByShadowText(/Ainda não há comentários/);
    act(() => view.dispatch({ selection: { anchor: 0, head: 2 } }));
    ask(2);
    fireEvent.input(await screen.findByShadowLabelText("Seu comentário sobre o trecho"), { target: { value: "ok" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Comentar" }));
    await waitFor(() => expect(onError).toHaveBeenCalledWith("comments: too many"));
    expect(screen.getByShadowLabelText("Seu comentário sobre o trecho")).toBeTruthy();
  });

  it("reads again each time the editor took in another device's change", async () => {
    const { api, remote } = show("um dois", []);
    await screen.findByShadowText(/Ainda não há comentários/);
    expect(api.commentsRead).toHaveBeenCalledTimes(1);
    remote();
    await waitFor(() => expect(api.commentsRead).toHaveBeenCalledTimes(2));
  });

  it("leaves no highlight once closed, even from a read still on its way", async () => {
    let land: (v: CommentsView) => void = () => {};
    const late = { my_name: "", threads: [thread("a", 3, 7, [theirs("a", "Tarde")])], version: "v7", unread: false, suggestions: [], text_changed: false };
    const commentsRead = vi
      .fn()
      .mockResolvedValueOnce({ my_name: "", threads: [], version: "v7", unread: false, suggestions: [], text_changed: false })
      .mockImplementationOnce(() => new Promise<CommentsView>((ok) => (land = ok)));
    const { view, remote, unmount } = show("um dois três", [], { commentsRead });
    await screen.findByShadowText(/Ainda não há comentários/);
    remote();
    await waitFor(() => expect(commentsRead).toHaveBeenCalledTimes(2));
    unmount();
    await act(async () => land(late));
    expect(drawnMarks(view.state)).toEqual([]);
  });

  it("hands the editor the version a change made, unless a save moved it on", async () => {
    const threads = [thread("a", 3, 7, [theirs("a", "Por que?")])];
    const commentsApply = vi.fn(() => Promise.resolve({ my_name: "", threads, version: "v8", unread: false, suggestions: [], text_changed: false }));
    const { base } = show("um dois", threads, { commentsApply });
    await screen.findByShadowText("Por que?");
    fireEvent.click(screen.getByShadowRole("button", { name: "Resolver" }));
    await waitFor(() => expect(base.current).toBe("v8"));
    // A save landed while the next change was on its way: the editor
    // keeps the version that save gave it.
    commentsApply.mockImplementationOnce(() => {
      base.current = "v9";
      return Promise.resolve({ my_name: "", threads, version: "v10", unread: false, suggestions: [], text_changed: false });
    });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Resolver" }));
    await waitFor(() => expect(commentsApply).toHaveBeenCalledTimes(2));
    await act(async () => {});
    expect(base.current).toBe("v9");
  });

  it("reads once more when a newer read overtook a change", async () => {
    let land: (v: CommentsView) => void = () => {};
    const commentsApply = vi.fn(() => new Promise<CommentsView>((ok) => (land = ok)));
    const { api, remote } = show("um dois", [thread("a", 3, 7, [theirs("a", "Por que?")])], { commentsApply });
    await screen.findByShadowText("Por que?");
    fireEvent.click(screen.getByShadowRole("button", { name: "Resolver" }));
    await waitFor(() => expect(commentsApply).toHaveBeenCalledTimes(1));
    remote();
    await waitFor(() => expect(api.commentsRead).toHaveBeenCalledTimes(2));
    await act(async () => land({ my_name: "", threads: [], version: "v7", unread: false, suggestions: [], text_changed: false }));
    await waitFor(() => expect(api.commentsRead).toHaveBeenCalledTimes(3));
  });

  it("tells apart authors who go by the same name, or by none", async () => {
    const other = (id: string, by: string, name: string): NoteComment => ({ id, by, name, text: id, at: 0, mine: false });
    show("um dois", [
      thread("a", 0, 2, [other("a", "bia1", "Ana"), other("b", "ana2", "Ana"), other("c", "caio", ""), other("d", "duda", "Duda")]),
    ]);
    expect(await screen.findByShadowText("Ana · bia1")).toBeTruthy();
    expect(screen.getByShadowText("Ana · ana2")).toBeTruthy();
    expect(screen.getByShadowText("Sem nome · caio")).toBeTruthy();
    expect(screen.getByShadowText("Duda")).toBeTruthy();
  });

  it("only reads when the note is read-only here", async () => {
    show("um dois três", [thread("a", 3, 7, [mine("a", "Meu")])], {}, true);
    await screen.findByShadowText("Meu");
    expect(screen.getByShadowText(/só para leitura/)).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: "Responder" })).toBeNull();
    expect(screen.queryByShadowRole("button", { name: "Editar comentário" })).toBeNull();
    expect(screen.queryByShadowLabelText("Seu nome nos comentários")).toBeNull();
  });

  /** Selects `from..to` and presses "Comentários", then writes `text`. */
  async function draftOn(view: EditorView, ask: (n: number) => void, n: number, from: number, to: number, text: string) {
    act(() => view.dispatch({ selection: { anchor: from, head: to } }));
    ask(n);
    fireEvent.input(await screen.findByShadowLabelText("Seu comentário sobre o trecho"), { target: { value: text } });
  }

  /** A panel on "um dois três" with a comment drafted on "dois", sent while
   * the typing before it is still being saved (`release` settles that). */
  async function sendWhileSaving() {
    const shown = show("um dois três", []);
    await screen.findByShadowText(/Ainda não há comentários/);
    await draftOn(shown.view, shown.ask, 2, 3, 7, "Veja.");
    shown.hold();
    fireEvent.click(screen.getByShadowRole("button", { name: "Comentar" }));
    return shown;
  }

  it("sends nothing while the typing before it was refused, and keeps the draft", async () => {
    const { api, release } = await sendWhileSaving();
    release(false);
    await act(async () => {});
    expect(api.commentsApply).not.toHaveBeenCalled();
    expect((screen.getByShadowLabelText("Seu comentário sobre o trecho") as HTMLTextAreaElement).value).toBe("Veja.");
  });

  it("keeps a comment on its words while it is being sent", async () => {
    const { api, view, ask, release } = await sendWhileSaving();
    // Locked while it goes: nothing typed now could be lost with it.
    const field = screen.getByShadowTestId("comment-draft") as HTMLElement & { disabled: boolean };
    expect(field.disabled).toBe(true);
    await waitFor(() => expect(screen.getByShadowRole("button", { name: "Cancelar" }).hasAttribute("disabled")).toBe(true));
    // Other words picked and "Comentários" pressed meanwhile.
    act(() => view.dispatch({ selection: { anchor: 0, head: 2 } }));
    ask(3);
    release(true);
    await waitFor(() => expect(api.commentsApply).toHaveBeenCalledTimes(1));
    const [, ops] = (api.commentsApply as ReturnType<typeof vi.fn>).mock.calls[0];
    expect(ops).toEqual([expect.objectContaining({ from: 3, to: 7, text: "Veja." })]);
  });

  it("tells the editor when a change lands after the panel closed", async () => {
    let land: (v: CommentsView) => void = () => {};
    const commentsApply = vi.fn(() => new Promise<CommentsView>((ok) => (land = ok)));
    const { onWritten, unmount } = show("um dois", [thread("a", 3, 7, [theirs("a", "Por que?")])], { commentsApply });
    await screen.findByShadowText("Por que?");
    fireEvent.click(screen.getByShadowRole("button", { name: "Resolver" }));
    await waitFor(() => expect(commentsApply).toHaveBeenCalledTimes(1));
    unmount();
    await act(async () => land({ my_name: "", threads: [], version: "v8", unread: false, suggestions: [], text_changed: false }));
    expect(onWritten).toHaveBeenCalledOnce();
  });

  it("reads again after a change stored but not read back", async () => {
    const threads = [thread("a", 3, 7, [theirs("a", "Por que?")])];
    const commentsApply = vi.fn(() => Promise.resolve({ my_name: "", threads: [], version: "v8", unread: true, suggestions: [], text_changed: false }));
    const { api } = show("um dois", threads, { commentsApply });
    await screen.findByShadowText("Por que?");
    fireEvent.click(screen.getByShadowRole("button", { name: "Resolver" }));
    await waitFor(() => expect(api.commentsRead).toHaveBeenCalledTimes(2));
    expect(screen.getByShadowText("Por que?")).toBeTruthy();
  });

  it("shows a comment whose time no date can hold, without its time", async () => {
    show("um dois", [thread("a", 3, 7, [{ ...theirs("a", "Data estranha"), at: 9e18 }])]);
    expect(await screen.findByShadowText("Data estranha")).toBeTruthy();
  });

  it("names the keys as the computer does", async () => {
    expect(commentKeys("MacIntel")).toBe("Cmd+Option+M");
    expect(commentKeys("Win32")).toBe("Ctrl+Alt+M");
    const { ask } = show("texto", []);
    await screen.findByShadowText(/Ainda não há comentários/);
    ask(2);
    expect(await screen.findByShadowText(/\(ou (Ctrl\+Alt|Cmd\+Option)\+M\)/)).toBeTruthy();
  });
});

/** Suggestion `id` of `text` for the words "dois" at `from..to`. */
function suggestion(id: string, from: number, to: number, text: string, extra: Partial<NoteSuggestion> = {}): NoteSuggestion {
  return {
    id,
    from,
    to,
    place: "here",
    quote: "dois",
    text,
    by: "bia",
    name: "Profa. Bia",
    at: 0,
    mine: false,
    state: "open",
    decided_by: "",
    decided_name: "",
    decided_mine: false,
    ...extra,
  };
}

/** The panel over "um dois três", a comment started on "dois" and turned
 * into a suggestion. */
async function suggesting() {
  const shown = show("um dois três", []);
  await screen.findByShadowText(/Ainda não há comentários/);
  act(() => shown.view.dispatch({ selection: { anchor: 3, head: 7 } }));
  shown.ask(2);
  fireEvent.click(await screen.findByShadowRole("switch", { name: "Sugerir outras palavras para o trecho" }));
  return shown;
}

describe("suggested changes", () => {
  it("turns the draft into a suggestion that starts from the selected words", async () => {
    const { api } = await suggesting();
    const field = await screen.findByShadowLabelText("Texto sugerido no lugar do trecho");
    expect((field as HTMLTextAreaElement).value).toBe("dois");
    // The same words would change nothing: not sent.
    const send = screen.getByShadowRole("button", { name: "Sugerir" });
    expect(send.hasAttribute("disabled")).toBe(true);
    fireEvent.input(field, { target: { value: "2 " } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Sugerir" }));
    await waitFor(() => expect(api.commentsApply).toHaveBeenCalledTimes(1));
    const [, ops] = (api.commentsApply as ReturnType<typeof vi.fn>).mock.calls[0];
    expect(ops).toEqual([{ op: "suggest", id: expect.stringMatching(/^[a-z0-9]{12}$/), from: 3, to: 7, text: "2 ", seen: "dois" }]);
  });

  it("shows the proposed words in the text and accepts them, the editor reading the note again", async () => {
    const { api, view, offer, onTextChanged } = show("um dois três", [], {}, false, [suggestion("s", 3, 7, "2")]);
    expect(await screen.findByShadowText("2")).toBeTruthy();
    expect(view.dom.querySelector(".qn-suggest-del")?.textContent).toBe("dois");
    expect(view.dom.querySelector(".qn-suggest-ins")?.textContent).toBe("2");
    // Not mine: no way to take it back, only to decide on it.
    expect(screen.queryByShadowRole("button", { name: "Retirar" })).toBeNull();
    offer([suggestion("s", 3, 3, "2", { place: "gone", state: "accepted", decided_by: "eu", decided_mine: true })], true);
    fireEvent.click(screen.getByShadowRole("button", { name: "Aceitar" }));
    await waitFor(() => expect(api.commentsApply).toHaveBeenCalledWith("n1", [{ op: "accept", id: "s" }], "v7"));
    await waitFor(() => expect(onTextChanged).toHaveBeenCalledTimes(1));
    expect(view.dom.querySelector(".qn-suggest-ins")).toBeNull();
  });

  it("lets the author take an open one back and hides decided ones until asked", async () => {
    const { api } = show("um dois três", [], {}, false, [
      suggestion("s", 3, 7, "", { mine: true, by: "eu", name: "" }),
      suggestion("r", 8, 12, "três!", { quote: "três", state: "rejected", decided_by: "eu", decided_mine: true }),
    ]);
    expect(await screen.findByShadowText("Apagar o trecho")).toBeTruthy();
    expect(screen.queryByShadowText("três!")).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Retirar" }));
    await waitFor(() => expect(api.commentsApply).toHaveBeenCalledWith("n1", [{ op: "dismiss", id: "s" }], "v7"));
    fireEvent.click(screen.getByShadowRole("switch", { name: "Mostrar 1 resolvido" }));
    expect(await screen.findByShadowText("três!")).toBeTruthy();
    expect(screen.getByShadowText("Recusada · Você")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Tirar da lista" }));
    await waitFor(() => expect(api.commentsApply).toHaveBeenCalledWith("n1", [{ op: "dismiss", id: "r" }], "v7"));
  });

  it("weighs the suggested words against the words as they read now", async () => {
    const { api, view, onError } = await suggesting();
    const field = await screen.findByShadowLabelText("Texto sugerido no lugar do trecho");
    // Typed into meanwhile: the words now read "drois".
    act(() => view.dispatch({ changes: { from: 4, insert: "r" } }));
    fireEvent.input(field, { target: { value: "doi" } });
    fireEvent.input(field, { target: { value: "dois" } });
    // The old words are a change again: may be sent, and are.
    fireEvent.click(screen.getByShadowRole("button", { name: "Sugerir" }));
    await waitFor(() => expect(api.commentsApply).toHaveBeenCalledTimes(1));
    const [, ops] = (api.commentsApply as ReturnType<typeof vi.fn>).mock.calls[0];
    expect(ops).toEqual([expect.objectContaining({ op: "suggest", from: 3, to: 8, text: "dois", seen: "drois" })]);
    expect(onError).not.toHaveBeenCalled();
  });

  it("weighs the suggested words again as the words change or the draft moves", async () => {
    const { view, ask } = await suggesting();
    const send = () => screen.getByShadowRole("button", { name: "Sugerir" }).hasAttribute("disabled");
    expect(send()).toBe(true);
    // Typed into, with the field left alone: "dois" is a change now.
    act(() => view.dispatch({ changes: { from: 4, insert: "r" } }));
    await waitFor(() => expect(send()).toBe(false));
    act(() => view.dispatch({ changes: { from: 4, to: 5 } }));
    await waitFor(() => expect(send()).toBe(true));
    // The draft moved to "três", the field still saying "dois".
    act(() => view.dispatch({ selection: { anchor: 8, head: 12 } }));
    ask(3);
    await waitFor(() => expect(send()).toBe(false));
  });

  it("refuses at sending a suggestion the words came to read as", async () => {
    const { api, view, onError, hold, release } = await suggesting();
    fireEvent.input(await screen.findByShadowLabelText("Texto sugerido no lugar do trecho"), { target: { value: "2" } });
    // Sent while the typing before it is still on its way, and the words
    // are changed to the same ones before it goes.
    hold();
    fireEvent.click(screen.getByShadowRole("button", { name: "Sugerir" }));
    act(() => view.dispatch({ changes: { from: 3, to: 7, insert: "2" } }));
    release(true);
    await waitFor(() => expect(onError).toHaveBeenCalledWith("As palavras sugeridas dizem o mesmo que o trecho agora."));
    expect(api.commentsApply).not.toHaveBeenCalled();
    // The draft stays for another try.
    expect((screen.getByShadowLabelText("Texto sugerido no lugar do trecho") as HTMLTextAreaElement).value).toBe("2");
  });

  it("tells apart an author and a decider who go by the same name", async () => {
    show("um dois três", [], {}, false, [
      suggestion("s", 3, 3, "2", { name: "Ana", place: "gone", state: "accepted", decided_by: "cid", decided_name: "Ana" }),
    ]);
    fireEvent.click(await screen.findByShadowRole("switch", { name: "Mostrar 1 resolvido" }));
    expect(await screen.findByShadowText("Ana · bia")).toBeTruthy();
    expect(screen.getByShadowText("Aceita · Ana · cid")).toBeTruthy();
  });

  it("names the proposed words on the button that shows them", async () => {
    show("um dois três", [], {}, false, [suggestion("s", 3, 7, "2"), suggestion("d", 8, 12, "", { quote: "três" })]);
    expect(await screen.findByShadowRole("button", { name: "Mostrar no texto: dois, sugerido: 2" })).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Mostrar no texto: três, sugerido: Apagar o trecho" })).toBeTruthy();
  });
});
