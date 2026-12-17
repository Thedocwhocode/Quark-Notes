import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { Folder } from "../lib/types";
import { t } from "../i18n";
import { FolderStyleDialog } from "./FolderStyleDialog";

const base: Folder = { id: "f1", parent_id: null, name: "Cardiologia", sort: 0, icon: null, color: null, sensitive: false };

function show(api: Partial<Api>, folder: Folder = base) {
  const onSaved = vi.fn();
  const onClose = vi.fn();
  render(
    <ApiContext.Provider value={api as unknown as Api}>
      <FolderStyleDialog folder={folder} onClose={onClose} onSaved={onSaved} />
    </ApiContext.Provider>,
  );
  return { onSaved, onClose };
}

const iconButton = (name: string, set: string) => screen.findByShadowRole("button", { name: t("folderstyle:icon_label", { name, set }) }, { timeout: 5000 });
const saveButton = () => screen.getByShadowText(t("folderstyle:save"));
const disabled = (el: HTMLElement) => (el.closest("[disabled]") ?? el).hasAttribute("disabled");

describe("folder icon and color dialog", () => {
  it("saves the icon found by name and the palette color picked", async () => {
    const saved: Folder = { ...base, icon: "tabler:heart", color: "red" };
    const setFolderStyle = vi.fn().mockResolvedValue(saved);
    const { onSaved, onClose } = show({ setFolderStyle });
    expect(disabled(saveButton())).toBe(true);
    const search = await screen.findByShadowLabelText(t("folderstyle:search"), { selector: "input" });
    fireEvent.input(search, { target: { value: "heart" } });
    fireEvent.click(await iconButton("heart", "Tabler"));
    fireEvent.click(screen.getByShadowRole("button", { name: t("folderstyle:color_red") }));
    expect(screen.getByShadowRole("button", { name: t("folderstyle:color_red") }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(saveButton());
    await waitFor(() => expect(setFolderStyle).toHaveBeenCalledWith("f1", "tabler:heart", "red"));
    expect(onSaved).toHaveBeenCalledWith(saved);
    expect(onClose).toHaveBeenCalled();
  });

  it("finds icons by theme and filters them by set", async () => {
    show({});
    const labels = () => [...document.querySelectorAll(".qn-icon-choice")].map((b) => b.getAttribute("aria-label") ?? "");
    // The click lands on the chip's inner button, as a real one does.
    const chip = await screen.findByShadowRole("button", { name: t("folderstyle:theme_money") });
    chip.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, composed: true }));
    fireEvent.click(screen.getByShadowRole("button", { name: "Healthicons" }));
    await waitFor(() => expect(labels().length).toBeGreaterThan(0), { timeout: 5000 });
    expect(labels().every((l) => l.endsWith(", de Healthicons"))).toBe(true);
    await waitFor(() => expect(labels()).toContain(t("folderstyle:icon_label", { name: "coins", set: "Healthicons" })));
    expect(labels()).not.toContain(t("folderstyle:icon_label", { name: "ambulance", set: "Healthicons" }));
    expect(labels().length).toBeLessThan(60);
  }, 15000);

  it("goes back to the default icon and color", async () => {
    const setFolderStyle = vi.fn().mockResolvedValue(base);
    show({ setFolderStyle }, { ...base, icon: "lucide:book", color: "#336699" });
    expect(await screen.findByShadowText(t("folderstyle:chosen", { name: "book", set: "Lucide" }), {}, { timeout: 5000 })).toBeTruthy();
    fireEvent.click(screen.getByShadowText(t("folderstyle:reset")));
    expect(screen.getByShadowText(t("folderstyle:no_icon"))).toBeTruthy();
    fireEvent.click(saveButton());
    await waitFor(() => expect(setFolderStyle).toHaveBeenCalledWith("f1", null, null));
  });

  it("warns when a free color would hardly show in the sidebar", async () => {
    show({});
    const input = screen.getByShadowLabelText(t("folderstyle:free_color"));
    fireEvent.change(input, { target: { value: "#F0EEEA" } });
    expect(await screen.findByShadowText(t("folderstyle:faint"))).toBeTruthy();
    fireEvent.change(input, { target: { value: "#1a237e" } });
    await waitFor(() => expect(screen.queryByShadowText(t("folderstyle:faint"))).toBeNull());
  });

  it("holds the choice still while a save is on its way, and frees it if the save fails", async () => {
    let fail: (e: unknown) => void = () => {};
    const setFolderStyle = vi.fn(() => new Promise<Folder>((_, reject) => (fail = reject)));
    show({ setFolderStyle });
    const color = (name: string) => screen.getByShadowRole("button", { name: t(`folderstyle:color_${name}`) });
    const search = await screen.findByShadowLabelText(t("folderstyle:search"), { selector: "input" });
    fireEvent.input(search, { target: { value: "heart" } });
    const heart = await iconButton("heart", "Tabler");
    fireEvent.click(color("red"));
    fireEvent.click(saveButton());
    await waitFor(() => expect(setFolderStyle).toHaveBeenCalledWith("f1", null, "red"));
    for (const el of [color("blue"), screen.getByShadowRole("button", { name: t("folderstyle:no_color") }), heart, screen.getByShadowLabelText(t("folderstyle:free_color"))]) {
      expect(disabled(el)).toBe(true);
    }
    fireEvent.click(color("blue"));
    expect(color("red").getAttribute("aria-pressed")).toBe("true");
    expect(color("blue").getAttribute("aria-pressed")).toBe("false");
    fail({ code: "invalid" });
    await waitFor(() => expect(disabled(color("blue"))).toBe(false));
    expect(disabled(heart)).toBe(false);
    fireEvent.click(color("blue"));
    expect(color("blue").getAttribute("aria-pressed")).toBe("true");
  }, 15000);

  it("keeps the dialog open and shows why when the vault refuses", async () => {
    const setFolderStyle = vi.fn().mockRejectedValue({ code: "invalid" });
    const { onSaved, onClose } = show({ setFolderStyle });
    fireEvent.click(screen.getByShadowRole("button", { name: t("folderstyle:color_teal") }));
    fireEvent.click(saveButton());
    await waitFor(() => expect(setFolderStyle).toHaveBeenCalled());
    await waitFor(() => expect(screen.getAllByShadowRole("alert").length).toBeGreaterThan(0));
    expect(onSaved).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });
});
