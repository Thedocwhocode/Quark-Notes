// Checks the ordered view behind the table and the mind map editors: reads
// that come back out of order never show an older note over a newer one,
// and a flush tells its caller when the vault refused a change the person
// has not discarded, even after the editor was closed and opened again.
import { describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { useOrderedView } from "./useOrderedView";
import type { NoteSummary } from "./types";

const summary = { id: "x", title: "", kind: "table" } as NoteSummary;
const applyOp = (v: string, op: string) => v + op;

/** The hook over note "x" with these `read` and `apply`, once its first
 * read (`first`, an empty note unless given) is shown. */
async function opened(read: (id: string) => Promise<string>, apply: (id: string, ops: string[]) => Promise<NoteSummary>, first = "") {
  // Made once, outside the render: a new function each render would start
  // a new writer and a new read every time.
  const onSummary = vi.fn();
  const hook = renderHook(() => useOrderedView({ noteId: "x", read, apply, applyOp, onSummary, remoteVersion: 0 }));
  await waitFor(() => expect(hook.result.current.view).toBe(first));
  return hook;
}

/** Just the hook's live result, for tests that keep the editor open. */
const mounted = async (...args: Parameters<typeof opened>) => (await opened(...args)).result;

type Mounted = Awaited<ReturnType<typeof mounted>>;

/** What a flush answers now: whether an export may go out. */
const flushed = (result: Mounted) => act(() => result.current.flush());

/** The person discards the refused change: the note is read again and
 * exports go out again. */
async function discarded(result: Mounted) {
  await act(() => result.current.discard());
  expect(result.current.refused).toBe(false);
  expect(await flushed(result)).toBe(true);
}

describe("useOrderedView", () => {
  it("keeps the newest read when an older one comes back last", async () => {
    let first: (v: string) => void = () => {};
    const read = vi
      .fn<(id: string) => Promise<string>>()
      .mockImplementationOnce(() => new Promise((r) => (first = r)))
      .mockImplementation(() => Promise.resolve("new"));
    const apply = vi.fn(() => Promise.resolve(summary));
    const onSummary = vi.fn();
    const { result, rerender } = renderHook(
      ({ remote }) => useOrderedView({ noteId: "x", read, apply, applyOp, onSummary, remoteVersion: remote }),
      { initialProps: { remote: 0 } },
    );
    rerender({ remote: 1 });
    await waitFor(() => expect(result.current.view).toBe("new"));
    await act(async () => first("old"));
    expect(result.current.view).toBe("new");
  });

  it("takes a failed read's error off once a retry reads the note, but not a save's error", async () => {
    const read = vi
      .fn<(id: string) => Promise<string>>()
      .mockResolvedValueOnce("")
      .mockRejectedValueOnce(new Error("The vault is locked."))
      .mockResolvedValue("b");
    const apply = vi.fn().mockRejectedValueOnce(new Error("no")).mockResolvedValue(summary);
    const result = await mounted(read, apply);
    await act(() => result.current.reload());
    expect(result.current.error).toBe("The vault is locked.");
    expect(result.current.stale).toBe(true);
    // The retry reads the note: the stale notice and its error both go.
    await act(() => result.current.reload());
    expect(result.current.stale).toBe(false);
    expect(result.current.error).toBeNull();
    // A refused save's error stays through the read that follows it.
    act(() => result.current.write(["a"]));
    await waitFor(() => expect(result.current.error).toBe("no"));
    await act(() => result.current.reload());
    expect(result.current.error).toBe("no");
  });

  it("says when a change was refused while a flush waited, until it is discarded", async () => {
    const read = vi.fn(() => Promise.resolve(""));
    const apply = vi.fn().mockRejectedValueOnce(new Error("no")).mockResolvedValue(summary);
    const result = await mounted(read, apply);
    act(() => result.current.write(["a"]));
    expect(await flushed(result)).toBe(false);
    expect(result.current.refused).toBe(true);
    await discarded(result);
  });

  it("keeps a refusal through the recovery read and later stored changes, until it is discarded", async () => {
    let reread: (v: string) => void = () => undefined;
    const read = vi
      .fn()
      .mockResolvedValueOnce("")
      .mockImplementationOnce(() => new Promise<string>((ok) => (reread = ok)))
      .mockResolvedValue("b");
    const apply = vi.fn().mockRejectedValueOnce(new Error("no")).mockResolvedValue(summary);
    const result = await mounted(read, apply);
    act(() => result.current.write(["a"]));
    await waitFor(() => expect(result.current.error).toBe("no"));
    // The recovery read is still out: no export.
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    expect(await flushed(result)).toBe(false);
    // It lands, putting the vault's note back, before the next flush starts:
    // the refused change is still missing, so still no export.
    await act(async () => reread(""));
    await waitFor(() => expect(result.current.view).toBe(""));
    expect(await flushed(result)).toBe(false);
    // An unrelated change is stored: the refused one is still missing.
    act(() => result.current.write(["b"]));
    expect(await flushed(result)).toBe(false);
    expect(apply).toHaveBeenCalledTimes(2);
    await discarded(result);
  });

  it("keeps a refusal when the editor is closed and opened again, after the closed editor's save", async () => {
    let refuse: (e: Error) => void = () => undefined;
    const read = vi.fn(() => Promise.resolve(""));
    const apply = vi
      .fn()
      .mockImplementationOnce(() => new Promise<NoteSummary>((_, no) => (refuse = no)))
      .mockResolvedValue(summary);
    const first = await opened(read, apply);
    act(() => first.result.current.write(["a"]));
    // The person picks another note while the save is out, then comes back.
    first.unmount();
    const onSummary = vi.fn();
    const { result: again } = renderHook(() => useOrderedView({ noteId: "x", read, apply, applyOp, onSummary, remoteVersion: 0 }));
    expect(again.current.refused).toBe(false);
    // Neither its first read nor an export starts before the closed
    // editor's save ends, and the vault refuses that save.
    const answer = act(() => again.current.flush());
    await new Promise((r) => setTimeout(r, 20));
    expect(read).toHaveBeenCalledTimes(1);
    await act(async () => refuse(new Error("no")));
    expect(await answer).toBe(false);
    expect(again.current.refused).toBe(true);
    await waitFor(() => expect(again.current.view).toBe(""));
    // Closed and opened once more: the refusal is still there.
    const third = await mounted(read, apply);
    expect(third.current.refused).toBe(true);
    expect(await flushed(third)).toBe(false);
    await discarded(third);
  });

  it("shows the vault's note again before a discard ends, and keeps the refusal while that read fails", async () => {
    const read = vi
      .fn()
      .mockResolvedValueOnce("v")
      .mockRejectedValueOnce(new Error("offline"))
      .mockRejectedValueOnce(new Error("offline"))
      .mockResolvedValue("v");
    const apply = vi.fn().mockRejectedValueOnce(new Error("no")).mockResolvedValue(summary);
    const result = await mounted(read, apply, "v");
    act(() => result.current.write(["a"]));
    // The refusal's recovery read fails too: the refused change stays on screen.
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(result.current.error).toBe("offline"));
    expect(result.current.view).toBe("va");
    // Discarding reads again; that read fails, so the refusal stays.
    await act(() => result.current.discard());
    expect(read).toHaveBeenCalledTimes(3);
    expect(result.current.refused).toBe(true);
    expect(result.current.view).toBe("va");
    expect(await flushed(result)).toBe(false);
    // The next try reads the vault's note, which replaces the refused change.
    await discarded(result);
    expect(result.current.view).toBe("v");
  });
});
