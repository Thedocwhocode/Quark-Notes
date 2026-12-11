import { describe, expect, it, vi } from "vitest";
import { render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { NoticesDialog } from "./NoticesDialog";
import { fakeApi } from "../test/app";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";

/** Opens the dialog over the given calls. */
function show(extra: Partial<Api>) {
  const api = fakeApi({ noticesPrefs: vi.fn(() => Promise.resolve({ on: true, private: false })), ...extra });
  render(
    <ApiContext.Provider value={api}>
      <NoticesDialog open onClose={() => undefined} />
    </ApiContext.Provider>,
  );
  return api;
}

/** Flips a Material switch as a click does (see ui.test.tsx). */
function flip(sw: HTMLElement, to: boolean) {
  const root = sw.getRootNode() as ShadowRoot;
  const input = root.querySelector("input") as HTMLInputElement;
  input.checked = to;
  input.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
}

/** The Material element behind a role found in its shadow root. */
function hostOf(el: HTMLElement) {
  return (el.getRootNode() as ShadowRoot).host as HTMLElement & { disabled: boolean };
}

describe("system notices dialog", () => {
  it("keeps each switch at once and hides the text only while notices are on", async () => {
    const noticesSetPrefs = vi.fn(() => Promise.resolve());
    show({ noticesSetPrefs });
    flip(await screen.findByShadowRole("switch", { name: "Esconder o texto da tarefa" }), true);
    await waitFor(() => expect(noticesSetPrefs).toHaveBeenCalledWith({ on: true, private: true }));
    await waitFor(() => expect(hostOf(screen.getByShadowRole("switch", { name: "Mostrar avisos do sistema" })).disabled).toBe(false));
    flip(screen.getByShadowRole("switch", { name: "Mostrar avisos do sistema" }), false);
    await waitFor(() => expect(noticesSetPrefs).toHaveBeenLastCalledWith({ on: false, private: true }));
    await waitFor(() => expect(hostOf(screen.getByShadowRole("switch", { name: "Esconder o texto da tarefa" })).disabled).toBe(true));
  });

  it("waits for one choice to be kept before taking the next", async () => {
    let done: () => void = () => {};
    const noticesSetPrefs = vi
      .fn()
      .mockImplementationOnce(() => new Promise<void>((r) => (done = r)))
      .mockResolvedValue(undefined);
    show({ noticesSetPrefs });
    flip(await screen.findByShadowRole("switch", { name: "Esconder o texto da tarefa" }), true);
    await waitFor(() => expect(hostOf(screen.getByShadowRole("switch", { name: "Mostrar avisos do sistema" })).disabled).toBe(true));
    // A second change while the first is being kept is not sent.
    flip(screen.getByShadowRole("switch", { name: "Mostrar avisos do sistema" }), false);
    expect(noticesSetPrefs).toHaveBeenCalledTimes(1);
    done();
    await waitFor(() => expect(hostOf(screen.getByShadowRole("switch", { name: "Mostrar avisos do sistema" })).disabled).toBe(false));
    // Built on the choice kept: the hidden text stays.
    flip(screen.getByShadowRole("switch", { name: "Mostrar avisos do sistema" }), false);
    await waitFor(() => expect(noticesSetPrefs).toHaveBeenLastCalledWith({ on: false, private: true }));
  });

  it("tries a notice and says when the system refused it", async () => {
    const noticesTest = vi
      .fn()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce({ code: "notice_failed", params: { detail: "negado" } });
    show({ noticesTest });
    (await screen.findByShadowRole("button", { name: "Testar aviso" })).click();
    expect(await screen.findByShadowText(/Aviso enviado/)).toBeTruthy();
    screen.getByShadowRole("button", { name: "Testar aviso" }).click();
    expect(await screen.findByShadowText("O sistema não mostrou o aviso: negado")).toBeTruthy();
    expect(screen.queryByShadowText(/Aviso enviado/)).toBeNull();
  });
});
