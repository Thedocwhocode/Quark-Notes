// Checks that the text queue signs in at the note's save logbook: every
// push moves the note's version on, the note counts as busy while text is
// on its way, and a read that waits for the note waits for that text too.
// Then checks the read of another device's change: a read that a save
// overtook is thrown away and tried again, and a failed read reports its
// error, then says so once a later read works.
import { describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { MutableRefObject } from "react";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { NoteTextQueue, textQueue, useRemoteText, type StoredText } from "./syncedText";
import type { EditQueue } from "./edits";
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

  it("marks a refused save in the logbook, kept after the editor closes", async () => {
    const onFail = vi.fn();
    const q = textQueue("n1", () => Promise.reject(new Error("refused")), { current: "b" }, vi.fn(), onFail);
    q.push([{ from: 0, to: 0, insert: "a" }]);
    q.release();
    await noteSaves.settle("n1");
    await waitFor(() => expect(onFail).toHaveBeenCalled());
    expect(noteSaves.refused("n1")).toBe(true);
    // Only the person clears it.
    noteSaves.discard("n1");
    expect(noteSaves.refused("n1")).toBe(false);
  });
});

/** An editor showing `doc`, an idle edit queue and the edit base `base`. */
function editorRefs(doc: string, base: string) {
  const view = { current: new EditorView({ state: EditorState.create({ doc }) }) } as MutableRefObject<EditorView | null>;
  const queue = { current: { idle: true } as EditQueue } as MutableRefObject<EditQueue | null>;
  return { view, queue, base: { current: base } };
}

describe("reading another device's change", () => {
  it("throws away a read that a save overtook, and reads again", async () => {
    const refs = editorRefs("a", "v1");
    const answers: ((t: StoredText) => void)[] = [];
    const read = vi.fn(() => new Promise<StoredText>((resolve) => answers.push(resolve)));
    renderHook(() => useRemoteText(1, read, refs.view, refs.queue, refs.base, vi.fn(), "n1"));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    // A save is stored while the read is on its way: the base moves on, and
    // the read, made before it, comes back with the same text.
    refs.base.current = "v2";
    await act(async () => answers[0]({ body: "a", version: "v1" }));
    expect(refs.base.current).toBe("v2");
    // The next read, after the save, is the one used.
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2), { timeout: 3000 });
    await act(async () => answers[1]({ body: "ab", version: "v3" }));
    expect(refs.base.current).toBe("v3");
    expect(refs.view.current!.state.doc.toString()).toBe("ab");
  });

  it("reports a failed read, and says so once reading again works", async () => {
    const refs = editorRefs("a", "v1");
    let fails = true;
    const read = vi.fn(() => (fails ? Promise.reject(new Error("sem disco")) : Promise.resolve({ body: "b", version: "v2" })));
    const onError = vi.fn();
    const onRead = vi.fn();
    const { result } = renderHook(() => useRemoteText(1, read, refs.view, refs.queue, refs.base, onError, "n1", onRead));
    await waitFor(() => expect(result.current.behind).toBe(true));
    expect(onError).toHaveBeenCalledTimes(1);
    expect(onRead).not.toHaveBeenCalled();
    fails = false;
    act(() => result.current.retry());
    await waitFor(() => expect(result.current.behind).toBe(false));
    expect(onRead).toHaveBeenCalledTimes(1);
    expect(refs.view.current!.state.doc.toString()).toBe("b");
  });
});
