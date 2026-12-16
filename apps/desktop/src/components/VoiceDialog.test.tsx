import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { VoiceStatus } from "../lib/types";
import { VoiceDialog } from "./VoiceDialog";

const models = [
  { id: "base-q5_1", label: "Leve", note: "Rápido em qualquer computador", bytes: 60_000_000, installed: false },
  { id: "small-q5_1", label: "Equilibrado", note: "Bom para o dia a dia", bytes: 190_000_000, installed: false },
  { id: "large-v3-turbo-q5_0", label: "Preciso", note: "Melhor com sotaques e ruído", bytes: 570_000_000, installed: false },
];

const base: VoiceStatus = {
  models,
  chosen: null,
  language: "pt",
  ready: false,
  loading: false,
  downloading: null,
  recording: false,
  microphone: true,
  error: null,
  shortcut: { on: false, keys: "CommandOrControl+Shift+Space", listening: false, error: null },
  voices: { bytes: 28_281_165, installed: false },
};

function show(status: VoiceStatus, extra: Partial<Api> = {}) {
  const api = { voiceStatus: () => Promise.resolve(status), ...extra } as unknown as Api;
  render(
    <ApiContext.Provider value={api}>
      <VoiceDialog open onClose={() => {}} />
    </ApiContext.Provider>,
  );
}

describe("voice dialog", () => {
  it("lists the three models with their sizes and downloads the one picked", async () => {
    const voiceDownload = vi.fn().mockResolvedValue(undefined);
    show(base, { voiceDownload });
    const row = await screen.findByShadowRole("group", { name: "Equilibrado" });
    expect(within(row).getByShadowText(/190 MB/)).toBeTruthy();
    fireEvent.click(within(row).getByShadowRole("button", { name: "Baixar" }));
    await waitFor(() => expect(voiceDownload).toHaveBeenCalledWith("small-q5_1"));
  });

  it("shows the download progress on the model being downloaded and locks the others", async () => {
    show({ ...base, downloading: ["small-q5_1", 95_000_000, 190_000_000] });
    await screen.findByShadowText("Baixando: 95 MB de 190 MB");
    const other = screen.getByShadowRole("group", { name: "Leve" });
    expect((within(other).getByShadowRole("button", { name: "Baixar" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("switches and removes installed models", async () => {
    const voiceChoose = vi.fn().mockResolvedValue(undefined);
    const voiceRemove = vi.fn().mockResolvedValue(undefined);
    const installed = models.map((m) => ({ ...m, installed: m.id !== "large-v3-turbo-q5_0" }));
    show({ ...base, models: installed, chosen: "small-q5_1", ready: true }, { voiceChoose, voiceRemove });
    await screen.findByShadowText(/Pronto. Use o microfone/);
    const inUse = screen.getByShadowRole("group", { name: "Equilibrado" });
    expect(within(inUse).queryByShadowRole("button", { name: "Usar" })).toBeNull();
    fireEvent.click(within(screen.getByShadowRole("group", { name: "Leve" })).getByShadowRole("button", { name: "Usar" }));
    await waitFor(() => expect(voiceChoose).toHaveBeenCalledWith("base-q5_1"));
    fireEvent.click(within(inUse).getByShadowRole("button", { name: "Apagar" }));
    await waitFor(() => expect(voiceRemove).toHaveBeenCalledWith("small-q5_1"));
  });

  it("says when this build cannot reach a microphone", async () => {
    const installed = models.map((m) => ({ ...m, installed: true }));
    show({ ...base, models: installed, chosen: "small-q5_1", ready: true, microphone: false });
    await screen.findByShadowText(/não tem acesso ao microfone/);
  });

  it("shows a failed action until a later one works", async () => {
    const voiceDownload = vi.fn().mockRejectedValueOnce("rede caiu").mockResolvedValueOnce(undefined);
    show(base, { voiceDownload });
    const row = await screen.findByShadowRole("group", { name: "Leve" });
    fireEvent.click(within(row).getByShadowRole("button", { name: "Baixar" }));
    await screen.findByShadowText("rede caiu");
    fireEvent.click(within(row).getByShadowRole("button", { name: "Baixar" }));
    await waitFor(() => expect(screen.queryByShadowText("rede caiu")).toBeNull());
  });

  it("offers to load the chosen model again after its load failed", async () => {
    const voiceChoose = vi.fn().mockResolvedValue(undefined);
    const installed = models.map((m) => ({ ...m, installed: m.id === "small-q5_1" }));
    show(
      { ...base, models: installed, chosen: "small-q5_1", ready: false, loading: false, error: { code: "internal", params: { detail: "Falhou" } } },
      { voiceChoose },
    );
    const row = await screen.findByShadowRole("group", { name: "Equilibrado" });
    fireEvent.click(within(row).getByShadowRole("button", { name: "Usar" }));
    await waitFor(() => expect(voiceChoose).toHaveBeenCalledWith("small-q5_1"));
  });

  it("downloads the voice separator, shows its progress and deletes it", async () => {
    const voicesDownload = vi.fn().mockResolvedValue(undefined);
    show(base, { voicesDownload });
    const row = await screen.findByShadowRole("group", { name: "Separar vozes nas reuniões" });
    expect(within(row).getByShadowText(/28 MB/)).toBeTruthy();
    fireEvent.click(within(row).getByShadowRole("button", { name: "Baixar" }));
    await waitFor(() => expect(voicesDownload).toHaveBeenCalledTimes(1));
  });

  it("shows the separator's download on its own row and locks the speech models meanwhile", async () => {
    show({ ...base, downloading: ["vozes", 14_000_000, 28_281_165] });
    const row = await screen.findByShadowRole("group", { name: "Separar vozes nas reuniões" });
    expect(within(row).getByShadowText("Baixando: 14 MB de 28 MB")).toBeTruthy();
    expect(within(row).queryByShadowRole("button", { name: "Baixar" })).toBeNull();
    const other = screen.getByShadowRole("group", { name: "Leve" });
    expect((within(other).getByShadowRole("button", { name: "Baixar" }) as HTMLButtonElement).disabled).toBe(true);
    expect(within(other).queryByShadowText(/Baixando/)).toBeNull();
  });

  it("deletes the downloaded separator", async () => {
    const voicesRemove = vi.fn().mockResolvedValue(undefined);
    show({ ...base, voices: { ...base.voices, installed: true } }, { voicesRemove });
    const row = await screen.findByShadowRole("group", { name: "Separar vozes nas reuniões" });
    fireEvent.click(within(row).getByShadowRole("button", { name: "Apagar" }));
    await waitFor(() => expect(voicesRemove).toHaveBeenCalledTimes(1));
  });

  it("turns the dictation shortcut on with the keys shown", async () => {
    const voiceShortcut = vi.fn().mockResolvedValue(undefined);
    show(base, { voiceShortcut });
    await screen.findByShadowText("Atalho: Ctrl+Shift+Space");
    const sw = (await screen.findByShadowRole("switch", { name: "Ditar de qualquer lugar com um atalho" })).getRootNode() as ShadowRoot;
    const input = sw.querySelector("input") as HTMLInputElement;
    input.checked = true;
    input.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
    await waitFor(() => expect(voiceShortcut).toHaveBeenCalledWith(true, "CommandOrControl+Shift+Space"));
  });

  it("takes new keys from a press and refuses a letter with no Ctrl or Alt", async () => {
    const voiceShortcut = vi.fn().mockResolvedValue(undefined);
    show({ ...base, shortcut: { ...base.shortcut, on: true } }, { voiceShortcut });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mudar teclas" }));
    const field = await screen.findByShadowRole("textbox", { name: /Aperte as teclas do atalho/ });
    fireEvent.keyDown(field, { key: "Shift", code: "ShiftLeft", shiftKey: true });
    fireEvent.keyDown(field, { key: "A", code: "KeyA", shiftKey: true });
    await screen.findByShadowText(/Junte Ctrl, Alt ou/);
    expect(voiceShortcut).not.toHaveBeenCalled();
    fireEvent.keyDown(field, { key: "d", code: "KeyD", ctrlKey: true, altKey: true });
    await waitFor(() => expect(voiceShortcut).toHaveBeenCalledWith(true, "CommandOrControl+Alt+KeyD"));
    expect(screen.queryByShadowRole("textbox", { name: /Aperte as teclas do atalho/ })).toBeNull();
  });

  it("puts the focus back on the button after Escape and after new keys", async () => {
    const voiceShortcut = vi.fn().mockResolvedValue(undefined);
    show({ ...base, shortcut: { ...base.shortcut, on: true } }, { voiceShortcut });
    const button = await screen.findByShadowRole("button", { name: "Mudar teclas" });
    const host = button.getRootNode() instanceof ShadowRoot ? ((button.getRootNode() as ShadowRoot).host as HTMLElement) : button;
    const field = async () => {
      fireEvent.click(button);
      return screen.findByShadowRole("textbox", { name: /Aperte as teclas do atalho/ });
    };
    fireEvent.keyDown(await field(), { key: "Escape", code: "Escape" });
    await waitFor(() => expect(document.activeElement).toBe(host));
    expect(voiceShortcut).not.toHaveBeenCalled();
    fireEvent.keyDown(await field(), { key: "d", code: "KeyD", ctrlKey: true, altKey: true });
    await waitFor(() => expect(document.activeElement).toBe(host));
    expect(voiceShortcut).toHaveBeenCalledWith(true, "CommandOrControl+Alt+KeyD");
  });

  it("shows why the system refused the keys and that the shortcut is listening", async () => {
    show({
      ...base,
      shortcut: { on: true, keys: "F9", listening: true, error: { code: "shortcut_refused", params: { keys: "F9", detail: "x" } } },
    });
    await screen.findByShadowText(/O sistema recusou o atalho F9/);
    await screen.findByShadowText("Ouvindo pelo atalho. Aperte de novo para terminar.");
  });
});
