import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { App } from "../App";
import type { Api } from "../lib/api";
import type { AskStatus, Folder, NoteSummary, SyncInfo } from "../lib/types";
import { findDialog } from "../test/dialog";

function fakeApi(overrides: Partial<Api>): Api {
  const notImpl = () => Promise.reject(new Error("not used"));
  return new Proxy(overrides as Api, {
    get: (t, k: string) => (k in t ? (t as never)[k] : notImpl),
  });
}

const off: SyncInfo = {
  enabled: false,
  server: null,
  state: "off",
  error: null,
  retry_in_secs: null,
  share_code: "qn1:abc",
  fingerprint: "AB12 CD34",
};

const note: NoteSummary = {
  id: "n1",
  title: "Pauta",
  excerpt: "",
  kind: "doc",
  folder_id: null,
  pinned: false,
  updated_at: 1,
  created_at: 1,
  trashed: false,
};
const made: NoteSummary = { ...note, id: "n2", title: "Agenda" };
const folderB: Folder = { id: "fb", parent_id: null, name: "Pasta B", sort: 0 };
const inB: NoteSummary = { ...note, id: "nb", title: "Nota da pasta B", folder_id: "fb" };

const ready = {
  models: [],
  recommended: "qwen3-4b",
  ram: 0,
  cpus: 1,
  chosen: "qwen3-4b",
  server_found: true,
  cpu_ok: true,
  ready: true,
  starting: false,
  downloading: null,
  asking: false,
  error: null,
  cloud: false,
} as AskStatus;

/**
 * An unlocked vault with one note, and a translation that makes "Agenda".
 * `listed` answers each read of a list made after the translation.
 */
function vault(listed: (folder: string | null) => Promise<NoteSummary[]>) {
  let translated = false;
  const notes = vi.fn((folder: string | null) =>
    translated ? listed(folder) : Promise.resolve(folder === "fb" ? [inB] : [note]),
  );
  const readNote = vi.fn((id: string) =>
    Promise.resolve({ note: id === "n2" ? made : note, body: "Consulta em março", version: "v0" }),
  );
  const api = fakeApi({
    vaultStatus: () => Promise.resolve("unlocked"),
    functions: () => Promise.resolve([]),
    folders: () => Promise.resolve([folderB]),
    notes,
    search: () => Promise.resolve([{ note, snippet: "", meaning: false }]),
    syncInfo: () => Promise.resolve(off),
    sharesIncoming: () => Promise.resolve([]),
    onSync: () => Promise.resolve(() => undefined),
    readNote,
    render: () => Promise.resolve({ html: "", css: "", diagnostics: [] } as never),
    askStatus: () => Promise.resolve(ready),
    onAsk: () => Promise.resolve(() => undefined),
    askCancel: () => Promise.resolve(),
    noteTranslate: () => {
      translated = true;
      return Promise.resolve({ note_id: "n2", kept: 0 });
    },
  });
  return { api, notes, readNote };
}

/** Opens "Pauta" from the list and translates it. */
async function translatePauta() {
  fireEvent.click(await screen.findByShadowText("Pauta"));
  fireEvent.click(await screen.findByShadowRole("button", { name: "Traduzir nota" }));
  const dialog = await findDialog();
  const go = await within(dialog).findByShadowRole("button", { name: "Traduzir" });
  await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
  fireEvent.click(go);
}

const OPENED = "Tradução pronta: abri a nota nova.";
const SAVED = "Tradução pronta: a nota nova está na lista de notas.";

describe("a translation done in the workspace", () => {
  it("never puts back an older list over the folder picked meanwhile", async () => {
    let finish: (l: NoteSummary[]) => void = () => undefined;
    const { api, notes } = vault((folder) =>
      folder === "fb"
        ? Promise.resolve([inB])
        : new Promise<NoteSummary[]>((r) => (finish = r)),
    );
    render(<App api={api} />);
    await translatePauta();
    await waitFor(() => expect(notes).toHaveBeenLastCalledWith(null));
    // The person goes to folder B while the list of all notes loads.
    fireEvent.click(await screen.findByShadowText("Pasta B"));
    expect(await screen.findByShadowText("Nota da pasta B")).toBeTruthy();
    await act(async () => finish([made, note]));
    expect(await screen.findByShadowText(SAVED)).toBeTruthy();
    expect(screen.queryByShadowText("Agenda")).toBeNull();
    expect(screen.getByShadowText("Nota da pasta B")).toBeTruthy();
  });

  it("from a search, says the new note is open only once all notes are listed", async () => {
    const { api } = vault(() => Promise.reject(new Error("disco cheio")));
    render(<App api={api} />);
    fireEvent.input(await screen.findByShadowLabelText("Buscar notas"), {
      target: { value: "Pauta" },
    });
    await translatePauta();
    expect(await screen.findByShadowText(SAVED)).toBeTruthy();
    expect(screen.queryByShadowText(OPENED)).toBeNull();
  });

  it("from a search, opens the new note in all notes when they are listed", async () => {
    const { api, readNote } = vault(() => Promise.resolve([made, note]));
    render(<App api={api} />);
    fireEvent.input(await screen.findByShadowLabelText("Buscar notas"), {
      target: { value: "Pauta" },
    });
    await translatePauta();
    expect(await screen.findByShadowText(OPENED)).toBeTruthy();
    await waitFor(() => expect(readNote).toHaveBeenCalledWith("n2"));
  });
});
