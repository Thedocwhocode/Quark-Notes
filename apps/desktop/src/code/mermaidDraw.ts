// How a Mermaid diagram is drawn, in whichever window runs it: one global
// setup, locked down, and one drawing at a time.
//
// It runs inside the drawing room (mermaidFrame.ts), a frame of the app's
// own pages with a window of its own. The app's main window keeps the
// built-in objects frozen (a guard against code that would plant something
// on them), and Mermaid's libraries assign methods such as `valueOf` and
// `toString` to their own objects, which a frozen original forbids: in the
// main window Mermaid could not even load.

/** The most text Mermaid draws (its own `maxTextSize`, kept as the default). */
export const MAX_TEXT = 50_000;

/** The most arrows one drawing may have (Mermaid's `maxEdges`, kept as the default). */
const MAX_EDGES = 500;

/** Settings a diagram's own `%%{init: …}%%` line may not change: Mermaid's
 * own list, plus the labels mode and the sanitizer's settings. */
const LOCKED = ["secure", "securityLevel", "startOnLoad", "maxTextSize", "suppressErrorRendering", "maxEdges", "htmlLabels", "dompurifyConfig"];

/** The part of Mermaid used here. */
export interface MermaidLike {
  initialize(config: Record<string, unknown>): void;
  render(id: string, text: string): Promise<{ svg: string }>;
}

/**
 * A function that draws `text` as SVG text, in light or dark colors, with
 * the Mermaid that `load` gives (loaded once, on the first drawing). It
 * throws Mermaid's error when the text is not a diagram it can draw.
 *
 * Mermaid keeps one global setup and draws in a scratch element of the
 * page, so drawings are made one at a time, in order, each with its own id.
 */
export function drawer(load: () => Promise<MermaidLike>): (text: string, dark: boolean) => Promise<string> {
  let loading: Promise<MermaidLike> | null = null;
  let queue: Promise<unknown> = Promise.resolve();
  let drawn = 0;
  return (text, dark) => {
    const job = queue.then(async () => {
      loading ??= load().catch((e: unknown) => {
        // A failed load is tried again next time, not remembered forever.
        loading = null;
        throw e;
      });
      const mermaid = await loading;
      mermaid.initialize({
        startOnLoad: false,
        secure: LOCKED,
        securityLevel: "strict",
        htmlLabels: false,
        suppressErrorRendering: true,
        maxTextSize: MAX_TEXT,
        maxEdges: MAX_EDGES,
        theme: dark ? "dark" : "default",
      });
      const id = `qn-mermaid-${++drawn}`;
      try {
        return (await mermaid.render(id, text)).svg;
      } finally {
        // Mermaid removes its scratch element itself; this covers the cases
        // where an error left it behind.
        document.getElementById(id)?.remove();
        document.getElementById(`d${id}`)?.remove();
      }
    });
    // The next drawing waits for this one, whether it worked or not.
    queue = job.catch(() => undefined);
    return job;
  };
}

/** The name under which the drawing room offers its drawing to the app. */
export const ROOM_FUNCTION = "qnMermaidDraw";

/** What the drawing room answers: the SVG, or the text of Mermaid's error.
 * Plain values, since an error object made in the room's window is not an
 * `Error` of the app's window. */
export type RoomReply = { svg: string } | { error: string };
