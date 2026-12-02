// A sidebar icon whose set failed to load is drawn as soon as a later try
// of the same set (another row, the dialog) succeeds, without a remount.
import { describe, expect, it, vi } from "vitest";
import { act, render, waitFor } from "@testing-library/react";
import { FolderIcon } from "./FolderIcon";
import { loadSet } from "../lib/folderStyle";

let tries = 0;
vi.mock("../lib/folderStyle", async (original) => {
  const real = await original<typeof import("../lib/folderStyle")>();
  return {
    ...real,
    // The first load of a set fails; the next ones are the real load.
    loadSet: (set: never) => (tries++ === 0 ? Promise.reject(new Error("falhou")) : real.loadSet(set)),
  };
});

describe("folder icon in the sidebar", () => {
  it("shows its own icon once a retry of the set succeeds", async () => {
    render(<FolderIcon icon="tabler:heart" color={null} />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(tries).toBe(1);
    expect(document.querySelector('[data-icon="tabler:heart"]')).toBeNull();
    await act(async () => {
      await loadSet("tabler");
    });
    await waitFor(() => expect(document.querySelector('[data-icon="tabler:heart"] svg')).not.toBeNull(), { timeout: 5000 });
  }, 15000);
});
