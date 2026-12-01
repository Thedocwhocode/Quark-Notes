import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { EditorSelection, EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { VoiceEvent } from "../lib/types";
import { MAX_AUDIO_BYTES, VoiceButtons } from "./VoiceButtons";

function makeView(doc: string) {
  const parent = document.createElement("div");
  return new EditorView({
    state: EditorState.create({ doc, selection: EditorSelection.single(doc.length) }),
    parent,
  });
}

function setup(ready: boolean, extra: Partial<Api> = {}, disabled = false) {
  const view = makeView("Notas:");
  let push: (e: VoiceEvent) => void = () => {};
  const onSetup = vi.fn();
  const api = {
    voiceStatus: () => Promise.resolve({ ready }),
    onVoice: (cb: (e: VoiceEvent) => void) => {
      push = cb;
      return Promise.resolve(() => {});
    },
    dictationStart: vi.fn().mockResolvedValue(undefined),
    dictationStop: vi.fn().mockResolvedValue("e fim"),
    ...extra,
  } as unknown as Api;
  const ui = (d: boolean) => (
    <ApiContext.Provider value={api}>
      <VoiceButtons getView={() => view} onSetup={onSetup} disabled={d} />
    </ApiContext.Provider>
  );
  const { rerender, unmount } = render(ui(disabled));
  return {
    view,
    api,
    onSetup,
    push: (e: VoiceEvent) => push(e),
    lock: () => rerender(ui(true)),
    unmount,
  };
}

describe("voice buttons", () => {
  it("open the setup dialog when no model is ready", async () => {
    const { api, onSetup } = setup(false);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ditar com o microfone" }));
    await waitFor(() => expect(onSetup).toHaveBeenCalled());
    expect(api.dictationStart).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Transcrever um arquivo de áudio" }));
    await waitFor(() => expect(onSetup).toHaveBeenCalledTimes(2));
  });

  it("dictate phrase by phrase at the cursor and add the last piece on stop", async () => {
    const { view, api, push } = setup(true);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ditar com o microfone" }));
    const stop = await screen.findByShadowRole("button", { name: "Parar o ditado" });
    expect(stop.getAttribute("aria-pressed")).toBe("true");
    expect(api.dictationStart).toHaveBeenCalled();
    screen.getByShadowText(/Gravando/);

    act(() => push({ kind: "text", text: "comprar pão" }));
    expect(view.state.doc.toString()).toBe("Notas: comprar pão");

    fireEvent.click(stop);
    await screen.findByShadowRole("button", { name: "Ditar com o microfone" });
    expect(view.state.doc.toString()).toBe("Notas: comprar pão e fim");
  });

  it("show a transcription error without stopping", async () => {
    const { push } = setup(true);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ditar com o microfone" }));
    await screen.findByShadowRole("button", { name: "Parar o ditado" });
    act(() => push({ kind: "error", message: { code: "transcription_failed", params: { detail: "sem memória" } } }));
    await screen.findByShadowText("A transcrição falhou: sem memória");
    await screen.findByShadowRole("button", { name: "Parar o ditado" });
  });

  it("transcribe an audio file into its own paragraph", async () => {
    const voiceTranscribe = vi.fn().mockResolvedValue("[00:00] bom dia");
    const { view } = setup(true, { voiceTranscribe });
    const input = screen.getByShadowTestId("arquivo-de-audio") as HTMLInputElement;
    const f = new File([new Uint8Array([1, 2, 3])], "Reunião.M4A", { type: "audio/mp4" });
    fireEvent.change(input, { target: { files: [f] } });
    await waitFor(() => expect(view.state.doc.toString()).toBe("Notas:\n\n[00:00] bom dia"));
    expect(voiceTranscribe).toHaveBeenCalledWith(expect.any(Uint8Array), "m4a");
  });

  it("refuse a file too large before reading it", async () => {
    const voiceTranscribe = vi.fn();
    setup(true, { voiceTranscribe });
    const input = screen.getByShadowTestId("arquivo-de-audio") as HTMLInputElement;
    const f = new File([new Uint8Array(1)], "longo.wav");
    Object.defineProperty(f, "size", { value: MAX_AUDIO_BYTES + 1 });
    fireEvent.change(input, { target: { files: [f] } });
    await screen.findByShadowText(/grande demais/);
    expect(voiceTranscribe).not.toHaveBeenCalled();
  });

  it("leave recording even when the last piece fails", async () => {
    const dictationStop = vi.fn().mockRejectedValue("A transcrição falhou: sem memória");
    setup(true, { dictationStop });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ditar com o microfone" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Parar o ditado" }));
    await screen.findByShadowText("A transcrição falhou: sem memória");
    await screen.findByShadowRole("button", { name: "Ditar com o microfone" });
  });

  it("close the microphone when the note closes while it is opening", async () => {
    let opened: () => void = () => {};
    const dictationStart = vi.fn(() => new Promise<void>((r) => (opened = r)));
    const { api, unmount } = setup(true, { dictationStart });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ditar com o microfone" }));
    await waitFor(() => expect(dictationStart).toHaveBeenCalled());
    unmount();
    await act(async () => opened());
    expect(api.dictationStop).toHaveBeenCalled();
  });

  it("keep dictated text out of a note that turned read-only", async () => {
    const { view, push, lock } = setup(true);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ditar com o microfone" }));
    await screen.findByShadowRole("button", { name: "Parar o ditado" });
    lock();
    act(() => push({ kind: "text", text: "não entra" }));
    expect(view.state.doc.toString()).toBe("Notas:");
    await screen.findByShadowText(/não está aberta para edição/);
  });
});

