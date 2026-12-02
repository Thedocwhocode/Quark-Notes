import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { App } from "../App";
import type { Api } from "../lib/api";
import type {
  IncomingShare,
  NoteSummary,
  SyncEvent,
  SyncInfo,
} from "../lib/types";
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
  excerpt: "item 1",
  kind: "doc",
  folder_id: null,
  pinned: false,
  updated_at: 1,
  created_at: 1,
  trashed: false,
};

/** An unlocked vault whose sync events the test can push. */
function unlocked(extra: Partial<Api> = {}) {
  let push: (e: SyncEvent) => void = () => undefined;
  const notes = vi.fn().mockResolvedValue([note]);
  const folders = vi.fn().mockResolvedValue([]);
  const api = fakeApi({
    vaultStatus: () => Promise.resolve("unlocked"),
    functions: () => Promise.resolve([]),
    folders,
    notes,
    syncInfo: () => Promise.resolve(off),
    sharesIncoming: () => Promise.resolve([]),
    onSync: (cb) => {
      push = cb;
      return Promise.resolve(() => undefined);
    },
    ...extra,
  });
  return { api, notes, folders, push: (e: SyncEvent) => act(() => push(e)) };
}

describe("sync in the window", () => {
  it("shows the status and turns sync on from the dialog", async () => {
    const syncEnable = vi
      .fn()
      .mockResolvedValue({
        ...off,
        enabled: true,
        server: "wss://s/v1/sync",
        state: "connecting",
      });
    const { api, push } = unlocked({ syncEnable });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Desligada"));
    const dialog = await findDialog();
    expect(within(dialog).getByShadowTestId("share-code").textContent).toBe(
      "qn1:abc",
    );
    fireEvent.input(await within(dialog).findByShadowLabelText("Endereço do servidor"), {
      target: { value: " wss://s/v1/sync " },
    });
    fireEvent.click(
      await within(dialog).findByShadowRole("button", { name: "Ligar sincronização" }),
    );
    await waitFor(() =>
      expect(syncEnable).toHaveBeenCalledWith("wss://s/v1/sync"),
    );
    await within(dialog).findByShadowText("Conectando…");
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Fechar" }));
    await push({
      kind: "status",
      ...off,
      enabled: true,
      server: "wss://s/v1/sync",
      state: "online",
    });
    await screen.findByShadowText("Sincronizado");
  });

  it("reloads the list and folders when another device changed them", async () => {
    const { api, notes, folders, push } = unlocked();
    render(<App api={api} />);
    await screen.findByShadowText("Pauta");
    const n0 = notes.mock.calls.length;
    const f0 = folders.mock.calls.length;
    await push({
      kind: "changes",
      notes: ["n1"],
      tree: true,
      shares: false,
      errors: [],
      attachments: [],
    });
    await waitFor(() => expect(notes.mock.calls.length).toBeGreaterThan(n0));
    expect(folders.mock.calls.length).toBeGreaterThan(f0);
  });

  it("reads a note's attachments again when a file came from another device", async () => {
    const attachments = vi.fn().mockResolvedValue([]);
    const { api, push } = unlocked({ attachments });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Pauta"));
    await waitFor(() => expect(attachments).toHaveBeenCalledWith("n1"));
    const before = attachments.mock.calls.length;
    await push({
      kind: "changes",
      notes: [],
      tree: false,
      shares: false,
      errors: [],
      attachments: ["n1"],
    });
    await waitFor(() => expect(attachments.mock.calls.length).toBeGreaterThan(before));
  });

  it("lists invitations and opens the note once accepted", async () => {
    const invite: IncomingShare = {
      id: 7,
      title: "Pauta",
      kind: "doc",
      from_code: "qn1:ana",
      from_fingerprint: "EF56 7890",
      role: "reader",
      known_sender: false,
      verified_sender: false,
      from_name: "",
    };
    let pending = [invite];
    const shareAccept = vi.fn().mockImplementation(() => {
      pending = [];
      return Promise.resolve("n1");
    });
    const { api } = unlocked({
      sharesIncoming: () => Promise.resolve(pending),
      shareAccept,
      readNote: () =>
        Promise.resolve({ note, body: "# Pauta\n\nitem 1", version: "v0" }),
      render: () => Promise.resolve({ html: "", css: "", diagnostics: [] } as never),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Compartilhados comigo"));
    const dialog = await findDialog();
    expect(within(dialog).getByShadowText(/EF56 7890/)).toBeTruthy();
    expect(within(dialog).getByShadowText("Só leitura")).toBeTruthy();
    expect(within(dialog).getByShadowText(/Pessoa nova/)).toBeTruthy();
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Aceitar" }));
    await waitFor(() => expect(shareAccept).toHaveBeenCalledWith(7));
    await waitFor(() =>
      expect(screen.queryByShadowText("Compartilhados comigo")).toBeNull(),
    );
  });

  it("shares a note from its menu", async () => {
    const noteShare = vi
      .fn()
      .mockResolvedValue([
        { code: "qn1:bia", fingerprint: "1111 2222", role: "reader", name: "" },
      ]);
    const { api, push } = unlocked({
      noteShare,
      noteMembers: () => Promise.resolve([]),
    });
    render(<App api={api} />);
    const item = await screen.findByShadowText("Pauta");
    await push({
      kind: "status",
      ...off,
      enabled: true,
      server: "wss://s",
      state: "online",
    });
    await screen.findByShadowText("Sincronizado");
    fireEvent.contextMenu(item);
    fireEvent.click(await screen.findByShadowText("Compartilhar…"));
    const dialog = await findDialog();
    fireEvent.input(await within(dialog).findByShadowLabelText(/código/i), {
      target: { value: "qn1:bia" },
    });
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Só leitura" }));
    fireEvent.click(
      await within(dialog).findByShadowRole("button", { name: "Compartilhar" }),
    );
    await waitFor(() =>
      expect(noteShare).toHaveBeenCalledWith("n1", "qn1:bia", "reader"),
    );
    await within(dialog).findByShadowText(/1111 2222/);
  });

  it("shares from the editor's button and names the person", async () => {
    const noteShare = vi.fn().mockResolvedValue([]);
    const contactName = vi.fn().mockResolvedValue([]);
    const noteMembers = vi
      .fn()
      .mockResolvedValueOnce([])
      .mockResolvedValue([
        { code: "qn1:bia", fingerprint: "1111 2222", role: "editor", name: "Bia" },
      ]);
    const { api, push } = unlocked({
      noteShare,
      contactName,
      noteMembers,
      readNote: () => Promise.resolve({ note, body: "# Pauta", version: "v0" }),
      render: () =>
        Promise.resolve({ html: "", css: "", diagnostics: [] } as never),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Pauta"));
    await push({
      kind: "status",
      ...off,
      enabled: true,
      server: "wss://s",
      state: "online",
    });
    fireEvent.click(
      await screen.findByShadowRole("button", { name: "Compartilhar esta nota" }),
    );
    const dialog = await findDialog();
    fireEvent.input(await within(dialog).findByShadowLabelText(/código/i), {
      target: { value: "qn1:bia" },
    });
    fireEvent.input(await within(dialog).findByShadowLabelText(/Nome/), {
      target: { value: "Bia" },
    });
    fireEvent.click(
      await within(dialog).findByShadowRole("button", { name: "Compartilhar" }),
    );
    await waitFor(() =>
      expect(contactName).toHaveBeenCalledWith("qn1:bia", "Bia"),
    );
    expect(noteShare).toHaveBeenCalledWith("n1", "qn1:bia", "editor");
    expect(await within(dialog).findByShadowText("Bia")).toBeTruthy();
  });

  it("names a contact in the contacts screen", async () => {
    const contactName = vi.fn().mockResolvedValue([
      { code: "qn1:ana", fingerprint: "EF56 7890", first_seen: 1, verified: false, name: "Ana" },
    ]);
    const { api, push } = unlocked({
      contactName,
      devicesList: () => Promise.resolve(),
      contacts: () =>
        Promise.resolve([
          { code: "qn1:ana", fingerprint: "EF56 7890", first_seen: 1, verified: false, name: "" },
        ]),
    });
    render(<App api={api} />);
    await screen.findByShadowText("Pauta");
    await push({
      kind: "status",
      ...off,
      enabled: true,
      server: "wss://s",
      state: "online",
    });
    fireEvent.click(await screen.findByShadowText("Sincronizado"));
    fireEvent.click(
      await screen.findByShadowRole("button", { name: "Contatos e aparelhos" }),
    );
    const field = await screen.findByShadowLabelText("Nome de EF56 7890");
    fireEvent.input(field, { target: { value: "Ana" } });
    fireEvent.blur(field);
    await waitFor(() =>
      expect(contactName).toHaveBeenCalledWith("qn1:ana", "Ana"),
    );
  });

  it("opens a read-only note with a banner", async () => {
    const { api, push } = unlocked({
      readNote: () => Promise.resolve({ note, body: "# Pauta", version: "v0" }),
      render: () => Promise.resolve({ html: "", css: "", diagnostics: [] } as never),
      noteWritable: () => Promise.resolve(false),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Pauta"));
    await push({
      kind: "status",
      ...off,
      enabled: true,
      server: "wss://s",
      state: "online",
    });
    expect(await screen.findByShadowText(/Somente leitura/)).toBeTruthy();
    // A note you may only read is not yours to share or format.
    expect(screen.queryByShadowRole("button", { name: "Compartilhar esta nota" })).toBeNull();
    expect(
      (screen.getByShadowRole("button", { name: "Negrito (Ctrl+B)" }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });

  it("lists devices and revokes a lost one", async () => {
    const deviceRevoke = vi.fn().mockResolvedValue(undefined);
    const devicesList = vi.fn().mockResolvedValue(undefined);
    const { api, push } = unlocked({
      devicesList,
      deviceRevoke,
      contacts: () =>
        Promise.resolve([
          {
            code: "qn1:ana",
            fingerprint: "EF56 7890",
            first_seen: 1,
            verified: false,
            name: "",
          },
        ]),
    });
    render(<App api={api} />);
    await screen.findByShadowText("Pauta");
    await push({
      kind: "status",
      ...off,
      enabled: true,
      server: "wss://s",
      state: "online",
    });
    fireEvent.click(await screen.findByShadowText("Sincronizado"));
    fireEvent.click(
      await screen.findByShadowRole("button", { name: "Contatos e aparelhos" }),
    );
    await screen.findByShadowText(/EF56 7890/);
    fireEvent.click(screen.getByShadowRole("tab", { name: "Aparelhos" }));
    await waitFor(() => expect(devicesList).toHaveBeenCalled());
    await push({
      kind: "changes",
      notes: [],
      tree: false,
      shares: false,
      errors: [],
      attachments: [],
      devices: [
        {
          id: "aa".repeat(32),
          created_at: 1,
          last_seen: 2,
          revoked: false,
          this_device: true,
        },
        {
          id: "bb".repeat(32),
          created_at: 1,
          last_seen: 2,
          revoked: false,
          this_device: false,
        },
      ],
    });
    expect(await screen.findByShadowText("Este computador")).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Revogar" }));
    await waitFor(() =>
      expect(deviceRevoke).toHaveBeenCalledWith("bb".repeat(32)),
    );
  });
});
