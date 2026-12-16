import { afterEach, describe, expect, it, vi } from "vitest";
import { renderHook } from "@testing-library/react";
import { useIdleLock, TOUCH_EVERY_MS } from "./idle";
import { vaultLocks } from "./session";
import { fakeApi } from "../test/app";

/** The hook over a fake Rust: the touches it got and a way to close the vault. */
function follow() {
  let closeVault: () => void = () => {};
  const unsubscribe = vi.fn();
  const vaultTouch = vi.fn(() => Promise.resolve());
  const onVaultClosed = vi.fn((cb: () => void) => {
    closeVault = cb;
    return Promise.resolve(unsubscribe);
  });
  const onClosed = vi.fn();
  const api = fakeApi({ vaultTouch, onVaultClosed });
  const hook = renderHook(() => useIdleLock(api, onClosed));
  return { vaultTouch, onClosed, unsubscribe, close: () => closeVault(), ...hook };
}

afterEach(() => {
  vi.useRealTimers();
});

describe("closing the vault when unused", () => {
  it("tells Rust of the person's activity at most every few seconds", () => {
    vi.useFakeTimers();
    const { vaultTouch, unmount } = follow();
    window.dispatchEvent(new KeyboardEvent("keydown"));
    window.dispatchEvent(new Event("pointermove"));
    window.dispatchEvent(new Event("wheel"));
    expect(vaultTouch).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(TOUCH_EVERY_MS - 1);
    window.dispatchEvent(new Event("pointerdown"));
    expect(vaultTouch).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(1);
    window.dispatchEvent(new Event("pointerdown"));
    expect(vaultTouch).toHaveBeenCalledTimes(2);
    unmount();
    vi.advanceTimersByTime(TOUCH_EVERY_MS);
    window.dispatchEvent(new KeyboardEvent("keydown"));
    expect(vaultTouch).toHaveBeenCalledTimes(2);
  });

  it("follows Rust to the unlock screen and drops work started before", async () => {
    const { onClosed, close, unsubscribe, unmount } = follow();
    await vi.waitFor(() => expect(onClosed).not.toHaveBeenCalled());
    await Promise.resolve();
    const before = vaultLocks.now();
    close();
    expect(onClosed).toHaveBeenCalledTimes(1);
    expect(vaultLocks.now()).toBe(before + 1);
    unmount();
    expect(unsubscribe).toHaveBeenCalled();
  });

  it("a failed report does not break the window", async () => {
    const vaultTouch = vi.fn(() => Promise.reject(new Error("closed")));
    const api = fakeApi({ vaultTouch, onVaultClosed: vi.fn(() => Promise.reject(new Error("no events"))) });
    const { unmount } = renderHook(() => useIdleLock(api, () => undefined));
    window.dispatchEvent(new KeyboardEvent("keydown"));
    await Promise.resolve();
    expect(vaultTouch).toHaveBeenCalledTimes(1);
    unmount();
  });
});
