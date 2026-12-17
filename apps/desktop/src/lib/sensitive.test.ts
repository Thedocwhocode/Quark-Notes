import { describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { guardedFolderIds, isSensitiveLocked, useSensitiveGate } from "./sensitive";
import { fakeApi } from "../test/app";
import type { Folder } from "./types";

const folder = (id: string, parent_id: string | null, sensitive = false): Folder => ({
  id,
  parent_id,
  name: id,
  sort: 0,
  icon: null,
  color: null,
  sensitive,
});

describe("guardedFolderIds", () => {
  it("covers a marked folder and every folder below it, and nothing beside it", () => {
    const ids = guardedFolderIds([
      folder("top", null, true),
      folder("mid", "top"),
      folder("deep", "mid"),
      folder("side", null),
      folder("under-side", "side"),
    ]);
    expect([...ids].sort()).toEqual(["deep", "mid", "top"]);
  });

  it("counts a folder whose parent is missing, or a loop of parents, only by its own mark", () => {
    const ids = guardedFolderIds([
      folder("orphan", "gone"),
      folder("marked-orphan", "gone", true),
      folder("a", "b"),
      folder("b", "a"),
    ]);
    expect([...ids]).toEqual(["marked-orphan"]);
  });

  it("finds the mark on the right folder in any order of the list", () => {
    const ids = guardedFolderIds([folder("deep", "mid"), folder("mid", "top"), folder("top", null, true)]);
    expect(ids.size).toBe(3);
  });
});

describe("isSensitiveLocked", () => {
  it("knows the closed drawer's refusal from any other error", () => {
    expect(isSensitiveLocked({ code: "sensitive_locked" })).toBe(true);
    expect(isSensitiveLocked({ code: "vault_locked" })).toBe(false);
    expect(isSensitiveLocked(new Error("sensitive_locked"))).toBe(false);
    expect(isSensitiveLocked("sensitive_locked")).toBe(false);
  });
});

describe("useSensitiveGate", () => {
  /** The hook over a fake Rust that says `status` and can close the drawer. */
  function gate(status: Promise<boolean>) {
    let close: () => void = () => {};
    const unsubscribe = vi.fn();
    const api = fakeApi({
      sensitiveStatus: vi.fn(() => status),
      sensitiveUnlock: vi.fn((pw: string) => (pw === "certa" ? Promise.resolve() : Promise.reject({ code: "wrong_password" }))),
      sensitiveLock: vi.fn(() => Promise.resolve()),
      onSensitiveClosed: vi.fn((cb: () => void) => {
        close = cb;
        return Promise.resolve(unsubscribe);
      }),
    });
    // Every value the hook showed, render by render.
    const shown: boolean[] = [];
    const hook = renderHook(() => {
      const g = useSensitiveGate(api);
      shown.push(g.open);
      return g;
    });
    return { api, unsubscribe, shown, close: () => close(), ...hook };
  }

  /**
   * A drawer opened with the password and then locked by hand, with Rust's
   * answer to the lock held back until `finish` lets it through.
   */
  async function lockOnItsWay() {
    const { result, api } = gate(Promise.resolve(false));
    await act(() => result.current.unlock("certa"));
    let closed: () => void = () => {};
    vi.mocked(api.sensitiveLock).mockReturnValueOnce(new Promise<void>((r) => (closed = r)));
    let locking: Promise<void> = Promise.resolve();
    act(() => {
      locking = result.current.lock();
    });
    const finish = () =>
      act(async () => {
        closed();
        await locking;
      });
    return { result, api, finish };
  }

  it("starts as Rust says, and opens only with the right password", async () => {
    const { result } = gate(Promise.resolve(false));
    expect(result.current.open).toBe(false);
    await expect(result.current.unlock("errada")).rejects.toEqual({ code: "wrong_password" });
    expect(result.current.open).toBe(false);
    await act(() => result.current.unlock("certa"));
    expect(result.current.open).toBe(true);
  });

  it("follows an open drawer Rust already had", async () => {
    const { result } = gate(Promise.resolve(true));
    await waitFor(() => expect(result.current.open).toBe(true));
  });

  it("closes on Rust's notice, by hand, and on a refusal", async () => {
    const { result, close, api } = gate(Promise.resolve(false));
    await waitFor(() => expect(api.onSensitiveClosed).toHaveBeenCalled());
    await act(() => result.current.unlock("certa"));
    act(() => close());
    await waitFor(() => expect(result.current.open).toBe(false));

    await act(() => result.current.unlock("certa"));
    await act(() => result.current.lock());
    expect(result.current.open).toBe(false);
    expect(api.sensitiveLock).toHaveBeenCalledTimes(1);

    await act(() => result.current.unlock("certa"));
    act(() => result.current.refused());
    expect(result.current.open).toBe(false);
  });

  it("lets a later fact win over a first answer that comes late", async () => {
    let answer: (open: boolean) => void = () => {};
    const { result } = gate(new Promise<boolean>((r) => (answer = r)));
    await act(() => result.current.unlock("certa"));
    act(() => result.current.refused());
    await act(async () => answer(true));
    expect(result.current.open).toBe(false);
  });

  it("asks Rust before closing on a notice that came late, and a newer fact here wins", async () => {
    const { result, close, api, shown } = gate(Promise.resolve(false));
    await waitFor(() => expect(api.onSensitiveClosed).toHaveBeenCalled());
    await act(() => result.current.unlock("certa"));
    // The drawer ran out and a password typed just after opened it again:
    // the notice of the first close arrives last. The drawer never shows
    // closed meanwhile, so nothing closes with it.
    const before = shown.length;
    let answer: (open: boolean) => void = () => {};
    vi.mocked(api.sensitiveStatus).mockReturnValueOnce(new Promise<boolean>((r) => (answer = r)));
    act(() => close());
    await act(async () => answer(true));
    expect(result.current.open).toBe(true);
    expect(shown.slice(before)).not.toContain(false);

    // Rust cannot say: shown closed, as not knowing is.
    vi.mocked(api.sensitiveStatus).mockReturnValueOnce(Promise.reject(new Error("ipc")));
    act(() => close());
    await waitFor(() => expect(result.current.open).toBe(false));
    await act(() => result.current.unlock("certa"));

    // Closed by hand while the question was on its way: Rust's older
    // answer changes nothing.
    vi.mocked(api.sensitiveStatus).mockReturnValueOnce(new Promise<boolean>((r) => (answer = r)));
    act(() => close());
    await act(() => result.current.lock());
    await act(async () => answer(true));
    expect(result.current.open).toBe(false);
  });

  it("shows the drawer closed only once Rust has closed it", async () => {
    const { result, finish } = await lockOnItsWay();
    // Rust has not answered: what reacts to the close would still find it open.
    expect(result.current.open).toBe(true);
    await finish();
    expect(result.current.open).toBe(false);
  });

  it("after a failed lock shows what Rust says, closed when it cannot say", async () => {
    const { result, api } = gate(Promise.resolve(false));
    await act(() => result.current.unlock("certa"));
    // Rust is still open: the window does not look closed.
    vi.mocked(api.sensitiveLock).mockReturnValueOnce(Promise.reject(new Error("ipc")));
    vi.mocked(api.sensitiveStatus).mockReturnValueOnce(Promise.resolve(true));
    await act(() => expect(result.current.lock()).rejects.toThrow("ipc"));
    expect(result.current.open).toBe(true);
    // Rust closed after all.
    vi.mocked(api.sensitiveLock).mockReturnValueOnce(Promise.reject(new Error("ipc")));
    vi.mocked(api.sensitiveStatus).mockReturnValueOnce(Promise.resolve(false));
    await act(() => expect(result.current.lock()).rejects.toThrow("ipc"));
    expect(result.current.open).toBe(false);
    // Rust cannot say: closed.
    await act(() => result.current.unlock("certa"));
    vi.mocked(api.sensitiveLock).mockReturnValueOnce(Promise.reject(new Error("ipc")));
    vi.mocked(api.sensitiveStatus).mockReturnValueOnce(Promise.reject(new Error("ipc")));
    await act(() => expect(result.current.lock()).rejects.toThrow("ipc"));
    expect(result.current.open).toBe(false);
  });

  it("keeps a password typed while the lock was on its way", async () => {
    const { result, finish } = await lockOnItsWay();
    await act(() => result.current.unlock("certa"));
    await finish();
    expect(result.current.open).toBe(true);
  });

  it("stops listening when the window goes", async () => {
    const { unmount, unsubscribe, api } = gate(Promise.resolve(false));
    await waitFor(() => expect(api.onSensitiveClosed).toHaveBeenCalled());
    await waitFor(() => expect(unsubscribe).not.toHaveBeenCalled());
    unmount();
    expect(unsubscribe).toHaveBeenCalledTimes(1);
  });
});
