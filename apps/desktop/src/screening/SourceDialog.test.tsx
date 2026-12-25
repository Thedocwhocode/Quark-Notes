// Checks the dialog of one search: a save sends only the fields typed in,
// so a rename another device made while it was open survives a change of
// date here; the fields stay fixed while an import runs; and the notes a
// failed import could not trash are listed, each with a way to open it.
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { SourceDialog, type SourceTarget } from "./SourceDialog";
import { fakeApi } from "../test/app";
import { findDialog } from "../test/dialog";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { ScreeningSource } from "../lib/types";

const PUBMED: ScreeningSource = { id: "s1", name: "PubMed", date: "2026-03-02", format: "ris", found: 3 };

/** The dialog on `target`, with the callbacks it reports to; `again`
 * shows it once more on another target, as the editor does when the view
 * changes. */
function show(target: SourceTarget, extra: Partial<Api> = {}) {
  const api = fakeApi(extra);
  const calls = {
    onClose: vi.fn(),
    flush: vi.fn(() => Promise.resolve(true)),
    onImported: vi.fn(),
    onLeft: vi.fn(),
    onOpenNote: vi.fn(),
    onSave: vi.fn(),
    onRemove: vi.fn(),
  };
  const dialog = (t: SourceTarget) => (
    <ApiContext.Provider value={api}>
      <SourceDialog noteId="t1" target={t} {...calls} />
    </ApiContext.Provider>
  );
  const { rerender } = render(dialog(target));
  return { ...calls, again: (t: SourceTarget) => rerender(dialog(t)) };
}

/** Picks `text` as the search's file. */
const pick = (text: string) =>
  fireEvent.change(screen.getByTestId("arquivo-da-busca"), {
    target: { files: [new File([text], "busca.ris", { type: "text/plain" })] },
  });

/** Fills in an Embase search of Feb 28 in the new-import dialog and picks
 * a one-record file; returns the dialog. */
async function importEmbase() {
  const dialog = await findDialog("Importar busca");
  fireEvent.input(within(dialog).getByShadowLabelText("Base"), { target: { value: "Embase" } });
  fireEvent.input(within(dialog).getByShadowLabelText("Dia da busca"), { target: { value: "2026-02-28" } });
  pick("TY  - JOUR\nER  - \n");
  return dialog;
}

describe("the dialog of a search", () => {
  it("keeps another device's rename when only the date is changed here", async () => {
    const { onSave, again } = show({ kind: "edit", source: PUBMED });
    const dialog = await findDialog("Busca");
    fireEvent.input(within(dialog).getByShadowLabelText("Dia da busca"), { target: { value: "2026-03-05" } });
    // Another device renames the search while the dialog is open.
    again({ kind: "edit", source: { ...PUBMED, name: "PubMed/MEDLINE" } });
    await waitFor(() =>
      expect((within(dialog).getByShadowLabelText("Base") as HTMLInputElement).value).toBe("PubMed/MEDLINE"),
    );
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Salvar" }));
    expect(onSave).toHaveBeenCalledWith("s1", "PubMed/MEDLINE", "2026-03-05");
  });

  it("keeps a name typed here over another device's rename", async () => {
    const { onSave, again } = show({ kind: "edit", source: PUBMED });
    const dialog = await findDialog("Busca");
    fireEvent.input(within(dialog).getByShadowLabelText("Base"), { target: { value: "Medline" } });
    again({ kind: "edit", source: { ...PUBMED, name: "PubMed/MEDLINE", date: "2026-03-04" } });
    // The date was not typed in, so it follows the other device.
    await waitFor(() =>
      expect((within(dialog).getByShadowLabelText("Dia da busca") as HTMLInputElement).value).toBe("2026-03-04"),
    );
    expect((within(dialog).getByShadowLabelText("Base") as HTMLInputElement).value).toBe("Medline");
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Salvar" }));
    expect(onSave).toHaveBeenCalledWith("s1", "Medline", "2026-03-04");
  });

  it("fixes the name and date while an import runs", async () => {
    let finish: (v: unknown) => void = () => {};
    const screeningImport = vi.fn(() => new Promise((resolve) => (finish = resolve)));
    const { onImported } = show({ kind: "new" }, { screeningImport } as Partial<Api>);
    const dialog = await importEmbase();
    await waitFor(() => expect(screeningImport).toHaveBeenCalledWith("t1", "Embase", "2026-02-28", "TY  - JOUR\nER  - \n"));
    expect(within(dialog).getByShadowLabelText("Base").hasAttribute("disabled")).toBe(true);
    expect(within(dialog).getByShadowLabelText("Dia da busca").hasAttribute("disabled")).toBe(true);
    finish({ format: "ris", found: 1, added: 1, duplicates: 0, new_articles: 1 });
    await waitFor(() => expect(onImported).toHaveBeenCalled());
  });

  it("takes the day as the language writes it, says it in words and stores it the vault's way", async () => {
    const { onSave } = show({ kind: "edit", source: PUBMED });
    const dialog = await findDialog("Busca");
    const day = within(dialog).getByShadowLabelText("Dia da busca");
    fireEvent.input(day, { target: { value: "31/02/2026" } });
    await waitFor(() => expect(within(dialog).getByShadowRole("button", { name: "Salvar" }).hasAttribute("disabled")).toBe(true));
    fireEvent.input(day, { target: { value: "05/03/2026" } });
    expect(await screen.findByShadowText("5 de março de 2026")).toBeTruthy();
    fireEvent.click(within(dialog).getByShadowRole("button", { name: "Salvar" }));
    expect(onSave).toHaveBeenCalledWith("s1", "PubMed", "2026-03-05");
  });

  it("says the very day it stores, also where the clocks skipped that day", async () => {
    // Samoa crossed the date line: there, 30 December 2011 never was.
    vi.stubEnv("TZ", "Pacific/Apia");
    try {
      expect(new Date("2011-12-30T12:00:00").getDate()).toBe(31);
      show({ kind: "edit", source: PUBMED });
      const dialog = await findDialog("Busca");
      fireEvent.input(within(dialog).getByShadowLabelText("Dia da busca"), { target: { value: "30/12/2011" } });
      expect(await screen.findByShadowText("30 de dezembro de 2011")).toBeTruthy();
    } finally {
      vi.unstubAllEnvs();
    }
  });

  it("lists the notes a failed import could not trash", async () => {
    const notes = [
      { id: "n1", title: "Sono e pressão" },
      { id: "n2", title: "" },
    ];
    const screeningImport = vi.fn().mockRejectedValue({
      code: "import_left_notes",
      params: { count: 2 },
      cause: { code: "not_found", params: { detail: "pasta" } },
      notes,
    });
    const { onLeft, onOpenNote, onClose, onImported } = show({ kind: "new" }, { screeningImport });
    const dialog = await importEmbase();
    expect(await screen.findByShadowText(/listadas abaixo/)).toBeTruthy();
    expect(onLeft).toHaveBeenCalledWith(notes);
    expect(onImported).not.toHaveBeenCalled();
    // The fields are free again once the import stopped.
    expect(within(dialog).getByShadowLabelText("Base").hasAttribute("disabled")).toBe(false);
    fireEvent.click(screen.getByShadowText("Ver as 2 notas que ficaram"));
    fireEvent.click(screen.getByShadowRole("button", { name: "Abrir “Sono e pressão”" }));
    expect(onClose).toHaveBeenCalled();
    expect(onOpenNote).toHaveBeenCalledWith("n1");
    // While the import runs again, the notes cannot be opened: leaving the
    // dialog would hide how the second try ends.
    screeningImport.mockReturnValue(new Promise(() => {}));
    pick("TY  - JOUR\nER  - \n");
    const open = () => screen.getByShadowRole("button", { name: "Abrir “Sono e pressão”" });
    await waitFor(() => expect(open().hasAttribute("disabled")).toBe(true));
  });
});
