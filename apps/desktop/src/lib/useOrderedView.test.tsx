// Checks the ordered view behind the table and the mind map editors: reads
// that come back out of order never show an older note over a newer one,
// and a flush tells its caller when the vault refused a change that no
// later stored change has followed.
import { describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { useOrderedView } from "./useOrderedView";
import type { NoteSummary } from "./types";

const summary = { id: "x", title: "", kind: "table" } as NoteSummary;
const applyOp = (v: string, op: string) => v + op;

/** The hook over note "x" with these `read` and `apply`, once its first
 * read (an empty note) is shown. */
async function mounted(read: (id: string) => Promise<string>, apply: (id: string, ops: string[]) => Promise<NoteSummary>) {
  // Made once, outside the render: a new function each render would start
  // a new writer and a new read every time.
  const onSummary = vi.fn();
  const { result } = renderHook(() => useOrderedView({ noteId: "x", read, apply, applyOp, onSummary, remoteVersion: 0 }));
  await waitFor(() => expect(result.current.view).toBe(""));
  return result;
}

type Mounted = Awaited<ReturnType<typeof mounted>>;

/** What a flush answers now: whether an export may go out. */
const flushed = (result: Mounted) => act(() => result.current.flush());

/** Makes one more change and checks that, once it is stored, exports go
 * out again. */
async function storedAgain(result: Mounted, op: string) {
  act(() => result.current.write([op]));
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

  it("says when a change was refused while a flush waited", async () => {
    const read = vi.fn(() => Promise.resolve(""));
    const apply = vi.fn().mockRejectedValueOnce(new Error("no")).mockResolvedValue(summary);
    const result = await mounted(read, apply);
    act(() => result.current.write(["a"]));
    expect(await flushed(result)).toBe(false);
    // True again once a change made after the refusal is stored.
    await storedAgain(result, "b");
  });

  it("refuses an export after a refusal whose recovery read landed before the flush, until a later change is stored", async () => {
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
    // The person's next change is stored: exports go out again.
    await storedAgain(result, "b");
  });

  it("keeps the refusal when only changes queued behind the refused one are stored", async () => {
    let refuse: (e: Error) => void = () => undefined;
    const read = vi.fn(() => Promise.resolve(""));
    const apply = vi
      .fn()
      .mockImplementationOnce(() => new Promise<NoteSummary>((_ok, no) => (refuse = no)))
      .mockResolvedValue(summary);
    const result = await mounted(read, apply);
    act(() => result.current.write(["a"]));
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(1));
    // Made on top of "a" while its save runs, and stored after "a" is refused.
    act(() => result.current.write(["b"]));
    await act(async () => refuse(new Error("no")));
    expect(await flushed(result)).toBe(false);
    expect(apply).toHaveBeenCalledTimes(2);
    await storedAgain(result, "c");
  });
});
