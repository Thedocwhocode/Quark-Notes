import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { NoteList, formatWhen } from "./NoteList";
import { NOTE_DRAG_TYPE, carriesNote, droppedNote } from "../lib/noteDrag";
import { listProps, listedNote } from "../test/noteList";

describe("formatWhen", () => {
  afterEach(() => vi.restoreAllMocks());

  it("shows the hour for today and the day and month otherwise, in the language asked", () => {
    const now = new Date(2026, 11, 1, 15, 30).getTime();
    const earlier = new Date(2026, 10, 3, 9, 0).getTime();
    expect(formatWhen(now, now, "en")).toBe(new Intl.DateTimeFormat("en", { hour: "2-digit", minute: "2-digit" }).format(now));
    expect(formatWhen(earlier, now, "es")).toBe(new Intl.DateTimeFormat("es", { day: "2-digit", month: "short" }).format(earlier));
  });

  it("shows nothing for a time no date can hold, rather than throwing", () => {
    const now = new Date(2026, 11, 1, 15, 30).getTime();
    expect(formatWhen(9e18, now, "en")).toBe("");
    expect(formatWhen(Number.NaN, now, "pt-BR")).toBe("");
  });

  it("builds a language's formatters once, not once per note", () => {
    const built = vi.spyOn(Intl, "DateTimeFormat");
    const now = new Date(2026, 11, 1, 15, 30).getTime();
    for (let i = 0; i < 50; i++) {
      formatWhen(now - i * 86_400_000, now, "zh-CN");
    }
    expect(built.mock.calls.length).toBeLessThanOrEqual(2);
  });
});

describe("dragging a note out of the list", () => {
  const list = (inTrash: boolean) => <NoteList {...listProps([listedNote("n1", "Artigo")], { inTrash })} />;

  it("carries the note's id under the app's own type, as a copy", () => {
    render(list(false));
    const item = screen.getByShadowText("Artigo").closest<HTMLElement>("[draggable]")!;
    expect(item.getAttribute("draggable")).toBe("true");
    const data = new Map<string, string>();
    const dataTransfer = {
      effectAllowed: "all",
      setData: (t: string, v: string) => data.set(t, v),
      getData: (t: string) => data.get(t) ?? "",
      get types() {
        return [...data.keys()];
      },
    };
    fireEvent.dragStart(item, { dataTransfer });
    expect(dataTransfer.effectAllowed).toBe("copy");
    const carried = { dataTransfer: dataTransfer as unknown as DataTransfer };
    expect(carriesNote(carried)).toBe(true);
    expect(droppedNote(carried)).toBe("n1");
    expect(data.get(NOTE_DRAG_TYPE)).toBe("n1");
  });

  it("lets nothing be dragged out of the trash, and reads no note from another drag", () => {
    render(list(true));
    expect(screen.getByShadowText("Artigo").closest("[draggable=true]")).toBeNull();
    const plain = { dataTransfer: { types: ["text/plain"], getData: () => "" } as unknown as DataTransfer };
    expect(carriesNote(plain)).toBe(false);
    expect(droppedNote(plain)).toBeNull();
    expect(carriesNote({ dataTransfer: null })).toBe(false);
  });
});
