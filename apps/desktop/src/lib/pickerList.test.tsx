// The two pickers that add notes to a keyed note (the manuscript's notes,
// the matrix's articles) share how a selection meets a room that shrinks
// while the dialog is open: a pick another device added meanwhile drops
// out, and a selection larger than the room left waits until enough is
// unticked, so nothing ticked is ever dropped without the person seeing.
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { within } from "shadow-dom-testing-library";
import type { ComponentType } from "react";
import { stillToAdd, type PickerProps } from "./pickerList";
import { NotePicker } from "../manuscript/NotePicker";
import { ArticlePicker } from "../matrix/ArticlePicker";
import { ApiContext } from "./context";
import { SensitiveOpenContext } from "./sensitive";
import { fakeApi } from "../test/app";
import { findDialog } from "../test/dialog";
import type { LibraryRow, NoteSummary, ReferenceView } from "./types";

describe("stillToAdd", () => {
  it("leaves out what is already in and counts what the room cannot take", () => {
    expect(stillToAdd(["a", "b", "c"], new Set(["b"]), 5)).toEqual({ add: ["a", "c"], over: 0 });
    expect(stillToAdd(["a", "b", "c"], new Set(), 1)).toEqual({ add: ["a", "b", "c"], over: 2 });
    expect(stillToAdd(["a"], new Set(), 0)).toEqual({ add: ["a"], over: 1 });
    expect(stillToAdd([], new Set(), -3)).toEqual({ add: [], over: 0 });
  });
});

const doc = (id: string, title: string) => ({ id, title, kind: "doc", trashed: false, excerpt: "" }) as NoteSummary;
const row = (id: string, title: string): LibraryRow => ({
  note: doc(id, title),
  reference: { title, authors: ["Ana Souza"], year: 2024, doi: "", journal: "" } as unknown as ReferenceView,
  pdfs: 0,
  held: false,
});

// Each picker, its dialog's title and how its add button and warning read.
const PICKERS: [string, ComponentType<PickerProps>, string, (n: number) => string, RegExp][] = [
  ["the manuscript's", NotePicker, "Incluir notas no manuscrito", (n) => `Incluir ${n} nota${n === 1 ? "" : "s"}`, /^Desmarque 1 nota:/],
  ["the matrix's", ArticlePicker, "Artigos da biblioteca", (n) => `Adicionar ${n} artigo${n === 1 ? "" : "s"}`, /^Desmarque 1 artigo:/],
];

describe.each(PICKERS)("%s picker", (_, Picker, title, addLabel, over) => {
  it("holds back a selection the shrunken room can't take, and adds once it fits", async () => {
    const api = fakeApi({
      notes: () => Promise.resolve([doc("a", "Alfa"), doc("b", "Beta")]),
      libraryList: () => Promise.resolve([row("a", "Alfa"), row("b", "Beta")]),
    });
    const onAdd = vi.fn();
    const at = (room: number) => (
      <ApiContext.Provider value={api}>
        <Picker open have={new Set()} room={room} onClose={vi.fn()} onAdd={onAdd} />
      </ApiContext.Provider>
    );
    const { rerender } = render(at(2));
    const dialog = await findDialog(title);
    for (const name of ["Alfa", "Beta"]) fireEvent.click(await within(dialog).findByShadowRole("checkbox", { name }));
    const add = within(dialog).getByShadowRole("button", { name: addLabel(2) }) as HTMLButtonElement;
    expect(add.disabled).toBe(false);
    // Another device took a place: both stay ticked, and the button waits.
    rerender(at(1));
    expect(await within(dialog).findByShadowText(over)).toBeTruthy();
    await waitFor(() => expect(add.disabled).toBe(true));
    // Unticking one is enough.
    fireEvent.click(within(dialog).getByShadowRole("checkbox", { name: "Beta" }));
    await waitFor(() => expect(within(dialog).queryByShadowText(over)).toBeNull());
    fireEvent.click(within(dialog).getByShadowRole("button", { name: addLabel(1) }));
    expect(onAdd).toHaveBeenCalledWith(["a"]);
  });
});

/** The article picker over `api`, with the drawer of sensitive notes `open` or not. */
const withDrawer = (api: ReturnType<typeof fakeApi>) => (open: boolean) => (
  <ApiContext.Provider value={api}>
    <SensitiveOpenContext.Provider value={open}>
      <ArticlePicker open have={new Set()} room={5} onClose={vi.fn()} onAdd={vi.fn()} />
    </SensitiveOpenContext.Provider>
  </ApiContext.Provider>
);

describe("the article picker and the drawer", () => {
  it("reads the library again when the drawer opens, keeping what is ticked", async () => {
    const libraryList = vi.fn((_f: string | null, shut?: boolean) =>
      Promise.resolve(shut ? [row("a", "Alfa"), { ...row("b", "Nota sensível"), held: true }] : [row("a", "Alfa"), row("b", "Beta")]),
    );
    const at = withDrawer(fakeApi({ libraryList }));
    const { rerender } = render(at(false));
    const dialog = await findDialog("Artigos da biblioteca");
    const alfa = await within(dialog).findByShadowRole("checkbox", { name: "Alfa" });
    fireEvent.click(alfa);
    rerender(at(true));
    await waitFor(() => expect(libraryList).toHaveBeenLastCalledWith(null, false));
    // The held row now shows its record.
    expect(await within(dialog).findByShadowText("Beta")).toBeTruthy();
    expect(within(dialog).queryByShadowText("Nota sensível")).toBeNull();
    expect((within(dialog).getByShadowRole("checkbox", { name: "Alfa" }) as HTMLInputElement).checked).toBe(true);
  });

  it("drops the failure of the first read once the drawer's reload works", async () => {
    const libraryList = vi
      .fn()
      .mockRejectedValueOnce({ code: "io", message: "disco indisponível" })
      .mockResolvedValue([row("a", "Alfa")]);
    const at = withDrawer(fakeApi({ libraryList }));
    const { rerender } = render(at(false));
    const dialog = await findDialog("Artigos da biblioteca");
    await waitFor(() => expect(within(dialog).queryByShadowRole("alert")).not.toBeNull());
    rerender(at(true));
    expect(await within(dialog).findByShadowRole("checkbox", { name: "Alfa" })).toBeTruthy();
    expect(within(dialog).queryByShadowRole("alert")).toBeNull();
  });

  it("keeps the open-drawer list when the earlier closed-drawer read comes back last", async () => {
    // Each read waits until the test answers it, so the answers can arrive
    // in the order that once let the older list win.
    const answers: ((rows: LibraryRow[]) => void)[] = [];
    const libraryList = vi.fn(() => new Promise<LibraryRow[]>((done) => answers.push(done)));
    const at = withDrawer(fakeApi({ libraryList }));
    const { rerender } = render(at(false));
    const dialog = await findDialog("Artigos da biblioteca");
    await waitFor(() => expect(answers).toHaveLength(1));
    rerender(at(true));
    await waitFor(() => expect(answers).toHaveLength(2));
    // The open-drawer read answers first, then the closed one, late.
    await act(async () => answers[1]([row("a", "Alfa"), row("b", "Beta")]));
    expect(await within(dialog).findByShadowText("Beta")).toBeTruthy();
    await act(async () => answers[0]([row("a", "Alfa"), { ...row("b", "Nota sensível"), held: true }]));
    expect(within(dialog).getByShadowText("Beta")).toBeTruthy();
    expect(within(dialog).queryByShadowText("Nota sensível")).toBeNull();
  });
});
