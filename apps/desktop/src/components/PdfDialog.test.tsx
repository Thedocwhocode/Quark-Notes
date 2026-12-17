import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { AttachmentInfo, Folder, NoteSummary, PdfAdded } from "../lib/types";
import { t } from "../i18n";
import { MAX_PDF_BYTES, PdfDialog, pdfOutcome } from "./PdfDialog";

const folder: Folder = { id: "f1", parent_id: null, name: "Artigos", sort: 0, icon: null, color: null, sensitive: false };

const note = (id: string, title = id): NoteSummary => ({
  id,
  folder_id: "f1",
  kind: "doc",
  title,
  excerpt: "",
  pinned: false,
  created_at: 0,
  updated_at: 0,
  trashed: false, sensitive: false, guarded: false,
});

const attachment: AttachmentInfo = {
  id: "a1",
  note_id: "n1",
  name: "estatinas.pdf",
  size: 2048,
  mime: "application/pdf",
  doi: "10.5555/stat",
  created_at: 0,
};

function show(extra: Partial<Api>) {
  const onAdded = vi.fn();
  const onChanged = vi.fn();
  const onOpenNote = vi.fn();
  const onRecordChanged = vi.fn();
  render(
    <ApiContext.Provider value={extra as unknown as Api}>
      <PdfDialog
        folder={folder}
        onClose={() => {}}
        onAdded={onAdded}
        onChanged={onChanged}
        onOpenNote={onOpenNote}
        onRecordChanged={onRecordChanged}
      />
    </ApiContext.Provider>,
  );
  return { onAdded, onChanged, onOpenNote, onRecordChanged };
}

function pick(size?: number) {
  const input = screen.getByTestId("arquivo-pdf") as HTMLInputElement;
  const file = new File([new Uint8Array([37, 80, 68, 70, 45])], "estatinas.pdf", { type: "application/pdf" });
  if (size !== undefined) Object.defineProperty(file, "size", { value: size });
  fireEvent.change(input, { target: { files: [file] } });
}

afterEach(() => vi.restoreAllMocks());

describe("PDF dialog", () => {
  it("names the note left in the folder when the file could not be kept, and opens it", async () => {
    // The reference was made, the file could not be kept and the note
    // could not go back to the trash: the folder has a note nobody asked for.
    const addPdf = vi.fn().mockRejectedValue({
      code: "import_left_notes",
      params: { count: 1 },
      cause: { code: "not_found", params: { detail: "pasta" } },
      notes: [{ id: "n7", title: "Estatinas e o coração" }],
    });
    const { onChanged, onOpenNote, onAdded } = show({ addPdf });
    pick();
    expect(await screen.findByShadowText(/O PDF não foi guardado .*“Estatinas e o coração”.*Abra-a e apague-a/)).toBeTruthy();
    // Not the words of a references import, which this was not.
    expect(screen.queryByShadowText(/A importação parou/)).toBeNull();
    expect(onChanged).toHaveBeenCalledTimes(1);
    expect(onAdded).not.toHaveBeenCalled();
    fireEvent.click(screen.getByShadowRole("button", { name: t("attachments:open_note") }));
    expect(onOpenNote).toHaveBeenCalledWith("n7", false);
  });

  it("says that a second PDF of an article that already has one is not kept, and how to recover a damaged one", () => {
    expect(t("attachments:add_body", { folder: "Artigos" })).toMatch(/se ela já tem um PDF do artigo, nada é guardado de novo/);
    // The same file is refused while the damaged copy is still kept, so it
    // has to be removed first.
    expect(t("errors:attachment_damaged")).toMatch(/Remova-o e anexe-o de novo/);
  });

  it("adds the chosen file to the folder, says what happened and opens the note", async () => {
    const r: PdfAdded = {
      outcome: "kept",
      note: note("n1", "Estatinas e o coração"),
      attachment,
      new_note: true,
      doi_from: "metadata",
      printed_doi: null,
    };
    const addPdf = vi.fn().mockResolvedValue(r);
    const { onAdded, onOpenNote } = show({ addPdf });
    pick();
    await waitFor(() => expect(onAdded).toHaveBeenCalledWith(r));
    expect(addPdf).toHaveBeenCalledWith("f1", "estatinas.pdf", new Uint8Array([37, 80, 68, 70, 45]));
    expect(await screen.findByShadowText(/Nota criada para “Estatinas e o coração”/)).toBeTruthy();
    expect(screen.getByShadowText(/O DOI veio dos dados do PDF/)).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: t("attachments:open_note") }));
    expect(onOpenNote).toHaveBeenCalledWith("n1", false);
  });

  it("does not refresh the list when the vault already had the article", async () => {
    const addPdf = vi.fn().mockResolvedValue({
      outcome: "already_kept",
      note: note("n9", "Já guardado"),
      attachment,
      same_file: false,
    } satisfies PdfAdded);
    const { onAdded } = show({ addPdf });
    pick();
    expect(await screen.findByShadowText(/Este artigo já está no cofre, em “Já guardado”/)).toBeTruthy();
    expect(onAdded).not.toHaveBeenCalled();
  });

  it("says when the note that already has the file is in the trash, and opens it there", async () => {
    const addPdf = vi.fn().mockResolvedValue({
      outcome: "already_kept",
      note: { ...note("n9", "Na lixeira"), trashed: true },
      attachment,
      same_file: true,
    } satisfies PdfAdded);
    const { onOpenNote } = show({ addPdf });
    pick();
    expect(await screen.findByShadowText(new RegExp(t("attachments:already_in_trash").slice(0, 30)))).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: t("attachments:open_note") }));
    expect(onOpenNote).toHaveBeenCalledWith("n9", true);
  });

  it("refuses a file over the limit without reading it", async () => {
    const addPdf = vi.fn();
    show({ addPdf });
    pick(MAX_PDF_BYTES + 1);
    expect(await screen.findByShadowText(t("errors:attachment_too_large", { megabytes: 100 }))).toBeTruthy();
    expect(addPdf).not.toHaveBeenCalled();
  });

  it("shows the reason a file was refused", async () => {
    const addPdf = vi.fn().mockRejectedValue({ code: "attachment_not_pdf" });
    show({ addPdf });
    pick();
    expect(await screen.findByShadowText(t("errors:attachment_not_pdf"))).toBeTruthy();
  });
});

describe("pdfOutcome", () => {
  it("names a note without a title as untitled and says where the DOI came from", () => {
    const text = pdfOutcome(
      { outcome: "kept", note: note("n1", "  "), attachment, new_note: false, doi_from: "metadata", printed_doi: null },
      t,
    );
    expect(text).toContain(`“${t("notes:untitled")}”`);
    expect(text).toContain(t("attachments:doi_from_metadata"));
    // A DOI only printed on the page is shown for the person to check.
    const printed = pdfOutcome(
      { outcome: "kept", note: note("n1", "A"), attachment, new_note: true, doi_from: null, printed_doi: "10.1000/x" },
      t,
    );
    expect(printed).toContain(t("attachments:doi_printed", { doi: "10.1000/x" }));
    expect(printed).toContain("10.1000/x");
    expect(
      pdfOutcome({ outcome: "already_kept", note: note("n1", "A"), attachment, same_file: true }, t),
    ).toBe(t("attachments:already_same_file", { title: "A" }));
  });

  it("puts the printed DOI on the record only when the person adds it", async () => {
    const printed: PdfAdded = {
      outcome: "kept",
      note: note("n1", "estatinas"),
      attachment,
      new_note: true,
      doi_from: null,
      printed_doi: "10.5555/stat",
    };
    const view = {
      title: "estatinas",
      title_from_file: true,
      authors: [],
      journal: "",
      year: null,
      doi: "10.5555/stat",
      doi_invalid: false,
      volume: "",
      issue: "",
      pages: "",
      publisher: "",
      study: null,
    };
    const referenceUseDoi = vi.fn().mockResolvedValue({ set: ["doi"], dropped: [], reference: view });
    const { onRecordChanged } = show({ addPdf: vi.fn().mockResolvedValue(printed), referenceUseDoi });
    pick();
    const add = await screen.findByShadowRole("button", { name: t("reference:use_doi") });
    expect(referenceUseDoi).not.toHaveBeenCalled();
    fireEvent.click(add);
    expect(await screen.findByShadowText(t("reference:doi_added", { doi: "10.5555/stat" }))).toBeTruthy();
    expect(referenceUseDoi).toHaveBeenCalledWith("n1", "10.5555/stat");
    expect(onRecordChanged).toHaveBeenCalledWith("n1");
    expect(screen.queryByShadowRole("button", { name: t("reference:use_doi") })).toBeNull();
  });

  it("keeps a DOI the record already has and says so", async () => {
    const printed: PdfAdded = {
      outcome: "kept",
      note: note("n1", "estatinas"),
      attachment,
      new_note: false,
      doi_from: null,
      printed_doi: "10.1000/cited",
    };
    const view = {
      title: "Estatinas",
      title_from_file: false,
      authors: [],
      journal: "",
      year: null,
      doi: "10.5555/stat",
      doi_invalid: false,
      volume: "",
      issue: "",
      pages: "",
      publisher: "",
      study: null,
    };
    const referenceUseDoi = vi.fn().mockResolvedValue({ set: [], dropped: [], reference: view });
    const { onRecordChanged } = show({ addPdf: vi.fn().mockResolvedValue(printed), referenceUseDoi });
    pick();
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:use_doi") }));
    expect(await screen.findByShadowText(t("reference:doi_kept", { doi: "10.5555/stat" }))).toBeTruthy();
    expect(onRecordChanged).not.toHaveBeenCalled();
  });

  it("offers no DOI to add when the metadata gave one", async () => {
    const r: PdfAdded = {
      outcome: "kept",
      note: note("n1"),
      attachment,
      new_note: true,
      doi_from: "metadata",
      printed_doi: null,
    };
    show({ addPdf: vi.fn().mockResolvedValue(r) });
    pick();
    expect(await screen.findByShadowText(pdfOutcome(r, t))).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: t("reference:use_doi") })).toBeNull();
  });
});
