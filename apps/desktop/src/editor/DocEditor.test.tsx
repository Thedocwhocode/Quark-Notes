import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import { DocEditor } from "./DocEditor";

function text() {
  return (screen.getByTestId("editor").querySelector(".cm-content") as HTMLElement).textContent;
}

describe("DocEditor", () => {
  it("applies another device's change without sending it back", async () => {
    let body = "# Pauta\nitem 1";
    const api = {
      readNote: vi.fn(async () => ({ id: "n1", body })),
      editNote: vi.fn(async () => ({ id: "n1", title: "Pauta" })),
      render: vi.fn(async () => ({ html: "", diagnostics: [] })),
    };
    const view = (remoteVersion: number) => (
      <ApiContext.Provider value={api as unknown as Api}>
        <DocEditor noteId="n1" catalog={[]} onSummary={() => undefined} initialMode="edit" remoteVersion={remoteVersion} />
      </ApiContext.Provider>
    );
    const r = render(view(0));
    await waitFor(() => expect(text()).toContain("item 1"));
    body = "# Pauta\nitem 1\nitem 2 de outro aparelho";
    r.rerender(view(1));
    await waitFor(() => expect(text()).toContain("item 2 de outro aparelho"));
    expect(api.editNote).not.toHaveBeenCalled();
  });
});
