import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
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
  snippets: [{ before, mark, after, nth: 0 }],
  count,
});

const found = (notes: Referrer[], total = notes.length): Referrers => ({ notes, total });

/** Shows the panel of note "alvo", answering with the given calls. */
function show(extra: Partial<Api>, onOpenNote = vi.fn()) {
  const api = fakeApi(extra);
  render(
    <ApiContext.Provider value={api}>
      <NoteBacklinks noteId="alvo" version={0} onOpenNote={onOpenNote} />
    </ApiContext.Provider>,
  );
  return { onOpenNote };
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

  it("shows an error when the references cannot be read", async () => {
    show({ noteReferences: vi.fn(() => Promise.reject({ code: "io", vars: {} })), noteMentions: vi.fn(() => Promise.resolve(found([]))) });
    expect(await screen.findByShadowRole("alert")).toBeTruthy();
    expect(screen.getByShadowText("Procurando referências…")).toBeTruthy();
  });
});
