import { afterEach, describe, expect, it, vi } from "vitest";
import { renderHook } from "@testing-library/react";
import { useIdleLock, RETRY_MS, TOUCH_EVERY_MS } from "./idle";
import { vaultLocks } from "./session";
import { fakeApi } from "../test/app";
import type { Api } from "./api";
import type { VaultStatus } from "./types";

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
  const vaultStatus = vi.fn(() => Promise.resolve<VaultStatus>("unlocked"));
  const api = fakeApi({ vaultTouch, onVaultClosed, vaultStatus });
  const hook = renderHook(() => useIdleLock(api, onClosed));
  return { vaultTouch, onClosed, unsubscribe, close: () => closeVault(), ...hook };
}

/** Rust's answers to "is the vault still open?", in turn; the last repeats. */
function answers(...list: VaultStatus[]) {
  return vi.fn<Api["vaultStatus"]>(() =>
    Promise.resolve(list.length > 1 ? (list.shift() as VaultStatus) : list[0]),
  );
}

/** A listener for the close that fails the first time and works after,
 * handing the window's callback to `got`. */
function deafOnce(got: (cb: () => void) => () => void = () => () => {}) {
  return vi
    .fn<Api["onVaultClosed"]>()
    .mockImplementationOnce(() => Promise.reject(new Error("no events")))
    .mockImplementation((cb) => Promise.resolve(got(cb)));
}

/** The hook on fake timers, over these answers from Rust. */
function hear(vaultStatus: Api["vaultStatus"], onVaultClosed: Api["onVaultClosed"]) {
  vi.useFakeTimers();
  const onClosed = vi.fn();
  const api = fakeApi({ vaultTouch: vi.fn(() => Promise.resolve()), vaultStatus, onVaultClosed });
  return { onClosed, ...renderHook(() => useIdleLock(api, onClosed)) };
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

  it("asks Rust whether the vault is open while it cannot listen, and follows the close once", async () => {
    const vaultStatus = answers("unlocked", "locked");
    const onVaultClosed = vi.fn(() => Promise.reject(new Error("no events")));
    const before = vaultLocks.now();
    const { onClosed, unmount } = hear(vaultStatus, onVaultClosed);
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    // Still open: nothing followed, and listening was tried again.
    expect(vaultStatus).toHaveBeenCalledTimes(1);
    expect(onVaultClosed).toHaveBeenCalledTimes(2);
    expect(onClosed).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(onClosed).toHaveBeenCalledTimes(1);
    expect(vaultLocks.now()).toBe(before + 1);
    // Once followed, the asking stops.
    await vi.advanceTimersByTimeAsync(RETRY_MS * 3);
    expect(vaultStatus).toHaveBeenCalledTimes(2);
    expect(onClosed).toHaveBeenCalledTimes(1);
    unmount();
  });

  it("takes a vault whose 24 words are still to be checked for open", async () => {
    const vaultStatus = answers("words_unchecked");
    const { onClosed, unmount } = hear(vaultStatus, vi.fn(() => Promise.resolve(() => undefined)));
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(vaultStatus).toHaveBeenCalledTimes(1);
    expect(onClosed).not.toHaveBeenCalled();
    unmount();
  });

  it("stops asking once Rust says the vault is open after listening began", async () => {
    const unsubscribe = vi.fn();
    let closeVault: () => void = () => {};
    const onVaultClosed = deafOnce((cb) => {
      closeVault = cb;
      return unsubscribe;
    });
    const vaultStatus = answers("unlocked");
    const { onClosed, unmount } = hear(vaultStatus, onVaultClosed);
    // Listening comes back here, but this answer was asked before it did.
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(onVaultClosed).toHaveBeenCalledTimes(2);
    expect(vaultStatus).toHaveBeenCalledTimes(1);
    // The first answer read while listening ends the asking.
    await vi.advanceTimersByTimeAsync(RETRY_MS * 4);
    expect(vaultStatus).toHaveBeenCalledTimes(2);
    expect(onVaultClosed).toHaveBeenCalledTimes(2);
    closeVault();
    expect(onClosed).toHaveBeenCalledTimes(1);
    unmount();
    expect(unsubscribe).toHaveBeenCalledTimes(1);
  });

  it("a close whose notice came before listening began is still followed", async () => {
    // Open when first asked; closed by the time listening is back, its notice lost.
    const { onClosed, unmount } = hear(answers("unlocked", "locked"), deafOnce());
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(onClosed).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(onClosed).toHaveBeenCalledTimes(1);
    unmount();
  });

  it("a vault closed before the first listener was in place is followed at once", async () => {
    const { onClosed, unmount } = hear(answers("locked"), vi.fn(() => Promise.resolve(() => {})));
    await vi.advanceTimersByTimeAsync(0);
    expect(onClosed).toHaveBeenCalledTimes(1);
    unmount();
  });

  it("keeps asking when the answer after listening began fails", async () => {
    const vaultStatus = vi
      .fn<Api["vaultStatus"]>()
      .mockImplementationOnce(() => Promise.reject(new Error("busy")))
      .mockImplementation(() => Promise.resolve("unlocked"));
    const onVaultClosed = vi.fn(() => Promise.resolve(() => {}));
    const { unmount } = hear(vaultStatus, onVaultClosed);
    await vi.advanceTimersByTimeAsync(0);
    expect(vaultStatus).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(RETRY_MS * 4);
    expect(vaultStatus).toHaveBeenCalledTimes(2);
    expect(onVaultClosed).toHaveBeenCalledTimes(1);
    unmount();
  });

  it("leaving before listening works asks nothing more", async () => {
    const vaultStatus = answers("locked");
    const { onClosed, unmount } = hear(vaultStatus, vi.fn(() => Promise.reject(new Error("no events"))));
    await vi.advanceTimersByTimeAsync(0);
    unmount();
    await vi.advanceTimersByTimeAsync(RETRY_MS * 3);
    expect(vaultStatus).not.toHaveBeenCalled();
    expect(onClosed).not.toHaveBeenCalled();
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
