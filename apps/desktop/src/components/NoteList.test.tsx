import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { NoteList, formatWhen } from "./NoteList";
import { NOTE_DRAG_TYPE, carriesNote, droppedNote } from "../lib/noteDrag";
import { listProps, listedNote } from "../test/noteList";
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
