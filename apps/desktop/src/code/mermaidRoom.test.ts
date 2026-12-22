// Checks the app's side of the Mermaid drawing room: it opens one hidden,
// sandboxed frame of the app's own page, hands it the text and gives back
// the SVG or Mermaid's error; a frame with nothing to draw with, or a
// drawing that hangs, closes the room, and the next drawing opens a new one.
import { afterEach, describe, expect, it, vi } from "vitest";
import { ROOM_FUNCTION, type RoomReply } from "./mermaidDraw";
import { RoomError, drawInRoom } from "./mermaidRoom";

/** The room's frames now in the page. */
const frames = () => Array.from(document.querySelectorAll<HTMLIFrameElement>("iframe.qn-mermaid-room"));

/** Lets the newest frame finish loading with `draw` as its drawing (none
 * when `draw` is null), as mermaidFrame.ts offers it. */
async function load(draw: ((text: unknown, dark: unknown) => Promise<RoomReply>) | null) {
  await vi.waitFor(() => expect(frames().length).toBeGreaterThan(0));
  const frame = frames().at(-1)!;
  const win = frame.contentWindow as unknown as Record<string, unknown>;
  if (draw) win[ROOM_FUNCTION] = draw;
  else delete win[ROOM_FUNCTION];
  frame.dispatchEvent(new Event("load"));
  return frame;
}

afterEach(() => {
  vi.useRealTimers();
  for (const f of frames()) f.remove();
});

describe("the Mermaid drawing room", () => {
  it("opens one sandboxed frame of the app's own page and draws in it", async () => {
    const draw = vi.fn(async (text: unknown, dark: unknown) => ({ svg: `<svg>${String(text)} ${String(dark)}</svg>` }));
    const first = drawInRoom("graph TD; A", true);
    const frame = await load(draw);
    expect(await first).toBe("<svg>graph TD; A true</svg>");
    expect(frame.getAttribute("sandbox")).toBe("allow-scripts allow-same-origin");
    expect(frame.getAttribute("src")).toMatch(/mermaid-frame\.html$/);
    expect(frame.getAttribute("aria-hidden")).toBe("true");
    // The same room draws the next one.
    expect(await drawInRoom("graph TD; B", false)).toBe("<svg>graph TD; B false</svg>");
    expect(frames()).toHaveLength(1);
  });

  it("gives back Mermaid's error as the app's own error", async () => {
    const pending = drawInRoom("graph TD; erro", false);
    await load(async () => ({ error: "Parse error on line 1" }));
    await expect(pending).rejects.toThrow("Parse error on line 1");
    await expect(pending).rejects.toBeInstanceOf(Error);
  });

  it("closes a room that loaded with nothing to draw with, and opens a new one next time", async () => {
    const pending = drawInRoom("graph TD; A", false);
    await load(null);
    await expect(pending).rejects.toEqual(new RoomError("closed"));
    expect(frames()).toHaveLength(0);
    const next = drawInRoom("graph TD; B", false);
    await load(async () => ({ svg: "<svg>B</svg>" }));
    expect(await next).toBe("<svg>B</svg>");
  });

  it("closes the room when a drawing hangs, so later ones aren't held up", async () => {
    vi.useFakeTimers();
    const pending = drawInRoom("graph TD; A", false);
    const settled = pending.catch((e: unknown) => e);
    await load(() => new Promise<RoomReply>(() => undefined));
    await vi.advanceTimersByTimeAsync(30_000);
    expect(await settled).toEqual(new RoomError("slow"));
    expect(frames()).toHaveLength(0);
  });

  it("closes a room that never loads", async () => {
    vi.useFakeTimers();
    const settled = drawInRoom("graph TD; A", false).catch((e: unknown) => e);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(await settled).toEqual(new RoomError("closed"));
    expect(frames()).toHaveLength(0);
  });
});
