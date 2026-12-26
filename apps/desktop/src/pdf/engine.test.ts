// Checks how the reader drives pdf.js: the file is opened from memory with
// the safe options (no forms, no system fonts, helper files from the app's
// own origin, the worker from the app's own files); a locked or broken
// file gives the reason; a page is drawn sharp on a dense screen with
// annotations left out, a poster-sized page on a canvas the webview can
// hold, and a drawing stopped on purpose is no error.
import { beforeEach, describe, expect, it, vi } from "vitest";
import readerCss from "./reader.css?raw";
import viewerCss from "pdfjs-dist/web/pdf_viewer.css?raw";
import { canvasRatio, MAX_CANVAS_PIXELS, MAX_CANVAS_SIDE, openPdf, PdfError } from "./engine";

// pdf.js can't run in the test window: this stand-in records what it is asked.
const pdfjs = vi.hoisted(() => {
  class RenderingCancelledException extends Error {
    name = "RenderingCancelledException";
  }
  const render = vi.fn();
  const page = {
    userUnit: 1,
    getViewport: ({ scale }: { scale: number }) => ({ width: 600 * scale, height: 800 * scale }),
    render,
    streamTextContent: vi.fn(() => "text stream"),
    getTextContent: vi.fn(async () => ({
      items: [{ str: "glice-", hasEOL: true }, { type: "beginMarkedContent" }, { str: "", hasEOL: false }, { str: "mia", hasEOL: false }],
    })),
  };
  const doc = { numPages: 3, getPage: vi.fn(() => Promise.resolve(page)) };
  const outcome: { open: () => Promise<unknown> } = { open: () => Promise.resolve(doc) };
  const destroy = vi.fn(() => Promise.resolve());
  const getDocument = vi.fn(() => ({ promise: outcome.open(), destroy }));
  const textLayers: { container: HTMLElement }[] = [];
  class TextLayer {
    container: HTMLElement;
    constructor(opts: { container: HTMLElement }) {
      this.container = opts.container;
      textLayers.push(opts);
    }
    render = vi.fn(() => Promise.resolve());
    textDivs = [document.createElement("span")];
    cancel = vi.fn();
  }
  return {
    module: {
      GlobalWorkerOptions: { workerSrc: "" },
      VerbosityLevel: { ERRORS: 0 },
      AnnotationMode: { DISABLE: 0 },
      getDocument,
      TextLayer,
    },
    render,
    destroy,
    outcome,
    doc,
    textLayers,
    RenderingCancelledException,
  };
});
vi.mock("pdfjs-dist/legacy/build/pdf.mjs", () => pdfjs.module);
vi.mock("pdfjs-dist/legacy/build/pdf.worker.min.mjs?url", () => ({ default: "/assets/pdf.worker.min.mjs" }));

beforeEach(() => {
  pdfjs.module.getDocument.mockClear();
  pdfjs.destroy.mockClear();
  pdfjs.render.mockReset();
  pdfjs.outcome.open = () => Promise.resolve(pdfjs.doc);
});

describe("PDF engine", () => {
  it("opens the file from memory with the safe options and its own worker", async () => {
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const doc = await openPdf(bytes);
    expect(doc.pages).toBe(3);
    expect(pdfjs.module.GlobalWorkerOptions.workerSrc).toBe("/assets/pdf.worker.min.mjs");
    const options = (pdfjs.module.getDocument.mock.calls[0] as unknown[])[0] as Record<string, unknown>;
    expect(options).toMatchObject({ data: bytes, enableXfa: false, useSystemFonts: false, disableWorkerRendering: true });
    expect(options.url).toBeUndefined();
    // The helper files come from the app itself, never from elsewhere.
    for (const key of ["cMapUrl", "standardFontDataUrl", "wasmUrl", "iccUrl"]) {
      const url = new URL(options[key] as string);
      expect(url.origin).toBe(window.location.origin);
      expect(url.pathname).toMatch(/\/pdfjs\/[a-z_]+\/$/);
    }
    // No password prompt is offered.
    expect(options.password).toBeUndefined();
    await doc.destroy();
    expect(pdfjs.destroy).toHaveBeenCalled();
  });

  it("names why a file did not open", async () => {
    const reasons: [string, string][] = [
      ["PasswordException", "locked"],
      ["InvalidPDFException", "damaged"],
      ["UnknownErrorException", "failed"],
    ];
    for (const [name, problem] of reasons) {
      pdfjs.outcome.open = () => Promise.reject(Object.assign(new Error(name), { name }));
      const err = await openPdf(new Uint8Array([1])).catch((e: unknown) => e);
      expect(err).toBeInstanceOf(PdfError);
      expect((err as PdfError).problem).toBe(problem);
    }
    // The worker of a file that failed is let go.
    expect(pdfjs.destroy).toHaveBeenCalledTimes(reasons.length);
  });

  it("draws a page sharp on a dense screen, without its annotations", async () => {
    const cancel = vi.fn();
    pdfjs.render.mockReturnValue({ promise: Promise.resolve(), cancel });
    const ratio = window.devicePixelRatio;
    Object.defineProperty(window, "devicePixelRatio", { value: 2, configurable: true });
    try {
      const page = await (await openPdf(new Uint8Array([1]))).page(2);
      expect([page.number, page.width, page.height]).toEqual([2, 600, 800]);
      const canvas = document.createElement("canvas");
      const drawing = page.draw(canvas, 1.5);
      await drawing.done;
      expect([canvas.width, canvas.height]).toEqual([1800, 2400]);
      expect([canvas.style.width, canvas.style.height]).toEqual(["900px", "1200px"]);
      expect(pdfjs.render).toHaveBeenCalledWith(
        expect.objectContaining({ canvas, annotationMode: 0, transform: [2, 0, 0, 2, 0, 0] }),
      );
      drawing.cancel();
      expect(cancel).toHaveBeenCalled();
    } finally {
      Object.defineProperty(window, "devicePixelRatio", { value: ratio, configurable: true });
    }
  });

  it("draws a poster-sized page less sharp, on a canvas the webview can hold, at its full size on screen", async () => {
    pdfjs.render.mockReturnValue({ promise: Promise.resolve(), cancel: vi.fn() });
    const page = await (await openPdf(new Uint8Array([1]))).page(1);
    const canvas = document.createElement("canvas");
    // 600 × 800 at zoom 30 is 18000 × 24000 CSS pixels.
    await page.draw(canvas, 30).done;
    expect(canvas.width * canvas.height).toBeLessThanOrEqual(MAX_CANVAS_PIXELS);
    expect(Math.max(canvas.width, canvas.height)).toBeLessThanOrEqual(MAX_CANVAS_SIDE);
    expect([canvas.style.width, canvas.style.height]).toEqual(["18000px", "24000px"]);
    const { transform } = pdfjs.render.mock.calls.at(-1)![0] as { transform: number[] };
    expect(transform[0]).toBeCloseTo(canvas.width / 18000, 3);
    // An ordinary page keeps the screen's full sharpness.
    expect(canvasRatio(900, 1200, 2)).toBe(2);
    // A very long, thin page is held by its longest side.
    expect(canvasRatio(100, 40000, 1)).toBeCloseTo(MAX_CANVAS_SIDE / 40000, 6);
  });

  it("treats a drawing stopped on purpose as no error, and passes on real ones", async () => {
    const page = await (await openPdf(new Uint8Array([1]))).page(1);
    const canvas = document.createElement("canvas");
    pdfjs.render.mockReturnValue({ promise: Promise.reject(new pdfjs.RenderingCancelledException()), cancel: vi.fn() });
    await expect(page.draw(canvas, 1).done).resolves.toBeUndefined();
    pdfjs.render.mockReturnValue({ promise: Promise.reject(new Error("broken image")), cancel: vi.fn() });
    await expect(page.draw(canvas, 1).done).rejects.toThrow("broken image");
  });

  it("lays the page's text out in the container it is given, emptied first", async () => {
    const page = await (await openPdf(new Uint8Array([1]))).page(1);
    const box = document.createElement("div");
    box.append(document.createElement("span"));
    const words = page.drawText(box, 1);
    await words.done;
    expect(box.childElementCount).toBe(0);
    expect(pdfjs.textLayers.at(-1)?.container).toBe(box);
    expect(words.spans()).toHaveLength(1);
  });

  it("gives a page's text run by run, one for each element it is laid out in", async () => {
    const doc = await openPdf(new Uint8Array([1]));
    // pdf.js makes an element for an empty run too, and none for a mark.
    expect(await doc.text(2)).toEqual([
      { text: "glice-", ends: true },
      { text: "", ends: false },
      { text: "mia", ends: false },
    ]);
    expect(pdfjs.doc.getPage).toHaveBeenLastCalledWith(2);
  });

  it("turns the text with a page the file keeps turned, as pdf.js's own viewer does", () => {
    const turn = (css: string, prefix: string, degrees: number) => {
      const rule = css.split("\n").findIndex((line) => line === `${prefix}[data-main-rotation="${degrees}"] {`);
      return rule < 0 ? null : css.split("\n")[rule + 1].trim();
    };
    for (const degrees of [90, 180, 270]) {
      expect(turn(viewerCss, "", degrees)).toMatch(/^transform: rotate/);
      expect(turn(readerCss, ".textLayer", degrees)).toBe(turn(viewerCss, "", degrees));
    }
  });
});
