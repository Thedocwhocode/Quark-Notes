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

describe("system notices dialog", () => {
  it("keeps each switch at once and hides the text only while notices are on", async () => {
    const noticesSetPrefs = vi.fn(() => Promise.resolve());
    show({ noticesSetPrefs });
    flip(await screen.findByShadowRole("switch", { name: "Esconder o texto da tarefa" }), true);
    await waitFor(() => expect(noticesSetPrefs).toHaveBeenCalledWith({ on: true, private: true }));
    flip(screen.getByShadowRole("switch", { name: "Mostrar avisos do sistema" }), false);
    await waitFor(() => expect(noticesSetPrefs).toHaveBeenLastCalledWith({ on: false, private: true }));
    await waitFor(() => {
      const host = (screen.getByShadowRole("switch", { name: "Esconder o texto da tarefa" }).getRootNode() as ShadowRoot).host as HTMLElement & { disabled: boolean };
      expect(host.disabled).toBe(true);
    });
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
