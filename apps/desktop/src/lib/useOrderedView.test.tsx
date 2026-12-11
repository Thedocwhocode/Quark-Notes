// Checks the ordered view behind the table and the mind map editors: reads
// that come back out of order never show an older note over a newer one,
// and a flush tells its caller when the vault refused a change meanwhile.
import { describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { useOrderedView } from "./useOrderedView";
import type { NoteSummary } from "./types";

const summary = { id: "x", title: "", kind: "table" } as NoteSummary;
const applyOp = (v: string, op: string) => v + op;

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
    const onSummary = vi.fn();
    const { result } = renderHook(() =>
      useOrderedView({ noteId: "x", read, apply, applyOp, onSummary, remoteVersion: 0 }),
    );
    await waitFor(() => expect(result.current.view).toBe(""));
    act(() => result.current.write(["a"]));
    expect(await act(() => result.current.flush())).toBe(false);
    act(() => result.current.write(["b"]));
    expect(await act(() => result.current.flush())).toBe(true);
  });
});
