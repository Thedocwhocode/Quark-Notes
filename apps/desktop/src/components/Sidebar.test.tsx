import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { Sidebar } from "./Sidebar";
import type { Folder } from "../lib/types";

const folders: Folder[] = [
  { id: "p", parent_id: null, name: "Pai", sort: 0 },
  { id: "f", parent_id: "p", name: "Filha", sort: 0 },
];

function setup() {
  render(
    <Sidebar
      folders={folders}
      place={{ kind: "all" }}
      onPlace={vi.fn()}
      onNewFolder={vi.fn()}
      onRenameFolder={vi.fn()}
      onDeleteFolder={vi.fn()}
      onLock={vi.fn()}
    />,
  );
}

describe("Sidebar folder tree", () => {
  it("opens a folder with the right arrow and closes it with the left arrow", async () => {
    setup();
    const row = await screen.findByRole("button", { name: /Pai/ });
    expect(row.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Filha")).toBeNull();

    fireEvent.keyDown(row, { key: "ArrowRight" });
    await waitFor(() => expect(row.getAttribute("aria-expanded")).toBe("true"));
    expect(screen.getByText("Filha")).toBeTruthy();

    fireEvent.keyDown(row, { key: "ArrowLeft" });
    await waitFor(() => expect(row.getAttribute("aria-expanded")).toBe("false"));
    expect(screen.queryByText("Filha")).toBeNull();
  });

  it("a folder without subfolders has no expanded state", async () => {
    setup();
    fireEvent.keyDown(await screen.findByRole("button", { name: /Pai/ }), { key: "ArrowRight" });
    const child = await screen.findByRole("button", { name: /Filha/ });
    expect(child.hasAttribute("aria-expanded")).toBe(false);
  });
});
