import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { ZoteroCollection, ZoteroReport } from "../lib/types";
import { t } from "../i18n";
import { articles as folder, madeNote as note } from "../test/references";
import { ZoteroImport, treeOrder, zoteroSummary } from "./ZoteroImport";

const col = (key: string, name: string, parent: string | null = null, items = 1): ZoteroCollection => ({
  key,
  name,
  parent,
  items,
});

const empty: ZoteroReport = { added: [], updated: 0, unchanged: 0, duplicates: 0, read_only: 0 };

function show(extra: Partial<Api>) {
  const onChanged = vi.fn();
  const onLeft = vi.fn();
  const onBusy = vi.fn();
  render(
    <ApiContext.Provider value={extra as unknown as Api}>
      <ZoteroImport folder={folder} disabled={false} onBusy={onBusy} onChanged={onChanged} onLeft={onLeft} />
    </ApiContext.Provider>,
  );
  return { onChanged, onLeft, onBusy };
}

beforeEach(() => localStorage.clear());
afterEach(() => vi.restoreAllMocks());

describe("tree order", () => {
  it("puts each collection right after the one it sits in, in Zotero's order", () => {
    const got = treeOrder([col("C", "Cap 1", "A"), col("A", "Tese"), col("B", "Artigo"), col("D", "Cap 1.1", "C")]);
    expect(got.map((p) => [p.collection.name, p.depth])).toEqual([
      ["Tese", 0],
      ["Cap 1", 1],
      ["Cap 1.1", 2],
      ["Artigo", 0],
    ]);
  });

  it("lists an orphan at the top and never loops on a cycle", () => {
    const got = treeOrder([col("A", "Um", "B"), col("B", "Dois", "A"), col("C", "Órfã", "ZZ"), col("D", "Si", "D")]);
    expect(got.map((p) => p.collection.name).sort()).toEqual(["Dois", "Si", "Um", "Órfã"]);
    expect(got).toHaveLength(4);
  });
});

describe("zotero import", () => {
  it("reads the collections, imports the ticked ones and says what happened", async () => {
    const zoteroCollections = vi.fn().mockResolvedValue([col("AB23CD45", "Tese", null, 12), col("EF67GH89", "Capítulo 2", "AB23CD45", 3)]);
    const zoteroImport = vi.fn().mockResolvedValue({ ...empty, added: [note("a")], updated: 2, unchanged: 1 });
    const { onChanged } = show({ zoteroCollections, zoteroImport });
    fireEvent.click(screen.getByShadowText(t("references:zotero_read")));
    const second = await screen.findByShadowRole("checkbox", {
      name: t("references:zotero_collection", { name: "Capítulo 2", count: 3 }),
    });
    fireEvent.click(second);
    fireEvent.click(screen.getByShadowText(t("references:zotero_import", { count: 1 })));
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
    expect(zoteroImport).toHaveBeenCalledWith("f1", ["EF67GH89"]);
    expect(await screen.findByShadowText(/1 referência importada\. 2 fichas atualizadas/)).toBeTruthy();
    // The ticks are remembered for the next time, on this device.
    expect(JSON.parse(localStorage.getItem("qn.zotero.picked.f1")!)).toEqual(["EF67GH89"]);
  });

  it("ticks again what was imported last time into this folder", async () => {
    localStorage.setItem("qn.zotero.picked.f1", JSON.stringify(["EF67GH89", "GONE2345"]));
    const zoteroCollections = vi.fn().mockResolvedValue([col("AB23CD45", "Tese"), col("EF67GH89", "Cap")]);
    const zoteroImport = vi.fn().mockResolvedValue(empty);
    const { onChanged } = show({ zoteroCollections, zoteroImport });
    fireEvent.click(screen.getByShadowText(t("references:zotero_read")));
    // Only the collection that still exists is ticked.
    fireEvent.click(await screen.findByShadowText(t("references:zotero_import", { count: 1 })));
    await waitFor(() => expect(zoteroImport).toHaveBeenCalledWith("f1", ["EF67GH89"]));
    expect(await screen.findByShadowText(t("references:zotero_nothing"))).toBeTruthy();
    expect(onChanged).not.toHaveBeenCalled();
  });

  it("tells how to turn Zotero's local API on when it is off", async () => {
    const zoteroCollections = vi.fn().mockRejectedValue({ code: "zotero_disabled" });
    show({ zoteroCollections });
    fireEvent.click(screen.getByShadowText(t("references:zotero_read")));
    expect(await screen.findByShadowText(t("errors:zotero_disabled"))).toBeTruthy();
    // The button stays, to try again once it is on.
    expect(screen.getByShadowText(t("references:zotero_read"))).toBeTruthy();
  });

  it("hands on the notes a failed import left behind", async () => {
    const notes = [{ id: "n1", title: "Deixada" }];
    const zoteroCollections = vi.fn().mockResolvedValue([col("AB23CD45", "Tese")]);
    const zoteroImport = vi.fn().mockRejectedValue({ code: "import_left_notes", params: { count: 1 }, cause: { code: "not_found", params: { detail: "pasta" } }, notes });
    const { onChanged, onLeft } = show({ zoteroCollections, zoteroImport });
    fireEvent.click(screen.getByShadowText(t("references:zotero_read")));
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: t("references:zotero_collection", { name: "Tese", count: 1 }) }));
    fireEvent.click(screen.getByShadowText(t("references:zotero_import", { count: 1 })));
    await waitFor(() => expect(onLeft).toHaveBeenCalledWith(notes));
    expect(onChanged).toHaveBeenCalled();
    expect(localStorage.getItem("qn.zotero.picked.f1")).toBeNull();
  });

  it("says when Zotero has no collections", async () => {
    show({ zoteroCollections: vi.fn().mockResolvedValue([]) });
    fireEvent.click(screen.getByShadowText(t("references:zotero_read")));
    expect(await screen.findByShadowText(t("references:zotero_empty"))).toBeTruthy();
  });

  it("sums up a read-only and duplicate outcome in order", () => {
    expect(zoteroSummary({ ...empty, duplicates: 2, read_only: 1 }, t)).toBe(
      `${t("references:duplicates", { count: 2 })} ${t("references:zotero_read_only", { count: 1 })}`,
    );
  });
});
