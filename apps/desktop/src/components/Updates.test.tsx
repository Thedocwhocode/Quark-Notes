import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { SecurityDialog } from "./SecurityDialog";
import { UpdateCard, useUpdates } from "./Updates";
import { fakeApi } from "../test/app";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { UpdateView } from "../lib/types";

const none: UpdateView = { current: "0.11.0", ready: true, auto: true, found: null, downloaded: false };
const found: UpdateView = { ...none, found: "0.12.0" };
const here: UpdateView = { ...found, downloaded: true };

/** The card and the "Segurança" dialog over one state, as the workspace has them. */
function Both({ api, dialog }: { api: Api; dialog: boolean }) {
  const updates = useUpdates(api);
  return (
    <>
      <UpdateCard updates={updates} />
      <SecurityDialog open={dialog} onClose={() => undefined} updates={updates} />
    </>
  );
}

/** Shows them over the given calls. */
function show(calls: Partial<Api>, dialog = false) {
  const api = fakeApi({ vaultIdleMinutes: () => Promise.resolve(15), ...calls });
  render(
    <ApiContext.Provider value={api}>
      <Both api={api} dialog={dialog} />
    </ApiContext.Provider>,
  );
}

const button = (name: string) => screen.findByShadowRole("button", { name });

describe("new versions", () => {
  it("downloads and installs only on a click, one step at a time", async () => {
    let finish = () => {};
    const updateDownload = vi.fn((onProgress: (p: number) => void) => {
      onProgress(40);
      return new Promise<void>((done) => (finish = done));
    });
    const updateInstall = vi.fn(() => new Promise<void>(() => undefined));
    const updateLook = vi.fn(() => Promise.resolve(found));
    show({ updateLook, updateDownload, updateInstall, updateView: () => Promise.resolve(here) });
    await screen.findByText("A versão 0.12.0 está disponível");
    expect(updateLook).toHaveBeenCalledWith(false);
    expect(updateDownload).not.toHaveBeenCalled();
    fireEvent.click(await button("Baixar"));
    const bar = await waitFor(() => {
      const el = document.querySelector("md-linear-progress") as (Element & { value: number }) | null;
      expect(el?.value).toBe(0.4);
      return el;
    });
    expect(bar).toBeTruthy();
    finish();
    await screen.findByText("A versão 0.12.0 está pronta para instalar");
    expect(updateInstall).not.toHaveBeenCalled();
    fireEvent.click(await button("Reiniciar e atualizar"));
    expect(updateInstall).toHaveBeenCalledTimes(1);
  });

  it("says why a file was refused and lets the person try again", async () => {
    const updateDownload = vi.fn(() => Promise.reject({ code: "update_bad_signature" }));
    show({ updateLook: () => Promise.resolve(found), updateDownload });
    fireEvent.click(await button("Baixar"));
    await screen.findByText(/não tem a assinatura do Quark Notes/);
    expect(await button("Baixar")).toBeTruthy();
  });

  it("stays quiet when the look nobody asked for fails", async () => {
    const updateView = vi.fn(() => Promise.resolve(none));
    show({ updateLook: () => Promise.reject({ code: "update_unreachable" }), updateView });
    await waitFor(() => expect(updateView).toHaveBeenCalled());
    expect(screen.queryByText(/Não consegui consultar/)).toBeNull();
  });

  it("puts the card away until the next opening", async () => {
    show({ updateLook: () => Promise.resolve(found) });
    fireEvent.click(await button("Agora não"));
    await waitFor(() => expect(screen.queryByText("A versão 0.12.0 está disponível")).toBeNull());
  });

  it("looks when asked and says there is nothing newer, or why it could not look", async () => {
    const answers = [() => Promise.resolve(none), () => Promise.resolve(none), () => Promise.reject({ code: "update_unreachable" })];
    const updateLook = vi.fn((_asked: boolean) => answers.shift()!());
    show({ updateLook }, true);
    fireEvent.click(await button("Procurar agora"));
    await screen.findByText("Você já tem a versão mais nova.");
    expect(updateLook).toHaveBeenLastCalledWith(true);
    fireEvent.click(await button("Procurar agora"));
    await screen.findByText(/Não consegui consultar/);
    expect(screen.queryByText("Você já tem a versão mais nova.")).toBeNull();
  });

  it("keeps the person's no", async () => {
    const updateSetAuto = vi.fn(() => Promise.resolve());
    show({ updateLook: () => Promise.resolve(none), updateSetAuto, updateView: () => Promise.resolve({ ...none, auto: false }) }, true);
    const sw = () => document.querySelector("md-switch") as (HTMLElement & { selected: boolean }) | null;
    await waitFor(() => expect(sw()?.selected).toBe(true));
    sw()!.selected = false;
    fireEvent(sw()!, new Event("change"));
    expect(updateSetAuto).toHaveBeenCalledWith(false);
    await waitFor(() => expect(sw()?.selected).toBe(false));
  });

  it("offers nothing in a copy run from the source code", async () => {
    show({ updateLook: () => Promise.resolve({ ...none, ready: false }) }, true);
    await screen.findByText(/aberta a partir do código-fonte/);
    expect(document.querySelector("md-switch")).toBeNull();
    expect(screen.queryByText("Procurar agora")).toBeNull();
  });
});
