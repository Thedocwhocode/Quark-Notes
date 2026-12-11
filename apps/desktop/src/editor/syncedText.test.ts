// Checks that the text queue signs in at the note's save logbook: every
// push moves the note's version on, the note counts as busy while text is
// on its way, and a read that waits for the note waits for that text too.
import { describe, expect, it } from "vitest";
import { NoteTextQueue } from "./syncedText";
import { noteSaves } from "../lib/noteSaves";

describe("text queue in the save logbook", () => {
  it("counts as a writer of the note until its text is stored", async () => {
    let land: () => void = () => {};
    const q = new NoteTextQueue(
      "n1",
      () => new Promise<void>((resolve) => (land = resolve)),
      () => {},
    );
    expect(noteSaves.version("n1")).toBe(0);
    q.push([{ from: 0, to: 0, insert: "a" }]);
    expect(noteSaves.version("n1")).toBe(1);
    expect(noteSaves.busy("n1")).toBe(true);
    let settled = false;
    const waiting = noteSaves.settle("n1").then(() => (settled = true));
    await Promise.resolve();
    expect(settled).toBe(false);
    land();
    await waiting;
    expect(settled).toBe(true);
    expect(noteSaves.busy("n1")).toBe(false);
    // An empty push changes nothing.
    q.push([]);
    expect(noteSaves.version("n1")).toBe(1);
    q.release();
  });
});
