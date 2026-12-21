import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { App } from "../App";
import type { Api } from "../lib/api";
import type {
  DeviceView,
  IncomingHandover,
  IncomingShare,
  Member,
  NoteSummary,
  SyncEvent,
  SyncInfo,
} from "../lib/types";
import { findDialog } from "../test/dialog";
import { fakeApi, off } from "../test/app";

/** The status event of sync coming online with `server` ("wss://s" unless given). */
function onlineEvent(server = "wss://s"): SyncEvent {
  return { kind: "status", ...off, enabled: true, server, state: "online" };
}

/** A device row: id `c` repeated, another device, on the server, not revoked,
 * unless `over` says otherwise. */
function device(c: string, over: Partial<DeviceView> = {}): DeviceView {
  return { id: c.repeat(32), created_at: 1, last_seen: 2, revoked: false, this_device: false, on_server: true, ...over };
}

/** The changes event that carries a fresh device list from the server. */
function devicesEvent(devices: DeviceView[]): SyncEvent {
  return { kind: "changes", notes: [], tree: false, shares: false, errors: [], attachments: [], incoming: [], devices };
}

/** Opens "Contatos e aparelhos" from the sync chip once it says "Sincronizado". */
async function openContacts() {
  fireEvent.click(await screen.findByShadowText("Sincronizado"));
  fireEvent.click(await screen.findByShadowRole("button", { name: "Contatos e aparelhos" }));
}

/** Opens Contatos e aparelhos → Aparelhos with the vault online, and waits
 * until opening the tab asks the server for its list; gives back the
 * `devicesList` mock and `push`. Like ringing the front desk: the list
 * only comes back after the call has gone out. */
async function openDevices(extra: Partial<Api> = {}) {
  const devicesList = vi.fn().mockResolvedValue(undefined);
  const { api, push } = unlocked({ devicesList, contacts: () => Promise.resolve([]), ...extra });
  render(<App api={api} />);
  await screen.findByShadowText("Pauta");
  await push(onlineEvent());
  await openContacts();
  const tab = await screen.findByShadowRole("tab", { name: "Aparelhos" });
  const before = devicesList.mock.calls.length;
  fireEvent.click(tab);
  await waitFor(() => expect(devicesList.mock.calls.length).toBeGreaterThan(before));
  return { devicesList, push };
}

const note: NoteSummary = {
  id: "n1",
  title: "Pauta",
  excerpt: "item 1",
  kind: "doc",
  folder_id: null,
  pinned: false,
  updated_at: 1,
  created_at: 1,
  trashed: false, sensitive: false, guarded: false,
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
    handoversIncoming: () => Promise.resolve([]),
    onSync: (cb) => {
      push = cb;
      return Promise.resolve(() => undefined);
    },
    ...extra,
  });
  return { api, notes, folders, push: (e: SyncEvent) => act(() => push(e)) };
}

/** Opens the sync window online with "wss://s" and pushes a reading of the
 * space used (4.6 of 5 GB); gives back the window, the reading and `push`. */
async function openWithUsage(extra: Partial<Api> = {}) {
  const syncUsage = vi.fn().mockResolvedValue(undefined);
  const { api, push } = unlocked({ syncUsage, ...extra });
  render(<App api={api} />);
  await screen.findByShadowText("Pauta");
  await push(onlineEvent());
  fireEvent.click(await screen.findByShadowText("Sincronizado"));
  const dialog = await findDialog();
  await waitFor(() => expect(syncUsage).toHaveBeenCalled());
  const GIB = 1024 * 1024 * 1024;
  await push({
    kind: "changes",
    notes: [],
    tree: false,
    shares: false,
    errors: [],
    attachments: [],
    incoming: [],
    usage: {
      stored: 4.6 * GIB,
      stored_max: 5 * GIB,
      items: 10,
      items_max: 1000,
      sent_today: 512 * 1024,
      sent_max: 2 * GIB,
      day_ends_in: 3600,
    },
  });
  const usage = await within(dialog).findByShadowTestId("sync-usage");
  return { dialog, usage, push };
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
      incoming: [],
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
      incoming: [],
    });
    await waitFor(() => expect(attachments.mock.calls.length).toBeGreaterThan(before));
  });

  it("reads only the row of attachments again when a PDF on its way moved on", async () => {
    const incomingAttachments = vi.fn().mockResolvedValue([]);
    const referenceGet = vi.fn().mockResolvedValue(null);
    const { api, push } = unlocked({ incomingAttachments, referenceGet });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Pauta"));
    await waitFor(() => expect(incomingAttachments).toHaveBeenCalledWith("n1"));
    const before = incomingAttachments.mock.calls.length;
    const records = referenceGet.mock.calls.length;
    await push({
      kind: "changes",
      notes: [],
      tree: false,
      shares: false,
      errors: [],
      attachments: [],
      incoming: ["n1"],
    });
    await waitFor(() => expect(incomingAttachments.mock.calls.length).toBeGreaterThan(before));
    // The record is not read again: a filling under way there stays.
    expect(referenceGet.mock.calls.length).toBe(records);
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

  /**
   * Shares the note "Pauta" from its menu with "qn1:bia", as a reader when
   * `reader` is set; the app answers with `member`. Returns the mock and
   * the dialog.
   */
  async function shareFromMenu(
    member: Member,
    reader: boolean,
    noteMembers: Api["noteMembers"] = () => Promise.resolve([]),
  ) {
    const noteShare = vi.fn().mockResolvedValue([member]);
    const { api, push } = unlocked({ noteShare, noteMembers });
    render(<App api={api} />);
    const item = await screen.findByShadowText("Pauta");
    await push(onlineEvent());
    await screen.findByShadowText("Sincronizado");
    fireEvent.contextMenu(item);
    fireEvent.click(await screen.findByShadowText("Compartilhar…"));
    const dialog = await findDialog();
    fireEvent.input(await within(dialog).findByShadowLabelText(/código/i), {
      target: { value: "qn1:bia" },
    });
    if (reader) {
      fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Só leitura" }));
    }
    fireEvent.click(
      await within(dialog).findByShadowRole("button", { name: "Compartilhar" }),
    );
    return { noteShare, dialog, push };
  }

  it("shares a note from its menu", async () => {
    const { noteShare, dialog } = await shareFromMenu(
      { code: "qn1:bia", fingerprint: "1111 2222", role: "reader", name: "", waiting: false },
      true,
    );
    await waitFor(() =>
      expect(noteShare).toHaveBeenCalledWith("n1", "qn1:bia", "reader"),
    );
    await within(dialog).findByShadowText(/1111 2222/);
  });

  it("shows an invite waiting for the person's key card until it goes out", async () => {
    const bia: Member = { code: "qn1:bia", fingerprint: "1111 2222", role: "editor", name: "", waiting: true };
    const noteMembers = vi.fn().mockResolvedValue([]);
    const { dialog, push } = await shareFromMenu(bia, false, noteMembers);
    await within(dialog).findByShadowText(/Convite à espera/);
    // The card came and the invite went out: the open window reads the list again.
    noteMembers.mockResolvedValue([{ ...bia, waiting: false }]);
    await push({ kind: "changes", notes: [], tree: true, shares: false, errors: [], attachments: [], incoming: [] });
    await waitFor(() => expect(within(dialog).queryByShadowText(/Convite à espera/)).toBeNull());
    await within(dialog).findByShadowText(/1111 2222/);
  });

  it("shares from the editor's button and names the person", async () => {
    const noteShare = vi.fn().mockResolvedValue([]);
    const contactName = vi.fn().mockResolvedValue([]);
    const noteMembers = vi
      .fn()
      .mockResolvedValueOnce([])
      .mockResolvedValue([
        { code: "qn1:bia", fingerprint: "1111 2222", role: "editor", name: "Bia", waiting: false },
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
    await push(onlineEvent());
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

  it("shows the space the account uses on the server, and warns when almost full", async () => {
    const { dialog, usage, push } = await openWithUsage();
    expect(usage.textContent).toContain("4,6 GB de 5 GB usados");
    expect(usage.textContent).toContain("Enviado hoje: 512 KB de 2 GB");
    expect(usage.textContent).toContain("10 de 1.000 alterações guardadas");
    expect(usage.textContent).toContain("quase cheia");
    // The same server and account again: the reading stays.
    await push(onlineEvent());
    expect(within(dialog).queryByShadowTestId("sync-usage")).not.toBeNull();
    // Another server: the reading belonged to the old one and goes away.
    await push(onlineEvent("wss://other"));
    await waitFor(() =>
      expect(within(dialog).queryByShadowTestId("sync-usage")).toBeNull(),
    );
  });

  it("forgets the space used as soon as the window turns sync off, before any status event", async () => {
    const syncDisable = vi.fn().mockResolvedValue(off);
    const { dialog } = await openWithUsage({ syncDisable });
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Desligar" }));
    await waitFor(() => expect(syncDisable).toHaveBeenCalled());
    await waitFor(() =>
      expect(within(dialog).queryByShadowTestId("sync-usage")).toBeNull(),
    );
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
    await push(onlineEvent());
    await openContacts();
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
    await push(onlineEvent());
    expect(await screen.findByShadowText(/Somente leitura/)).toBeTruthy();
    // A note you may only read is not yours to share or format.
    expect(screen.queryByShadowRole("button", { name: "Compartilhar esta nota" })).toBeNull();
    expect(
      (screen.getByShadowRole("button", { name: "Negrito (Ctrl+B)" }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });

  it("lists devices and revokes a lost one", async () => {
    const deviceRevoke = vi.fn().mockResolvedValue(undefined);
    const { push } = await openDevices({ deviceRevoke });
    await push(
      devicesEvent([
        device("aa", { this_device: true }),
        device("bb"),
        device("cc", { last_seen: 3, on_server: false }),
      ]),
    );
    expect(await screen.findByShadowText("Este computador")).toBeTruthy();
    const revoke = screen.getAllByShadowRole("button", { name: "Revogar" });
    expect(revoke).toHaveLength(2);
    fireEvent.click(revoke[0]);
    await waitFor(() =>
      expect(deviceRevoke).toHaveBeenCalledWith("bb".repeat(32)),
    );
    // A device the restored server no longer lists is still revocable,
    // with a line that says why it is not on the server's list.
    expect(screen.getByShadowText(/Não está mais na lista do servidor/)).toBeTruthy();
    fireEvent.click(revoke[1]);
    await waitFor(() =>
      expect(deviceRevoke).toHaveBeenCalledWith("cc".repeat(32)),
    );
  });

  it("hides the old device list until the server sends a fresh one, and stops waiting when asking fails", async () => {
    const listWith = (revoked: boolean) =>
      devicesEvent([device("aa", { this_device: true }), device("bb", { revoked })]);
    // Opening the tab asks the server again; its answer comes after.
    const { devicesList, push } = await openDevices();
    await push(listWith(true));
    expect(await screen.findByShadowText("Revogado")).toBeTruthy();
    // Asking again hides the old list: its "revoked" may predate a restore.
    const asked = devicesList.mock.calls.length;
    fireEvent.click(screen.getByShadowRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(devicesList.mock.calls.length).toBe(asked + 1));
    expect(screen.queryByShadowText("Revogado")).toBeNull();
    expect(screen.getByShadowText("Carregando…")).toBeTruthy();
    // The server's answer shows again, with what it says now.
    await push(listWith(false));
    expect(await screen.findByShadowRole("button", { name: "Revogar" })).toBeTruthy();
    // A request that fails ends the wait: the error shows, not "Carregando…",
    // and the old list stays hidden.
    devicesList.mockRejectedValueOnce("sem conexão com o servidor");
    fireEvent.click(screen.getByShadowRole("button", { name: "Atualizar" }));
    expect(await screen.findByShadowText("sem conexão com o servidor")).toBeTruthy();
    await waitFor(() => expect(screen.queryByShadowText("Carregando…")).toBeNull());
    expect(screen.queryByShadowRole("button", { name: "Revogar" })).toBeNull();
  });
});

const WORDS = Array.from({ length: 24 }, (_, i) => `palavra${i + 1}`);

describe("changing the master key", () => {
  async function openRotation(extra: Partial<Api>) {
    const { api } = unlocked({ masterRotationPending: () => Promise.resolve(false), ...extra });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Trocar a chave mestra" }));
    const dialog = await findDialog("Trocar a chave mestra");
    fireEvent.input(await within(dialog).findByShadowLabelText("Senha atual", { selector: "input" }), {
      target: { value: "a senha de sempre" },
    });
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Gerar as palavras novas" }));
    await within(dialog).findByShadowTestId("new-recovery-words");
    return dialog;
  }

  it("asks the password, shows the new words and changes only once they are typed back", async () => {
    const masterRotationBegin = vi.fn().mockResolvedValue(WORDS);
    const masterRotationConfirm = vi.fn().mockResolvedValue(undefined);
    const dialog = await openRotation({ masterRotationBegin, masterRotationConfirm });
    expect(masterRotationBegin).toHaveBeenCalledWith("a senha de sempre");
    expect(within(dialog).getByShadowText("palavra24")).toBeTruthy();
    const next = (await within(dialog).findByShadowRole("button", { name: "Continuar" })) as HTMLButtonElement;
    expect(next.disabled).toBe(true);
    fireEvent.click(await within(dialog).findByShadowRole("checkbox", { name: "Anotei as 24 palavras novas" }));
    await waitFor(() => expect(next.disabled).toBe(false));
    fireEvent.click(next);
    const change = (await within(dialog).findByShadowRole("button", { name: "Trocar a chave mestra" })) as HTMLButtonElement;
    fireEvent.input(await within(dialog).findByShadowLabelText("As 24 palavras novas", { selector: "textarea" }), {
      target: { value: WORDS.slice(0, 23).join(" ") },
    });
    await waitFor(() => expect(change.disabled).toBe(true));
    fireEvent.input(await within(dialog).findByShadowLabelText("As 24 palavras novas", { selector: "textarea" }), {
      target: { value: ` ${WORDS.join(" ").toUpperCase()} ` },
    });
    await waitFor(() => expect(change.disabled).toBe(false));
    expect(masterRotationConfirm).not.toHaveBeenCalled();
    fireEvent.click(change);
    await waitFor(() => expect(masterRotationConfirm).toHaveBeenCalledWith(WORDS.join(" ")));
    await screen.findByShadowText(/Chave mestra trocada/);
  });

  it("drops the change when cancelled after the words were shown", async () => {
    const masterRotationCancel = vi.fn().mockResolvedValue(undefined);
    const masterRotationConfirm = vi.fn();
    const dialog = await openRotation({
      masterRotationBegin: () => Promise.resolve(WORDS),
      masterRotationCancel,
      masterRotationConfirm,
    });
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(masterRotationCancel).toHaveBeenCalled());
    expect(masterRotationConfirm).not.toHaveBeenCalled();
  });

  it("shows Rust's answer when the password is wrong, and stays on the first step", async () => {
    const { api } = unlocked({
      masterRotationPending: () => Promise.resolve(true),
      masterRotationBegin: () => Promise.reject("Senha incorreta."),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Trocar a chave mestra" }));
    const dialog = await findDialog("Trocar a chave mestra");
    await within(dialog).findByShadowText(/Uma troca começada antes ainda espera/);
    fireEvent.input(await within(dialog).findByShadowLabelText("Senha atual", { selector: "input" }), {
      target: { value: "errada" },
    });
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Gerar as palavras novas" }));
    await within(dialog).findByShadowText("Senha incorreta.");
    expect(within(dialog).queryByShadowTestId("new-recovery-words")).toBeNull();
  });
});

describe("when the old account stayed open (v0.9.54)", () => {
  const online: SyncInfo = { ...off, enabled: true, server: "wss://s/v1/sync", state: "online" };

  it("keeps the notice after reconnecting, until dismissed", async () => {
    let info: SyncInfo = { ...online, old_account_notice: "left_open" };
    const syncDismissOldAccountNotice = vi.fn(() => {
      info = { ...info, old_account_notice: null };
      return Promise.resolve(info);
    });
    const { api } = unlocked({ syncInfo: () => Promise.resolve(info), syncDismissOldAccountNotice });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Sincronizado"));
    const dialog = await findDialog();
    await within(dialog).findByShadowText(/A conta antiga ficou aberta no servidor/);
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Entendi" }));
    await waitFor(() => expect(syncDismissOldAccountNotice).toHaveBeenCalled());
    await waitFor(() =>
      expect(within(dialog).queryByShadowText(/A conta antiga ficou aberta no servidor/)).toBeNull(),
    );
  });

  it("offers joining the new keys though the account is not closed", async () => {
    const { api } = unlocked({ syncInfo: () => Promise.resolve(online) });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Sincronizado"));
    const dialog = await findDialog();
    await within(dialog).findByShadowText(/continua na conta antiga/);
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Entrar com as palavras novas" }));
    const relink = await findDialog("Este aparelho precisa das palavras novas");
    // The old account may still be open, so the dialog never says it closed.
    await within(relink).findByShadowText(/passar para a conta nova/);
    expect(within(relink).queryByShadowText(/encerrada/)).toBeNull();
  });
});

describe("after another device changed the master key", () => {
  const closed: SyncInfo = {
    ...off,
    enabled: true,
    server: "wss://s/v1/sync",
    state: "offline",
    account_closed: true,
  };

  it("offers joining with the new words and tells what is still on its way", async () => {
    const vaultRelink = vi.fn().mockResolvedValue(undefined);
    let info = closed;
    const { api } = unlocked({
      syncInfo: () => Promise.resolve(info),
      vaultRelink: (...args: Parameters<Api["vaultRelink"]>) => {
        info = { ...closed, account_closed: false, state: "connecting" };
        return vaultRelink(...args);
      },
      carryLeft: () => Promise.resolve({ notes: 2, waiting_for_owners: 0, files: 1 }),
    });
    render(<App api={api} />);
    const dialog = await findDialog("Este aparelho precisa das palavras novas");
    const join = (await within(dialog).findByShadowRole("button", { name: "Entrar com as palavras novas" })) as HTMLButtonElement;
    fireEvent.input(await within(dialog).findByShadowLabelText("As 24 palavras novas", { selector: "textarea" }), {
      target: { value: WORDS.join(" ") },
    });
    expect(join.disabled).toBe(true);
    fireEvent.input(await within(dialog).findByShadowLabelText("A senha deste aparelho", { selector: "input" }), {
      target: { value: "cavalo correto bateria grampo" },
    });
    await waitFor(() => expect(join.disabled).toBe(false));
    fireEvent.click(join);
    await waitFor(() =>
      expect(vaultRelink).toHaveBeenCalledWith(WORDS.join(" "), "cavalo correto bateria grampo"),
    );
    await screen.findByShadowText(/Faltam trazer 3 itens/);
    await screen.findByShadowText("Conectando…");
  });

  it("offers joining the new keys, not a third change, from the sidebar", async () => {
    const masterRotationBegin = vi.fn();
    const { api } = unlocked({ syncInfo: () => Promise.resolve(closed), masterRotationBegin });
    render(<App api={api} />);
    const first = await findDialog("Este aparelho precisa das palavras novas");
    fireEvent.click(await within(first).findByShadowRole("button", { name: "Agora não" }));
    await waitFor(() =>
      expect(screen.queryByShadowRole("dialog", { name: "Este aparelho precisa das palavras novas" })).toBeNull(),
    );
    fireEvent.click(await screen.findByShadowRole("button", { name: "Trocar a chave mestra" }));
    await findDialog("Este aparelho precisa das palavras novas");
    expect(screen.queryByShadowRole("dialog", { name: "Trocar a chave mestra" })).toBeNull();
    expect(masterRotationBegin).not.toHaveBeenCalled();
  });

  it("can be put off and found again on the sync screen", async () => {
    const { api } = unlocked({ syncInfo: () => Promise.resolve(closed) });
    render(<App api={api} />);
    const first = await findDialog("Este aparelho precisa das palavras novas");
    fireEvent.click(await within(first).findByShadowRole("button", { name: "Agora não" }));
    await waitFor(() =>
      expect(screen.queryByShadowRole("dialog", { name: "Este aparelho precisa das palavras novas" })).toBeNull(),
    );
    fireEvent.click(await screen.findByShadowText("Conta encerrada"));
    const sync = await findDialog("Sincronização e compartilhamento");
    fireEvent.click(await within(sync).findByShadowRole("button", { name: "Entrar com as palavras novas" }));
    await findDialog("Este aparelho precisa das palavras novas");
  });
});

describe("a member who changed keys", () => {
  const moved: IncomingHandover = {
    id: 5,
    from_code: "qn1:bia2",
    from_fingerprint: "9999 0000",
    moved_from_code: "qn1:bia",
    moved_from_name: "Bia",
    notes: ["Pauta", ""],
    disputed: false,
  };
  const online: SyncInfo = { ...off, enabled: true, server: "wss://s/v1/sync", state: "online" };

  it("is answered in the inbox, with the new fingerprint and the notes it reaches", async () => {
    let pending = [moved];
    const handoverAccept = vi.fn().mockImplementation(() => {
      pending = [];
      return Promise.resolve();
    });
    const { api } = unlocked({
      syncInfo: () => Promise.resolve(online),
      handoversIncoming: () => Promise.resolve(pending),
      handoverAccept,
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Compartilhados comigo"));
    const dialog = await findDialog();
    await within(dialog).findByShadowText(/9999 0000/);
    expect(within(dialog).getByShadowText(/Está em 2 notas suas: Pauta, Sem título/)).toBeTruthy();
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Aceitar" }));
    await waitFor(() => expect(handoverAccept).toHaveBeenCalledWith(5));
  });

  it("cannot be accepted offline or while another message disputes it, only declined", async () => {
    const handoverDecline = vi.fn().mockResolvedValue(undefined);
    const handoverAccept = vi.fn();
    const { api } = unlocked({
      syncInfo: () => Promise.resolve({ ...online, state: "offline" }),
      handoversIncoming: () => Promise.resolve([moved, { ...moved, id: 6, disputed: true }]),
      handoverAccept,
      handoverDecline,
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Compartilhados comigo"));
    const dialog = await findDialog();
    await within(dialog).findByShadowText(/Para aceitar, conecte-se/);
    await within(dialog).findByShadowText(/Outra mensagem diz/);
    const accepts = (await within(dialog).findAllByShadowRole("button", { name: "Aceitar" })) as HTMLButtonElement[];
    expect(accepts.every((b) => b.disabled)).toBe(true);
    fireEvent.click((await within(dialog).findAllByShadowRole("button", { name: "Recusar" }))[1]);
    await waitFor(() => expect(handoverDecline).toHaveBeenCalledWith(6));
    expect(handoverAccept).not.toHaveBeenCalled();
  });
});

describe("after the account was deleted on another device", () => {
  const deleted: SyncInfo = {
    ...off,
    enabled: true,
    server: "wss://s/v1/sync",
    state: "offline",
    error: { code: "sync_offline", params: { detail: "this account was deleted" } },
    account_deleted: true,
  };

  it("says so and points to deleting this computer's vault, with no other way out", async () => {
    const { api } = unlocked({ syncInfo: () => Promise.resolve(deleted) });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Conta apagada"));
    const dialog = await findDialog();
    await within(dialog).findByShadowText(/use Segurança > Apagar a conta/);
    // Neither the error of a dropped connection nor joining new words:
    // the account is gone.
    expect(within(dialog).queryByShadowText(/this account was deleted/)).toBeNull();
    expect(within(dialog).queryByShadowRole("button", { name: "Entrar com as palavras novas" })).toBeNull();
    expect(within(dialog).queryByShadowText(/encerrada/)).toBeNull();
  });
});
