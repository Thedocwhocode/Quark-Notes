import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { CloudStatus } from "../lib/types";
import { CloudPanel } from "./CloudPanel";

const KEY = "sk-ant-api03-chave-de-teste-ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/** A vault that keeps the key where the window cannot read it back. */
function show(start: Partial<CloudStatus> = {}, extra: Partial<Api> = {}) {
  let state: CloudStatus = { has_key: false, on: false, model: "claude-opus-5-5", ...start };
  const kept: string[] = [];
  const api = {
    cloudStatus: vi.fn(async () => state),
    cloudSetKey: vi.fn(async (key: string) => {
      kept.push(key);
      state = { ...state, has_key: true };
    }),
    cloudUse: vi.fn(async (on: boolean) => {
      state = { ...state, on };
    }),
    cloudForgetKey: vi.fn(async () => {
      state = { ...state, has_key: false, on: false };
    }),
    ...extra,
  } as unknown as Api;
  const onChanged = vi.fn();
  const view = render(
    <ApiContext.Provider value={api}>
      <CloudPanel onChanged={onChanged} />
    </ApiContext.Provider>,
  );
  return { api, kept, onChanged, view };
}

describe("cloud panel", () => {
  it("says what leaves the computer before any key is asked for", async () => {
    show();
    expect(await screen.findByShadowText(/claude-opus-5-5/)).toBeTruthy();
    expect(screen.getByShadowText(/sai deste computador, por conexão cifrada/)).toBeTruthy();
    expect(screen.getByShadowText(/cifrada no cofre deste aparelho/)).toBeTruthy();
    expect(screen.queryByShadowRole("switch")).toBeNull();
  });

  it("hands the key to the vault, clears the field and starts switched off", async () => {
    const { api, kept, onChanged, view } = show();
    const field = await screen.findByShadowLabelText("Chave da API da Anthropic");
    fireEvent.input(field, { target: { value: KEY } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Guardar chave" }));
    await waitFor(() => expect(kept).toEqual([KEY]));
    expect(await screen.findByShadowText("Há uma chave guardada neste aparelho.")).toBeTruthy();
    // Gone from the window: no field holds it, no text shows it.
    expect(screen.queryByShadowLabelText("Chave da API da Anthropic")).toBeNull();
    expect(view.container.innerHTML).not.toContain("sk-ant-api03");
    expect(api.cloudUse).not.toHaveBeenCalled();
    expect(onChanged).toHaveBeenCalled();
  });

  it("switches the cloud on and forgets the key", async () => {
    const { api } = show({ has_key: true });
    fireEvent.click(await screen.findByShadowRole("switch", { name: "Responder pela nuvem" }));
    await waitFor(() => expect(api.cloudUse).toHaveBeenCalledWith(true));
    fireEvent.click(screen.getByShadowRole("button", { name: "Esquecer a chave" }));
    await waitFor(() => expect(api.cloudForgetKey).toHaveBeenCalled());
    expect(await screen.findByShadowLabelText("Chave da API da Anthropic")).toBeTruthy();
  });

  it("drops a slow status read that a later change has overtaken", async () => {
    // The read after switching on is slow and answers with the state from
    // before the key was forgotten; it must not bring the key back.
    let late: (s: CloudStatus) => void = () => {};
    const reads: Array<() => Promise<CloudStatus>> = [
      async () => ({ has_key: true, on: false, model: "claude-opus-5-5" }),
      () => new Promise<CloudStatus>((r) => (late = r)),
      async () => ({ has_key: false, on: false, model: "claude-opus-5-5" }),
    ];
    const cloudStatus = vi.fn(() => reads.shift()!());
    const { api } = show({}, { cloudStatus });
    fireEvent.click(await screen.findByShadowRole("switch", { name: "Responder pela nuvem" }));
    await waitFor(() => expect(cloudStatus).toHaveBeenCalledTimes(2));
    fireEvent.click(screen.getByShadowRole("button", { name: "Esquecer a chave" }));
    await waitFor(() => expect(api.cloudForgetKey).toHaveBeenCalled());
    expect(await screen.findByShadowLabelText("Chave da API da Anthropic")).toBeTruthy();
    await act(async () => late({ has_key: true, on: true, model: "claude-opus-5-5" }));
    expect(screen.queryByShadowText("Há uma chave guardada neste aparelho.")).toBeNull();
    expect(screen.getByShadowLabelText("Chave da API da Anthropic")).toBeTruthy();
  });

  it("touches nothing once closed while the vault is still keeping the key", async () => {
    let done: () => void = () => {};
    const cloudSetKey = vi.fn(() => new Promise<void>((r) => (done = r)));
    const { api, onChanged, view } = show({}, { cloudSetKey });
    const field = await screen.findByShadowLabelText("Chave da API da Anthropic");
    fireEvent.input(field, { target: { value: KEY } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Guardar chave" }));
    await waitFor(() => expect(cloudSetKey).toHaveBeenCalled());
    view.unmount();
    await act(async () => done());
    expect(onChanged).not.toHaveBeenCalled();
    expect(api.cloudStatus).toHaveBeenCalledTimes(1);
  });

  it("shows a turned-down key in words and keeps the field", async () => {
    const cloudSetKey = vi.fn().mockRejectedValue({ code: "cloud_key_invalid", args: {} });
    show({}, { cloudSetKey });
    const field = await screen.findByShadowLabelText("Chave da API da Anthropic");
    fireEvent.input(field, { target: { value: "sk-proj-errada" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Guardar chave" }));
    expect(await screen.findByShadowText(/não parece uma chave da Anthropic/)).toBeTruthy();
    expect(screen.getByShadowLabelText("Chave da API da Anthropic")).toBeTruthy();
  });
});
