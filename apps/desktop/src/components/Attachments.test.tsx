import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { AntivirusInfo, AttachmentInfo, IncomingAttachment, SaveOutcome } from "../lib/types";
import { t } from "../i18n";
import { AttachImageButton, AttachPdfButton, AttachmentsBar, heldText, imageOutcome, incomingNews } from "./Attachments";
import { ImageUnreadable, MAX_IMAGE_INPUT_BYTES, toPng } from "../lib/image";

// The window's redrawing of a picture needs a real canvas; here it is
// stood in for, test by test.
vi.mock("../lib/image", async (original) => ({
  ...(await original<typeof import("../lib/image")>()),
  toPng: vi.fn(),
}));
import { noteSaves } from "../lib/noteSaves";
import { sizeText } from "../lib/size";
import { MAX_PDF_BYTES } from "./PdfDialog";

const coming = (id: string, received: number, interrupted: boolean): IncomingAttachment => ({
  id,
  note_id: "n1",
  name: `${id}.pdf`,
  size: 4 * 1024 * 1024,
  received,
  pieces: 4,
  interrupted,
  created_at: 0,
});

const att = (id: string, note_id = "n1"): AttachmentInfo => ({
  id,
  note_id,
  name: `${id}.pdf`,
  size: 3 * 1024 * 1024,
  mime: "application/pdf",
  doi: null,
  created_at: 0,
});

/** What the app answers for a copy saved in Downloads. */
const saved = (path = "/home/a/Downloads/a1.pdf"): SaveOutcome => ({ kind: "saved", path });

function bar(extra: Partial<Api>, props: { noteId?: string; readOnly?: boolean; onRead?: (a: AttachmentInfo) => void } = {}) {
  const onNotice = vi.fn();
  const onError = vi.fn();
  const api = {
    incomingAttachments: vi.fn().mockResolvedValue([]),
    antivirusInfo: vi.fn().mockResolvedValue(null),
    ...extra,
  } as unknown as Api;
  const view = render(
    <ApiContext.Provider value={api}>
      <AttachmentsBar
        noteId={props.noteId ?? "n1"}
        version={0}
        readOnly={props.readOnly}
        onNotice={onNotice}
        onError={onError}
        onRead={props.onRead}
      />
    </ApiContext.Provider>,
  );
  const rerender = (noteId: string, version = 0) =>
    view.rerender(
      <ApiContext.Provider value={api}>
        <AttachmentsBar noteId={noteId} version={version} onNotice={onNotice} onError={onError} />
      </ApiContext.Provider>,
    );
  return { onNotice, onError, rerender, view };
}

afterEach(() => vi.restoreAllMocks());

async function confirmSave() {
  // Saving waits until the app has said whether there is an antivirus.
  await waitFor(async () => {
    const all = await screen.findAllByShadowRole("button", { name: t("attachments:save_confirm") });
    expect((all[all.length - 1] as HTMLButtonElement).disabled).toBe(false);
  });
  const confirm = await screen.findAllByShadowRole("button", { name: t("attachments:save_confirm") });
  fireEvent.click(confirm[confirm.length - 1]);
}

describe("attachments bar", () => {
  it("shows nothing for a note without PDFs", async () => {
    const attachments = vi.fn().mockResolvedValue([]);
    const { view } = bar({ attachments });
    await waitFor(() => expect(attachments).toHaveBeenCalledWith("n1"));
    expect(view.container.textContent).toBe("");
  });

  it("saves a copy only after warning that it leaves the vault unencrypted, and says where it went", async () => {
    const saveAttachment = vi.fn().mockResolvedValue(saved());
    const { onNotice } = bar({ attachments: vi.fn().mockResolvedValue([att("a1")]), saveAttachment });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) }));
    expect(await screen.findByShadowText(t("attachments:save_body", { name: "a1.pdf" }))).toBeTruthy();
    expect(saveAttachment).not.toHaveBeenCalled();
    await confirmSave();
    await waitFor(() => expect(onNotice).toHaveBeenCalledWith(t("attachments:saved", { path: "/home/a/Downloads/a1.pdf" })));
    expect(saveAttachment).toHaveBeenCalledWith("a1", false, false, false);
  });

  it("saves the clean copy by default and the original only when ticked, saying what it carries", async () => {
    const saveAttachment = vi.fn().mockResolvedValue(saved());
    bar({ attachments: vi.fn().mockResolvedValue([att("a1")]), saveAttachment });
    const open = async () =>
      fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) }));
    await open();
    expect(await screen.findByShadowText(t("attachments:save_clean_hint"))).toBeTruthy();
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: t("attachments:save_original") }));
    expect(await screen.findByShadowText(t("attachments:save_original_hint"))).toBeTruthy();
    await confirmSave();
    await waitFor(() => expect(saveAttachment).toHaveBeenCalledWith("a1", true, false, false));
    // The tick does not stay for the next copy.
    await waitFor(async () => expect(((await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) })) as HTMLButtonElement).disabled).toBe(false));
    await open();
    expect(await screen.findByShadowText(t("attachments:save_clean_hint"))).toBeTruthy();
    await confirmSave();
    await waitFor(() => expect(saveAttachment).toHaveBeenLastCalledWith("a1", false, false, false));
  });

  it("saves nothing when the warning is turned down", async () => {
    const saveAttachment = vi.fn().mockResolvedValue(saved());
    bar({ attachments: vi.fn().mockResolvedValue([att("a1")]), saveAttachment });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) }));
    const cancel = await screen.findAllByShadowRole("button", { name: t("ui:cancel") });
    fireEvent.click(cancel[cancel.length - 1]);
    await new Promise((r) => setTimeout(r, 0));
    expect(saveAttachment).not.toHaveBeenCalled();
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

  it("holds every row's buttons while one PDF is being saved or removed", async () => {
    let done: (o: SaveOutcome) => void = () => {};
    const saveAttachment = vi.fn(() => new Promise<SaveOutcome>((r) => (done = r)));
    bar({ attachments: vi.fn().mockResolvedValue([att("a1"), att("a2")]), saveAttachment });
    const button = (key: string, name: string) =>
      screen.getByShadowRole("button", { name: t(key, { name }) }) as HTMLButtonElement;
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) }));
    await confirmSave();
    // A removal started on the other row now would end while the save is
    // still running, and a later one would clear the first one's hold.
    await waitFor(() => expect(button("attachments:remove_label", "a2.pdf").disabled).toBe(true));
    expect(button("attachments:save_copy_label", "a2.pdf").disabled).toBe(true);
    expect(button("attachments:save_copy_label", "a1.pdf").disabled).toBe(true);
    done(saved());
    await waitFor(() => expect(button("attachments:remove_label", "a2.pdf").disabled).toBe(false));
  });

  it("shows a PDF on its way with how much came, and one left unfinished with why, with nothing to save or remove", async () => {
    bar({
      attachments: vi.fn().mockResolvedValue([]),
      incomingAttachments: vi.fn().mockResolvedValue([coming("c1", 1, false), coming("c2", 2, true)]),
    });
    expect(await screen.findByShadowText(t("attachments:incoming_progress", { percent: 25 }))).toBeTruthy();
    expect(screen.getByShadowText(t("attachments:incoming_interrupted"))).toBeTruthy();
    expect(screen.getByShadowText(t("attachments:incoming_interrupted_hint", { name: "c2.pdf" }))).toBeTruthy();
    expect(screen.getByShadowRole("listitem", { name: t("attachments:incoming_label", { name: "c1.pdf" }) })).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: t("attachments:save_copy_label", { name: "c1.pdf" }) })).toBeNull();
    expect(screen.queryByShadowRole("button", { name: t("attachments:remove_label", { name: "c2.pdf" }) })).toBeNull();
  });

  it("still lists the kept PDFs when the ones on their way cannot be read", async () => {
    const { onError } = bar({
      attachments: vi.fn().mockResolvedValue([att("a1")]),
      incomingAttachments: vi.fn().mockRejectedValue("falhou"),
    });
    expect(await screen.findByShadowText("a1.pdf")).toBeTruthy();
    await waitFor(() => expect(onError).toHaveBeenCalled());
  });

  it("offers no removal on a note shared to read only", async () => {
    bar({ attachments: vi.fn().mockResolvedValue([att("a1")]) }, { readOnly: true });
    expect(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) })).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: t("attachments:remove_label", { name: "a1.pdf" }) })).toBeNull();
  });

  it("opens a PDF in the reader, also on a note shared to read only, and offers no reader when none is given", async () => {
    const onRead = vi.fn();
    bar({ attachments: vi.fn().mockResolvedValue([att("a1")]) }, { readOnly: true, onRead });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:read_label", { name: "a1.pdf" }) }));
    expect(onRead).toHaveBeenCalledWith(att("a1"));
    // A bar given no reader shows no button for it.
    bar({ attachments: vi.fn().mockResolvedValue([att("a2")]) });
    await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a2.pdf" }) });
    expect(screen.queryByShadowRole("button", { name: t("attachments:read_label", { name: "a2.pdf" }) })).toBeNull();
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

  it("keeps a save question open while pieces of another PDF of the note come", async () => {
    const incomingAttachments = vi
      .fn()
      .mockResolvedValueOnce([coming("c1", 1, false)])
      .mockResolvedValue([coming("c1", 2, false)]);
    const { rerender } = bar({ attachments: vi.fn().mockResolvedValue([att("a1")]), incomingAttachments });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) }));
    expect(await screen.findByShadowText(t("attachments:save_body", { name: "a1.pdf" }))).toBeTruthy();
    // A piece came: the same note is read again.
    rerender("n1", 1);
    expect(await screen.findByShadowText(t("attachments:incoming_progress", { percent: 50 }))).toBeTruthy();
    expect(screen.getByShadowText(t("attachments:save_body", { name: "a1.pdf" }))).toBeTruthy();
    expect(screen.getByShadowText("a1.pdf")).toBeTruthy();
  });

  it("drops a question about a PDF that is gone when the note is read again", async () => {
    const attachments = vi.fn().mockResolvedValueOnce([att("a1")]).mockResolvedValue([]);
    const { rerender } = bar({ attachments });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:remove_label", { name: "a1.pdf" }) }));
    expect(await screen.findAllByShadowRole("button", { name: t("attachments:remove") })).not.toHaveLength(0);
    rerender("n1", 1);
    await waitFor(() => expect(screen.queryAllByShadowRole("button", { name: t("attachments:remove") })).toHaveLength(0));
  });

  it("tells a screen reader when a PDF on its way is left unfinished or goes on, and not of each piece", async () => {
    const incomingAttachments = vi
      .fn()
      .mockResolvedValueOnce([coming("c1", 1, false)])
      .mockResolvedValueOnce([coming("c1", 2, false)])
      .mockResolvedValueOnce([coming("c1", 2, true)])
      .mockResolvedValue([coming("c1", 3, false)]);
    const { rerender } = bar({ attachments: vi.fn().mockResolvedValue([]), incomingAttachments });
    const status = await screen.findByShadowRole("status");
    expect(await screen.findByShadowText(t("attachments:incoming_progress", { percent: 25 }))).toBeTruthy();
    expect(status.textContent).toBe("");
    rerender("n1", 1);
    expect(await screen.findByShadowText(t("attachments:incoming_progress", { percent: 50 }))).toBeTruthy();
    expect(status.textContent).toBe("");
    rerender("n1", 2);
    await waitFor(() => expect(status.textContent).toBe(t("attachments:incoming_now_interrupted", { name: "c1.pdf" })));
    rerender("n1", 3);
    await waitFor(() => expect(status.textContent).toBe(t("attachments:incoming_resumed", { name: "c1.pdf" })));
  });

  it("drops a pending save or removal question when another note opens", async () => {
    const saveAttachment = vi.fn().mockResolvedValue(saved());
    const removeAttachment = vi.fn().mockResolvedValue(undefined);
    let second: (l: AttachmentInfo[]) => void = () => {};
    const attachments = vi.fn((id: string) =>
      id === "n1" ? Promise.resolve([att("a1")]) : new Promise<AttachmentInfo[]>((r) => (second = r)),
    );
    const { rerender } = bar({ attachments, saveAttachment, removeAttachment });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) }));
    expect(await screen.findByShadowText(t("attachments:save_body", { name: "a1.pdf" }))).toBeTruthy();
    // Another note opens while the warning is up; its list comes later.
    rerender("n2");
    await act(async () => second([att("b1", "n2")]));
    expect(await screen.findByShadowText("b1.pdf")).toBeTruthy();
    expect(screen.queryByShadowText(t("attachments:save_body", { name: "a1.pdf" }))).toBeNull();
    expect(screen.queryAllByShadowRole("button", { name: t("attachments:save_confirm") })).toHaveLength(0);
    expect(saveAttachment).not.toHaveBeenCalled();
    expect(removeAttachment).not.toHaveBeenCalled();
  });
});

describe("the antivirus check before a copy is saved", () => {
  const clamav: AntivirusInfo = { name: "ClamAV", may_send: false };
  const defender: AntivirusInfo = { name: "Microsoft Defender", may_send: true };
  const openSave = async () =>
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) }));
  const scanBox = async (scanner: string) =>
    (await screen.findByShadowRole("checkbox", { name: t("attachments:scan", { scanner }) })) as HTMLInputElement;
  /** Saves a1.pdf with ClamAV's check ticked, as it comes; gives the bar's notice spy. */
  async function saveCheckedByClamav(saveAttachment: Api["saveAttachment"]) {
    const { onNotice } = bar({ attachments: vi.fn().mockResolvedValue([att("a1")]), saveAttachment, antivirusInfo: vi.fn().mockResolvedValue(clamav) });
    await openSave();
    await scanBox("ClamAV");
    await confirmSave();
    return onNotice;
  }

  it("checks with an antivirus that keeps the file here, ticked by default", async () => {
    const saveAttachment = vi.fn().mockResolvedValue(saved());
    bar({ attachments: vi.fn().mockResolvedValue([att("a1")]), saveAttachment, antivirusInfo: vi.fn().mockResolvedValue(clamav) });
    await openSave();
    expect((await scanBox("ClamAV")).checked).toBe(true);
    expect(await screen.findByShadowText(t("attachments:scan_local_hint", { scanner: "ClamAV" }))).toBeTruthy();
    await confirmSave();
    await waitFor(() => expect(saveAttachment).toHaveBeenCalledWith("a1", false, true, false));
  });

  it("asks before a check that may send the file to Microsoft, each time", async () => {
    const saveAttachment = vi.fn().mockResolvedValue(saved());
    bar({ attachments: vi.fn().mockResolvedValue([att("a1")]), saveAttachment, antivirusInfo: vi.fn().mockResolvedValue(defender) });
    await openSave();
    expect((await scanBox("Microsoft Defender")).checked).toBe(false);
    expect(await screen.findByShadowText(t("attachments:scan_may_send_hint", { scanner: "Microsoft Defender" }))).toBeTruthy();
    await confirmSave();
    await waitFor(() => expect(saveAttachment).toHaveBeenCalledWith("a1", false, false, false));
    // Ticked, the check runs and the app is told the person agreed to sending.
    await waitFor(async () => expect(((await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) })) as HTMLButtonElement).disabled).toBe(false));
    await openSave();
    const box = await scanBox("Microsoft Defender");
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    await confirmSave();
    await waitFor(() => expect(saveAttachment).toHaveBeenLastCalledWith("a1", false, true, true));
  });

  it("holds a flagged file back, says why, and saves it unchecked only when asked", async () => {
    const saveAttachment = vi
      .fn()
      .mockResolvedValueOnce({ kind: "flagged", scanner: "ClamAV", signature: "Eicar-Test-Signature" } satisfies SaveOutcome)
      .mockResolvedValueOnce(saved());
    const onNotice = await saveCheckedByClamav(saveAttachment);
    const said = t("attachments:held_flagged_named", { name: "a1.pdf", scanner: "ClamAV", signature: "Eicar-Test-Signature" });
    expect(await screen.findByShadowText(said)).toBeTruthy();
    expect(onNotice).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:held_save_anyway") }));
    await waitFor(() => expect(saveAttachment).toHaveBeenLastCalledWith("a1", false, false, false));
    await waitFor(() => expect(onNotice).toHaveBeenCalledWith(t("attachments:saved", { path: "/home/a/Downloads/a1.pdf" })));
  });

  it("keeps nothing when the person turns the held copy down", async () => {
    const saveAttachment = vi.fn().mockResolvedValue({ kind: "unchecked", reason: "failed" } satisfies SaveOutcome);
    const onNotice = await saveCheckedByClamav(saveAttachment);
    expect(await screen.findByShadowText(t("attachments:held_unchecked_failed", { name: "a1.pdf" }))).toBeTruthy();
    expect(await screen.findByShadowRole("button", { name: t("attachments:held_save_unchecked") })).toBeTruthy();
    const cancel = await screen.findAllByShadowRole("button", { name: t("ui:cancel") });
    fireEvent.click(cancel[cancel.length - 1]);
    await new Promise((r) => setTimeout(r, 0));
    expect(saveAttachment).toHaveBeenCalledTimes(1);
    expect(onNotice).not.toHaveBeenCalled();
  });

  it("lets nothing be saved before the app says whether there is an antivirus", async () => {
    const saveAttachment = vi.fn().mockResolvedValue(saved());
    let answer: (av: AntivirusInfo | null) => void = () => {};
    const antivirusInfo = vi.fn(() => new Promise<AntivirusInfo | null>((r) => (answer = r)));
    bar({ attachments: vi.fn().mockResolvedValue([att("a1")]), saveAttachment, antivirusInfo });
    await openSave();
    expect(await screen.findByShadowText(t("attachments:scan_looking"))).toBeTruthy();
    const confirm = await screen.findAllByShadowRole("button", { name: t("attachments:save_confirm") });
    const button = confirm[confirm.length - 1] as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    fireEvent.click(button);
    expect(saveAttachment).not.toHaveBeenCalled();
    // Once ClamAV answers, its check comes ticked and the save runs it.
    await act(async () => answer(clamav));
    expect((await scanBox("ClamAV")).checked).toBe(true);
    await confirmSave();
    await waitFor(() => expect(saveAttachment).toHaveBeenCalledWith("a1", false, true, false));
  });

  /**
   * Opens the save dialog with ClamAV ticked and confirms it, with the check
   * still running: `answer` gives the check's outcome later. `attachments`
   * reads the note (the first reading should hold `a1`).
   */
  async function saveWaitingOnClamav(attachments = vi.fn().mockResolvedValue([att("a1")])) {
    let resolve: (o: SaveOutcome) => void = () => {};
    const saveAttachment = vi.fn(() => new Promise<SaveOutcome>((r) => (resolve = r)));
    const shown = bar({ attachments, saveAttachment, antivirusInfo: vi.fn().mockResolvedValue(clamav) });
    await openSave();
    await scanBox("ClamAV");
    await confirmSave();
    await waitFor(() => expect(saveAttachment).toHaveBeenCalled());
    return { ...shown, attachments, answer: (o: SaveOutcome) => resolve(o) };
  }

  /** ClamAV's answer that it found something, with no name given. */
  const flaggedByClamav: SaveOutcome = { kind: "flagged", scanner: "ClamAV", signature: null };

  /** What the app says when ClamAV held `a1.pdf` back. */
  const heldByClamav = () => t("attachments:held_flagged", { name: "a1.pdf", scanner: "ClamAV" });

  it("still says why a copy was held back when another note is open by then", async () => {
    const { onError, onNotice, rerender, answer } = await saveWaitingOnClamav();
    rerender("n2");
    await act(async () => answer(flaggedByClamav));
    await waitFor(() => expect(onError).toHaveBeenCalledWith(heldByClamav()));
    expect(onNotice).not.toHaveBeenCalled();
    expect(screen.queryByShadowText(t("attachments:held_title"))).toBeNull();
  });

  it("says why when the file is gone from the note by the time the check answers", async () => {
    const { onError, rerender, attachments, answer } = await saveWaitingOnClamav(
      vi.fn().mockResolvedValueOnce([att("a1")]).mockResolvedValue([]),
    );
    // Another device removed the file: the note is read again, now empty.
    rerender("n1", 1);
    await waitFor(() => expect(attachments).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByShadowText("a1.pdf")).toBeNull());
    await act(async () => answer(flaggedByClamav));
    await waitFor(() => expect(onError).toHaveBeenCalledWith(heldByClamav()));
    expect(screen.queryByShadowText(t("attachments:held_title"))).toBeNull();
  });

  /**
   * A save held by ClamAV whose answer comes in the same moment as a reading
   * of the note that no longer has the file, in the order given: the list
   * on screen has not been drawn again when the answer is applied.
   */
  async function heldAsTheFileGoes(listFirst: boolean) {
    let relist: (l: AttachmentInfo[]) => void = () => {};
    const { onError, rerender, attachments, answer } = await saveWaitingOnClamav(
      vi
        .fn()
        .mockResolvedValueOnce([att("a1")])
        .mockImplementation(() => new Promise<AttachmentInfo[]>((r) => (relist = r))),
    );
    rerender("n1", 1);
    await waitFor(() => expect(attachments).toHaveBeenCalledTimes(2));
    await act(async () => {
      if (listFirst) relist([]);
      answer(flaggedByClamav);
      if (!listFirst) relist([]);
    });
    await waitFor(() => expect(onError).toHaveBeenCalledWith(heldByClamav()));
    expect(onError).toHaveBeenCalledTimes(1);
    expect(screen.queryByShadowText(t("attachments:held_title"))).toBeNull();
  }

  it("says why when the note is read again without the file just before the check answers", async () => {
    await heldAsTheFileGoes(true);
  });

  it("says why when the check answers just before the note is read again without the file", async () => {
    await heldAsTheFileGoes(false);
  });

  it("says why a copy was held back when the bar has closed by the time the check answers", async () => {
    const { onError, onNotice, view, answer } = await saveWaitingOnClamav();
    // A canvas note, the library or the trash opens: the bar goes away.
    view.unmount();
    await act(async () => answer(flaggedByClamav));
    expect(onError).toHaveBeenCalledWith(heldByClamav());
    expect(onNotice).not.toHaveBeenCalled();
  });

  it("says so, and saves only unchecked, when the app cannot tell whether there is an antivirus", async () => {
    const saveAttachment = vi.fn().mockResolvedValue(saved());
    bar({ attachments: vi.fn().mockResolvedValue([att("a1")]), saveAttachment, antivirusInfo: vi.fn().mockRejectedValue(new Error("no answer")) });
    await openSave();
    expect(await screen.findByShadowText(t("attachments:scan_info_failed"))).toBeTruthy();
    expect(screen.queryAllByShadowRole("button", { name: t("attachments:save_confirm") })).toHaveLength(0);
    const unchecked = await screen.findAllByShadowRole("button", { name: t("attachments:held_save_unchecked") });
    fireEvent.click(unchecked[unchecked.length - 1]);
    await waitFor(() => expect(saveAttachment).toHaveBeenCalledWith("a1", false, false, false));
  });

  it("puts each held outcome in words", () => {
    expect(heldText({ kind: "flagged", scanner: "ClamAV", signature: null }, "a.pdf", t)).toBe(
      t("attachments:held_flagged", { name: "a.pdf", scanner: "ClamAV" }),
    );
    expect(heldText({ kind: "doubtful", scanner: "Microsoft Defender" }, "a.pdf", t)).toBe(
      t("attachments:held_doubtful", { name: "a.pdf", scanner: "Microsoft Defender" }),
    );
    for (const reason of ["none", "would_send", "too_big", "failed"] as const) {
      const text = heldText({ kind: "unchecked", reason }, "a.pdf", t);
      expect(text).toBe(t(`attachments:held_unchecked_${reason}`, { name: "a.pdf" }));
      expect(text).toContain("a.pdf");
    }
  });
});

describe("news of the PDFs on their way", () => {
  it("says nothing on a note's first reading, nor for a file new or with more pieces", () => {
    expect(incomingNews(null, [coming("c1", 0, true)], t)).toBe("");
    const before = new Map([["c1", false]]);
    expect(incomingNews(before, [coming("c1", 3, false), coming("c2", 0, true)], t)).toBe("");
  });

  it("names each file left unfinished or going on again", () => {
    const before = new Map([
      ["c1", false],
      ["c2", true],
    ]);
    expect(incomingNews(before, [coming("c1", 1, true), coming("c2", 2, false)], t)).toBe(
      `${t("attachments:incoming_now_interrupted", { name: "c1.pdf" })} ${t("attachments:incoming_resumed", { name: "c2.pdf" })}`,
    );
  });
});

describe("attachments bar, once closed", () => {
  it("reports nothing about a save or a removal that ends after it closed", async () => {
    let savedNow: (o: SaveOutcome) => void = () => {};
    let removed: () => void = () => {};
    const saveAttachment = vi.fn(() => new Promise<SaveOutcome>((r) => (savedNow = r)));
    const removeAttachment = vi.fn(() => new Promise<void>((r) => (removed = r)));
    const attachments = vi.fn().mockResolvedValue([att("a1"), att("a2")]);

    const first = bar({ attachments, saveAttachment, removeAttachment });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.pdf" }) }));
    await confirmSave();
    await waitFor(() => expect(saveAttachment).toHaveBeenCalledWith("a1", false, false, false));
    first.view.unmount();
    await act(async () => savedNow(saved()));

    const second = bar({ attachments, saveAttachment, removeAttachment });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:remove_label", { name: "a2.pdf" }) }));
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:remove") }));
    await waitFor(() => expect(removeAttachment).toHaveBeenCalledWith("a2"));
    second.view.unmount();
    await act(async () => removed());

    for (const b of [first, second]) {
      expect(b.onNotice).not.toHaveBeenCalled();
      expect(b.onError).not.toHaveBeenCalled();
    }
  });
});

describe("attach button", () => {
  function button(extra: Partial<Api>) {
    const onDone = vi.fn();
    const onError = vi.fn();
    const view = render(
      <ApiContext.Provider value={extra as unknown as Api}>
        <AttachPdfButton noteId="n1" onDone={onDone} onError={onError} />
      </ApiContext.Provider>,
    );
    return { onDone, onError, view };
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
      printed_doi: null,
    };
    const attachPdf = vi.fn().mockResolvedValue(r);
    const { onDone } = button({ attachPdf });
    pick();
    await waitFor(() => expect(onDone).toHaveBeenCalledWith(r, t("attachments:kept_on_note", { title: "Nota" })));
    expect(attachPdf).toHaveBeenCalledWith("n1", "artigo.pdf", new Uint8Array([37, 80, 68, 70]));
  });

  it("says nothing once it is gone before the vault answers", async () => {
    let done: (v: unknown) => void = () => {};
    let fail: (e: unknown) => void = () => {};
    const attachPdf = vi
      .fn()
      .mockImplementationOnce(() => new Promise((r) => (done = r)))
      .mockImplementationOnce(() => new Promise((_, f) => (fail = f)));
    const first = button({ attachPdf });
    pick();
    await waitFor(() => expect(attachPdf).toHaveBeenCalledTimes(1));
    first.view.unmount();
    await act(async () => done({ outcome: "kept", note: { id: "n1", title: "Nota", trashed: false }, attachment: att("a1"), new_note: false, doi_from: null, printed_doi: null }));
    expect(first.onDone).not.toHaveBeenCalled();
    const second = button({ attachPdf });
    pick();
    await waitFor(() => expect(attachPdf).toHaveBeenCalledTimes(2));
    second.view.unmount();
    await act(async () => fail({ code: "attachment_not_pdf" }));
    expect(second.onError).not.toHaveBeenCalled();
  });

  it("refuses a file over the limit without reading it", async () => {
    const attachPdf = vi.fn();
    const { onError } = button({ attachPdf });
    pick(MAX_PDF_BYTES + 1);
    await waitFor(() => expect(onError).toHaveBeenCalledWith(t("errors:attachment_too_large", { megabytes: 100 })));
    expect(attachPdf).not.toHaveBeenCalled();
  });
});

/** An image the vault keeps, as the list gives it. */
const picture = (id: string): AttachmentInfo => ({ ...att(id), name: `${id}.png`, mime: "image/png", size: 2048 });

describe("images in the bar", () => {
  const realCreate = URL.createObjectURL;
  const realRevoke = URL.revokeObjectURL;
  afterEach(() => {
    URL.createObjectURL = realCreate;
    URL.revokeObjectURL = realRevoke;
  });

  it("shows an image's thumbnail from memory, frees it when gone, and offers no reader", async () => {
    URL.createObjectURL = vi.fn(() => "blob:thumb-1");
    URL.revokeObjectURL = vi.fn();
    const attachmentView = vi.fn().mockResolvedValue(new Uint8Array([137, 80, 78, 71]).buffer);
    const onRead = vi.fn();
    const { view } = bar({ attachments: vi.fn().mockResolvedValue([picture("a1"), att("a2")]), attachmentView }, { onRead });
    const img = (await screen.findByShadowRole("img", { name: t("attachments:image_alt", { name: "a1.png" }) })) as HTMLImageElement;
    expect(img.getAttribute("src")).toBe("blob:thumb-1");
    expect(attachmentView).toHaveBeenCalledWith("a1");
    // Only the PDF is read in the app; the image is not a document.
    expect(screen.queryByShadowRole("button", { name: t("attachments:read_label", { name: "a1.png" }) })).toBeNull();
    expect(await screen.findByShadowRole("button", { name: t("attachments:read_label", { name: "a2.pdf" }) })).toBeTruthy();
    view.unmount();
    expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:thumb-1");
  });

  it("keeps the icon when a thumbnail cannot be read, and saves an image with no original to offer", async () => {
    URL.createObjectURL = vi.fn(() => "blob:never");
    const saveAttachment = vi.fn().mockResolvedValue(saved("/home/a/Downloads/a1.png"));
    bar({
      attachments: vi.fn().mockResolvedValue([picture("a1")]),
      attachmentView: vi.fn().mockRejectedValue(new Error("no")),
      saveAttachment,
    });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:save_copy_label", { name: "a1.png" }) }));
    expect(await screen.findByShadowText(t("attachments:save_image_hint"))).toBeTruthy();
    expect(screen.queryByShadowText(t("attachments:save_original"))).toBeNull();
    await confirmSave();
    await waitFor(() => expect(saveAttachment).toHaveBeenCalledWith("a1", false, false, false));
    expect(URL.createObjectURL).not.toHaveBeenCalled();
    expect(screen.queryByShadowRole("img")).toBeNull();
  });

  it("asks to remove the image, not a PDF", async () => {
    URL.createObjectURL = vi.fn(() => "blob:x");
    URL.revokeObjectURL = vi.fn();
    bar({ attachments: vi.fn().mockResolvedValue([picture("a1")]), attachmentView: vi.fn().mockResolvedValue(new ArrayBuffer(4)) });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("attachments:remove_label", { name: "a1.png" }) }));
    expect(await screen.findByShadowText(t("attachments:remove_image_title"))).toBeTruthy();
  });
});

describe("attach image button", () => {
  function button(extra: Partial<Api>) {
    const onDone = vi.fn();
    const onError = vi.fn();
    render(
      <ApiContext.Provider value={extra as unknown as Api}>
        <AttachImageButton noteId="n1" onDone={onDone} onError={onError} />
      </ApiContext.Provider>,
    );
    return { onDone, onError };
  }
  const pick = (size?: number) => {
    const file = new File([new Uint8Array([255, 216, 255])], "praia.jpg", { type: "image/jpeg" });
    if (size !== undefined) Object.defineProperty(file, "size", { value: size });
    fireEvent.change(screen.getByTestId("anexar-imagem"), { target: { files: [file] } });
    return file;
  };
  const kept = {
    outcome: "kept",
    note: { id: "n1", folder_id: null, kind: "doc", title: "Nota", excerpt: "", pinned: false, created_at: 0, updated_at: 0, trashed: false },
    attachment: picture("a1"),
    new_note: false,
    doi_from: null,
    printed_doi: null,
  } as const;

  it("is on the note's logbook while the picture is still being drawn again", async () => {
    let drawn: (b: Uint8Array) => void = () => {};
    vi.mocked(toPng).mockReturnValueOnce(new Promise((r) => (drawn = r)));
    let stored = () => {};
    const { onDone } = button({ attachImage: vi.fn(() => new Promise<never>((r) => (stored = () => r(kept as never)))) });
    pick();
    expect(noteSaves.busy("n1")).toBe(true);
    await act(async () => drawn(new Uint8Array([1])));
    expect(noteSaves.busy("n1")).toBe(true);
    await act(async () => stored());
    await waitFor(() => expect(onDone).toHaveBeenCalled());
    expect(noteSaves.busy("n1")).toBe(false);
  });

  it("tells the note's logbook when a file goes in, and when it did not", async () => {
    vi.mocked(toPng).mockResolvedValueOnce(new Uint8Array([1])).mockResolvedValueOnce(new Uint8Array([1]));
    const heard: string[] = [];
    const undo = noteSaves.subscribe(() => heard.push(noteSaves.state("n1")));
    let end: (ok: boolean) => void = () => {};
    const { onDone } = button({
      attachImage: vi.fn(() => new Promise<never>((r, no) => (end = (ok) => (ok ? r(kept as never) : no(new Error("disco cheio")))))),
    });
    pick();
    await waitFor(() => expect(heard).toContain("saving"));
    await act(async () => end(false));
    await waitFor(() => expect(noteSaves.state("n1")).toBe("refused"));
    // Trying again starts clean.
    pick();
    await waitFor(() => expect(noteSaves.state("n1")).toBe("saving"));
    await act(async () => end(true));
    await waitFor(() => expect(onDone).toHaveBeenCalled());
    await waitFor(() => expect(heard.at(-1)).toBe("saved"));
    undo();
  });

  it("sends the picture drawn again as a PNG, never the file as it came", async () => {
    const png = new Uint8Array([137, 80, 78, 71]);
    vi.mocked(toPng).mockResolvedValueOnce(png);
    const attachImage = vi.fn().mockResolvedValue(kept);
    const { onDone } = button({ attachImage });
    const file = pick();
    await waitFor(() => expect(onDone).toHaveBeenCalledWith(kept, t("attachments:image_kept", { title: "Nota" })));
    expect(toPng).toHaveBeenCalledWith(file);
    expect(attachImage).toHaveBeenCalledWith("n1", "praia.jpg", png);
  });

  it("says the file is not an image the app can read when the system cannot draw it", async () => {
    vi.mocked(toPng).mockRejectedValueOnce(new ImageUnreadable());
    const attachImage = vi.fn();
    const { onError } = button({ attachImage });
    pick();
    await waitFor(() => expect(onError).toHaveBeenCalledWith(t("errors:attachment_not_image")));
    expect(attachImage).not.toHaveBeenCalled();
  });

  it("refuses a picture over the limit without drawing it", async () => {
    vi.mocked(toPng).mockClear();
    const attachImage = vi.fn();
    const { onError } = button({ attachImage });
    pick(MAX_IMAGE_INPUT_BYTES + 1);
    await waitFor(() => expect(onError).toHaveBeenCalledWith(t("errors:attachment_too_large", { megabytes: 50 })));
    expect(toPng).not.toHaveBeenCalled();
    expect(attachImage).not.toHaveBeenCalled();
  });

  it("says an image already kept is already there", () => {
    const already = { outcome: "already_kept", note: kept.note, attachment: picture("a1"), same_file: true } as const;
    expect(imageOutcome(already as never, t)).toBe(t("attachments:already_same_file", { title: "Nota" }));
  });
});

describe("sizeText", () => {
  it("reads KB under a megabyte and MB above", () => {
    expect(sizeText(10, "pt-BR")).toBe("1 KB");
    expect(sizeText(512 * 1024, "pt-BR")).toBe("512 KB");
    expect(sizeText(3.5 * 1024 * 1024, "pt-BR")).toBe("3,5 MB");
    expect(sizeText(5 * 1024 * 1024 * 1024, "pt-BR")).toBe("5 GB");
    expect(sizeText(0, "pt-BR")).toBe("0 KB");
  });
});
