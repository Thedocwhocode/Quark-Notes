import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { SemanticStatus } from "../lib/types";
import { SemanticDialog, megabytes } from "./SemanticDialog";

const base: SemanticStatus = {
  model: "e5",
  models: [],
  installed: false,
  enabled: false,
  ready: false,
  loading: false,
  downloading: null,
  indexed: 0,
  total: 0,
  download_bytes: 490_000_000,
  error: null,
};

function show(status: SemanticStatus, extra: Partial<Api> = {}) {
  const api = { semanticStatus: () => Promise.resolve(status), ...extra } as unknown as Api;
  render(
    <ApiContext.Provider value={api}>
      <SemanticDialog open onClose={() => {}} />
    </ApiContext.Provider>,
  );
}

describe("semantic search dialog", () => {
  it("offers the download with its size before the model is here", async () => {
    const semanticDownload = vi.fn().mockResolvedValue(undefined);
    show(base, { semanticDownload });
    await screen.findByShadowText(/Precisa baixar o modelo uma vez \(490 MB\)/);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Baixar modelo" }));
    await waitFor(() => expect(semanticDownload).toHaveBeenCalled());
  });

  it("shows download and indexing progress", async () => {
    show({ ...base, downloading: [245_000_000, 490_000_000] });
    await screen.findByShadowText("Baixando: 245 MB de 490 MB");
  });

  it("lets the user turn it off and shows how many notes are ready", async () => {
    const semanticEnable = vi.fn().mockResolvedValue(undefined);
    show({ ...base, installed: true, enabled: true, ready: true, indexed: 3, total: 5 }, { semanticEnable });
    await screen.findByShadowText(/Preparando as notas: 3 de 5/);
    fireEvent.click(await screen.findByShadowRole("switch", { name: "Usar na barra de busca" }));
    await waitFor(() => expect(semanticEnable).toHaveBeenCalledWith(false));
  });

  it("holds the on/off switch while a model downloads", async () => {
    show({ ...base, installed: true, enabled: true, ready: true, downloading: [1, 2] });
    const sw = await screen.findByShadowRole("switch", { name: "Usar na barra de busca" });
    expect((sw as HTMLInputElement).disabled).toBe(true);
  });

  it("reads the PDFs after the notes and says how many are read", async () => {
    show({ ...base, installed: true, enabled: true, ready: true, indexed: 2, total: 5, pdf_indexed: 0, pdf_total: 3 });
    await screen.findByShadowText(/Preparando as notas: 2 de 5/);
    // The PDFs wait for the notes.
    expect(screen.queryByShadowText(/Lendo os PDFs/)).toBeNull();
  });

  it("shows the PDFs being read once the notes are ready, then how many were read", async () => {
    const status = { ...base, installed: true, enabled: true, ready: true, indexed: 5, total: 5, pdf_indexed: 1, pdf_total: 3 };
    show(status);
    await screen.findByShadowText(/Lendo os PDFs: 1 de 3/);
    expect(screen.getAllByShadowLabelText("PDFs lidos").length).toBeGreaterThan(0);
    expect(screen.queryByShadowText("1 PDF lido.")).toBeNull();
  });

  it("says how many PDFs were read once all are", async () => {
    show({ ...base, installed: true, enabled: true, ready: true, indexed: 5, total: 5, pdf_indexed: 3, pdf_total: 3 });
    await screen.findByShadowText("3 PDFs lidos.");
    expect(screen.queryByShadowText(/Lendo os PDFs/)).toBeNull();
  });

  it("says nothing of PDFs when there are none", async () => {
    show({ ...base, installed: true, enabled: true, ready: true, indexed: 5, total: 5, pdf_indexed: 0, pdf_total: 0 });
    await screen.findByShadowText("Pronto: 5 notas preparadas.");
    expect(screen.queryByShadowText(/Lendo os PDFs|PDFs? lidos?\./)).toBeNull();
  });

  it("clears a failed download once a retry works", async () => {
    const semanticDownload = vi
      .fn()
      .mockRejectedValueOnce(new Error("rede caiu"))
      .mockResolvedValueOnce(undefined);
    show(base, { semanticDownload });
    const button = await screen.findByShadowRole("button", { name: "Baixar modelo" });
    fireEvent.click(button);
    await screen.findByShadowText(/rede caiu/);
    fireEvent.click(button);
    await waitFor(() => expect(semanticDownload).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByShadowText(/rede caiu/)).toBeNull());
  });

  const both = (gemma: { installed: boolean; runs_here: boolean }): SemanticStatus["models"] => [
    { model: "gemma", download_bytes: 310_000_000, ...gemma },
    { model: "e5", installed: true, runs_here: true, download_bytes: 471_000_000 },
  ];

  it("switches at once to a model already on disk", async () => {
    const semanticChoose = vi.fn().mockResolvedValue(undefined);
    show({ ...base, installed: true, models: both({ installed: true, runs_here: true }) }, { semanticChoose });
    await screen.findByShadowText(/Compatível: roda dentro do app/);
    fireEvent.click(await screen.findByShadowRole("button", { name: "EmbeddingGemma 2" }));
    await waitFor(() => expect(semanticChoose).toHaveBeenCalledWith("gemma"));
  });

  it("offers the download of a model picked that is not on disk, and keeps the old one until then", async () => {
    const semanticDownload = vi.fn().mockResolvedValue(undefined);
    const semanticChoose = vi.fn();
    show({ ...base, installed: true, enabled: true, models: both({ installed: false, runs_here: true }) }, { semanticDownload, semanticChoose });
    fireEvent.click(await screen.findByShadowRole("button", { name: "EmbeddingGemma 2" }));
    await screen.findByShadowText(/Este modelo ainda não está no computador \(310 MB\)/);
    expect(semanticChoose).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Baixar modelo" }));
    await waitFor(() => expect(semanticDownload).toHaveBeenCalledWith("gemma"));
  });

  it("holds the switch from the press of the download, before any status shows it", async () => {
    // The command never answers: only the press can have held the switch.
    const semanticDownload = vi.fn(() => new Promise<void>(() => {}));
    show({ ...base, installed: true, enabled: true, models: both({ installed: false, runs_here: true }) }, { semanticDownload });
    fireEvent.click(await screen.findByShadowRole("button", { name: "EmbeddingGemma 2" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Baixar modelo" }));
    const sw = await screen.findByShadowRole("switch", { name: "Usar na barra de busca" });
    await waitFor(() => expect((sw as HTMLInputElement).disabled).toBe(true));
  });

  it("lets go of the switch when the download cannot start", async () => {
    const semanticDownload = vi.fn().mockRejectedValue(new Error("sem espaço"));
    show({ ...base, installed: true, enabled: true, models: both({ installed: false, runs_here: true }) }, { semanticDownload });
    fireEvent.click(await screen.findByShadowRole("button", { name: "EmbeddingGemma 2" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Baixar modelo" }));
    await screen.findByShadowText(/sem espaço/);
    const sw = await screen.findByShadowRole("switch", { name: "Usar na barra de busca" });
    expect((sw as HTMLInputElement).disabled).toBe(false);
  });

  it("offers to delete only the model shown, never one picked that is not on disk", async () => {
    show({ ...base, installed: true, enabled: true, models: both({ installed: false, runs_here: true }) });
    await screen.findByShadowRole("button", { name: "Apagar o modelo" });
    fireEvent.click(await screen.findByShadowRole("button", { name: "EmbeddingGemma 2" }));
    await screen.findByShadowText(/Este modelo ainda não está no computador/);
    expect(screen.queryByShadowRole("button", { name: "Apagar o modelo" })).toBeNull();
  });

  it("says why EmbeddingGemma 2 cannot be picked where the local server does not run", async () => {
    show({ ...base, installed: true, models: both({ installed: false, runs_here: false }) });
    const gemma = await screen.findByShadowRole("button", { name: "EmbeddingGemma 2" });
    expect(gemma.hasAttribute("disabled")).toBe(true);
    expect(screen.getAllByShadowText(/precisa do servidor local do app/).length).toBeGreaterThan(0);
  });

  // EmbeddingGemma 2 loaded and every note ready; `images` fills in its image reader.
  const gemma = (images: Partial<NonNullable<SemanticStatus["images"]>>): SemanticStatus => ({
    ...base,
    model: "gemma",
    installed: true,
    enabled: true,
    ready: true,
    indexed: 5,
    total: 5,
    images: {
      available: true,
      installed: false,
      enabled: false,
      ready: false,
      download_bytes: 554_821_056,
      downloading: null,
      indexed: 0,
      total: 0,
      set_aside: 0,
      pdf_indexed: 0,
      pdf_total: 0,
      pdf_set_aside: 0,
      ...images,
    },
  });

  it("offers EmbeddingGemma 2's image reader with its size, and only there", async () => {
    const semanticImagesDownload = vi.fn().mockResolvedValue(undefined);
    show(gemma({}), { semanticImagesDownload });
    await screen.findByShadowText(/leitor de imagens de 555 MB/);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Baixar leitor de imagens" }));
    await waitFor(() => expect(semanticImagesDownload).toHaveBeenCalled());
  });

  it("says nothing of images with e5-small", async () => {
    show({ ...gemma({}), model: "e5" });
    await screen.findByShadowText("Pronto: 5 notas preparadas.");
    expect(screen.queryByShadowText("Imagens das notas")).toBeNull();
  });

  it("shows the image reader's download", async () => {
    show(gemma({ downloading: [100_000_000, 554_821_056] }));
    await screen.findByShadowText("Baixando o leitor de imagens: 100 MB de 555 MB");
    expect(screen.queryByShadowRole("button", { name: "Baixar leitor de imagens" })).toBeNull();
  });

  it("turns images off and deletes the reader", async () => {
    const semanticImages = vi.fn().mockResolvedValue(undefined);
    const semanticImagesRemove = vi.fn().mockResolvedValue(undefined);
    show(gemma({ installed: true, enabled: true, ready: true, indexed: 4, total: 4 }), { semanticImages, semanticImagesRemove });
    await screen.findByShadowText("4 imagens lidas.");
    fireEvent.click(await screen.findByShadowRole("switch", { name: "Ler também as imagens" }));
    await waitFor(() => expect(semanticImages).toHaveBeenCalledWith(false));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Apagar leitor de imagens" }));
    await waitFor(() => expect(semanticImagesRemove).toHaveBeenCalled());
  });

  it("reads the images after the notes and before the PDFs", async () => {
    show({ ...gemma({ installed: true, enabled: true, ready: true, indexed: 1, total: 3 }), pdf_indexed: 0, pdf_total: 2 });
    await screen.findByShadowText(/Lendo as imagens: 1 de 3/);
    expect(screen.queryByShadowText(/Lendo os PDFs/)).toBeNull();
  });

  it("waits for the notes before reading the images", async () => {
    show({ ...gemma({ installed: true, enabled: true, ready: true, indexed: 0, total: 3 }), indexed: 2 });
    await screen.findByShadowText(/Preparando as notas: 2 de 5/);
    expect(screen.queryByShadowText(/Lendo as imagens/)).toBeNull();
  });

  it("lets the PDFs be read while an image the model failed on waits for the next start", async () => {
    show({ ...gemma({ installed: true, enabled: true, ready: true, indexed: 2, total: 3, set_aside: 1 }), pdf_indexed: 1, pdf_total: 3 });
    await screen.findByShadowText(/Lendo os PDFs: 1 de 3/);
    expect(screen.queryByShadowText(/Lendo as imagens/)).toBeNull();
    await screen.findByShadowText("1 imagem não pôde ser lida agora; tento de novo quando o app abrir.");
  });

  it("counts the PDFs whose figures were read and those set aside", async () => {
    show(gemma({ installed: true, enabled: true, ready: true, indexed: 3, total: 3, pdf_indexed: 1, pdf_total: 3, pdf_set_aside: 1 }));
    await screen.findByShadowText("Figuras dos PDFs: 1 de 3 PDFs lidos.");
    await screen.findByShadowText("1 PDF não teve as figuras lidas agora; tento de novo quando o app abrir.");
  });

  it("says nothing of figures when the notes have no PDF", async () => {
    show(gemma({ installed: true, enabled: true, ready: true, indexed: 1, total: 1 }));
    await screen.findByShadowText("1 imagem lida.");
    expect(screen.queryByShadowText(/Figuras dos PDFs/)).toBeNull();
  });

  it("formats sizes in megabytes", () => {
    expect(megabytes(1_500_000)).toBe("2 MB");
  });
});
