// The note cards' words on the board, and the note opened beside it
// (phase 18, deliverable 4a).
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { NoteCards, cardTexts, type CardWords } from "./NoteCards";
import { CardPanel } from "./CardPanel";
import type { NoteSummary } from "../lib/types";

const words: CardWords = { untitled: "Sem título", missing: "Nota que você não tem", trashed: "Na lixeira", list: "Cartões" };

function summary(id: string, title: string, trashed = false): NoteSummary {
  return { id, folder_id: null, kind: "doc", title, excerpt: `Começo de ${title || "nada"}`, pinned: false, created_at: 0, updated_at: 0, trashed, sensitive: false, guarded: false };
}

describe("NoteCards", () => {
  const notes = new Map<string, NoteSummary | null>([
    ["a", summary("a", "Métodos")],
    ["b", null],
    ["c", summary("c", "", true)],
  ]);

  it("hands the board each note's title and first lines, the words for a missing one and the trash tag", () => {
    expect(cardTexts(notes, words)).toEqual({
      a: { title: "Métodos", tag: "", body: "Começo de Métodos", missing: false },
      b: { title: "Nota que você não tem", tag: "", body: "", missing: true },
      c: { title: "Sem título", tag: "Na lixeira", body: "Começo de nada", missing: false },
    });
    // A note not read yet gets nothing, so its card does not flash "missing".
    expect(cardTexts(new Map(), words)).toEqual({});
  });

  it("lists the cards on screen as buttons that open them, in the board's order", () => {
    const cards = [
      { id: "3", note: "c" },
      { id: "1", note: "a" },
      { id: "9", note: "unread" },
      { id: "2", note: "b" },
    ];
    const onOpen = vi.fn();
    render(<NoteCards cards={cards} texts={cardTexts(notes, words)} label="Cartões" openLabel={(n) => `Abrir: ${n}`} onOpen={onOpen} />);
    const list = screen.getByShadowRole("list", { name: "Cartões" });
    const items = within(list).getAllByShadowRole("button").map((i) => i.textContent);
    expect(items).toEqual(["Abrir: Sem título, Na lixeira", "Abrir: Métodos", "Abrir: Nota que você não tem"]);
    // Out of sight until one has focus: the board paints the text itself.
    expect(list.className).toBe("qn-card-keys");
    fireEvent.click(within(list).getByShadowRole("button", { name: "Abrir: Métodos" }));
    expect(onOpen).toHaveBeenCalledWith("a");
  });
});

describe("CardPanel", () => {
  it("shows the note's editor, opens it fully, and closes on Escape unless the editor used the key", async () => {
    const onOpen = vi.fn();
    const onClose = vi.fn();
    render(
      <CardPanel
        note={summary("a", "Métodos")}
        editor={<input aria-label="Texto" onKeyDown={(e) => e.key === "Escape" && e.preventDefault()} />}
        onOpen={onOpen}
        onClose={onClose}
      />,
    );
    const panel = screen.getByShadowRole("dialog", { name: "Nota Métodos ao lado do quadro" });
    expect(document.activeElement).toBe(panel);
    fireEvent.keyDown(within(panel).getByShadowLabelText("Texto"), { key: "Escape" });
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.keyDown(panel, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
    // (The buttons are custom elements: they take a moment to come up.)
    fireEvent.click(await within(panel).findByShadowRole("button", { name: "Abrir a nota" }));
    expect(onOpen).toHaveBeenCalledTimes(1);
    fireEvent.click(within(panel).getByShadowRole("button", { name: "Fechar a nota" }));
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("names an untitled note and has no open button when the note can't be opened", async () => {
    render(<CardPanel note={summary("a", "")} editor={null} onClose={() => undefined} />);
    const panel = screen.getByShadowRole("dialog", { name: "Nota Nota sem título ao lado do quadro" });
    await within(panel).findByShadowRole("button", { name: "Fechar a nota" });
    expect(within(panel).queryByShadowRole("button", { name: "Abrir a nota" })).toBeNull();
  });
});
