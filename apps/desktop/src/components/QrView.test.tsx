// The QR code tab: the drawing follows what is typed, only the newest answer
// shows, errors say why, and copy and save send the text and level on screen.
import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { QrView } from "./QrView";
import { ApiContext } from "../lib/context";
import { fakeApi } from "../test/app";
import { pickSelect } from "../test/select";
import type { Api } from "../lib/api";

const SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29"></svg>';

function show(extra: Partial<Api> = {}) {
  const api = fakeApi({ qrSvg: vi.fn(() => Promise.resolve(SVG)), ...extra });
  const view = render(
    <ApiContext.Provider value={api}>
      <QrView />
    </ApiContext.Provider>,
  );
  return { api, view };
}

/** Types into the field, once its inner input has been drawn. */
const type = async (value: string) => fireEvent.input(await screen.findByShadowLabelText("Link ou texto"), { target: { value } });
const button = (name: string) => screen.getByShadowRole("button", { name }) as HTMLButtonElement;
const picture = () => screen.queryByAltText("QR code do texto escrito") as HTMLImageElement | null;

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("QrView", () => {
  it("draws only once typing pauses, with the latest text", async () => {
    const { api } = show();
    expect(screen.getByShadowText(/nada é enviado/)).toBeTruthy();
    expect(((await screen.findByShadowRole("button", { name: "Salvar PNG" })) as HTMLButtonElement).disabled).toBe(true);
    await type("h");
    await type("ht");
    await type("https://quark.notes");
    await waitFor(() => expect(picture()).toBeTruthy());
    expect(api.qrSvg).toHaveBeenCalledTimes(1);
    expect(api.qrSvg).toHaveBeenCalledWith("https://quark.notes", "medium");
    // The drawing goes in as data, never as live markup in the page.
    expect(picture()!.src.startsWith("data:image/svg+xml;charset=utf-8,")).toBe(true);
    expect(button("Salvar PNG").disabled).toBe(false);
  });

  it("never lets a slow answer for an older text cover the newer one", async () => {
    let first: (svg: string) => void = () => undefined;
    const qrSvg = vi
      .fn()
      .mockImplementationOnce(() => new Promise<string>((ok) => (first = ok)))
      .mockImplementationOnce(() => Promise.resolve(SVG.replace("29 29", "33 33")));
    show({ qrSvg });
    await type("antigo");
    await waitFor(() => expect(qrSvg).toHaveBeenCalledTimes(1));
    await type("novo");
    await waitFor(() => expect(picture()?.src).toContain(encodeURIComponent("33 33")));
    first(SVG);
    await new Promise((ok) => setTimeout(ok, 0));
    expect(picture()!.src).toContain(encodeURIComponent("33 33"));
  });

  it("says why a text cannot become a code and keeps the buttons off", async () => {
    const qrSvg = vi.fn(() => Promise.reject({ code: "qr_too_long", params: { max: "2953" } }));
    show({ qrSvg });
    await type("x".repeat(3000));
    expect(await screen.findByShadowText(/o máximo é 2953 bytes/)).toBeTruthy();
    expect(picture()).toBeNull();
    expect(button("Copiar imagem").disabled).toBe(true);
    // Emptying the field goes back to the hint, with nothing asked.
    await type("   ");
    expect(await screen.findByShadowText(/nada é enviado/)).toBeTruthy();
    expect(qrSvg).toHaveBeenCalledTimes(1);
  });

  it("saves with the level picked and says where", async () => {
    const saveQr = vi.fn(() => Promise.resolve("/home/ana/Downloads/qrcode.png"));
    const { view } = show({ saveQr });
    await type("Olá");
    await pickSelect(view.container, "high");
    await waitFor(() => expect(button("Salvar PNG").disabled).toBe(false));
    fireEvent.click(button("Salvar PNG"));
    expect(await screen.findByShadowText("Salvo em /home/ana/Downloads/qrcode.png")).toBeTruthy();
    expect(saveQr).toHaveBeenCalledWith("Olá", "high", "png");
    fireEvent.click(button("Salvar SVG"));
    await waitFor(() => expect(saveQr).toHaveBeenCalledWith("Olá", "high", "svg"));
    // A new text makes the old outcome old news.
    await type("Olá!");
    await waitFor(() => expect(screen.queryByShadowText(/Salvo em/)).toBeNull());
  });

  it("copies the PNG as a picture, and points to saving when the system refuses", async () => {
    const write = vi.fn(() => Promise.resolve());
    vi.stubGlobal("ClipboardItem", class {
      constructor(public items: Record<string, Blob>) {}
    });
    Object.defineProperty(navigator, "clipboard", { value: { write }, configurable: true });
    const qrPng = vi.fn(() => Promise.resolve(new Uint8Array([137, 80, 78, 71]).buffer));
    show({ qrPng });
    await type("abc");
    await waitFor(() => expect(button("Copiar imagem").disabled).toBe(false));
    fireEvent.click(button("Copiar imagem"));
    expect(await screen.findByShadowText(/Imagem copiada/)).toBeTruthy();
    expect(qrPng).toHaveBeenCalledWith("abc", "medium");
    const [[items]] = write.mock.calls as unknown as [[{ items: Record<string, Blob> }[]]];
    expect(items[0].items["image/png"].type).toBe("image/png");

    write.mockImplementationOnce(() => Promise.reject(new Error("denied")));
    fireEvent.click(button("Copiar imagem"));
    expect(await screen.findByShadowText(/Use "Salvar PNG"/)).toBeTruthy();
  });
});
