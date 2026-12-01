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
});

