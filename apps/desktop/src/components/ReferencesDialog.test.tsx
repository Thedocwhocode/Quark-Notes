import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import { SensitiveOpenContext, SensitiveUnlockContext } from "../lib/sensitive";
import type { Api } from "../lib/api";
import type { Folder, ImportReport, ReferencesText } from "../lib/types";
import { t } from "../i18n";
import { articles as folder, madeNote as note } from "../test/references";
import { ReferencesDialog, exportName } from "./ReferencesDialog";
import type { LeftNote } from "./LeftNotes";
import { MAX_IMPORT_BYTES } from "../lib/referenceFile";

function show(mode: "import" | "export", extra: Partial<Api>) {
  const onImported = vi.fn();
  const onOpenNote = vi.fn();
  const onChanged = vi.fn();
  const onLeft = vi.fn();
  const api = extra as unknown as Api;
  // Keeps the notes left behind as the workspace does.
  function Host() {
    const [left, setLeft] = useState<LeftNote[]>([]);
    return (
      <ReferencesDialog
        mode={mode}
        folder={folder}
        onClose={() => {}}
        onImported={onImported}
        onOpenNote={onOpenNote}
        onChanged={onChanged}
        left={left}
        onLeft={(id, notes) => {
          onLeft(id, notes);
          setLeft(notes);
        }}
      />
    );
  }
  const view = render(
    <ApiContext.Provider value={api}>
      <Host />
    </ApiContext.Provider>,
  );
  return { onImported, onOpenNote, onChanged, onLeft, view };
}

function pick(content: string | Uint8Array, size?: number) {
  const input = screen.getByTestId("arquivo-de-referencias") as HTMLInputElement;
  const file = new File([content as BlobPart], "biblioteca.bib", { type: "text/plain" });
  if (size !== undefined) Object.defineProperty(file, "size", { value: size });
  fireEvent.change(input, { target: { files: [file] } });
}

afterEach(() => vi.restoreAllMocks());

describe("references dialog", () => {
  it("imports the chosen file into the folder and says what was left out", async () => {
    const report: ImportReport = { format: "bibtex", added: [note("a"), note("b")], duplicates: 1, broken: [] };
    const importReferences = vi.fn().mockResolvedValue(report);
    const { onImported } = show("import", { importReferences });
    pick("@article{a, title={A}}");
    await waitFor(() => expect(onImported).toHaveBeenCalledWith(report));
    expect(importReferences).toHaveBeenCalledWith("f1", "@article{a, title={A}}");
    expect(await screen.findByShadowText(/2 referências importadas\./)).toBeTruthy();
    expect(screen.getByShadowText(/1 já estava no cofre/)).toBeTruthy();
  });

  it("names the entries it could not read, by line and key", async () => {
    const broken = [{ line: 12, key: "silva2020" }, { line: 30, key: "" }, ...[41, 42, 43, 44, 45].map((line) => ({ line, key: `k${line}` }))];
    const importReferences = vi.fn().mockResolvedValue({ format: "bibtex", added: [note("a")], duplicates: 0, broken } satisfies ImportReport);
    show("import", { importReferences });
    pick("@article{a, title={A}}");
    const said = await screen.findByShadowText(/7 entradas com defeito ficaram de fora/);
    expect(said.textContent).toContain("linha 12 (silva2020), linha 30, linha 41 (k41), linha 42 (k42), linha 43 (k43) e mais 2");
  });

  it("does not refresh the list when nothing was new, and shows why", async () => {
    const importReferences = vi
      .fn()
      .mockResolvedValue({ format: "ris", added: [], duplicates: 3, broken: [] } satisfies ImportReport);
    const { onImported } = show("import", { importReferences });
    pick("TY  - JOUR\nER  - \n");
    expect(await screen.findByShadowText(/Nada novo/)).toBeTruthy();
    expect(onImported).not.toHaveBeenCalled();
  });

  it("lists every note an import could not trash, each with a way to open it", async () => {
    const notes = Array.from({ length: 7 }, (_, i) => ({ id: `n${i}`, title: i === 6 ? "" : "Mesmo título" }));
    const importReferences = vi.fn().mockRejectedValue({
      code: "import_left_notes",
      params: { count: 7 },
      cause: { code: "not_found", params: { detail: "pasta" } },
      notes,
    });
    const { onOpenNote, onChanged, onLeft } = show("import", { importReferences });
    pick("@article{a, title={A}}");
    expect(await screen.findByShadowText(/listadas abaixo/)).toBeTruthy();
    // The folder's list is refreshed, as the notes are still there, and
    // the notes go to the workspace, which keeps them past this opening.
    expect(onChanged).toHaveBeenCalled();
    expect(onLeft).toHaveBeenCalledWith("f1", notes);
    fireEvent.click(screen.getByShadowText(t("references:left_notes", { count: 7 })));
    const open = screen.getAllByShadowRole("button", { name: /^Abrir “/ });
    expect(open).toHaveLength(7);
    // A note whose text was never written has no title yet.
    expect(screen.getByShadowRole("button", { name: `Abrir “${t("notes:untitled")}”` })).toBeTruthy();
    fireEvent.click(open[6]);
    expect(onOpenNote).toHaveBeenCalledWith("n6");
  });

  it("shows the reason a file was refused", async () => {
    const importReferences = vi.fn().mockRejectedValue({ code: "import_unknown_format" });
    show("import", { importReferences });
    pick("texto qualquer");
    expect(await screen.findByShadowText(t("errors:import_unknown_format"))).toBeTruthy();
  });

  it("refuses a file over the limit without reading it", async () => {
    const importReferences = vi.fn();
    show("import", { importReferences });
    pick("@article{a, title={A}}", MAX_IMPORT_BYTES + 1);
    expect(await screen.findByShadowText(t("errors:import_too_large", { megabytes: 20 }))).toBeTruthy();
    expect(importReferences).not.toHaveBeenCalled();
  });

  it("refuses a file that is not UTF-8 instead of garbling its accents", async () => {
    const importReferences = vi.fn();
    show("import", { importReferences });
    // "@article{a, title={Coração}}" saved in Windows-1252: ç = 0xE7, ã = 0xE3.
    const latin1 = new Uint8Array([
      ...new TextEncoder().encode("@article{a, title={Cora"),
      0xe7,
      0xe3,
      ...new TextEncoder().encode("o}}"),
    ]);
    pick(latin1);
    expect(await screen.findByShadowText(t("references:not_utf8"))).toBeTruthy();
    expect(importReferences).not.toHaveBeenCalled();
  });

  it("reads accents in a UTF-8 file as they are", async () => {
    const importReferences = vi.fn().mockResolvedValue({ format: "bibtex", added: [], duplicates: 0, broken: [] });
    show("import", { importReferences });
    pick(new TextEncoder().encode("@article{a, title={Coração}}"));
    await waitFor(() => expect(importReferences).toHaveBeenCalledWith("f1", "@article{a, title={Coração}}"));
  });

  it("exports in the chosen format and copies it", async () => {
    const exportReferences = vi.fn().mockResolvedValue({ text: "TY  - JOUR\r\nER  - \r\n", leftOut: 0 });
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    show("export", { exportReferences });
    fireEvent.click(screen.getByShadowRole("button", { name: "RIS" }));
    fireEvent.click(screen.getByShadowText(t("references:copy")));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("TY  - JOUR\r\nER  - \r\n"));
    expect(exportReferences).toHaveBeenCalledWith("f1", "ris", false);
    expect(await screen.findByShadowText(t("references:copied"))).toBeTruthy();
  });

  it("does not show a copy from an earlier opening in the next one", async () => {
    let finish: () => void = () => {};
    const writeText = vi.fn(() => new Promise<void>((r) => (finish = r)));
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const exportReferences = vi.fn().mockResolvedValue({ text: "@article{a}", leftOut: 0 });
    const api = { exportReferences } as unknown as Api;
    const view = (f: Folder | null) => (
      <ApiContext.Provider value={api}>
        <ReferencesDialog mode="export" folder={f} onClose={() => {}} onImported={() => {}} />
      </ApiContext.Provider>
    );
    const { rerender } = render(view(folder));
    fireEvent.click(screen.getByShadowText(t("references:copy")));
    await waitFor(() => expect(writeText).toHaveBeenCalled());
    // Closed and opened again while the clipboard was still busy.
    rerender(view(null));
    rerender(view(folder));
    finish();
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByShadowText(t("references:copied"))).toBeNull();
  });

  it("keeps the other buttons off until the copy reaches the clipboard", async () => {
    let finish: () => void = () => {};
    const writeText = vi.fn(() => new Promise<void>((r) => (finish = r)));
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const saveReferences = vi.fn().mockResolvedValue({ path: "/tmp/Artigos.bib", leftOut: 0 });
    show("export", { exportReferences: vi.fn().mockResolvedValue({ text: "@article{a}", leftOut: 0 }), saveReferences });
    fireEvent.click(screen.getByShadowText(t("references:copy")));
    await waitFor(() => expect(writeText).toHaveBeenCalled());
    const save = screen.getByShadowRole("button", { name: t("references:save") });
    expect(save.hasAttribute("disabled")).toBe(true);
    finish();
    await waitFor(() => expect(save.hasAttribute("disabled")).toBe(false));
  });

  it("does not change the format while an export is on its way", async () => {
    let finish: (out: ReferencesText) => void = () => {};
    const exportReferences = vi.fn(() => new Promise<ReferencesText>((r) => (finish = r)));
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    show("export", { exportReferences });
    fireEvent.click(screen.getByShadowText(t("references:copy")));
    await waitFor(() => expect(exportReferences).toHaveBeenCalledWith("f1", "bibtex", false));
    const ris = screen.getByShadowRole("button", { name: "RIS" }) as HTMLButtonElement;
    expect(ris.disabled).toBe(true);
    fireEvent.click(ris);
    finish({ text: "@article{a}", leftOut: 0 });
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("@article{a}"));
    expect(screen.getByShadowRole("button", { name: "BibTeX" }).getAttribute("aria-pressed")).toBe("true");
  });

  it("copies without the sensitive notes' references, and puts them in only when asked", async () => {
    const exportReferences = vi
      .fn()
      .mockResolvedValueOnce({ text: "@article{a}", leftOut: 2 })
      .mockResolvedValueOnce({ text: "@article{a}\n@article{b}", leftOut: 0 });
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    render(
      <ApiContext.Provider value={{ exportReferences } as unknown as Api}>
        <SensitiveOpenContext.Provider value={true}>
          <ReferencesDialog mode="export" folder={folder} onClose={() => {}} onImported={() => {}} />
        </SensitiveOpenContext.Provider>
      </ApiContext.Provider>,
    );
    fireEvent.click(screen.getByShadowText(t("references:copy")));
    expect(await screen.findByShadowText(/2 referências de notas sensíveis ficaram de fora\./)).toBeTruthy();
    expect(exportReferences).toHaveBeenLastCalledWith("f1", "bibtex", false);
    const include = screen.getByShadowRole("button", { name: "Incluir mesmo assim" });
    await waitFor(() => expect(include.hasAttribute("disabled")).toBe(false));
    fireEvent.click(include);
    await waitFor(() => expect(exportReferences).toHaveBeenLastCalledWith("f1", "bibtex", true));
    await waitFor(() => expect(writeText).toHaveBeenLastCalledWith("@article{a}\n@article{b}"));
    expect(screen.queryByShadowText(/ficaram de fora/)).toBeNull();
  });

  it("puts nothing on the clipboard when the dialog closes while the password is checked", async () => {
    const exportReferences = vi.fn().mockResolvedValue({ text: "@article{a}", leftOut: 1 });
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    let finish: () => void = () => {};
    const unlock = vi.fn(() => new Promise<void>((done) => (finish = done)));
    // The dialog's content stays up through its closing animation; here
    // the animation never ends, so the notice could only go with `open`.
    const ui = (shown: boolean) => (
      <ApiContext.Provider value={{ exportReferences } as unknown as Api}>
        <SensitiveOpenContext.Provider value={false}>
          <SensitiveUnlockContext.Provider value={unlock}>
            <ReferencesDialog mode="export" folder={shown ? folder : null} onClose={() => {}} onImported={() => {}} />
          </SensitiveUnlockContext.Provider>
        </SensitiveOpenContext.Provider>
      </ApiContext.Provider>
    );
    const { rerender } = render(ui(true));
    fireEvent.click(screen.getByShadowText(t("references:copy")));
    // The button waits while the copy is still on its way.
    const include = await screen.findByShadowRole("button", { name: "Incluir mesmo assim" });
    await waitFor(() => expect(include.hasAttribute("disabled")).toBe(false));
    fireEvent.click(include);
    const input = (await screen.findAllByShadowLabelText(/senha/i, { selector: "input" }))[0];
    fireEvent.input(input, { target: { value: "certa" } });
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir" }));
    await waitFor(() => expect(unlock).toHaveBeenCalled());
    rerender(ui(false));
    await act(async () => finish());
    expect(exportReferences).toHaveBeenCalledTimes(1);
    expect(writeText).toHaveBeenCalledTimes(1);
  });

  it("saves the export to Downloads and says where", async () => {
    const saveReferences = vi.fn().mockResolvedValue({ path: "/home/ana/Downloads/Artigos (2).json", leftOut: 0 });
    show("export", { saveReferences });
    fireEvent.click(screen.getByShadowRole("button", { name: "CSL-JSON" }));
    fireEvent.click(screen.getByShadowText(t("references:save")));
    await waitFor(() => expect(saveReferences).toHaveBeenCalledWith("f1", "csl-json", "Artigos.json", false));
    expect(await screen.findByShadowText(/Artigos \(2\)\.json/)).toBeTruthy();
  });

  it("names the saved file after the folder", () => {
    expect(exportName("Artigos", "bibtex")).toBe("Artigos.bib");
    expect(exportName("Cardio/IC: 2024?", "ris")).toBe("CardioIC 2024.ris");
    expect(exportName(" .. ", "csl-json")).toBe("referencias.json");
  });
});
