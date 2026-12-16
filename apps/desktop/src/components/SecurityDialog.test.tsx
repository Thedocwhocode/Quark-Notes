import { describe, expect, it, vi } from "vitest";
import { render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { SecurityDialog } from "./SecurityDialog";
import { fakeApi } from "../test/app";
import { pickSelect } from "../test/select";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";

/** Opens the dialog over the given calls, with the wait kept as `minutes`. */
function show(minutes: number, extra: Partial<Api> = {}) {
  const api = fakeApi({ vaultIdleMinutes: vi.fn(() => Promise.resolve(minutes)), ...extra });
  const view = render(
    <ApiContext.Provider value={api}>
      <SecurityDialog open onClose={() => undefined} />
    </ApiContext.Provider>,
  );
  return { api, container: view.container };
}

/** The value the select shows. */
function shown(container: Element) {
  const el = (document.querySelector("md-outlined-select") ?? container.querySelector("md-outlined-select")) as (HTMLElement & { value: string }) | null;
  return el?.value;
}

describe("security dialog", () => {
  it("shows the wait kept and keeps a new one", async () => {
    const vaultSetIdleMinutes = vi.fn(() => Promise.resolve());
    const { container } = show(15, { vaultSetIdleMinutes });
    await screen.findByText(/Conta como uso digitar/);
    await waitFor(() => expect(shown(container)).toBe("15"));
    await pickSelect(document.body, "5");
    await waitFor(() => expect(vaultSetIdleMinutes).toHaveBeenCalledWith(5));
    await waitFor(() => expect(shown(container)).toBe("5"));
    expect(screen.queryByText(/lê as suas notas/)).toBeNull();
  });

  it("warns when the vault never closes by itself", async () => {
    show(0);
    expect(await screen.findByText(/lê as suas notas/)).toBeTruthy();
  });

  it("keeps the old wait shown when the vault refuses the new one", async () => {
    const vaultSetIdleMinutes = vi.fn(() => Promise.reject({ code: "vault_locked" }));
    const { container } = show(30, { vaultSetIdleMinutes });
    await waitFor(() => expect(shown(container)).toBe("30"));
    await pickSelect(document.body, "60");
    await waitFor(() => expect(vaultSetIdleMinutes).toHaveBeenCalledWith(60));
    expect(await screen.findByText("O cofre está trancado.")).toBeTruthy();
    expect(shown(container)).toBe("30");
  });
});
