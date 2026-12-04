import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { Playground } from "../lib/types";
import { PlaygroundDialog, spacedHex } from "./PlaygroundDialog";

/** A playground answer as Rust gives it for a small note, sync off, cloud off. */
function answer(extra: Partial<Playground> = {}): Playground {
  return {
    note_id: "n1",
    title: "Sepse",
    body: "# Sepse\n\nLactato acima de quatro.",
    doc: "ab".repeat(16),
    account: "cd".repeat(16),
    held: null,
    sealed: {
      key_version: 1,
      update_id: "11".repeat(16),
      nonce: "22".repeat(24),
      cipher_head: "33".repeat(96),
      cipher_len: 1004,
      tag: "44".repeat(16),
      plain_len: 180,
      signed_len: 260,
      blob_len: 1064,
      frame_len: 1120,
    },
    checks: { opens_with_key: true, other_key_refused: true, words_looked_for: 3, words_found: [] },
    sync_on: false,
    cloud_on: false,
    ...extra,
  };
}

/** Renders the dialog for note n1 with `notePlayground` answering as given. */
function show(notePlayground: Api["notePlayground"], kind = "doc") {
  const api = { notePlayground } as unknown as Api;
  const onClose = vi.fn();
  const view = render(
    <ApiContext.Provider value={api}>
      <PlaygroundDialog noteId="n1" kind={kind} onClose={onClose} />
    </ApiContext.Provider>,
  );
  return { onClose, view };
}

describe("playground dialog", () => {
  it("spaces hex into bytes", () => {
    expect(spacedHex("0a1b2c")).toBe("0a 1b 2c");
    expect(spacedHex("")).toBe("");
  });

  it("shows the note beside its envelope, with the checks that held", async () => {
    const call = vi.fn().mockResolvedValue(answer());
    show(call);
    expect(await screen.findByShadowText(/Lactato acima de quatro/)).toBeTruthy();
    expect(call).toHaveBeenCalledWith("n1");
    expect(screen.getByShadowText("22 ".repeat(23) + "22")).toBeTruthy();
    // 1004 bytes of ciphertext, 96 shown.
    expect(screen.getByShadowText(/e mais 908 bytes/)).toBeTruthy();
    expect(screen.getByShadowText(/Procurei 3 palavras da nota/)).toBeTruthy();
    expect(screen.getByShadowText(/Com outra chave, o envelope não abre/)).toBeTruthy();
    expect(screen.getByShadowText(/Guardado no servidor: 1\.064/)).toBeTruthy();
    expect(screen.getByShadowText(/A sincronização está desligada/)).toBeTruthy();
    expect(screen.queryByShadowText(/A IA na nuvem está ligada/)).toBeNull();
  });

  it("warns that the cloud AI sends text protected only by TLS", async () => {
    show(vi.fn().mockResolvedValue(answer({ cloud_on: true, sync_on: true })));
    expect(await screen.findByShadowText(/protegido só pelo TLS/)).toBeTruthy();
    expect(screen.queryByShadowText(/A sincronização está desligada/)).toBeNull();
  });

  it("raises the alarm when a word shows in clear", async () => {
    const leaky = answer({
      checks: { opens_with_key: true, other_key_refused: true, words_looked_for: 3, words_found: ["Lactato"] },
    });
    show(vi.fn().mockResolvedValue(leaky));
    expect(await screen.findByShadowText(/aparecem em claro no que iria ao servidor: Lactato/)).toBeTruthy();
  });

  it("says why nothing would go for a note shared to read", async () => {
    show(vi.fn().mockResolvedValue(answer({ held: "read_only", sealed: null, checks: null })));
    expect(await screen.findByShadowText(/só para leitura/)).toBeTruthy();
    expect(screen.queryByShadowText(/Texto cifrado/)).toBeNull();
    expect(screen.getByShadowText("ab ".repeat(15) + "ab")).toBeTruthy();
  });

  it("labels a board's words as the board's", async () => {
    show(vi.fn().mockResolvedValue(answer()), "canvas");
    expect(await screen.findByShadowText("As palavras do quadro.")).toBeTruthy();
  });

  it("seals again with new bytes on request", async () => {
    const call = vi
      .fn()
      .mockResolvedValueOnce(answer())
      .mockResolvedValueOnce(answer({ sealed: { ...answer().sealed!, nonce: "55".repeat(24) } }));
    show(call);
    await screen.findByShadowText(/Lactato acima de quatro/);
    fireEvent.click(screen.getByShadowRole("button", { name: "Cifrar de novo" }));
    expect(await screen.findByShadowText("55 ".repeat(23) + "55")).toBeTruthy();
    expect(call).toHaveBeenCalledTimes(2);
  });

  it("keeps the newest answer when an older reseal arrives late", async () => {
    // The reseal of the first note is held back until the dialog moved on.
    let late: (p: Playground) => void = () => {};
    const call = vi
      .fn()
      .mockResolvedValueOnce(answer())
      .mockImplementationOnce(() => new Promise<Playground>((ok) => (late = ok)))
      .mockResolvedValueOnce(answer({ note_id: "n2", body: "Segunda nota" }));
    const api = { notePlayground: call } as unknown as Api;
    const dialog = (noteId: string) => (
      <ApiContext.Provider value={api}>
        <PlaygroundDialog noteId={noteId} kind="doc" onClose={() => {}} />
      </ApiContext.Provider>
    );
    const { rerender } = render(dialog("n1"));
    await screen.findByShadowText(/Lactato acima de quatro/);
    fireEvent.click(screen.getByShadowRole("button", { name: "Cifrar de novo" }));
    rerender(dialog("n2"));
    expect(await screen.findByShadowText("Segunda nota")).toBeTruthy();
    late(answer());
    await new Promise((r) => setTimeout(r, 0));
    expect(screen.getByShadowText("Segunda nota")).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Cifrar de novo" })).toBeTruthy();
  });

  it("shows an error from Rust", async () => {
    show(vi.fn().mockRejectedValue("nota não encontrada"));
    await waitFor(() => expect(screen.getByShadowText(/nota não encontrada/)).toBeTruthy());
  });
});
