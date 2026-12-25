import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { App } from "../App";
import { fakeApi } from "../test/app";
import { OPENING_MS, resetOpening } from "./BrandScene";

const locked = () => render(<App api={fakeApi({ vaultStatus: () => Promise.resolve("locked") })} />);
const opening = () => document.querySelector(".qn-opening");
const password = () => screen.findByShadowLabelText("Senha", { selector: "input" });

describe("the opening", () => {
  beforeEach(resetOpening);
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("plays once, with the form ready behind it", async () => {
    const first = locked();
    expect(await password()).toBeTruthy();
    expect(opening()).not.toBeNull();
    expect(document.querySelectorAll(".qn-brand-subject")).toHaveLength(6);
    first.unmount();
    locked();
    await password();
    expect(opening()).toBeNull();
  });

  it("ends on its own", async () => {
    vi.useFakeTimers();
    locked();
    await act(() => vi.advanceTimersByTimeAsync(0));
    await act(() => vi.advanceTimersByTimeAsync(OPENING_MS - 100));
    expect(opening()).not.toBeNull();
    await act(() => vi.advanceTimersByTimeAsync(200));
    expect(opening()).toBeNull();
  });

  it("gives way to the first key or click", async () => {
    for (const hurry of [() => fireEvent.keyDown(window, { key: "a" }), () => fireEvent.pointerDown(window)]) {
      resetOpening();
      const view = locked();
      await password();
      expect(opening()).not.toBeNull();
      hurry();
      expect(opening()).toBeNull();
      view.unmount();
    }
  });

  it("keeps the cursor in the password field on a click over the picture", async () => {
    locked();
    await password();
    // The browser moves the focus on a mousedown nobody cancels.
    expect(fireEvent.mouseDown(document.querySelector(".qn-brand-scene")!)).toBe(false);
  });

  it("does not play for who asks the system for less motion", async () => {
    const real = window.matchMedia;
    vi.spyOn(window, "matchMedia").mockImplementation((q) => ({ ...real(q), matches: q.includes("reduced-motion") }));
    locked();
    await password();
    expect(opening()).toBeNull();
  });
});
