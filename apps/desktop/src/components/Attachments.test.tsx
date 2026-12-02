import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { AttachmentInfo } from "../lib/types";
import { t } from "../i18n";
import { AttachPdfButton, AttachmentsBar, sizeText } from "./Attachments";
import { MAX_PDF_BYTES } from "./PdfDialog";

const att = (id: string, note_id = "n1"): AttachmentInfo => ({
  id,
  note_id,
  name: `${id}.pdf`,
  size: 3 * 1024 * 1024,
  doi: null,
  created_at: 0,
});

function bar(extra: Partial<Api>, props: { noteId?: string; readOnly?: boolean } = {}) {
  const onNotice = vi.fn();
  const onError = vi.fn();
  const api = extra as unknown as Api;
  const view = render(
    <ApiContext.Provider value={api}>
      <AttachmentsBar noteId={props.noteId ?? "n1"} version={0} readOnly={props.readOnly} onNotice={onNotice} onError={onError} />
    </ApiContext.Provider>,
  );
  const rerender = (noteId: string) =>
    view.rerender(
      <ApiContext.Provider value={api}>
        <AttachmentsBar noteId={noteId} version={0} onNotice={onNotice} onError={onError} />
      </ApiContext.Provider>,
    );
  return { onNotice, onError, rerender, view };
}

afterEach(() => vi.restoreAllMocks());

describe("attachments bar", () => {
  it("shows nothing for a note without PDFs", async () => {
    const attachments = vi.fn().mockResolvedValue([]);
    const { view } = bar({ attachments });
    await waitFor(() => expect(attachments).toHaveBeenCalledWith("n1"));
    expect(view.container.textContent).toBe("");
  });

  it("saves a copy and says where it went", async () => {
    const saveAttachment = vi.fn().mockResolvedValue("/home/a/Downloads/a1.pdf");
    const { onNotice } = bar({ attachments: vi.fn().mockResolvedValue([att("a1")]), saveAttachment });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) }));
    await waitFor(() => expect(onNotice).toHaveBeenCalledWith(t("attachments:saved", { path: "/home/a/Downloads/a1.pdf" })));
    expect(saveAttachment).toHaveBeenCalledWith("a1");
  });

  it("removes a PDF only after the person confirms", async () => {
    const removeAttachment = vi.fn().mockResolvedValue(undefined);
    bar({ attachments: vi.fn().mockResolvedValue([att("a1"), att("a2")]), removeAttachment });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:remove_label", { name: "a1.pdf" }) }));
    expect(removeAttachment).not.toHaveBeenCalled();
    const confirm = await screen.findAllByShadowRole("button", { name: t("attachments:remove") });
    fireEvent.click(confirm[confirm.length - 1]);
    await waitFor(() => expect(removeAttachment).toHaveBeenCalledWith("a1"));
    await waitFor(() =>
      expect(screen.queryByShadowRole("button", { name: t("attachments:remove_label", { name: "a1.pdf" }) })).toBeNull(),
    );
    expect(screen.getByShadowRole("button", { name: t("attachments:remove_label", { name: "a2.pdf" }) })).toBeTruthy();
  });

  it("offers no removal on a note shared to read only", async () => {
    bar({ attachments: vi.fn().mockResolvedValue([att("a1")]) }, { readOnly: true });
    expect(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) })).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: t("attachments:remove_label", { name: "a1.pdf" }) })).toBeNull();
  });

  it("never shows a list that arrives after another note was opened", async () => {
    let late: (l: AttachmentInfo[]) => void = () => {};
    const attachments = vi.fn((id: string) =>
      id === "n1" ? new Promise<AttachmentInfo[]>((r) => (late = r)) : Promise.resolve([att("b1", "n2")]),
    );
    const { rerender } = bar({ attachments });
    rerender("n2");
    expect(await screen.findByShadowText("b1.pdf")).toBeTruthy();
    late([att("a1")]);
    await new Promise((r) => setTimeout(r, 0));
    expect(screen.queryByShadowText("a1.pdf")).toBeNull();
  });
});

describe("attach button", () => {
  function button(extra: Partial<Api>) {
    const onDone = vi.fn();
    const onError = vi.fn();
    render(
      <ApiContext.Provider value={extra as unknown as Api}>
        <AttachPdfButton noteId="n1" onDone={onDone} onError={onError} />
      </ApiContext.Provider>,
    );
    return { onDone, onError };
  }
  const pick = (size?: number) => {
    const file = new File([new Uint8Array([37, 80, 68, 70])], "artigo.pdf");
    if (size !== undefined) Object.defineProperty(file, "size", { value: size });
    fireEvent.change(screen.getByTestId("anexar-pdf"), { target: { files: [file] } });
  };

  it("attaches the file to the note and says what happened", async () => {
    const r = {
      outcome: "kept",
      note: { id: "n1", folder_id: null, kind: "doc", title: "Nota", excerpt: "", pinned: false, created_at: 0, updated_at: 0, trashed: false },
      attachment: att("a1"),
      new_note: false,
      doi_from: null,
    };
    const attachPdf = vi.fn().mockResolvedValue(r);
    const { onDone } = button({ attachPdf });
    pick();
    await waitFor(() => expect(onDone).toHaveBeenCalledWith(r, t("attachments:kept_on_note", { title: "Nota" })));
    expect(attachPdf).toHaveBeenCalledWith("n1", "artigo.pdf", new Uint8Array([37, 80, 68, 70]));
  });

  it("refuses a file over the limit without reading it", async () => {
    const attachPdf = vi.fn();
    const { onError } = button({ attachPdf });
    pick(MAX_PDF_BYTES + 1);
    await waitFor(() => expect(onError).toHaveBeenCalledWith(t("errors:attachment_too_large", { megabytes: 100 })));
    expect(attachPdf).not.toHaveBeenCalled();
  });
});

describe("sizeText", () => {
  it("reads KB under a megabyte and MB above", () => {
    expect(sizeText(10, "pt-BR")).toBe("1 KB");
    expect(sizeText(512 * 1024, "pt-BR")).toBe("512 KB");
    expect(sizeText(3.5 * 1024 * 1024, "pt-BR")).toBe("3,5 MB");
  });
});
