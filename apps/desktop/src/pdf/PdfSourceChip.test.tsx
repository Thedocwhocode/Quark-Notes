// Checks the way back from a note to its PDF: a note made from a mark
// offers to open the file at its page and mark; one whose file has not
// reached this device says so; a note without a source shows nothing.
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { PdfSourceChip } from "./PdfSourceChip";
import { fakeApi } from "../test/app";
import { ApiContext } from "../lib/context";
import type { PdfSource } from "../lib/types";

function chip(source: PdfSource | null) {
  const onOpen = vi.fn();
  const notePdfSource = vi.fn(async () => source);
  const view = render(
    <ApiContext.Provider value={fakeApi({ notePdfSource })}>
      <PdfSourceChip noteId="n1" version={0} onOpen={onOpen} />
    </ApiContext.Provider>,
  );
  return { onOpen, notePdfSource, view };
}

const source: PdfSource = { attachment: "f1", page: 7, highlight: "h1", name: "silva2021.pdf", owner: "r1" };

describe("PDF source of a note", () => {
  it("opens the file at the page and mark the note came from", async () => {
    const { onOpen } = chip(source);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir “silva2021.pdf” na página 7" }));
    expect(onOpen).toHaveBeenCalledWith(source);
  });

  it("says the file is not on this device instead of offering to open it", async () => {
    chip({ ...source, name: null, owner: null });
    expect(await screen.findByText("O PDF de onde veio esta nota não está neste aparelho (p. 7).")).toBeTruthy();
    expect(screen.queryByShadowRole("button")).toBeNull();
  });

  it("shows nothing for a note without a source", async () => {
    const { notePdfSource, view } = chip(null);
    await waitFor(() => expect(notePdfSource).toHaveBeenCalledWith("n1"));
    expect(view.container.textContent).toBe("");
  });
});
