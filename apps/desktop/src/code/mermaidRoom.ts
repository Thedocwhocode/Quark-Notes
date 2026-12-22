// The app's side of the drawing room (mermaidFrame.ts): opens the hidden
// frame on the first drawing, hands it each text and turns its answer back
// into an SVG or an error. A frame that does not open, or a drawing that
// takes too long, closes the room; the next drawing opens a fresh one.
import { ROOM_FUNCTION, type RoomReply } from "./mermaidDraw";

/** The longest the room may take to open (Mermaid loads with it). */
const OPEN_MS = 30_000;

/** The longest one drawing may wait before the room is closed. The frame
 * runs on the app's own thread, so this ends a drawing left waiting (a
 * load or a promise that never settles), not a long stretch of Mermaid's
 * own layout work, which holds the window until it finishes; Mermaid's
 * text and arrow limits keep that stretch short. */
const DRAW_MS = 30_000;

/** Why the room failed, for the message the preview shows. */
export class RoomError extends Error {
  /** "closed": the room did not open; "slow": a drawing took too long. */
  readonly why: "closed" | "slow";
  constructor(why: "closed" | "slow") {
    super(`mermaid room ${why}`);
    this.why = why;
  }
}

type Draw = (text: unknown, dark: unknown) => Promise<RoomReply>;

/** The open room: its frame and, once it loaded, its drawing function. */
let room: { frame: HTMLIFrameElement; ready: Promise<Draw> } | null = null;

/** Takes the room's frame away, so the next drawing opens a fresh one. */
function close(frame: HTMLIFrameElement) {
  if (room?.frame === frame) room = null;
  frame.remove();
}

/** The room's drawing function, opening the room if it isn't open. */
function open(): Promise<Draw> {
  // A frame taken out of the page some other way is a closed room too.
  if (room && !room.frame.isConnected) room = null;
  if (room) return room.ready;
  const frame = document.createElement("iframe");
  // Same origin, so the app can call into it, but no forms, pop-ups or
  // navigation of the app's window from inside it.
  frame.setAttribute("sandbox", "allow-scripts allow-same-origin");
  frame.setAttribute("aria-hidden", "true");
  frame.tabIndex = -1;
  frame.className = "qn-mermaid-room";
  frame.src = `${import.meta.env.BASE_URL}mermaid-frame.html`;
  const ready = new Promise<Draw>((ok, fail) => {
    const timer = setTimeout(() => {
      close(frame);
      fail(new RoomError("closed"));
    }, OPEN_MS);
    // The frame's module script has run by its load event.
    frame.addEventListener("load", () => {
      clearTimeout(timer);
      const draw = (frame.contentWindow as unknown as Record<string, unknown> | null)?.[ROOM_FUNCTION];
      if (typeof draw === "function") ok(draw as Draw);
      else {
        close(frame);
        fail(new RoomError("closed"));
      }
    });
  });
  room = { frame, ready };
  document.body.appendChild(frame);
  return ready;
}

/** Draws `text` in the room as SVG text, in light or dark colors. Throws
 * Mermaid's error when the text is not a diagram it can draw, or a
 * `RoomError` when the room failed. */
export async function drawInRoom(text: string, dark: boolean): Promise<string> {
  const draw = await open();
  const frame = room?.frame;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const slow = new Promise<never>((_, fail) => {
    timer = setTimeout(() => {
      // A drawing stuck in Mermaid would hold up every later one: the room
      // goes, and its work with it.
      if (frame) close(frame);
      fail(new RoomError("slow"));
    }, DRAW_MS);
  });
  try {
    const reply = await Promise.race([draw(text, dark), slow]);
    if ("svg" in reply && typeof reply.svg === "string") return reply.svg;
    throw new Error("error" in reply ? String(reply.error) : "");
  } finally {
    clearTimeout(timer);
  }
}
