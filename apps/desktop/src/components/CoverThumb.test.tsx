import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render } from "@testing-library/react";
import { CoverThumb } from "./CoverThumb";
import type { CoverRendered } from "../lib/types";

const cover = (i: number): CoverRendered => ({ note_id: `n${i}`, html: `<h1>Capa ${i}</h1>`, css: "" }) as CoverRendered;

describe("many covers at once", () => {
  let frames: FrameRequestCallback[] = [];
  beforeEach(() => {
    frames = [];
    vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => frames.push(f));
    // Every look at the clock finds it 5 ms later, so each cover costs 5 ms.
    let now = 0;
    vi.spyOn(performance, "now").mockImplementation(() => (now += 5));
  });
  afterEach(() => {
    // Leave no turn waiting for the next test.
    while (frames.length) frames.shift()?.(0);
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });
  const drawn = (box: HTMLElement) =>
    [...box.querySelectorAll("[data-testid=cover-thumb]")].filter((e) => e.shadowRoot?.querySelector("h1")).length;
  const frame = () => act(() => frames.shift()?.(0));

  it("draws a few in each frame, so the window never waits for all of them", () => {
    const { container } = render(<>{Array.from({ length: 7 }, (_, i) => <CoverThumb key={i} cover={cover(i)} width={38} inTurn />)}</>);
    expect(drawn(container)).toBe(2);
    frame();
    expect(drawn(container)).toBe(4);
    frame();
    frame();
    expect(drawn(container)).toBe(7);
    // The first covers come first, and each is its own.
    expect([...container.querySelectorAll("[data-testid=cover-thumb]")].map((e) => e.shadowRoot?.querySelector("h1")?.textContent)).toEqual(
      Array.from({ length: 7 }, (_, i) => `Capa ${i}`),
    );
  });

  it("draws only the last of a cover that changed while it waited, and none that left", () => {
    const list = (covers: number[]) => covers.map((c, key) => <CoverThumb key={key} cover={cover(c)} width={38} inTurn />);
    const { container, rerender } = render(<>{list([0, 1, 2, 3])}</>);
    rerender(<>{list([0, 1, 9])}</>);
    frame();
    const titles = [...container.querySelectorAll("[data-testid=cover-thumb]")].map((e) => e.shadowRoot?.querySelector("h1")?.textContent);
    expect(titles).toEqual(["Capa 0", "Capa 1", "Capa 9"]);
    frame();
    expect(frames).toHaveLength(0);
  });
});
