import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { NoteList, ROWS_PER_STEP, formatWhen } from "./NoteList";
import { NOTE_DRAG_TYPE, carriesNote, droppedNote } from "../lib/noteDrag";
import { listProps, listedNote } from "../test/noteList";
import { noteSaves } from "../lib/noteSaves";
import { OrderedWriter } from "../lib/orderedWriter";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";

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

describe("the word that the note is saved", () => {
  it("shows on the open note once something changed in it, first as saving", async () => {
    let done = () => {};
    const w = new OrderedWriter<string>(() => new Promise((r) => (done = r)), () => {});
    noteSaves.join("n1", w);
    render(<NoteList {...listProps([listedNote("n1", "Artigo"), listedNote("n2", "Outra")], { selectedId: "n1" })} />);
    expect(screen.queryByShadowTestId("saved-mark")).toBeNull();
    await act(async () => {
      noteSaves.pushed("n1");
      w.push(["a"]);
    });
    expect(screen.getByShadowTestId("saved-mark").textContent).toContain("Salvando…");
    await act(async () => done());
    expect(screen.getByShadowTestId("saved-mark").textContent).toContain("Salvo");
    // A lost change takes the word back.
    act(() => noteSaves.miss("n1"));
    expect(screen.queryByShadowTestId("saved-mark")).toBeNull();
  });
});

describe("dragging a note out of the list", () => {
  const list = (inTrash: boolean) => <NoteList {...listProps([listedNote("n1", "Artigo")], { inTrash })} />;

  it("carries the note's id under the app's own type, for a board to copy or a folder to take", async () => {
    render(list(false));
    const item = screen.getByShadowText("Artigo").closest<HTMLElement>("[draggable]")!;
    expect(item.getAttribute("draggable")).toBe("true");
    const data = new Map<string, string>();
    const dataTransfer = {
      effectAllowed: "all",
      setDragImage: vi.fn(),
      setData: (t: string, v: string) => data.set(t, v),
      getData: (t: string) => data.get(t) ?? "",
      get types() {
        return [...data.keys()];
      },
    };
    fireEvent.dragStart(item, { dataTransfer });
    expect(dataTransfer.effectAllowed).toBe("copyMove");
    // A tag with the title, not the whole row, which would hide the folder.
    expect((dataTransfer.setDragImage.mock.calls[0][0] as HTMLElement).textContent).toBe("Artigo");
    const carried = { dataTransfer: dataTransfer as unknown as DataTransfer };
    expect(carriesNote(carried)).toBe(true);
    expect(droppedNote(carried)).toBe("n1");
    expect(data.get(NOTE_DRAG_TYPE)).toBe("n1");
    // Once the browser has its picture, the tag is gone from the page.
    await new Promise((r) => setTimeout(r));
    expect(document.querySelector(".qn-drag-tag")).toBeNull();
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

describe("a note found by one of its images", () => {
  it("shows the image's thumbnail and says the match is in the image", async () => {
    const attachmentView = vi.fn().mockResolvedValue(new Uint8Array([137, 80, 78, 71]));
    const created = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:miniatura");
    vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {});
    render(
      <ApiContext.Provider value={{ attachmentView } as unknown as Api}>
        <NoteList
          {...listProps([listedNote("n1", "Artigo")], {
            snippets: { n1: "grafico.png" },
            byMeaning: { n1: true },
            images: { n1: "img-1" },
          })}
        />
      </ApiContext.Provider>,
    );
    expect(screen.getByShadowText("na imagem")).toBeTruthy();
    const img = await screen.findByShadowRole("img", { name: /grafico\.png/ });
    expect(img.getAttribute("src")).toBe("blob:miniatura");
    expect(attachmentView).toHaveBeenCalledWith("img-1");
    created.mockRestore();
  });
});

describe("a note found by a figure in its PDF", () => {
  it("says the match is a figure on that page, with no thumbnail, and a passage stays a page", () => {
    render(
      <NoteList
        {...listProps([listedNote("n1", "Artigo"), listedNote("n2", "Resumo")], {
          snippets: { n1: "sobrevida.pdf", n2: "curva de sobrevida" },
          pdfPages: { n1: 2, n2: 5 },
          figures: { n1: true },
        })}
      />,
    );
    expect(screen.getByShadowText("numa figura do PDF, p. 2")).toBeTruthy();
    expect(screen.getByShadowText("no PDF, p. 5")).toBeTruthy();
    expect(screen.queryByShadowText("no PDF, p. 2")).toBeNull();
    expect(screen.queryByShadowRole("img")).toBeNull();
  });
});

describe("a sensitive note in the list", () => {
  const guarded = { ...listedNote("s1", "Consulta"), excerpt: "texto que não deve sair", guarded: true };

  it("shows its title and a lock, never a passage of its text", () => {
    render(<NoteList {...listProps([guarded], { snippets: { s1: "trecho achado" } })} />);
    expect(screen.getByShadowText("Consulta")).toBeTruthy();
    expect(screen.getByShadowRole("img", { name: "Nota sensível" })).toBeTruthy();
    expect(screen.queryByShadowText(/texto que não deve sair/)).toBeNull();
    expect(screen.queryByShadowText(/trecho achado/)).toBeNull();
  });

  it("never shows its excerpt, even with no passage found", () => {
    // Without a search, the excerpt is what a row would show: a snippet in
    // the case above hides it anyway, so this one goes without.
    render(<NoteList {...listProps([guarded])} />);
    expect(screen.getByShadowText("Consulta")).toBeTruthy();
    expect(screen.queryByShadowText(/texto que não deve sair/)).toBeNull();
  });

  it("draws no cover for it, since a cover can show its words", () => {
    const cover = (id: string) => ({
      note_id: id,
      template: "cientifica",
      kind: "scientific" as const,
      html: "<h1>Capa</h1>",
      css: "",
      diagnostics: [],
    });
    const plain = listedNote("p1", "Comum");
    render(<NoteList {...listProps([guarded, plain], { covers: { s1: cover("s1"), p1: cover("p1") } })} />);
    expect(screen.queryAllByShadowTestId("cover-page")).toHaveLength(1);
  });

  it("offers to mark a note", async () => {
    const onSensitive = vi.fn();
    render(<NoteList {...listProps([listedNote("p1", "Comum")], { onSensitive })} />);
    fireEvent.contextMenu(screen.getByShadowText("Comum").closest<HTMLElement>("[draggable]")!);
    fireEvent.click(await screen.findByShadowText("Marcar como sensível"));
    expect(onSensitive).toHaveBeenCalledWith(expect.objectContaining({ id: "p1" }));
  });

  it("offers to take a note's own mark off", async () => {
    const onSensitive = vi.fn();
    const marked = { ...listedNote("m1", "Marcada"), sensitive: true, guarded: true };
    render(<NoteList {...listProps([marked], { onSensitive })} />);
    fireEvent.contextMenu(screen.getByShadowText("Marcada").closest<HTMLElement>("[draggable]")!);
    fireEvent.click(await screen.findByShadowText("Desmarcar como sensível"));
    expect(onSensitive).toHaveBeenCalledWith(marked);
  });
});

describe("a long list", () => {
  afterEach(() => vi.unstubAllGlobals());

  /** Watchers made, each with what it watches and the call that says it is near. */
  function watchers() {
    const made: { near: () => void; watched: Element[]; root: unknown }[] = [];
    vi.stubGlobal(
      "IntersectionObserver",
      class {
        watched: Element[] = [];
        constructor(tell: (seen: { isIntersecting: boolean }[]) => void, options: { root?: unknown }) {
          made.push({ near: () => tell([{ isIntersecting: true }]), watched: this.watched, root: options.root });
        }
        observe(el: Element) {
          this.watched.push(el);
        }
        disconnect() {
          this.watched.length = 0;
        }
      },
    );
    return made;
  }
  const many = (count: number) => Array.from({ length: count }, (_, i) => listedNote(`n${i}`, `Nota ${i}`));
  const rows = () => screen.getAllByShadowTestId("note-item");

  it("draws the first rows only, and more as the last one comes near", () => {
    const made = watchers();
    render(<NoteList {...listProps(many(2000))} />);
    expect(rows()).toHaveLength(ROWS_PER_STEP);
    // A screen reader still hears how long the list is.
    expect(rows()[0].parentElement?.getAttribute("aria-setsize")).toBe("2000");
    expect(made.at(-1)?.watched).toEqual([rows().at(-1)]);
    expect(made.at(-1)?.root).toBe(rows()[0].closest(".qn-list"));
    act(() => made.at(-1)?.near());
    expect(rows()).toHaveLength(2 * ROWS_PER_STEP);
    expect(made.at(-1)?.watched).toEqual([rows().at(-1)]);
  });

  it("starts over in another place and stops at the end", () => {
    const made = watchers();
    const { rerender } = render(<NoteList {...listProps(many(70))} />);
    act(() => made.at(-1)?.near());
    expect(rows()).toHaveLength(70);
    const before = made.length;
    // Two folders may have the same name: the place tells them apart.
    rerender(<NoteList {...listProps(many(90), { place: "folder b" })} />);
    expect(rows()).toHaveLength(ROWS_PER_STEP);
    expect(made.length).toBe(before + 1);
  });

  it("starts over on the way back too, after a place too short to grow", () => {
    const made = watchers();
    const { rerender } = render(<NoteList {...listProps(many(200))} />);
    act(() => made.at(-1)?.near());
    expect(rows()).toHaveLength(2 * ROWS_PER_STEP);
    rerender(<NoteList {...listProps(many(3), { place: "folder b" })} />);
    rerender(<NoteList {...listProps(many(200))} />);
    expect(rows()).toHaveLength(ROWS_PER_STEP);
  });

  it("goes on watching the last row when the notes change order", () => {
    const made = watchers();
    const notes = many(200);
    const { rerender } = render(<NoteList {...listProps(notes)} />);
    // The last row drawn leaves the list (its note was moved away).
    rerender(<NoteList {...listProps([...notes.filter((_, i) => i !== ROWS_PER_STEP - 1), notes[ROWS_PER_STEP - 1]])} />);
    expect(made.at(-1)?.watched).toEqual([rows().at(-1)]);
    expect(rows().at(-1)?.isConnected).toBe(true);
  });

  it("draws every row in a webview that cannot tell what is near", () => {
    vi.stubGlobal("IntersectionObserver", undefined);
    render(<NoteList {...listProps(many(200))} />);
    expect(rows()).toHaveLength(200);
  });

  it("writes the time in the color of the words beside it, never fainter", () => {
    const now = Date.now();
    render(<NoteList {...listProps([{ ...listedNote("n1", "Artigo"), updated_at: now }])} />);
    let el: HTMLElement | null = screen.getByShadowText(formatWhen(now));
    for (; el && !el.classList.contains("qn-note-item"); el = el.parentElement) expect([el.style.opacity, el.tagName === "SPAN" ? el.style.color : ""]).toEqual(["", ""]);
  });
});
