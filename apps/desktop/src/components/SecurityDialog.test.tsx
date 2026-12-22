import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { SecurityDialog } from "./SecurityDialog";
import { fakeApi } from "../test/app";
import { pickSelect } from "../test/select";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { AccessLine, ExportedAll } from "../lib/types";
import { SensitiveOpenContext } from "../lib/sensitive";
import { ACCESS_PAGE } from "./AccessLog";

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

/** The dialog, open, over a diary longer than a page whose pages come
 * from `accessLog`; `at(open)` draws it again open or closed. */
function diaryDialog(accessLog: Api["accessLog"]) {
  const api = fakeApi({
    vaultIdleMinutes: () => Promise.resolve(15),
    accessLog,
    accessLogCheck: () => Promise.resolve({ lines: ACCESS_PAGE + 10, broken_at: null }),
  });
  const at = (open: boolean) => (
    <ApiContext.Provider value={api}>
      <SecurityDialog open={open} onClose={() => undefined} />
    </ApiContext.Provider>
  );
  return { view: render(at(true)), at };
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

/** Line `seq` of the diary: an opening of "Prontuário". */
function opened(seq: number, detail = ""): AccessLine {
  return { seq, at: 1_766_000_000_000 + seq, action: "open", target: "n1", title: "Prontuário", detail };
}

describe("the access diary", () => {
  it("lists the lines newest first and says the chain holds", async () => {
    const accessLog = vi.fn(() =>
      Promise.resolve<AccessLine[]>([opened(2, "file"), { seq: 1, at: 1_766_000_000_000, action: "drawer", target: "", title: "", detail: "" }]),
    );
    show(15, { accessLog, accessLogCheck: () => Promise.resolve({ lines: 2, broken_at: null }) });
    expect(await screen.findByText("O diário confere: 2 linhas, nenhuma alterada.")).toBeTruthy();
    expect(screen.getByText("Abriu “Prontuário”")).toBeTruthy();
    expect(screen.getByText(/arquivo anexado/)).toBeTruthy();
    expect(screen.getByText("Notas sensíveis abertas com a senha")).toBeTruthy();
    expect(accessLog).toHaveBeenCalledWith(null, ACCESS_PAGE);
    // A short page: nothing older to ask for.
    expect(screen.queryByRole("button", { name: "Mostrar linhas mais antigas" })).toBeNull();
  });

  it("says an empty diary has no lines yet, not '0 linha'", async () => {
    show(15, { accessLog: () => Promise.resolve([]), accessLogCheck: () => Promise.resolve({ lines: 0, broken_at: null }) });
    expect(await screen.findByText("O diário confere: nenhuma linha ainda.")).toBeTruthy();
  });

  it("says which line breaks the chain, or that lines were cut from the end", async () => {
    show(15, { accessLog: () => Promise.resolve([opened(5)]), accessLogCheck: () => Promise.resolve({ lines: 5, broken_at: 3 }) });
    expect(await screen.findByText(/A linha 3 não confere/)).toBeTruthy();
  });

  it("says lines were cut from the end", async () => {
    show(15, { accessLog: () => Promise.resolve([opened(5)]), accessLogCheck: () => Promise.resolve({ lines: 5, broken_at: 6 }) });
    expect(await screen.findByText(/Faltam linhas no fim/)).toBeTruthy();
  });

  it("says when no sensitive note was used yet", async () => {
    show(15, { accessLog: () => Promise.resolve([]), accessLogCheck: () => Promise.resolve({ lines: 0, broken_at: null }) });
    expect(await screen.findByText("Nenhuma nota sensível foi usada neste aparelho ainda.")).toBeTruthy();
  });

  it("reads older lines a page at a time, and not into a list read again since", async () => {
    const full = Array.from({ length: ACCESS_PAGE }, (_, i) => opened(ACCESS_PAGE + 10 - i));
    let older: (lines: AccessLine[]) => void = () => undefined;
    const accessLog = vi.fn((before: number | null) =>
      before === null ? Promise.resolve(full) : new Promise<AccessLine[]>((done) => (older = done)),
    );
    const { view, at } = diaryDialog(accessLog);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar linhas mais antigas" }));
    expect(accessLog).toHaveBeenLastCalledWith(11, ACCESS_PAGE);
    await act(async () => older([opened(10)]));
    expect(await screen.findAllByText("Abriu “Prontuário”")).toHaveLength(ACCESS_PAGE + 1);
    expect(screen.queryByShadowRole("button", { name: "Mostrar linhas mais antigas" })).toBeNull();

    // Asked for, then the dialog closes and opens again before it comes.
    view.rerender(at(false));
    view.rerender(at(true));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar linhas mais antigas" }));
    view.rerender(at(false));
    view.rerender(at(true));
    await waitFor(() => expect(screen.getAllByText("Abriu “Prontuário”")).toHaveLength(ACCESS_PAGE));
    await act(async () => older([opened(10)]));
    expect(screen.getAllByText("Abriu “Prontuário”")).toHaveLength(ACCESS_PAGE);
  });

  it("lets a new opening ask for older lines while an old request hangs, and drops its error", async () => {
    const full = Array.from({ length: ACCESS_PAGE }, (_, i) => opened(ACCESS_PAGE + 10 - i));
    // One way to fail each older-page request, in the order asked.
    const fails: ((e: Error) => void)[] = [];
    const accessLog = vi.fn((before: number | null) =>
      before === null ? Promise.resolve(full) : new Promise<AccessLine[]>((_, no) => fails.push(no)),
    );
    const { view, at } = diaryDialog(accessLog);
    const button = () => screen.findByShadowRole("button", { name: "Mostrar linhas mais antigas" });
    fireEvent.click(await button());
    await waitFor(async () => expect((await button()).hasAttribute("disabled")).toBe(true));
    view.rerender(at(false));
    view.rerender(at(true));
    await waitFor(() => expect(screen.getAllByText("Abriu “Prontuário”")).toHaveLength(ACCESS_PAGE));
    // The new opening's button works before the old request ends.
    await waitFor(async () => expect((await button()).hasAttribute("disabled")).toBe(false));
    // Asked again; the old request's end neither shows its error nor
    // frees the button the new one holds.
    fireEvent.click(await button());
    await waitFor(() => expect(fails).toHaveLength(2));
    await act(async () => fails[0](new Error("falha antiga")));
    expect(screen.queryByText("falha antiga")).toBeNull();
    expect((await button()).hasAttribute("disabled")).toBe(true);
  });
  it("exports everything, then puts the sensitive notes in when asked", async () => {
    const done = (leftOut: number): ExportedAll => ({ path: "/baixados/exportacao-quark-notes", notes: 12, files: 3, leftOut, unread: 0, incomplete: 1 });
    const exportEverything = vi.fn((guarded: boolean) => Promise.resolve(done(guarded ? 0 : 2)));
    const api = fakeApi({ vaultIdleMinutes: () => Promise.resolve(15), exportEverything });
    render(
      <ApiContext.Provider value={api}>
        <SensitiveOpenContext.Provider value={true}>
          <SecurityDialog open onClose={() => undefined} />
        </SensitiveOpenContext.Provider>
      </ApiContext.Provider>,
    );
    fireEvent.click(await screen.findByShadowRole("button", { name: "Exportar tudo" }));
    expect(exportEverything).toHaveBeenLastCalledWith(false);
    expect(await screen.findByText("Pronto: 12 notas exportadas para /baixados/exportacao-quark-notes. Anexos: 3.")).toBeTruthy();
    expect(screen.getByText(/2 notas sensíveis, ou que guardam trechos de uma, ficaram de fora\./)).toBeTruthy();
    expect(screen.getByText(/Uma nota pode estar incompleta: parte dela ainda não chegou a este aparelho/)).toBeTruthy();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Incluir mesmo assim" }));
    expect(exportEverything).toHaveBeenLastCalledWith(true);
    await waitFor(() => expect(screen.queryByText(/ficaram de fora/)).toBeNull());
  });

  it("drops an export's answer once the dialog closed and opened again", async () => {
    let finish: (d: ExportedAll) => void = () => undefined;
    const exportEverything = vi.fn(() => new Promise<ExportedAll>((done) => (finish = done)));
    const api = fakeApi({ vaultIdleMinutes: () => Promise.resolve(15), exportEverything });
    const at = (open: boolean) => (
      <ApiContext.Provider value={api}>
        <SecurityDialog open={open} onClose={() => undefined} />
      </ApiContext.Provider>
    );
    const view = render(at(true));
    const button = () => screen.findByShadowRole("button", { name: "Exportar tudo" });
    fireEvent.click(await button());
    expect(await screen.findByShadowRole("button", { name: "Exportando…" })).toBeTruthy();
    view.rerender(at(false));
    view.rerender(at(true));
    // The new opening may export at once; the old answer shows nothing.
    expect((await button()).hasAttribute("disabled")).toBe(false);
    await act(async () => finish({ path: "/velho", notes: 1, files: 0, leftOut: 0, unread: 0, incomplete: 0 }));
    expect(screen.queryByText(/\/velho/)).toBeNull();
  });
});
