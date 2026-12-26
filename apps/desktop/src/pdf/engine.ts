// The PDF engine behind the reader (phase 16, deliverable 1): a thin wrapper
// over pdf.js that opens a file from bytes already in memory and draws its
// pages and their text. Nothing here touches the disk or the network: the
// bytes come from the vault (the clean copy made in the isolated reader
// process, never the original), the helper files pdf.js needs (character
// maps, colour profiles, the Foxit stand-ins for Times, Courier, Symbol and
// Dingbats, image decoders) ship inside the app and are fetched from the
// app's own origin, and the parsing runs in a Web Worker from that same
// origin.
//
// pdf.js is loaded the first time a PDF is opened, as its own chunk, so the
// app does not carry its weight until someone reads a PDF. We use its
// "legacy" build because the modern one needs JavaScript features (2025+)
// that the WebKit and WebView2 webviews may not have yet.
//
// What is left off on purpose: forms (XFA), scripts, links and annotations
// are never drawn or run; only the page picture and its text are.
//
// Analogy: a slide projector borrowed from the library. It only shows the
// slide you hand it, from the tray you hand it; it has no cable to the
// outside and keeps no copy once you take the tray back.

/** pdf.js itself, as loaded. */
type PdfJs = typeof import("pdfjs-dist/legacy/build/pdf.mjs");
type PdfDocumentProxy = import("pdfjs-dist/legacy/build/pdf.mjs").PDFDocumentProxy;

/** The largest picture inside a PDF that is decoded, in pixels (about a
 * 64-megapixel scan); bigger ones are skipped rather than eat the memory. */
const MAX_IMAGE_PIXELS = 64 * 1024 * 1024;

/** Why a file could not be opened, in words the reader turns into a message. */
export type PdfProblem = "locked" | "damaged" | "failed";

/** A PDF that could not be opened, and why. */
export class PdfError extends Error {
  constructor(readonly problem: PdfProblem) {
    super(problem);
    this.name = "PdfError";
  }
}

/** A drawing that can be stopped before it ends (when the page scrolls away
 * or the zoom changes). */
interface Drawing {
  done: Promise<void>;
  cancel(): void;
}

/** A page's text being laid out, and the elements it goes in: one for each
 * run of `PdfDoc.text`, in the same order. */
interface TextDrawing extends Drawing {
  spans(): readonly HTMLElement[];
}

/** A run of a page's text as the file holds it (a line, a word, sometimes one
 * letter), and whether a line ends after it. */
export interface TextRun {
  text: string;
  ends: boolean;
}

/** One page: its size at 100 % (CSS pixels, before zoom) and how to draw it. */
export interface PdfPage {
  /** Page number, from 1. */
  number: number;
  width: number;
  height: number;
  /** The page's own unit size (most PDFs: 1); the text layer needs it. */
  userUnit: number;
  /** Draws the page picture on `canvas` at `scale`, sharp on high-density screens. */
  draw(canvas: HTMLCanvasElement, scale: number): Drawing;
  /** Lays out the page's text, invisible but selectable, in `container`. */
  drawText(container: HTMLElement, scale: number): TextDrawing;
}

/** An open PDF. */
export interface PdfDoc {
  pages: number;
  page(number: number): Promise<PdfPage>;
  /** The text of a page, without drawing it. */
  text(number: number): Promise<TextRun[]>;
  /** Frees the worker and the memory; the document can't be used after. */
  destroy(): Promise<void>;
}

// One pdf.js for the whole app, loaded on first use.
let loading: Promise<PdfJs> | null = null;

/** pdf.js and its worker, loaded (once) as their own chunk. */
function loadPdfJs(): Promise<PdfJs> {
  loading ??= Promise.all([
    import("pdfjs-dist/legacy/build/pdf.mjs"),
    import("pdfjs-dist/legacy/build/pdf.worker.min.mjs?url"),
  ]).then(([pdfjs, worker]) => {
    pdfjs.GlobalWorkerOptions.workerSrc = worker.default;
    return pdfjs;
  });
  loading.catch(() => {
    loading = null; // a failed load (say, a chunk that didn't arrive) may be tried again
  });
  return loading;
}

/** The address of one of the helper folders the app ships (see
 * scripts/pdf-assets.mjs), on the app's own origin. */
function assetUrl(folder: string): string {
  return new URL(`pdfjs/${folder}/`, document.baseURI).href;
}

/** Turns pdf.js's error into the reason the reader shows. */
function problemOf(err: unknown): PdfProblem {
  const name = (err as { name?: unknown } | null)?.name;
  if (name === "PasswordException") return "locked";
  if (name === "InvalidPDFException") return "damaged";
  return "failed";
}

/** The largest canvas a page is drawn on, in pixels (about 33 million, what
 * pdf.js's own viewer allows), and the longest side, in pixels: safely under
 * what every desktop webview can hold. A bigger canvas would draw nothing. */
export const MAX_CANVAS_PIXELS = 2 ** 25;
export const MAX_CANVAS_SIDE = 16384;

/** How many canvas pixels to use per CSS pixel for a page shown at `width` ×
 * `height` CSS pixels on a screen of `density`: the screen's density, lowered
 * just enough for a very large page (a poster, a drawing) to fit the limits.
 * The page keeps its size on screen; it is only less sharp. */
export function canvasRatio(width: number, height: number, density: number): number {
  const area = Math.max(1, width * height);
  return Math.min(
    density,
    Math.sqrt(MAX_CANVAS_PIXELS / area),
    MAX_CANVAS_SIDE / Math.max(1, width),
    MAX_CANVAS_SIDE / Math.max(1, height),
  );
}

/** Opens the PDF in `bytes`. The array is handed to the worker and can't be
 * used again by the caller. Throws a `PdfError`. */
export async function openPdf(bytes: Uint8Array): Promise<PdfDoc> {
  let pdfjs: PdfJs;
  try {
    pdfjs = await loadPdfJs();
  } catch {
    throw new PdfError("failed");
  }
  const task = pdfjs.getDocument({
    data: bytes,
    cMapUrl: assetUrl("cmaps"),
    cMapPacked: true,
    standardFontDataUrl: assetUrl("standard_fonts"),
    wasmUrl: assetUrl("wasm"),
    iccUrl: assetUrl("iccs"),
    // Forms in XFA would be drawn as live HTML; the reader shows pictures only.
    enableXfa: false,
    // Fonts the PDF names but doesn't carry come from the shipped standard
    // fonts (Foxit: serif, fixed, symbol, dingbats), never looked up by name
    // among the computer's fonts. A sans-serif one (Helvetica, Arial) has no
    // shipped file, since the Liberation fonts are left out (see
    // scripts/pdf-assets.mjs), and is drawn with the window's generic
    // sans-serif font: the same words, in a slightly different shape.
    useSystemFonts: false,
    // Drawing happens on the page's own canvas, in the window.
    disableWorkerRendering: true,
    maxImageSize: MAX_IMAGE_PIXELS,
    verbosity: pdfjs.VerbosityLevel.ERRORS,
    // No `onPassword`: a locked file fails with pdf.js's PasswordException
    // and is refused, never prompted for.
  });
  let doc: PdfDocumentProxy;
  try {
    doc = await task.promise;
  } catch (err) {
    void task.destroy();
    throw new PdfError(problemOf(err));
  }
  return {
    pages: doc.numPages,
    async page(number) {
      const page = await doc.getPage(number);
      const base = page.getViewport({ scale: 1 });
      return {
        number,
        width: base.width,
        height: base.height,
        userUnit: page.userUnit,
        draw(canvas, scale) {
          const viewport = page.getViewport({ scale });
          const ratio = canvasRatio(viewport.width, viewport.height, window.devicePixelRatio || 1);
          canvas.width = Math.max(1, Math.floor(viewport.width * ratio));
          canvas.height = Math.max(1, Math.floor(viewport.height * ratio));
          canvas.style.width = `${Math.floor(viewport.width)}px`;
          canvas.style.height = `${Math.floor(viewport.height)}px`;
          const task = page.render({
            canvas,
            viewport,
            annotationMode: pdfjs.AnnotationMode.DISABLE,
            transform: ratio === 1 ? undefined : [ratio, 0, 0, ratio, 0, 0],
          });
          return {
            done: task.promise.then(
              () => undefined,
              (err: unknown) => {
                // A drawing stopped on purpose is not an error.
                if ((err as { name?: unknown } | null)?.name !== "RenderingCancelledException") throw err;
              },
            ),
            cancel: () => task.cancel(),
          };
        },
        drawText(container, scale) {
          container.replaceChildren();
          const layer = new pdfjs.TextLayer({
            textContentSource: page.streamTextContent(),
            container,
            viewport: page.getViewport({ scale }),
          });
          return { done: layer.render(), cancel: () => layer.cancel(), spans: () => layer.textDivs };
        },
      };
    },
    async text(number) {
      const { items } = await (await doc.getPage(number)).getTextContent();
      return items.flatMap((i) => ("str" in i ? [{ text: i.str, ends: i.hasEOL }] : []));
    },
    destroy: () => task.destroy(),
  };
}
