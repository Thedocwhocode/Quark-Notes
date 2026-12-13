// Checks the PDF reader as a person uses it: it opens the vault's copy and
// shows the pages and the file's marks; a passage selected on one page
// becomes a mark and a note; a selection across pages, or none, is
// refused with a reason and nothing is asked of the vault; a mark can be
// removed and its note opened; a read-only note shows its marks but makes
// none, and neither does a note whose permission is not known yet; marks
// changed on another device show without reopening the file; a passage
// over too many lines is refused whole; while open the reader is all the
// keyboard reaches, and the focus goes back on close; a locked file says
// why; Escape closes.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { PdfReader, TAB_STOPS, type ReadingTarget } from "./PdfReader";
import { fakeApi } from "../test/app";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { Highlight, NoteSummary } from "../lib/types";

// The engine draws nothing in the test window: each page gets a line of
// text in its text layer, as pdf.js would lay it out.
const engine = vi.hoisted(() => ({ fail: null as null | "locked", destroyed: 0 }));
vi.mock("./engine", () => {
  class PdfError extends Error {
    constructor(readonly problem: string) {
      super(problem);
    }
  }
  const drawing = () => ({ done: Promise.resolve(), cancel: () => undefined });
  return {
    PdfError,
    openPdf: async () => {
      if (engine.fail) throw new PdfError(engine.fail);
      return {
        pages: 2,
        page: async (number: number) => ({
          number,
          width: 100,
          height: 200,
          userUnit: 1,
          draw: drawing,
          drawText: (box: HTMLElement) => {
            box.replaceChildren(Object.assign(document.createElement("span"), { textContent: `A insulina reduziu a glicemia na página ${number}.` }));
            return drawing();
          },
        }),
        destroy: async () => {
          engine.destroyed++;
        },
      };
    },
  };
});

const target: ReadingTarget = { attachment: "f1", name: "silva2021.pdf", page: 1 };

const mark = (id: string, page: number, text: string, note: string | null = "n-" + id): Highlight => ({
  id,
  attachment: "f1",
  page,
  rects: [{ x: 0.1, y: 0.2, w: 0.5, h: 0.05 }],
  text,
  note,
  created_at: 1,
});

const madeNote = { id: "n-new", title: "A insulina reduziu a glicemia na página 1." } as NoteSummary;

function setup(marks: Highlight[] = [], readOnly: boolean | "unknown" = false, cards: string[] = []) {
  const api = {
    attachmentView: vi.fn(async () => new ArrayBuffer(4)),
    pdfHighlights: vi.fn(async () => marks),
    pdfHighlightAdd: vi.fn(async (_a: string, page: number, rects: Highlight["rects"], text: string) => ({
      highlight: { ...mark("new", page, text), rects },
      note: madeNote,
    })),
    pdfHighlightRemove: vi.fn(async () => undefined),
    reviewMarks: vi.fn(async () => cards),
    reviewSet: vi.fn(async () => undefined),
  };
  const props = { onClose: vi.fn(), onOpenNote: vi.fn(), onNoteMade: vi.fn() };
  const provided = fakeApi(api as Partial<Api>);
  const reader = (revision: number, cardsVersion = 0) => (
    <ApiContext.Provider value={provided}>
      <PdfReader target={target} readOnly={readOnly} revision={revision} cardsVersion={cardsVersion} {...props} />
    </ApiContext.Provider>
  );
  const view = render(reader(0));
  // The note holding the marks changed (sync): the same reader, a new revision.
  const changed = (revision: number) => view.rerender(reader(revision));
  // The account's task list, which keeps the review cards, changed (sync).
  const cardsChanged = (version: number) => view.rerender(reader(0, version));
  return { api, ...props, view, changed, cardsChanged };
}

/** Selects the text of page `from` through page `to` and tells the reader. */
function select(from: number, to = from) {
  const span = (n: number) => document.querySelector(`[data-page="${n}"] .textLayer span`)!.firstChild!;
  const range = document.createRange();
  range.setStart(span(from), 2);
  range.setEnd(span(to), 29);
  const sel = document.getSelection()!;
  sel.removeAllRanges();
  sel.addRange(range);
  act(() => {
    document.dispatchEvent(new Event("selectionchange"));
  });
}

/** Waits for page 1's text, selects a passage on it and gives back the
 * "Destacar" button, once it is ready to press. */
async function selectFirstPage(): Promise<HTMLElement> {
  await screen.findByText("p. 1 de 2");
  await waitFor(() => expect(document.querySelector('[data-page="1"] .textLayer span')).toBeTruthy());
  select(1);
  const button = screen.getByShadowRole("button", { name: "Destacar" });
  await waitFor(() => expect(button.hasAttribute("disabled")).toBe(false));
  return button;
}

beforeEach(() => {
  engine.fail = null;
  engine.destroyed = 0;
  // The selection sits on the page's first line; the page fills 100 × 200 px.
  vi.spyOn(Range.prototype, "getClientRects").mockReturnValue([{ left: 10, top: 40, width: 50, height: 10 }] as unknown as DOMRectList);
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({ left: 0, top: 0, width: 100, height: 200 } as DOMRect);
  // Every page is on screen at once (the test window has no layout).
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      constructor(private readonly tell: IntersectionObserverCallback) {}
      observe(target: Element) {
        queueMicrotask(() => this.tell([{ target, isIntersecting: true } as IntersectionObserverEntry], this as never));
      }
      unobserve() {}
      disconnect() {}
    },
  );
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("PDF reader", () => {
  it("opens the vault's copy and shows the pages and the file's marks", async () => {
    const { api } = setup([mark("m1", 2, "Os pacientes eram adultos.")]);
    expect(await screen.findByText("p. 1 de 2")).toBeTruthy();
    expect(api.attachmentView).toHaveBeenCalledWith("f1");
    expect(await screen.findByText("Os pacientes eram adultos.")).toBeTruthy();
    // The mark lies on its page, as boxes in fractions of the page.
    await waitFor(() => expect(document.querySelectorAll('[data-page="2"] .qn-pdf-mark')).toHaveLength(1));
    const box = document.querySelector<HTMLElement>('[data-page="2"] .qn-pdf-mark')!;
    expect([box.style.left, box.style.top, box.style.width]).toEqual(["10%", "20%", "50%"]);
    // Nothing selected yet: nothing to mark.
    expect(screen.getByShadowRole("button", { name: "Destacar" }).hasAttribute("disabled")).toBe(true);
  });

  it("turns a passage selected on one page into a mark and a note", async () => {
    const { api, onNoteMade } = setup();
    const button = await selectFirstPage();
    fireEvent.click(button);
    await waitFor(() => expect(api.pdfHighlightAdd).toHaveBeenCalled());
    expect(api.pdfHighlightAdd).toHaveBeenCalledWith("f1", 1, [{ x: 0.1, y: 0.2, w: 0.5, h: 0.05 }], "insulina reduziu a glicemia");
    expect(onNoteMade).toHaveBeenCalledWith(madeNote);
    expect(await screen.findByText("Nota “A insulina reduziu a glicemia na página 1.” criada com o trecho, a citação e a página.")).toBeTruthy();
    // The new mark is listed, and the selection is gone.
    expect(screen.getByText("insulina reduziu a glicemia")).toBeTruthy();
    expect(document.getSelection()!.isCollapsed).toBe(true);
  });

  it("forgets a passage once the selection is cleared, so nothing stale is marked", async () => {
    const { api } = setup();
    const button = await selectFirstPage();
    document.getSelection()!.removeAllRanges();
    act(() => {
      document.dispatchEvent(new Event("selectionchange"));
    });
    await waitFor(() => expect(button.hasAttribute("disabled")).toBe(true));
    fireEvent.click(button);
    expect(api.pdfHighlightAdd).not.toHaveBeenCalled();
  });

  it("refuses a passage that runs across two pages, without asking the vault", async () => {
    const { api } = setup();
    await screen.findByText("p. 1 de 2");
    await waitFor(() => expect(document.querySelector('[data-page="2"] .textLayer span')).toBeTruthy());
    select(1, 2);
    fireEvent.click(screen.getByShadowRole("button", { name: "Destacar" }));
    expect(await screen.findByText("O trecho passa de uma página para outra: destaque uma página por vez.")).toBeTruthy();
    expect(api.pdfHighlightAdd).not.toHaveBeenCalled();
  });

  it("removes a mark, keeping its note, and opens a mark's note", async () => {
    const { api, onOpenNote } = setup([mark("m1", 1, "Primeiro trecho."), mark("m2", 2, "Segundo trecho.")]);
    await screen.findByText("Primeiro trecho.");
    fireEvent.click(screen.getAllByShadowRole("button", { name: "Remover destaque" })[0]);
    await waitFor(() => expect(screen.queryByText("Primeiro trecho.")).toBeNull());
    expect(api.pdfHighlightRemove).toHaveBeenCalledWith("f1", "m1");
    expect(screen.getByText("Destaque removido. A nota que ele criou continua no cofre.")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir a nota do destaque" }));
    expect(onOpenNote).toHaveBeenCalledWith("n-m2");
  });

  it("makes a mark a review card and takes it out again, even on a note shared to read", async () => {
    const { api } = setup([mark("m1", 1, "Primeiro trecho."), mark("m2", 2, "Segundo trecho.")], true, ["m2"]);
    await screen.findByText("Primeiro trecho.");
    // m2 is already a card; m1 is not.
    await screen.findByShadowRole("button", { name: "Tirar este destaque da revisão espaçada" });
    expect(screen.getAllByShadowRole("button", { name: "Tirar este destaque da revisão espaçada" })).toHaveLength(1);
    fireEvent.click(screen.getByShadowRole("button", { name: "Estudar este destaque na revisão espaçada" }));
    await screen.findByText("Destaque na revisão espaçada: ele aparece na aba Revisão.");
    expect(api.reviewSet).toHaveBeenCalledWith("f1", "m1", true);
    expect(screen.getAllByShadowRole("button", { name: "Tirar este destaque da revisão espaçada" })).toHaveLength(2);
    fireEvent.click(screen.getAllByShadowRole("button", { name: "Tirar este destaque da revisão espaçada" })[1]);
    await screen.findByText("Destaque fora da revisão espaçada, com as respostas que tinha.");
    expect(api.reviewSet).toHaveBeenLastCalledWith("f1", "m2", false);
  });

  it("reads which marks are cards again when the task list changes on another device", async () => {
    const { api, cardsChanged } = setup([mark("m1", 1, "Primeiro trecho.")]);
    await screen.findByShadowRole("button", { name: "Estudar este destaque na revisão espaçada" });
    api.reviewMarks.mockResolvedValueOnce(["m1"]);
    cardsChanged(1);
    expect(await screen.findByShadowRole("button", { name: "Tirar este destaque da revisão espaçada" })).toBeTruthy();
    expect(api.reviewMarks).toHaveBeenCalledTimes(2);
  });

  it("keeps a card just made when a read of the cards that started before it arrives late", async () => {
    const { api, cardsChanged } = setup([mark("m1", 1, "Primeiro trecho.")]);
    const add = await screen.findByShadowRole("button", { name: "Estudar este destaque na revisão espaçada" });
    let late: (ids: string[]) => void = () => undefined;
    api.reviewMarks.mockImplementationOnce(() => new Promise((ok) => (late = ok)));
    cardsChanged(1);
    await waitFor(() => expect(api.reviewMarks).toHaveBeenCalledTimes(2));
    fireEvent.click(add);
    await screen.findByText("Destaque na revisão espaçada: ele aparece na aba Revisão.");
    // The older read, from before the card was made, arrives now.
    late([]);
    await new Promise((ok) => setTimeout(ok, 0));
    expect(screen.getByShadowRole("button", { name: "Tirar este destaque da revisão espaçada" })).toBeTruthy();
  });

  it("shows a read-only note's marks but makes and removes none", async () => {
    setup([mark("m1", 1, "Primeiro trecho.")], true);
    await screen.findByText("Primeiro trecho.");
    expect(screen.queryByShadowRole("button", { name: "Destacar" })).toBeNull();
    expect(screen.queryByShadowRole("button", { name: "Remover destaque" })).toBeNull();
    expect(screen.getByText(/a nota é só para leitura/)).toBeTruthy();
  });

  it("holds the controls back while it is not known whether the note can be written", async () => {
    setup([mark("m1", 1, "Primeiro trecho.")], "unknown");
    await screen.findByText("Primeiro trecho.");
    expect(screen.queryByShadowRole("button", { name: "Destacar" })).toBeNull();
    expect(screen.queryByShadowRole("button", { name: "Remover destaque" })).toBeNull();
    // Nothing says the note is read-only: it may well not be.
    expect(screen.queryByText(/a nota é só para leitura/)).toBeNull();
  });

  it("shows marks made on another device without reopening the file", async () => {
    const { api, changed } = setup([mark("m1", 1, "Primeiro trecho.")]);
    await screen.findByText("Primeiro trecho.");
    api.pdfHighlights.mockResolvedValue([mark("m1", 1, "Primeiro trecho."), mark("m2", 2, "Trecho de outro aparelho.")]);
    changed(1);
    expect(await screen.findByText("Trecho de outro aparelho.")).toBeTruthy();
    expect(api.pdfHighlights).toHaveBeenCalledTimes(2);
    // The file itself was read once and is still open.
    expect(api.attachmentView).toHaveBeenCalledTimes(1);
    expect(engine.destroyed).toBe(0);
  });

  it("refuses whole a passage over more lines than a mark can hold", async () => {
    const { api } = setup();
    const button = await selectFirstPage();
    // A long page, one box per line down it: none can be merged with another.
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({ left: 0, top: 0, width: 100, height: 4000 } as DOMRect);
    const lines = Array.from({ length: 257 }, (_, i) => ({ left: 10, top: i * 12, width: 50, height: 10 }));
    vi.spyOn(Range.prototype, "getClientRects").mockReturnValue(lines as unknown as DOMRectList);
    fireEvent.click(button);
    expect(await screen.findByText("O trecho ocupa linhas demais para um destaque: selecione uma parte menor.")).toBeTruthy();
    expect(api.pdfHighlightAdd).not.toHaveBeenCalled();
  });

  it("is all the keyboard reaches while open, and gives the focus back on close", async () => {
    const behind = document.body.appendChild(Object.assign(document.createElement("button"), { textContent: "Ler" }));
    behind.focus();
    try {
      const { view } = setup();
      await screen.findByText("p. 1 de 2");
      expect(behind.inert).toBe(true);
      view.unmount();
      expect(behind.inert).toBe(false);
      expect(document.activeElement).toBe(behind);
    } finally {
      behind.remove();
    }
  });

  it("takes Tab round inside the reader, both ways", async () => {
    setup();
    await screen.findByText("p. 1 de 2");
    const reader = await screen.findByShadowRole("dialog");
    const stops = Array.from(reader.querySelectorAll<HTMLElement>(TAB_STOPS));
    expect(stops.length).toBeGreaterThan(2);
    const [first, middle, last] = [stops[0], stops[1], stops[stops.length - 1]];
    // jsdom cannot move the focus into a Material button's shadow root, so
    // say where the focus is and watch where the reader sends it.
    const focused = vi.spyOn(document, "activeElement", "get");
    const toFirst = vi.spyOn(first, "focus");
    const toLast = vi.spyOn(last, "focus");
    const press = (on: HTMLElement, shiftKey: boolean) => {
      focused.mockReturnValue(on);
      const e = new KeyboardEvent("keydown", { key: "Tab", shiftKey, bubbles: true, cancelable: true });
      on.dispatchEvent(e);
      return e.defaultPrevented;
    };
    try {
      expect(press(last, false)).toBe(true);
      expect(toFirst).toHaveBeenCalledTimes(1);
      expect(press(first, true)).toBe(true);
      expect(toLast).toHaveBeenCalledTimes(1);
      // In the middle, Tab is left to the window: nothing is forced.
      expect(press(middle, false)).toBe(false);
      expect(press(middle, true)).toBe(false);
      expect(toFirst).toHaveBeenCalledTimes(1);
      expect(toLast).toHaveBeenCalledTimes(1);
    } finally {
      focused.mockRestore();
    }
  });

  it("says why a locked file does not open", async () => {
    engine.fail = "locked";
    setup();
    expect(await screen.findByText("Este PDF tem senha e não pode ser aberto aqui.")).toBeTruthy();
  });

  it("closes on Escape and lets the file go", async () => {
    const { onClose, view } = setup();
    await screen.findByText("p. 1 de 2");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalled();
    view.unmount();
    expect(engine.destroyed).toBe(1);
  });
});
