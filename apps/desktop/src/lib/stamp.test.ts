import { describe, expect, it } from "vitest";
import { renderHook } from "@testing-library/react";
import { useStamp } from "./stamp";

describe("useStamp", () => {
  it("stays current while what it watches is the same", () => {
    const place = { kind: "all" };
    const { result, rerender } = renderHook(({ a, b }) => useStamp(a, b), {
      initialProps: { a: "n1" as string | null, b: place },
    });
    const still = result.current[0]();
    rerender({ a: "n1", b: place });
    expect(still()).toBe(true);
  });

  it("is stale once a watched value changes, and a new stamp starts over", () => {
    const { result, rerender } = renderHook(({ a }) => useStamp(a), {
      initialProps: { a: "n1" as string | null },
    });
    const still = result.current[0]();
    rerender({ a: "n2" });
    expect(still()).toBe(false);
    const again = result.current[0]();
    rerender({ a: "n2" });
    expect(again()).toBe(true);
  });

  it("is stale at once when a move is announced, before anything is drawn", () => {
    const { result } = renderHook(() => useStamp("n1"));
    const [stamp, moved] = result.current;
    const still = stamp();
    moved();
    expect(still()).toBe(false);
    expect(stamp()()).toBe(true);
  });
});
