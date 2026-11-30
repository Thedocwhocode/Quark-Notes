import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { SemanticStatus } from "../lib/types";
import { SemanticDialog, megabytes } from "./SemanticDialog";

const base: SemanticStatus = {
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
    await screen.findByText(/Precisa baixar o modelo uma vez \(490 MB\)/);
    fireEvent.click(screen.getByRole("button", { name: "Baixar modelo" }));
    await waitFor(() => expect(semanticDownload).toHaveBeenCalled());
  });

  it("shows download and indexing progress", async () => {
    show({ ...base, downloading: [245_000_000, 490_000_000] });
    await screen.findByText("Baixando: 245 MB de 490 MB");
  });

  it("lets the user turn it off and shows how many notes are ready", async () => {
    const semanticEnable = vi.fn().mockResolvedValue(undefined);
    show({ ...base, installed: true, enabled: true, ready: true, indexed: 3, total: 5 }, { semanticEnable });
    await screen.findByText(/Preparando as notas: 3 de 5/);
    fireEvent.click(screen.getByLabelText("Usar na barra de busca"));
    await waitFor(() => expect(semanticEnable).toHaveBeenCalledWith(false));
  });

  it("clears a failed download once a retry works", async () => {
    const semanticDownload = vi
      .fn()
      .mockRejectedValueOnce(new Error("rede caiu"))
      .mockResolvedValueOnce(undefined);
    show(base, { semanticDownload });
    const button = await screen.findByRole("button", { name: "Baixar modelo" });
    fireEvent.click(button);
    await screen.findByText(/rede caiu/);
    fireEvent.click(button);
    await waitFor(() => expect(semanticDownload).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByText(/rede caiu/)).toBeNull());
  });

  it("formats sizes in megabytes", () => {
    expect(megabytes(1_500_000)).toBe("2 MB");
  });
});
