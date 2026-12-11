// Checks the ordered view behind the table and the mind map editors: reads
// that come back out of order never show an older note over a newer one,
// and a flush tells its caller when the vault refused a change meanwhile.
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
    expect(await act(() => result.current.flush())).toBe(false);
    act(() => result.current.write(["b"]));
    // True again once the note is read back after the refusal.
    await waitFor(async () => expect(await act(() => result.current.flush())).toBe(true));
  });

  it("refuses an export after a refusal that ended before the flush, until the note is read back", async () => {
    let reread: (v: string) => void = () => undefined;
    const read = vi
      .fn()
      .mockResolvedValueOnce("")
      .mockImplementationOnce(() => new Promise<string>((ok) => (reread = ok)));
    const apply = vi.fn().mockRejectedValueOnce(new Error("no"));
    const result = await mounted(read, apply);
    act(() => result.current.write(["a"]));
    // The refusal lands and its recovery read starts before any flush.
    await waitFor(() => expect(result.current.error).toBe("no"));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    expect(await act(() => result.current.flush())).toBe(false);
    await act(async () => reread(""));
    await waitFor(() => expect(result.current.view).toBe(""));
    expect(await act(() => result.current.flush())).toBe(true);
  });
});
