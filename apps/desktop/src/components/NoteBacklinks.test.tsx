import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { NoteBacklinks } from "./NoteBacklinks";
import { fakeApi } from "../test/app";
import { ApiContext } from "../lib/context";
import { SensitiveOpenContext } from "../lib/sensitive";
import type { Api } from "../lib/api";
import type { NoteSummary, Referrer, Referrers, Related } from "../lib/types";

/** A text note's summary with the given id and title. */
const note = (id: string, title: string): NoteSummary => ({
  id,
  folder_id: null,
  kind: "doc",
  title,
  excerpt: "",
  pinned: false,
  created_at: 0,
  updated_at: 0,
  trashed: false, sensitive: false, guarded: false,
});

/** A note that names the open one once, in a passage around `mark`. */
const referrer = (id: string, title: string, before: string, mark: string, after: string, count = 1): Referrer => ({
  note: note(id, title),
  snippets: [{ before, mark, after, at: 0 }],
  boards: [],
  count,
});

const found = (notes: Referrer[], total = notes.length): Referrers => ({ notes, total });

/** The panel of note "alvo" at the given vault version and title; with
 * `onLink`, as in a note that can be edited, and `readText`, the text on
 * its screen. */
const panel = (
  api: Api,
  onOpenNote: (id: string) => void,
  version = 0,
  title = "Alvo",
  onLink?: (id: string) => boolean,
  readText?: () => string,
) => (
  <ApiContext.Provider value={api}>
    <NoteBacklinks noteId="alvo" version={version} title={title} onOpenNote={onOpenNote} onLink={onLink} readText={readText} />
  </ApiContext.Provider>
);

/** Shows the panel of note "alvo", answering with the given calls; semantic
 * search is off unless `noteRelated` is given. */
function show(extra: Partial<Api>, onOpenNote = vi.fn(), onLink?: (id: string) => boolean, readText?: () => string) {
  const api = fakeApi({ noteRelated: vi.fn(() => Promise.resolve(null)), ...extra });
  const { rerender } = render(panel(api, onOpenNote, 0, "Alvo", onLink, readText));
  return { onOpenNote, api, rerender };
}

/** No links and no mentions: only the suggestions differ. */
const nothing = { noteReferences: vi.fn(() => Promise.resolve(found([]))), noteMentions: vi.fn(() => Promise.resolve(found([]))) };

/** Suggestions read by the model, each a note with a passage. */
const alike = (...notes: [string, string][]): Related => ({
  notes: notes.map(([id, title]) => ({ note: note(id, title), excerpt: `Trecho de ${title}` })),
  indexed: true,
});

describe("note references panel", () => {
  it("counts the links and mentions, lists them with their passage and opens a note", async () => {
    const { onOpenNote } = show({
      noteReferences: vi.fn(() => Promise.resolve(found([referrer("a", "Glicólise", "Antes, leia ", "Ciclo de Krebs", " com calma.", 5)], 3))),
      noteMentions: vi.fn(() => Promise.resolve(found([]))),
    });
    expect(await screen.findByShadowText("3 com link · 0 sem link")).toBeTruthy();
    // Closed, only the count shows.
    expect(screen.queryByShadowText("Glicólise")).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Mostrar as referências" }));
    expect(await screen.findByShadowText("Ciclo de Krebs")).toBeTruthy();
    expect(screen.getByShadowText("5 vezes nesta nota")).toBeTruthy();
    expect(screen.getByShadowText("E mais 2 notas.")).toBeTruthy();
    expect(screen.getByShadowText("Nenhuma outra nota de texto escreve este título.")).toBeTruthy();
    // A link is not offered to become a link again.
    expect(screen.queryByShadowRole("button", { name: /Virar link/ })).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir a nota \"Glicólise\"" }));
    expect(onOpenNote).toHaveBeenCalledWith("a");
  });

  it("drops the passages read with the sensitive drawer open as soon as it closes", async () => {
    const passage = found([referrer("s", "Prontuário", "Ver ", "Alvo", " na consulta.")]);
    let answer: (r: Referrers) => void = () => {};
    const noteReferences = vi
      .fn<() => Promise<Referrers>>()
      // Read on show, and again as the panel opens.
      .mockResolvedValueOnce(passage)
      .mockResolvedValueOnce(passage)
      .mockReturnValueOnce(new Promise<Referrers>((r) => (answer = r)));
    const api = fakeApi({ noteRelated: vi.fn(() => Promise.resolve(null)), noteReferences, noteMentions: vi.fn(() => Promise.resolve(found([]))) });
    const at = (open: boolean) => (
      <SensitiveOpenContext.Provider value={open}>{panel(api, vi.fn())}</SensitiveOpenContext.Provider>
    );
    const { rerender } = render(at(true));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    expect(await screen.findByShadowText("Alvo")).toBeTruthy();
    rerender(at(false));
    // Gone before Rust answers again, which it does without the passage.
    expect(screen.queryByShadowText(" na consulta.")).toBeNull();
    expect(screen.queryByShadowText("Prontuário")).toBeNull();
    await waitFor(() => expect(noteReferences).toHaveBeenCalledTimes(3));
    await act(async () => answer(found([])));
    expect(screen.queryByShadowText("Prontuário")).toBeNull();
  });

  it("turns a mention into a link and reads the lists again", async () => {
    let linked = found([]);
    let mentioned = found([referrer("b", "", "O ", "ciclo de Krebs", " produz ATP.")]);
    const noteReferences = vi.fn(() => Promise.resolve(linked));
    const noteMentions = vi.fn(() => Promise.resolve(mentioned));
    const noteLinkMention = vi.fn(() => {
      linked = found([referrer("b", "", "O ", "Ciclo de Krebs", " produz ATP.")]);
      mentioned = found([]);
      return Promise.resolve(note("b", ""));
    });
    show({ noteReferences, noteMentions, noteLinkMention });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Virar link esta menção em \"Nota sem título\"" }));
    await waitFor(() => expect(noteLinkMention).toHaveBeenCalledWith("b", "alvo", 0));
    expect(await screen.findByShadowText("A menção em \"Nota sem título\" virou link.")).toBeTruthy();
    expect(await screen.findByShadowText("1 com link · 0 sem link")).toBeTruthy();
    expect(screen.getByShadowText("Nenhuma outra nota de texto escreve este título.")).toBeTruthy();
  });

  it("says why a mention could not become a link and shows the lists as they are now", async () => {
    // Named on opening the note and on opening the panel; gone after that.
    const named = found([referrer("b", "Aula", "O ", "ciclo de Krebs", "")]);
    const noteMentions = vi.fn().mockResolvedValueOnce(named).mockResolvedValueOnce(named).mockResolvedValue(found([]));
    const noteLinkMention = vi.fn(() => Promise.reject({ code: "not_found", vars: { what: "the mention is no longer there" } }));
    show({ noteReferences: vi.fn(() => Promise.resolve(found([]))), noteMentions, noteLinkMention });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Virar link esta menção em \"Aula\"" }));
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    expect(await screen.findByShadowText("0 com link · 0 sem link")).toBeTruthy();
    expect(noteMentions).toHaveBeenCalledTimes(3);
  });

  it("shows an error when the references cannot be read, and stops saying it is looking", async () => {
    show({ noteReferences: vi.fn(() => Promise.reject({ code: "io", vars: {} })), noteMentions: vi.fn(() => Promise.resolve(found([]))) });
    const alert = await screen.findByShadowRole("alert");
    expect(screen.queryByShadowText("Procurando referências…")).toBeNull();
    fireEvent.click(within(alert).getByShadowRole("button", { name: "Fechar" }));
    expect(screen.queryByShadowRole("alert")).toBeNull();
    expect(screen.queryByShadowText("Procurando referências…")).toBeNull();
  });

  it("reads the lists again when the vault changes or the note's title does", async () => {
    let mentioned = found([]);
    const noteMentions = vi.fn(() => Promise.resolve(mentioned));
    const { onOpenNote, api, rerender } = show({ noteReferences: vi.fn(() => Promise.resolve(found([]))), noteMentions });
    expect(await screen.findByShadowText("0 com link · 0 sem link")).toBeTruthy();
    // Another note, trashed until now, comes back naming this one.
    mentioned = found([referrer("b", "Aula", "O ", "Alvo", "")]);
    rerender(panel(api, onOpenNote, 1));
    expect(await screen.findByShadowText("0 com link · 1 sem link")).toBeTruthy();
    // Renamed: the mentions are of the new title.
    mentioned = found([]);
    rerender(panel(api, onOpenNote, 1, "Outro"));
    expect(await screen.findByShadowText("0 com link · 0 sem link")).toBeTruthy();
    expect(noteMentions).toHaveBeenCalledTimes(3);
  });
  it("shows a link drawn as an arrow on a board, and opens that board", async () => {
    const byArrow: Referrer = {
      note: note("a", "Hipótese"),
      snippets: [],
      boards: [
        { id: "b1", title: "Mapa da tese" },
        { id: "b2", title: "  " },
      ],
      count: 0,
    };
    // Three links in the text (one passage shown) and one arrow: the count
    // is of the text alone, as the label says "in this note".
    const both: Referrer = { ...referrer("c", "Método", "ver ", "Tese", " aqui", 3), boards: [{ id: "b3", title: "Outro" }] };
    const { onOpenNote } = show({
      noteReferences: vi.fn(() => Promise.resolve(found([byArrow, both]))),
      noteMentions: vi.fn(() => Promise.resolve(found([]))),
    });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    expect(await screen.findByShadowText('Seta no quadro "Mapa da tese"')).toBeTruthy();
    // A board with no title is named as one, and no count repeats what is shown.
    expect(screen.getByShadowText('Seta no quadro "Quadro sem título"')).toBeTruthy();
    expect(screen.queryByShadowText("2 vezes nesta nota")).toBeNull();
    expect(screen.getByShadowText("3 vezes nesta nota")).toBeTruthy();
    expect(screen.queryByShadowText("4 vezes nesta nota")).toBeNull();
    fireEvent.click(
      screen.getByShadowRole("button", { name: 'Abrir o quadro "Mapa da tese", onde a seta liga as duas notas' }),
    );
    expect(onOpenNote).toHaveBeenCalledWith("b1");
  });

  it("says when suggestions are off, not read yet or none", async () => {
    const noteRelated = vi
      .fn()
      .mockResolvedValueOnce({ notes: [], indexed: false })
      .mockResolvedValue({ notes: [], indexed: true });
    const { api, onOpenNote, rerender } = show({ ...nothing, noteRelated });
    // Closed, the vault is not compared with the note.
    expect(await screen.findByShadowText("0 com link · 0 sem link")).toBeTruthy();
    expect(noteRelated).not.toHaveBeenCalled();
    fireEvent.click(screen.getByShadowRole("button", { name: "Mostrar as referências" }));
    expect(await screen.findByShadowText("A busca por sentido ainda não leu esta nota.")).toBeTruthy();
    rerender(panel(api, onOpenNote, 1));
    expect(await screen.findByShadowText("Nenhuma nota parecida sem link.")).toBeTruthy();
    expect(screen.queryByShadowRole("list", { name: "Notas parecidas, ainda sem link" })).toBeNull();
  });

  it("says semantic search is off when it is", async () => {
    show(nothing);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    expect(await screen.findByShadowText("A busca por sentido está desligada, ou o modelo ainda não está pronto (carregando, ou com falha). Quando funcionar, as notas parecidas com esta aparecem aqui.")).toBeTruthy();
  });

  it("links a suggested note at the cursor, sets another aside and opens a third", async () => {
    const onLink = vi.fn(() => true);
    const noteRelatedDismiss = vi.fn(() => Promise.resolve());
    const { onOpenNote } = show(
      {
        ...nothing,
        noteRelated: vi.fn(() => Promise.resolve(alike(["a", "Diuréticos"], ["b", ""], ["c", "Rins"]))),
        noteRelatedDismiss,
      },
      vi.fn(),
      onLink,
    );
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    expect(await screen.findByShadowText("Trecho de Diuréticos")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: 'Ligar: pôr um link para "Diuréticos" no cursor' }));
    expect(onLink).toHaveBeenCalledWith("a");
    expect(screen.getByShadowText('O link para "Diuréticos" entrou no cursor.')).toBeTruthy();
    expect(screen.queryByShadowText("Trecho de Diuréticos")).toBeNull();
    // A note with no title is named as one.
    fireEvent.click(screen.getByShadowRole("button", { name: 'Dispensar: não sugerir mais "Nota sem título" para esta nota' }));
    await waitFor(() => expect(noteRelatedDismiss).toHaveBeenCalledWith("alvo", "b"));
    await waitFor(() => expect(screen.queryByShadowRole("button", { name: 'Abrir a nota "Nota sem título"' })).toBeNull());
    fireEvent.click(screen.getByShadowRole("button", { name: 'Abrir a nota "Rins"' }));
    expect(onOpenNote).toHaveBeenCalledWith("c");
  });

  it("only offers to set a suggestion aside in a note that cannot be edited", async () => {
    show({ ...nothing, noteRelated: vi.fn(() => Promise.resolve(alike(["a", "Diuréticos"]))) });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    expect(await screen.findByShadowRole("button", { name: 'Dispensar: não sugerir mais "Diuréticos" para esta nota' })).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: /Ligar: pôr um link/ })).toBeNull();
  });

  it("keeps a suggestion that could not be set aside, and says why", async () => {
    show({
      ...nothing,
      noteRelated: vi.fn(() => Promise.resolve(alike(["a", "Diuréticos"]))),
      noteRelatedDismiss: vi.fn(() => Promise.reject({ code: "io", vars: {} })),
    });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: 'Dispensar: não sugerir mais "Diuréticos" para esta nota' }));
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    expect(screen.getByShadowText("Trecho de Diuréticos")).toBeTruthy();
  });

  it("still lists the references when the suggestions fail", async () => {
    show({
      noteReferences: vi.fn(() => Promise.resolve(found([referrer("a", "Glicólise", "Antes, leia ", "Alvo", "")]))),
      noteMentions: vi.fn(() => Promise.resolve(found([]))),
      noteRelated: vi.fn(() => Promise.reject({ code: "io", vars: {} })),
    });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    expect(screen.getByShadowText("1 com link · 0 sem link")).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: 'Abrir a nota "Glicólise"' })).toBeTruthy();
  });

  it("keeps a suggestion whose link could not go in", async () => {
    const onLink = vi.fn(() => false);
    show({ ...nothing, noteRelated: vi.fn(() => Promise.resolve(alike(["a", "Diuréticos"]))) }, vi.fn(), onLink);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: 'Ligar: pôr um link para "Diuréticos" no cursor' }));
    expect(onLink).toHaveBeenCalledWith("a");
    expect(screen.getByShadowText("Trecho de Diuréticos")).toBeTruthy();
    expect(screen.queryByShadowText('O link para "Diuréticos" entrou no cursor.')).toBeNull();
  });

  it("never brings back a suggestion set aside while a reading was on its way", async () => {
    let answer: (r: Related) => void = () => undefined;
    const noteRelated = vi
      .fn()
      .mockResolvedValueOnce(alike(["a", "Diuréticos"]))
      .mockImplementation(() => new Promise<Related>((r) => (answer = r)));
    const { api, onOpenNote, rerender } = show({ ...nothing, noteRelated, noteRelatedDismiss: vi.fn(() => Promise.resolve()) });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    expect(await screen.findByShadowText("Trecho de Diuréticos")).toBeTruthy();
    // Another device changes the vault: a new reading leaves, then the press.
    rerender(panel(api, onOpenNote, 1));
    await waitFor(() => expect(noteRelated).toHaveBeenCalledTimes(2));
    fireEvent.click(screen.getByShadowRole("button", { name: 'Dispensar: não sugerir mais "Diuréticos" para esta nota' }));
    await waitFor(() => expect(screen.queryByShadowText("Trecho de Diuréticos")).toBeNull());
    // The late reading still names the note: it stays off the list.
    await act(async () => answer(alike(["a", "Diuréticos"])));
    expect(screen.queryByShadowText("Trecho de Diuréticos")).toBeNull();
    expect(await screen.findByShadowText("Nenhuma nota parecida sem link.")).toBeTruthy();
  });

  it("brings an accepted suggestion back once its link is taken out of the text", async () => {
    // The text on the note's screen: the link goes in on "Ligar", and an
    // undo takes it out again.
    let text = "Insuficiência cardíaca";
    const onLink = vi.fn((id: string) => {
      text += ` [[qn:${id}]]`;
      return true;
    });
    const noteRelated = vi.fn(() => Promise.resolve(alike(["a", "Diuréticos"])));
    const readText = () => text;
    const { api, onOpenNote, rerender } = show({ ...nothing, noteRelated }, vi.fn(), onLink, readText);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar as referências" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: 'Ligar: pôr um link para "Diuréticos" no cursor' }));
    expect(screen.queryByShadowText("Trecho de Diuréticos")).toBeNull();
    // Saved before the vault has the link: a reading that still names
    // the note leaves it out while the link is on the screen.
    rerender(panel(api, onOpenNote, 1, "Alvo", onLink, readText));
    await waitFor(() => expect(noteRelated).toHaveBeenCalledTimes(2));
    expect(await screen.findByShadowText("Nenhuma nota parecida sem link.")).toBeTruthy();
    // Undone and saved again: the suggestion comes back.
    text = "Insuficiência cardíaca";
    rerender(panel(api, onOpenNote, 2, "Alvo", onLink, readText));
    expect(await screen.findByShadowText("Trecho de Diuréticos")).toBeTruthy();
  });

  it("reads no suggestions after a mention becomes a link once the panel was closed", async () => {
    let done: (n: NoteSummary) => void = () => undefined;
    const noteLinkMention = vi.fn(() => new Promise<NoteSummary>((r) => (done = r)));
    const noteRelated = vi.fn(() => Promise.resolve(null));
    show({
      noteReferences: vi.fn(() => Promise.resolve(found([]))),
      noteMentions: vi.fn(() => Promise.resolve(found([referrer("b", "Aula", "O ", "ciclo de Krebs", "")]))),
      noteLinkMention,
      noteRelated,
    });
    const toggle = await screen.findByShadowRole("button", { name: "Mostrar as referências" });
    fireEvent.click(toggle);
    fireEvent.click(await screen.findByShadowRole("button", { name: 'Virar link esta menção em "Aula"' }));
    await waitFor(() => expect(noteLinkMention).toHaveBeenCalled());
    expect(noteRelated).toHaveBeenCalledTimes(1);
    // Closed while the mention was becoming a link: the reading after it
    // leaves the vault uncompared.
    fireEvent.click(toggle);
    await act(async () => done(note("b", "Aula")));
    expect(await screen.findByShadowText('A menção em "Aula" virou link.')).toBeTruthy();
    expect(noteRelated).toHaveBeenCalledTimes(1);
  });

  it("reads nothing again when the panel is closed", async () => {
    const noteReferences = vi.fn(() => Promise.resolve(found([])));
    const noteRelated = vi.fn(() => Promise.resolve(null));
    show({ noteReferences, noteMentions: vi.fn(() => Promise.resolve(found([]))), noteRelated });
    // The same button opens and closes the panel.
    const toggle = await screen.findByShadowRole("button", { name: "Mostrar as referências" });
    fireEvent.click(toggle);
    expect(await screen.findByShadowText("A busca por sentido está desligada, ou o modelo ainda não está pronto (carregando, ou com falha). Quando funcionar, as notas parecidas com esta aparecem aqui.")).toBeTruthy();
    fireEvent.click(toggle);
    await waitFor(() => expect(screen.queryByShadowText("A busca por sentido está desligada, ou o modelo ainda não está pronto (carregando, ou com falha). Quando funcionar, as notas parecidas com esta aparecem aqui.")).toBeNull());
    expect(noteReferences).toHaveBeenCalledTimes(2);
    expect(noteRelated).toHaveBeenCalledTimes(1);
  });
});
