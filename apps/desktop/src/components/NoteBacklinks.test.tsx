import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { NoteBacklinks } from "./NoteBacklinks";
import { fakeApi } from "../test/app";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { NoteSummary, Referrer, Referrers } from "../lib/types";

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
  trashed: false,
});

/** A note that names the open one once, in a passage around `mark`. */
const referrer = (id: string, title: string, before: string, mark: string, after: string, count = 1): Referrer => ({
  note: note(id, title),
  snippets: [{ before, mark, after, at: 0 }],
  boards: [],
  count,
});

const found = (notes: Referrer[], total = notes.length): Referrers => ({ notes, total });

/** The panel of note "alvo" at the given vault version and title. */
const panel = (api: Api, onOpenNote: (id: string) => void, version = 0, title = "Alvo") => (
  <ApiContext.Provider value={api}>
    <NoteBacklinks noteId="alvo" version={version} title={title} onOpenNote={onOpenNote} />
  </ApiContext.Provider>
);

/** Shows the panel of note "alvo", answering with the given calls. */
function show(extra: Partial<Api>, onOpenNote = vi.fn()) {
  const api = fakeApi(extra);
  const { rerender } = render(panel(api, onOpenNote));
  return { onOpenNote, api, rerender };
}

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
});
