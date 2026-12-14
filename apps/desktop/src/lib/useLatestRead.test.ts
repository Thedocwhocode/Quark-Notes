import { describe, expect, it, vi } from "vitest";
import { renderHook } from "@testing-library/react";
import { useLatestRead } from "./useLatestRead";

/** A promise and the hands that settle it. */
function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((a, b) => {
    resolve = a;
    reject = b;
  });
  return { promise, resolve, reject };
}

describe("newest reading only", () => {
  it("drops an older answer that arrives after a newer reading started", async () => {
    const { result } = renderHook(() => useLatestRead());
    const done = vi.fn();
    const failed = vi.fn();
    const old = deferred<string>();
    const fresh = deferred<string>();
    const first = result.current(old.promise, done, failed);
    const second = result.current(fresh.promise, done, failed);
    fresh.resolve("nova");
    old.resolve("velha");
    await Promise.all([first, second]);
    expect(done.mock.calls).toEqual([["nova"]]);
    expect(failed).not.toHaveBeenCalled();
  });

  it("hands the newest error over as text, and drops an older one", async () => {
    const { result } = renderHook(() => useLatestRead());
    const failed = vi.fn();
    const old = deferred<string>();
    const fresh = deferred<string>();
    const first = result.current(old.promise, vi.fn(), failed);
    const second = result.current(fresh.promise, vi.fn(), failed);
    old.reject(new Error("velho"));
    fresh.reject(new Error("cofre trancado"));
    await Promise.all([first, second]);
    expect(failed).toHaveBeenCalledTimes(1);
    expect(failed.mock.calls[0][0]).toMatch(/cofre trancado/);
  });

  it("keeps the same function between renders", () => {
    const { result, rerender } = renderHook(() => useLatestRead());
    const before = result.current;
    rerender();
    expect(result.current).toBe(before);
  });
});
