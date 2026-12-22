// The drawing room: the script of mermaid-frame.html, a hidden frame the
// app opens the first time it draws a Mermaid diagram (phase 11). The frame
// is one of the app's own pages, with a window of its own whose built-in
// objects are not frozen, so Mermaid can load there (see mermaidDraw.ts).
//
// Analogy: the draftsman works in a small room off the main office, where
// the furniture isn't bolted down. You pass a note through the door; they
// pass back the sketch, or a note saying what didn't make sense.
import mermaid from "mermaid";
import { ROOM_FUNCTION, type RoomReply, drawer } from "./mermaidDraw";

const draw = drawer(() => Promise.resolve(mermaid));

/** Draws `text` and answers with the SVG or the error's text, never a throw. */
async function answer(text: unknown, dark: unknown): Promise<RoomReply> {
  if (typeof text !== "string") return { error: "not a text" };
  try {
    return { svg: await draw(text, dark === true) };
  } catch (e) {
    return { error: e instanceof Error ? e.message : String(e) };
  }
}

// Offered to the app, which reaches it as this frame's window: the frame
// shares the app's origin, so no message passing is needed.
(window as unknown as Record<string, unknown>)[ROOM_FUNCTION] = answer;
