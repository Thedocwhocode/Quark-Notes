// One icon set that fails to load must not make the dialog say that the
// search is over while the other sets are still coming in.
import { describe, expect, it, vi } from "vitest";
import { render, waitFor } from "@testing-library/react";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { Folder } from "../lib/types";
import { t } from "../i18n";
import { FolderStyleDialog } from "./FolderStyleDialog";

vi.mock("../lib/folderStyle", async (original) => {
  const real = await original<typeof import("../lib/folderStyle")>();
  return {
    ...real,
    // Healthicons fails at once; Lucide never arrives; the rest load.
    loadSet: (set: string) =>
      set === "health" ? Promise.reject(new Error("falhou")) : set === "lucide" ? new Promise(() => {}) : real.loadSet(set as never),
  };
});

const base: Folder = { id: "f1", parent_id: null, name: "Cardiologia", sort: 0, icon: null, color: null, sensitive: false };

describe("folder icon dialog while sets load", () => {
  it("still says it is loading after another set failed", async () => {
    render(
      <ApiContext.Provider value={{} as unknown as Api}>
        <FolderStyleDialog folder={base} onClose={() => {}} onSaved={() => {}} />
      </ApiContext.Provider>,
    );
    await waitFor(() => expect(document.body.textContent).toContain(t("folderstyle:load_failed")));
    await waitFor(() => expect(document.querySelectorAll(".qn-icon-choice").length).toBeGreaterThan(0), { timeout: 5000 });
    const status = document.querySelector(".qn-icon-grid + [role=status]");
    expect(status?.textContent).toBe(t("folderstyle:loading"));
    expect(document.querySelector(".qn-icon-grid")?.getAttribute("aria-busy")).toBe("true");
  }, 15000);
});
