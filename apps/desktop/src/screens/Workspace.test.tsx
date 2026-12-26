import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { App } from "../App";
import { hasKey } from "../i18n";
import { withSummary } from "./Workspace";
import type { Api } from "../lib/api";
import type { AskEvent, AskStatus, Folder, NoteSummary, ScreeningView, SyncEvent, VoiceEvent } from "../lib/types";
import { findDialog } from "../test/dialog";
import { findLabelled } from "../test/labelled";
import { fakeApi, off } from "../test/app";
import { NOTE_DRAG_TYPE } from "../lib/noteDrag";
import { noteSaves } from "../lib/noteSaves";
import { ready } from "../test/askStatus";
import { keptMeeting, meetingReady } from "../test/meeting";
import { NO_THESIS } from "../manuscript/model";
import { patientWaits } from "../test/waits";

// pdf.js can't draw in the test window: the reader gets a three-page file.
vi.mock("../pdf/engine", () => ({
  PdfError: class extends Error {},
  openPdf: async () => ({
    pages: 3,
    page: async (number: number) => ({
      number,
      width: 100,
      height: 200,
      userUnit: 1,
      draw: () => ({ done: Promise.resolve(), cancel: () => undefined }),
      drawText: () => ({ done: Promise.resolve(), cancel: () => undefined }),
    }),
    destroy: async () => undefined,
  }),
}));

// Each test here draws the whole app, whose Material controls each carry a
// shadow root, so one shadow-DOM query takes a good part of a second on a
// busy CI machine, and the one-second default wait got too few looks there
// (the look at what the server sees failed once on the CI, Dec 23, and once
// on a first local run). The same screens are awaited, with more patience.
patientWaits();

const note: NoteSummary = {
  id: "n1",
  title: "Pauta",
  excerpt: "",
  kind: "doc",
  folder_id: null,
  pinned: false,
  updated_at: 1,
  created_at: 1,
  trashed: false, sensitive: false, guarded: false,
};
const made: NoteSummary = { ...note, id: "n2", title: "Agenda" };
const folderB: Folder = { id: "fb", parent_id: null, name: "Pasta B", sort: 0, icon: null, color: null, sensitive: false };
const inB: NoteSummary = { ...note, id: "nb", title: "Nota da pasta B", folder_id: "fb" };

/** The calls every unlocked vault here answers the same way. */
const unlocked: Partial<Api> = {
  vaultStatus: () => Promise.resolve("unlocked"),
  functions: () => Promise.resolve([]),
  folders: () => Promise.resolve([folderB]),
  search: () => Promise.resolve([{ note, snippet: "", meaning: false }]),
  syncInfo: () => Promise.resolve(off),
  sharesIncoming: () => Promise.resolve([]),
  handoversIncoming: () => Promise.resolve([]),
  onSync: () => Promise.resolve(() => undefined),
  render: () => Promise.resolve({ html: "", css: "", diagnostics: [] } as never),
  askStatus: () => Promise.resolve(ready),
  onAsk: () => Promise.resolve(() => undefined),
  askCancel: () => Promise.resolve(),
};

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
    ...unlocked,
    notes,
    readNote,
    noteTranslate: () => {
      translated = true;
      return Promise.resolve({ note_id: "n2", kept: 0 });
    },
  });
  return { api, notes, readNote };
}

/** Says yes to marking the folder sensitive. */
async function confirmFolderMark() {
  const dialog = await findDialog();
  expect(await within(dialog).findByShadowText(/passam a abrir só com a sua senha/)).toBeTruthy();
  fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Marcar como sensível" }));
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

/** A stand-in for sync's stream of events: `onSync` goes in the fake API,
 * and `changes` sends one batch, as when another device changed something
 * (only what changed is given; the rest says nothing changed). */
function syncFeed() {
  let emit: (e: SyncEvent) => void = () => undefined;
  return {
    onSync: (cb: (e: SyncEvent) => void) => {
      emit = cb;
      return Promise.resolve(() => undefined);
    },
    changes: (c: Partial<Omit<Extract<SyncEvent, { kind: "changes" }>, "kind">>) =>
      act(() => emit({ kind: "changes", notes: [], tree: false, shares: false, errors: [], attachments: [], incoming: [], ...c })),
  };
}

describe("a request the server turned down", () => {
  it("is told in the app's language, with no word of the server's", async () => {
    const sync = syncFeed();
    const { api } = vault(() => Promise.resolve([]));
    api.onSync = sync.onSync;
    render(<App api={api} />);
    await screen.findByShadowText("Pasta B");
    const text = "not found on the server (no such account)";
    sync.changes({ errors: [text], refusals: [{ code: "not_found", text }] });
    expect(await screen.findByShadowText(/recusou um pedido: a pessoa, a nota ou o aparelho não está mais nele\./)).toBeTruthy();
    expect(screen.queryByShadowText(/no such account/)).toBeNull();
    // A change that could not be read says more, so it goes first.
    sync.changes({ errors: [text, "nota ilegível"], refusals: [{ code: "not_found", text }] });
    expect(await screen.findByShadowText(/não puderam ser lidas: nota ilegível/)).toBeTruthy();
  });

  it("has words for every reason the server gives", () => {
    for (const code of ["bad_request", "device", "forbidden", "not_found", "too_large", "unsupported", "internal", "account_closed", "account_deleted", "their_account_closed"]) {
      expect(hasKey(`workspace:refused_${code}`), code).toBe(true);
    }
  });
});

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

describe("a mind map made into a text note", () => {
  /** Map "Mapa da tese" in folder B: renames its central idea, asks for a
   * text note while that save waits, lets `meanwhile` act, then lets the
   * save through. Returns the reads to check. */
  async function convertWhile(meanwhile: (reads: { readNote: ReturnType<typeof vi.fn>; notes: ReturnType<typeof vi.fn> }) => Promise<void>) {
    const map: NoteSummary = { ...note, id: "mm", title: "Mapa da tese", kind: "mindmap", folder_id: "fb" };
    const outline: NoteSummary = { ...note, id: "n9", title: "Tópicos da tese", folder_id: "fb" };
    let converted = false;
    let stored: () => void = () => undefined;
    const readNote = vi.fn((id: string) => Promise.resolve({ note: id === "n9" ? outline : id === "mm" ? map : note, body: "", version: "v0" }));
    const mindmapToNote = vi.fn(() => {
      converted = true;
      return Promise.resolve(outline);
    });
    const inFolder = () => (converted ? [outline, map] : [map]);
    const notes = vi.fn((folder: string | null) => Promise.resolve(folder === "fb" ? inFolder() : [...inFolder(), note]));
    const api = fakeApi({
      ...unlocked,
      notes,
      readNote,
      mindmapRead: () => Promise.resolve({ nodes: [{ id: "root", parent: null, text: "Tese", fold: false }] }),
      // The edit's save waits until the test lets it through.
      mindmapApply: vi.fn(() => new Promise<NoteSummary>((ok) => (stored = () => ok(map)))),
      mindmapToNote,
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Mapa da tese"));
    fireEvent.keyDown(await findLabelled('[role="treeitem"]', "Tese"), { key: "F2" });
    const field = await findLabelled("input", "Texto da ideia");
    fireEvent.change(field, { target: { value: "Tese revista" } });
    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.click(await findLabelled("md-icon-button", "Criar nota de texto com os tópicos"));
    await meanwhile({ readNote, notes });
    expect(mindmapToNote).not.toHaveBeenCalled();
    await act(async () => stored());
    expect(await screen.findByShadowText("Nota nova criada: ela está na lista de notas.")).toBeTruthy();
    expect(mindmapToNote).toHaveBeenCalledWith("mm");
    return { readNote, notes };
  }

  it("keeps the new note listed, not opened, when another note is picked while a save waits", async () => {
    const { readNote } = await convertWhile(async (reads) => {
      fireEvent.click(screen.getByShadowText("Pauta"));
      await waitFor(() => expect(reads.readNote).toHaveBeenCalledWith("n1"));
    });
    expect(await screen.findByShadowText("Tópicos da tese")).toBeTruthy();
    expect(readNote).not.toHaveBeenCalledWith("n9");
  });

  it("lists the new note in the folder the person opened while a save waited", async () => {
    let listsBefore = 0;
    const { readNote, notes } = await convertWhile(async (reads) => {
      // The sidebar's row comes first; the list may show the name too.
      fireEvent.click((await screen.findAllByShadowText("Pasta B"))[0]);
      await waitFor(() => expect(reads.notes).toHaveBeenLastCalledWith("fb"));
      listsBefore = reads.notes.mock.calls.length;
    });
    expect(notes.mock.calls.length).toBeGreaterThan(listsBefore);
    // The list read after the conversion is folder B's, the place now shown.
    await waitFor(() => expect(notes).toHaveBeenLastCalledWith("fb"));
    expect(await screen.findByShadowText("Tópicos da tese")).toBeTruthy();
    expect(readNote).not.toHaveBeenCalledWith("n9");
  });
});

describe("notes an import could not trash", () => {
  const left = [
    { id: "x1", title: "Igual" },
    { id: "x2", title: "Igual" },
    { id: "x3", title: "" },
  ];
  const listed = (id: string, title: string): NoteSummary => ({ ...note, id, title, folder_id: "fb" });

  /** The folder menu's "Importar referências…", then a file picked. */
  async function importIntoB() {
    // The sidebar's row comes first; the list may show the name too.
    fireEvent.contextMenu((await screen.findAllByShadowText("Pasta B"))[0]);
    fireEvent.click(await screen.findByShadowText("Importar referências…"));
    const dialog = await findDialog();
    return dialog;
  }

  it("stay listed after one of them is opened, until each is trashed", async () => {
    let inFolder = left.map((n) => listed(n.id, n.title));
    const trashNote = vi.fn((id: string) => {
      const gone = inFolder.find((n) => n.id === id) ?? note;
      inFolder = inFolder.filter((n) => n.id !== id);
      return Promise.resolve({ ...gone, trashed: true });
    });
    const { api: base } = vault(() => Promise.resolve([note]));
    const api = fakeApi({
      ...base,
      notes: (folder: string | null) => Promise.resolve(folder === "fb" ? inFolder : [note, ...inFolder]),
      readNote: (id: string) =>
        Promise.resolve({ note: inFolder.find((n) => n.id === id) ?? note, body: "", version: "v0" }),
      importReferences: () =>
        Promise.reject({
          code: "import_left_notes",
          params: { count: 3 },
          cause: { code: "not_found", params: { detail: "pasta" } },
          notes: left,
        }),
      trashNote,
    } as Partial<Api>);
    render(<App api={api} />);
    await importIntoB();
    const input = screen.getByTestId("arquivo-de-referencias") as HTMLInputElement;
    fireEvent.change(input, { target: { files: [new File(["@article{a, title={A}}"], "b.bib")] } });
    expect(await screen.findByShadowText(/listadas abaixo/)).toBeTruthy();
    fireEvent.click(screen.getByShadowText("Ver as 3 notas que ficaram"));
    fireEvent.click(screen.getAllByShadowRole("button", { name: "Abrir “Igual”" })[0]);
    // The note opens, and the notice says where the rest is.
    expect(
      await screen.findByShadowText(
        "As outras 2 notas que a importação deixou continuam listadas em Importar referências, no menu da pasta.",
      ),
    ).toBeTruthy();
    await waitFor(() => expect(screen.queryByTestId("arquivo-de-referencias")).toBeNull());

    // Back in the dialog, all three are still there to open.
    await importIntoB();
    expect(await screen.findByShadowText(/Uma importação anterior não conseguiu apagar estas 3 notas/)).toBeTruthy();
    fireEvent.click(screen.getByShadowText("Ver as 3 notas que ficaram"));
    expect(screen.getAllByShadowRole("button", { name: /^Abrir “/ })).toHaveLength(3);
    fireEvent.click(screen.getAllByShadowRole("button", { name: "Abrir “Igual”" })[1]);

    // The first one is trashed from the folder's list: it leaves the list.
    await waitFor(() => expect(screen.queryByTestId("arquivo-de-referencias")).toBeNull());
    fireEvent.contextMenu((await screen.findAllByShadowText("Igual"))[0]);
    fireEvent.click(await screen.findByShadowText("Mover para a lixeira"));
    await waitFor(() => expect(trashNote).toHaveBeenCalledWith("x1"));
    await importIntoB();
    fireEvent.click(await screen.findByShadowText("Ver as 2 notas que ficaram"));
    const open = screen.getAllByShadowRole("button", { name: /^Abrir “/ });
    expect(open).toHaveLength(2);
    expect(screen.getByShadowRole("button", { name: "Abrir “Sem título”" })).toBeTruthy();
  });
});

// A manuscript shows its chapters' titles and words from their own notes:
// trashing a chapter from the list reads the open manuscript again, as a
// change sync brings does, so its row says the note is in the trash.
describe("a manuscript open while one of its chapters is trashed", () => {
  /** The workspace with manuscript "Tese" open over chapter "Introdução";
   * `trashNote` moves the chapter out of the list, then answers `answer`. */
  async function thesisOpen(answer: (n: NoteSummary) => Promise<NoteSummary> = (n) => Promise.resolve({ ...n, trashed: true })) {
    const thesis: NoteSummary = { ...note, id: "m1", title: "Tese", kind: "manuscript" };
    const chapter: NoteSummary = { ...note, id: "c1", title: "Introdução" };
    let listed = [thesis, chapter];
    const section = { id: "s1", note: "c1", depth: 1, goal: 0, title: "Introdução", words: 3 };
    const manuscriptRead = vi.fn(() =>
      Promise.resolve({
        title: "Tese",
        goal: 0,
        words: 3,
        sections: [{ ...section, state: listed.includes(chapter) ? "ready" : "trashed", part: "texto", guarded: false }],
        versions: [],
        thesis: NO_THESIS,
      }),
    );
    const trashNote = vi.fn((id: string) => {
      listed = listed.filter((n) => n.id !== id);
      return answer(chapter);
    });
    const sync = syncFeed();
    const api = fakeApi({
      ...unlocked,
      notes: () => Promise.resolve(listed),
      readNote: (id: string) => Promise.resolve({ note: id === "m1" ? thesis : chapter, body: "", version: "v0" }),
      manuscriptRead,
      trashNote,
      onSync: sync.onSync,
    } as Partial<Api>);
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Tese"));
    await waitFor(() => expect(manuscriptRead).toHaveBeenCalledTimes(1));
    /** Another device trashed the chapter: sync says only the tree changed. */
    const trashedElsewhere = () => {
      listed = [thesis];
      sync.changes({ tree: true });
    };
    return { manuscriptRead, trashNote, trashedElsewhere };
  }

  /** Trashes the chapter from the note list's menu. */
  async function trashChapter(trashNote: ReturnType<typeof vi.fn>) {
    fireEvent.contextMenu((await screen.findAllByShadowText("Introdução"))[0]);
    fireEvent.click(await screen.findByShadowText("Mover para a lixeira"));
    await waitFor(() => expect(trashNote).toHaveBeenCalledWith("c1"));
  }

  it("is read again", async () => {
    const { manuscriptRead, trashNote } = await thesisOpen();
    await trashChapter(trashNote);
    await waitFor(() => expect(manuscriptRead).toHaveBeenCalledTimes(2));
    expect(await screen.findByShadowText(/^Na lixeira/)).toBeTruthy();
  });

  it("is read again when the trash failed after the chapter moved, and the error shows", async () => {
    // The chapter's trash mark is stored, then the manifest's copy fails.
    const { manuscriptRead, trashNote } = await thesisOpen(() => Promise.reject(new Error("manifest write failed")));
    await trashChapter(trashNote);
    expect(await screen.findByShadowText(/manifest write failed/)).toBeTruthy();
    await waitFor(() => expect(manuscriptRead).toHaveBeenCalledTimes(2));
    expect(await screen.findByShadowText(/^Na lixeira/)).toBeTruthy();
  });

  it("is read again when another device trashed the chapter", async () => {
    const { manuscriptRead, trashedElsewhere } = await thesisOpen();
    trashedElsewhere();
    await waitFor(() => expect(manuscriptRead).toHaveBeenCalledTimes(2));
    expect(await screen.findByShadowText(/^Na lixeira/)).toBeTruthy();
  });
});

describe("the library view in the workspace", () => {
  const inside: NoteSummary = { ...note, id: "nc", title: "Artigo da subpasta", folder_id: "fc" };
  const folderC: Folder = { ...folderB, id: "fc", parent_id: "fb", name: "Pasta C" };
  const reference = {
    title: "Artigo da subpasta",
    title_from_file: false,
    authors: ["Ana Silva"],
    journal: "BMJ",
    year: 2020,
    doi: "",
    doi_invalid: false,
    study: null,
    volume: "",
    issue: "",
    pages: "",
    publisher: "",
  };

  function library() {
    const { api: base } = vault(() => Promise.resolve([note]));
    const libraryList = vi.fn(() => Promise.resolve([{ note: inside, reference, pdfs: 1, held: false }]));
    const readNote = vi.fn((id: string) =>
      Promise.resolve({ note: id === "nc" ? inside : note, body: "", version: "v0" }),
    );
    const api = fakeApi({
      ...base,
      folders: () => Promise.resolve([folderB, folderC]),
      libraryList,
      readNote,
      trashed: () => Promise.resolve([]), sensitive: false, guarded: false,
    } as Partial<Api>);
    return { api, libraryList, readNote };
  }

  it("shows a folder's articles in place of the editor, and opens one from a folder inside it", async () => {
    const { api, libraryList, readNote } = library();
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Pasta B"));
    expect(await screen.findByShadowText("Nota da pasta B")).toBeTruthy();
    const toggle = await screen.findByShadowRole("button", { name: "Ver como biblioteca" });
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(toggle);
    // The sensitive notes are closed: the list is read as a closed drawer shows it.
    await waitFor(() => expect(libraryList).toHaveBeenCalledWith("fb", true));
    expect(await screen.findByShadowText("Biblioteca: Pasta B")).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: "Ver como biblioteca" }).getAttribute("aria-pressed")).toBe("true");

    // The article is in folder C, inside B: not in the list beside the table.
    fireEvent.click(await screen.findByShadowRole("button", { name: "Artigo da subpasta" }));
    await waitFor(() => expect(readNote).toHaveBeenCalledWith("nc"));
    await waitFor(() => expect(screen.queryByShadowText("Biblioteca: Pasta B")).toBeNull());
  });

  it("hides the table when a note is picked in the list, and has no toggle in the trash", async () => {
    const { api } = library();
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ver como biblioteca" }));
    expect(await screen.findByShadowText(/^Biblioteca: /)).toBeTruthy();
    fireEvent.click(await screen.findByShadowText("Pauta"));
    await waitFor(() => expect(screen.queryByShadowText(/^Biblioteca: /)).toBeNull());

    fireEvent.click(await screen.findByShadowText("Lixeira"));
    await waitFor(() => expect(screen.queryByShadowRole("button", { name: "Ver como biblioteca" })).toBeNull());
  });

  it("counts again the PDFs a sync brought, though no note changed", async () => {
    const { api: base, libraryList } = library();
    const sync = syncFeed();
    const api = fakeApi({
      ...(base as unknown as Partial<Api>),
      onSync: sync.onSync,
    } as Partial<Api>);
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ver como biblioteca" }));
    expect(await screen.findByShadowRole("button", { name: "Artigo da subpasta" })).toBeTruthy();
    await waitFor(() => expect(screen.queryByShadowLabelText("Lendo os artigos…")).toBeNull());
    const before = libraryList.mock.calls.length;
    sync.changes({ attachments: ["nc"] });
    await waitFor(() => expect(libraryList.mock.calls.length).toBeGreaterThan(before));
  });

  it("closes the table when Ask opens the note already selected", async () => {
    const { api: base } = library();
    let emit: (e: AskEvent) => void = () => undefined;
    const api = fakeApi({
      ...(base as unknown as Partial<Api>),
      askStatus: () =>
        Promise.resolve({
          ...ready,
          models: [{ id: "qwen3-4b", label: "Leve", note: "", bytes: 1, min_ram: 0, fits: true, installed: true }],
        } as AskStatus),
      askPrepare: () => Promise.resolve(),
      askConversations: () => Promise.resolve([]),
      askConversation: () => Promise.resolve([]),
      cloudStatus: () => Promise.resolve({ has_key: false, on: false, model: "m" }),
      onAsk: (cb: (e: AskEvent) => void) => {
        emit = cb;
        return Promise.resolve(() => undefined);
      },
      askQuestion: () => Promise.resolve({ cited: [1], not_found: false, conversation: "c1", remembered: false }),
    } as Partial<Api>);
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Pauta"));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ver como biblioteca" }));
    expect(await screen.findByShadowText(/^Biblioteca: /)).toBeTruthy();

    fireEvent.click(await screen.findByShadowRole("button", { name: "Pergunte às notas" }));
    fireEvent.input(await screen.findByShadowLabelText("Sua pergunta"), { target: { value: "Quando?" } });
    fireEvent.click(await screen.findByShadowRole("button", { name: "Perguntar" }));
    act(() => emit({ tipo: "fontes", fontes: [{ n: 1, note_id: "n1", title: "Pauta", seq: 0, text: "Consulta" }] }));
    act(() => emit({ tipo: "texto", texto: "Em março [1]." }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Fonte 1: Pauta" }));
    await waitFor(() => expect(screen.queryByShadowText(/^Biblioteca: /)).toBeNull());
  });
});

describe("an edited note's summary", () => {
  const a: NoteSummary = { ...note, id: "a", title: "A" };
  const b: NoteSummary = { ...note, id: "b", title: "B" };
  const p: NoteSummary = { ...note, id: "p", title: "P", pinned: true };

  it("moves the note to the top of its group", () => {
    const list = [p, a, b];
    expect(withSummary(list, { ...b, title: "B2" }).map((n) => n.title)).toEqual(["P", "B2", "A"]);
    expect(withSummary(list, { ...a, pinned: true }).map((n) => n.id)).toEqual(["a", "p", "b"]);
  });

  it("leaves out a note the list does not show", () => {
    const list = [a, b];
    const elsewhere: NoteSummary = { ...note, id: "nc", folder_id: "fc" };
    expect(withSummary(list, elsewhere)).toBe(list);
  });
});

describe("a search that finds a note by its PDF", () => {
  it("says the page of the PDF beside the note, and drops it when the search is cleared", async () => {
    const { api: base } = vault(() => Promise.resolve([note]));
    const other: NoteSummary = { ...note, id: "n3", title: "Outra" };
    const api = fakeApi({
      ...base,
      notes: () => Promise.resolve([note, other]),
      search: () =>
        Promise.resolve([
          { note, snippet: "o [lactato] caiu", meaning: false, page: 2 },
          { note: other, snippet: "", meaning: false, page: null },
        ]),
    } as Partial<Api>);
    render(<App api={api} />);
    fireEvent.input(await screen.findByShadowLabelText("Buscar notas"), { target: { value: "lactato" } });
    expect(await screen.findByShadowText("no PDF, p. 2")).toBeTruthy();
    // Only the note found in its PDF says a page.
    expect(screen.getAllByShadowText(/^no PDF, p\./)).toHaveLength(1);
    fireEvent.input(await screen.findByShadowLabelText("Buscar notas"), { target: { value: "" } });
    await waitFor(() => expect(screen.queryByShadowText("no PDF, p. 2")).toBeNull());
  });
});

describe("covers in the note list", () => {
  const other: NoteSummary = { ...note, id: "n3", title: "Ideias soltas" };
  const drawn = (id: string, html: string) => ({ note_id: id, template: "cientifica", kind: "scientific" as const, html, css: "", diagnostics: [] });

  it("draws each note's cover once per version, and again only for the note that changed", async () => {
    let list = [note, other];
    const sync = syncFeed();
    const covers = vi.fn((ids: string[]) => Promise.resolve(ids.filter((id) => id === "n1").map((id) => drawn(id, `<p>v${list[0].updated_at}</p>`))));
    const { api: base } = vault(() => Promise.resolve(list));
    const api = fakeApi({
      ...(base as unknown as Partial<Api>),
      notes: () => Promise.resolve(list),
      covers,
      onSync: sync.onSync,
    } as Partial<Api>);
    render(<App api={api} />);
    await waitFor(() => expect(screen.getAllByShadowTestId("cover-thumb")).toHaveLength(1));
    expect(covers).toHaveBeenCalledTimes(1);
    expect(covers.mock.calls[0][0]).toEqual(["n1", "n3"]);

    // The same list read again draws nothing; a note changed elsewhere is
    // the only one drawn again.
    list = [{ ...note, updated_at: 2 }, other];
    sync.changes({ notes: ["n1"] });
    await waitFor(() => expect(covers).toHaveBeenCalledTimes(2));
    expect(covers.mock.calls[1][0]).toEqual(["n1"]);
    await new Promise((r) => setTimeout(r, 30));
    expect(covers).toHaveBeenCalledTimes(2);
  });

  it("never shows covers a slower, older drawing brings after a newer one", async () => {
    let list = [note];
    const sync = syncFeed();
    let first: (c: ReturnType<typeof drawn>[]) => void = () => undefined;
    const covers = vi
      .fn()
      .mockImplementationOnce(() => new Promise((r) => (first = r)))
      .mockImplementation(() => Promise.resolve([drawn("n1", "<p>nova</p>")]));
    const { api: base } = vault(() => Promise.resolve(list));
    const api = fakeApi({
      ...(base as unknown as Partial<Api>),
      notes: () => Promise.resolve(list),
      covers,
      onSync: sync.onSync,
    } as Partial<Api>);
    render(<App api={api} />);
    await waitFor(() => expect(covers).toHaveBeenCalledTimes(1));
    list = [{ ...note, updated_at: 2 }];
    sync.changes({ notes: ["n1"] });
    await waitFor(() => expect(covers).toHaveBeenCalledTimes(2));
    const page = async () => (await screen.findByShadowTestId("cover-thumb")).shadowRoot!.querySelector(".qn-cover-page")!;
    await waitFor(async () => expect((await page()).textContent).toBe("nova"));
    await act(async () => first([drawn("n1", "<p>velha</p>")]));
    expect((await page()).textContent).toBe("nova");
  });
});

describe("an article's record beside the editor", () => {
  it("stays one panel however often the person goes from one article to another", async () => {
    // The record and the editor once shared the note's id as their key, so
    // React kept the record of every article opened before and the panels
    // piled up above the editor.
    const record = {
      title: "Pauta",
      title_from_file: false,
      authors: ["Ana Silva"],
      journal: "BMJ",
      year: 2020,
      doi: "",
      doi_invalid: false,
      study: null,
      volume: "",
      issue: "",
      pages: "",
      publisher: "",
    };
    const both = [note, made];
    const { api: base } = vault(() => Promise.resolve(both));
    const api = fakeApi({
      ...(base as unknown as Partial<Api>),
      notes: () => Promise.resolve(both),
      readNote: (id: string) => Promise.resolve({ note: id === "n2" ? made : note, body: "", version: "v0" }),
      referenceGet: () => Promise.resolve(record),
      summaryGet: () => Promise.resolve(null),
      attachments: () => Promise.resolve([]),
      grobidGet: () => Promise.resolve(null),
    } as Partial<Api>);
    render(<App api={api} />);
    for (const title of ["Pauta", "Agenda", "Pauta", "Agenda"]) {
      fireEvent.click((await screen.findAllByShadowText(title))[0]);
      await waitFor(() => expect(screen.queryAllByShadowText("Ficha do artigo").length).toBeGreaterThan(0));
      await act(async () => new Promise((r) => setTimeout(r, 20)));
    }
    expect(screen.getAllByShadowText("Ficha do artigo")).toHaveLength(1);
  });
});

describe("a dashboard note", () => {
  it("opens the note a block points to", async () => {
    const board: NoteSummary = { ...note, id: "d1", title: "Semana", kind: "dashboard" };
    const readNote = vi.fn((id: string) => Promise.resolve({ note: id === "d1" ? board : note, body: "", version: "v0" }));
    const api = fakeApi({
      ...unlocked,
      notes: () => Promise.resolve([board, note]),
      readNote,
      tasksList: () => Promise.resolve({ tasks: [], projects: [], day: { start: "08:00", end: "18:00" }, focus_min: {} } as never),
      dashboardRead: () =>
        Promise.resolve({ title: "Semana", blocks: [{ id: "b", kind: "note", w: 4, h: 2, title: "", source: { note: "n1" } }] }),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Semana"));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir Pauta" }));
    await waitFor(() => expect(readNote).toHaveBeenCalledWith("n1"));
  });
});

describe("a link to another note", () => {
  const target = "0b5c6d7e-1111-4222-8333-944455556666";
  const linked: NoteSummary = { ...note, id: target, title: "Método" };
  // Opens "Pauta", which links to "Método", and presses the link's title
  // in the editor; the vault answers where "Método" is with
  // `noteLinkTitles`, and the trash lists `inTrash`.
  async function pressLink(noteLinkTitles: Api["noteLinkTitles"], inTrash: NoteSummary[]) {
    const trashed = vi.fn(() => Promise.resolve(inTrash));
    const readNote = vi.fn((id: string) =>
      Promise.resolve({ note: id === target ? linked : note, body: `# Pauta\nVer [[qn:${target}]]`, version: "v0" }),
    );
    const api = fakeApi({
      ...unlocked,
      notes: () => Promise.resolve([note, linked]),
      trashed,
      readNote,
      noteLinkTitles,
      render: () => Promise.resolve({ html: `<p>Ver [[qn:${target}]]</p>`, css: "", diagnostics: [] } as never),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Pauta"));
    fireEvent.mouseDown(await screen.findByShadowRole("link", { name: "Método" }));
    await waitFor(() => expect(readNote).toHaveBeenCalledWith(target));
    return { trashed };
  }

  it("opens the note where it is now, though its title was read while it was in the trash", async () => {
    // Read once while it was in the trash; another device restored it since.
    const noteLinkTitles = vi
      .fn()
      .mockResolvedValueOnce([{ ...linked, trashed: true }])
      .mockResolvedValue([linked]);
    const { trashed } = await pressLink(noteLinkTitles, []);
    expect(noteLinkTitles).toHaveBeenLastCalledWith([target]);
    expect(trashed).not.toHaveBeenCalled();
  });

  it("opens from all notes a note restored between asking where it is and reading the trash", async () => {
    // The vault answers "in the trash" both times; the trash, read just
    // after, no longer lists it: another device restored it in between.
    const noteLinkTitles = vi.fn(() => Promise.resolve([{ ...linked, trashed: true }]));
    const { trashed } = await pressLink(noteLinkTitles, []);
    expect(trashed).toHaveBeenCalled();
    // The note opens in the editor, not behind the trash's notice.
    expect(screen.queryByShadowText("Notas na lixeira não podem ser editadas")).toBeNull();
  });
});

describe("a code note", () => {
  it("opens in the code editor and is created from the list", async () => {
    const code: NoteSummary = { ...note, id: "c1", title: "Média", kind: "code" };
    const createNote = vi.fn(() => Promise.resolve(code));
    const api = fakeApi({
      ...unlocked,
      notes: () => Promise.resolve([code, note]),
      createNote,
      readNote: (id: string) => Promise.resolve({ note: id === "c1" ? code : note, body: "", version: "v0" }),
      codeRead: () => Promise.resolve({ title: "Média", lang: "R", body: "mean(x)\n", version: "v0" }),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Média"));
    // The code editor is a lazy chunk (CodeMirror and its languages): its
    // first load in a busy test worker can pass the 1 s default wait.
    expect(await screen.findByShadowRole("button", { name: "Copiar código" }, { timeout: 5000 })).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: "Nova nota de código" }));
    await waitFor(() => expect(createNote).toHaveBeenCalledWith(null, "code"));
  });
});

describe("a note made from a PDF mark", () => {
  it("opens its PDF at the page it came from, lets marks be made once the note is known writable, and leads to a mark's note", async () => {
    const quote: NoteSummary = { ...note, id: "q1", title: "A insulina reduziu a glicemia." };
    const readNote = vi.fn((id: string) => Promise.resolve({ note: id === "q1" ? quote : note, body: "", version: "v0" }));
    const attachmentView = vi.fn(() => Promise.resolve(new ArrayBuffer(4)));
    const api = fakeApi({
      ...unlocked,
      notes: () => Promise.resolve([quote, note]),
      readNote,
      attachments: () => Promise.resolve([]),
      incomingAttachments: () => Promise.resolve([]),
      notePdfSource: (id: string) =>
        Promise.resolve(id === "q1" ? { attachment: "f1", page: 3, highlight: "h1", name: "silva2021.pdf", owner: "n1" } : null),
      attachmentView,
      noteWritable: vi.fn(() => Promise.resolve(true)),
      pdfHighlights: () =>
        Promise.resolve([{ id: "h1", attachment: "f1", page: 1, rects: [{ x: 0.1, y: 0.1, w: 0.5, h: 0.05 }], text: "Trecho", note: "n1", created_at: 1 }]),
    } as Partial<Api>);
    // Which pages were scrolled to.
    const landed: Element[] = [];
    const scrolled = vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(function (this: Element) {
      landed.push(this);
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("A insulina reduziu a glicemia."));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir “silva2021.pdf” na página 3" }));
    expect(await screen.findByShadowRole("dialog", { name: "Leitor de PDF: silva2021.pdf" }, { timeout: 5000 })).toBeTruthy();
    // The reader asks for the file once it is on screen, not before.
    await waitFor(() => expect(attachmentView).toHaveBeenCalledWith("f1"));
    // It lands on page 3, the page the passage was marked on.
    await waitFor(() => expect(landed.some((el) => el instanceof HTMLElement && el.dataset.page === "3")).toBe(true));
    // The note holding the PDF's marks is asked whether it can be written,
    // and only then is "Destacar" offered.
    expect(await screen.findByShadowRole("button", { name: "Destacar" })).toBeTruthy();
    expect(api.noteWritable).toHaveBeenCalledWith("n1");
    // The mark's note opens in place of the reader.
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir a nota do destaque" }));
    await waitFor(() => expect(screen.queryByShadowRole("dialog", { name: "Leitor de PDF: silva2021.pdf" })).toBeNull());
    await waitFor(() => expect(readNote).toHaveBeenLastCalledWith("n1"));
    scrolled.mockRestore();
  });
});

describe("the review tab and the PDF reader", () => {
  it("reads the review queue again when the reader that a card opened is closed", async () => {
    // A due card whose PDF is opened from the review tab: the reader can
    // add or drop cards, so closing it must refresh the tab under it.
    const card = {
      id: "h1",
      attachment: "f1",
      owner: "n1",
      file: "silva2021.pdf",
      page: 2,
      text: "Trecho marcado",
      reviews: 0,
      due: 1,
      waits: [0.01, 1, 3, 9],
    };
    const reviewQueue = vi.fn(() => Promise.resolve({ due: [card], due_count: 1, cards: 1, next: null }));
    const api = fakeApi({
      ...unlocked,
      notes: () => Promise.resolve([note]),
      reviewQueue,
      reviewMarks: () => Promise.resolve(["h1"]),
      attachmentView: () => Promise.resolve(new ArrayBuffer(4)),
      noteWritable: () => Promise.resolve(true),
      pdfHighlights: () => Promise.resolve([]),
    } as Partial<Api>);
    const scrolled = vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => undefined);
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Revisão"));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Mostrar o trecho" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Abrir no PDF" }));
    const dialog = { name: "Leitor de PDF: silva2021.pdf" };
    expect(await screen.findByShadowRole("dialog", dialog, { timeout: 5000 })).toBeTruthy();
    const before = reviewQueue.mock.calls.length;
    fireEvent.click(screen.getByShadowRole("button", { name: "Fechar o leitor" }));
    await waitFor(() => expect(screen.queryByShadowRole("dialog", dialog)).toBeNull());
    await waitFor(() => expect(reviewQueue.mock.calls.length).toBeGreaterThan(before));
    scrolled.mockRestore();
  });
});

describe("the graph tab", () => {
  it("reads the vault again after a folder is deleted here, with sync off", async () => {
    // Nothing comes from sync, so only the deletion itself can tell the
    // graph that notes moved out of the folder.
    const graphVault = vi.fn(() => Promise.resolve({ nodes: [], edges: [], total: 0, center: null }));
    const deleteFolder = vi.fn(() => Promise.resolve());
    const api = fakeApi({ ...unlocked, notes: () => Promise.resolve([note]), graphVault, deleteFolder } as Partial<Api>);
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Grafo"));
    await waitFor(() => expect(graphVault).toHaveBeenCalledTimes(1));
    // The folder is named in the sidebar first, then in the graph's filter.
    fireEvent.contextMenu((await screen.findAllByShadowText("Pasta B"))[0]);
    fireEvent.click(await screen.findByShadowText("Apagar pasta"));
    const dialog = await findDialog();
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Apagar pasta" }));
    await waitFor(() => expect(deleteFolder).toHaveBeenCalledWith("fb"));
    await waitFor(() => expect(graphVault).toHaveBeenCalledTimes(2));
  });
});

describe("a note the dictation shortcut made", () => {
  it("is listed and opened, with a word on where it came from", async () => {
    let emit: (e: VoiceEvent) => void = () => undefined;
    let dictated = false;
    const notes = vi.fn(() => Promise.resolve(dictated ? [made, note] : [note]));
    const readNote = vi.fn((id: string) =>
      Promise.resolve({ note: id === "n2" ? made : note, body: "palavra1 palavra2", version: "v0" }),
    );
    const api = fakeApi({
      ...unlocked,
      notes,
      readNote,
      onVoice: (cb: (e: VoiceEvent) => void) => {
        emit = cb;
        return Promise.resolve(() => undefined);
      },
    });
    render(<App api={api} />);
    await screen.findByShadowText("Pauta");
    dictated = true;
    act(() => emit({ kind: "saved", note: "n2" }));
    expect(await screen.findByShadowText("O ditado virou uma nota nova.")).toBeTruthy();
    await waitFor(() => expect(readNote).toHaveBeenCalledWith("n2"));
  });
});

describe("a meeting's minutes", () => {
  const meeting = { ...keptMeeting, lines: 4 };
  const LISTED = "Resumo da reunião criado: ele está em “Todas as notas”, fora das pastas.";

  type Reads = { readNote: ReturnType<typeof vi.fn> };
  /** What a test adds to the vault: more notes (`also`), the body every
   * note reads as, other answers (`api`) and a step before the minutes. */
  interface Setup {
    also?: NoteSummary[];
    body?: string;
    api?: Partial<Api>;
    before?: (reads: Reads) => Promise<void>;
  }

  /** Starts the minutes of `meeting` from the window, lets `meanwhile` act
   * while the model writes, then lets the note "Agenda" come. */
  async function summarizeWhile(meanwhile: (reads: Reads) => Promise<void>, setup: Setup = {}) {
    const { also = [], body = "## Resumo" } = setup;
    let written = false;
    let finish: () => void = () => undefined;
    const notes = vi.fn(() => Promise.resolve(written ? [made, note, ...also] : [note, ...also]));
    const readNote = vi.fn((id: string) =>
      Promise.resolve({ note: also.find((n) => n.id === id) ?? (id === "n2" ? made : note), body, version: "v0" }),
    );
    const api = fakeApi({
      ...unlocked,
      notes,
      readNote,
      ...setup.api,
      meetingStatus: () => Promise.resolve(meetingReady),
      meetingList: () => Promise.resolve([meeting]),
      meetingSummarize: vi.fn(
        () =>
          new Promise<NoteSummary>((ok) => {
            finish = () => {
              written = true;
              ok(made);
            };
          }),
      ),
    });
    render(<App api={api} />);
    await screen.findByShadowText("Pauta");
    await setup.before?.({ readNote });
    fireEvent.click(await findLabelled("md-icon-button", "Reunião"));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Resumir numa nota" }));
    await screen.findByShadowRole("button", { name: "Parar o resumo" });
    await meanwhile({ readNote });
    await act(async () => finish());
    return { readNote };
  }

  it("open on their own when the person stayed where they were", async () => {
    const { readNote } = await summarizeWhile(async () => undefined);
    expect(await screen.findByShadowText("Resumo da reunião criado: abri a nota.")).toBeTruthy();
    await waitFor(() => expect(readNote).toHaveBeenCalledWith("n2"));
  });

  it("stay listed, not opened, when another note was picked while the model wrote", async () => {
    const { readNote } = await summarizeWhile(async (reads) => {
      // The window steps aside first, as the person would close it.
      fireEvent.click(within(await findDialog()).getByShadowRole("button", { name: "Fechar" }));
      fireEvent.click(await screen.findByShadowText("Pauta"));
      await waitFor(() => expect(reads.readNote).toHaveBeenCalledWith("n1"));
    });
    expect(await screen.findByShadowText(LISTED)).toBeTruthy();
    expect(await screen.findByShadowText("Agenda")).toBeTruthy();
    expect(readNote).not.toHaveBeenCalledWith("n2");
  });

  it("stay listed when a link was pressed and the minutes came while the vault was asked where it leads", async () => {
    const target = "0b5c6d7e-1111-4222-8333-944455556666";
    const linked: NoteSummary = { ...note, id: target, title: "Método" };
    let answer: () => void = () => undefined;
    // The editor reads the link's title at once; only the question asked
    // by the press waits for the test to answer it.
    let hold = false;
    const { readNote } = await summarizeWhile(
      async () => {
        fireEvent.click(within(await findDialog()).getByShadowRole("button", { name: "Fechar" }));
        // The editor's link, not the preview's: the preview shows the same
        // title once the vault has said where it leads.
        const link = await waitFor(() => {
          const found = screen.getAllByShadowRole("link", { name: "Método" }).find((l) => l.tagName === "SPAN");
          if (!found) throw new Error("the editor shows no link to “Método” yet");
          return found;
        });
        hold = true;
        fireEvent.mouseDown(link);
      },
      {
        also: [linked],
        body: `# Pauta\nVer [[qn:${target}]]`,
        api: {
          // Where the link leads is answered only when the test says so.
          noteLinkTitles: () =>
            hold ? new Promise((ok) => (answer = () => ok([linked]))) : Promise.resolve([linked]),
          render: () => Promise.resolve({ html: `<p>Ver [[qn:${target}]]</p>`, css: "", diagnostics: [] } as never),
        },
        // "Pauta" is open before the minutes start, so only the link moves.
        before: async (reads) => {
          fireEvent.click(await screen.findByShadowText("Pauta"));
          await waitFor(() => expect(reads.readNote).toHaveBeenCalledWith("n1"));
        },
      },
    );
    expect(await screen.findByShadowText(LISTED)).toBeTruthy();
    await act(async () => answer());
    await waitFor(() => expect(readNote).toHaveBeenCalledWith(target));
    expect(readNote).not.toHaveBeenCalledWith("n2");
  });
});

describe("a sensitive note in the workspace", () => {
  const secret: NoteSummary = { ...note, id: "ns", title: "Prontuário", sensitive: true, guarded: true };

  function guardedVault() {
    const readNote = vi.fn(() => Promise.resolve({ note: secret, body: "Consulta em março", version: "v0" }));
    const sensitiveUnlock = vi.fn((pw: string) => (pw === "certa" ? Promise.resolve() : Promise.reject({ code: "wrong_password" })));
    const sensitiveLock = vi.fn(() => Promise.resolve());
    const api = fakeApi({
      ...unlocked,
      notes: () => Promise.resolve([secret]),
      readNote,
      sensitiveStatus: () => Promise.resolve(false),
      onSensitiveClosed: () => Promise.resolve(() => undefined),
      sensitiveUnlock,
      sensitiveLock,
    });
    return { api, readNote, sensitiveUnlock, sensitiveLock };
  }

  /** Types the vault password in the drawer's form and presses "Abrir". */
  async function openDrawer(form: HTMLElement) {
    const [pw] = await within(form).findAllByShadowLabelText(/senha/i, { selector: "input" });
    fireEvent.input(pw, { target: { value: "certa" } });
    fireEvent.click(within(form).getByShadowRole("button", { name: "Abrir" }));
  }

  it("asks for the password in place of the note, reads it only once open, and closes by hand", async () => {
    const { api, readNote, sensitiveUnlock, sensitiveLock } = guardedVault();
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Prontuário"));
    const form = await screen.findByShadowRole("form", { name: "Abrir nota sensível" });
    expect(readNote).not.toHaveBeenCalled();

    await openDrawer(form);
    await waitFor(() => expect(sensitiveUnlock).toHaveBeenCalledWith("certa"));
    await waitFor(() => expect(readNote).toHaveBeenCalledWith("ns"));

    fireEvent.click(await screen.findByShadowRole("button", { name: "Fechar agora" }));
    await waitFor(() => expect(sensitiveLock).toHaveBeenCalled());
    expect(await screen.findByShadowRole("form", { name: "Abrir nota sensível" })).toBeTruthy();
  });

  /** The guarded vault with "Desmarcar como sensível" pressed on its note
   * while the drawer is closed: Rust refuses until `opened()` is called,
   * which the drawer's password answer does once `unlocked` settles. */
  async function askedToTakeTheMarkOff(unlocked: () => Promise<void> = () => Promise.resolve()) {
    const { api: base } = guardedVault();
    const plain = { ...secret, sensitive: false, guarded: false };
    let open = false;
    const setNoteSensitive = vi.fn(() => (open ? Promise.resolve(plain) : Promise.reject({ code: "sensitive_locked" })));
    const api = fakeApi({
      ...base,
      sensitiveUnlock: vi.fn(() =>
        unlocked().then(() => {
          open = true;
        }),
      ),
      setNoteSensitive,
    });
    render(<App api={api} />);
    fireEvent.contextMenu((await screen.findAllByShadowText("Prontuário"))[0]);
    fireEvent.click(await screen.findByShadowText("Desmarcar como sensível"));
    const form = await screen.findByShadowRole("form", { name: "Abrir nota sensível" });
    return { setNoteSensitive, form };
  }

  it("asks for the password to take a mark off while the drawer is closed, then takes it off", async () => {
    const { setNoteSensitive, form } = await askedToTakeTheMarkOff();
    expect(within(form).getByShadowText(/pede a senha do cofre/)).toBeTruthy();
    await openDrawer(form);
    await waitFor(() => expect(setNoteSensitive).toHaveBeenCalledTimes(2));
    expect(setNoteSensitive).toHaveBeenLastCalledWith("ns", false);
    await waitFor(() => expect(screen.queryByShadowRole("form", { name: "Abrir nota sensível" })).toBeNull());
  });

  it("leaves the mark on when the password box is closed while the password is checked", async () => {
    let checked: () => void = () => {};
    const { setNoteSensitive, form } = await askedToTakeTheMarkOff(() => new Promise<void>((ok) => (checked = ok)));
    await openDrawer(form);
    // Escape on the box before the password's answer comes back.
    const box = [...document.querySelectorAll("md-dialog")].find((d) => d.contains(form))!;
    act(() => {
      box.shadowRoot!.querySelector("dialog")!.dispatchEvent(new Event("cancel", { cancelable: true }));
    });
    await act(async () => checked());
    await waitFor(() => expect(screen.queryByShadowRole("form", { name: "Abrir nota sensível" })).toBeNull());
    expect(setNoteSensitive).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["the article", "Artigo do sono"],
    ["its folder", "Pasta B"],
  ])("takes an article's abstract off an open screening when %s is marked sensitive", async (_what, target) => {
    const review: NoteSummary = { ...note, id: "sc", title: "Revisão do sono", kind: "screening" };
    const article: NoteSummary = { ...note, id: "ar", title: "Artigo do sono", folder_id: "fb" };
    let marked = false;
    const stage = { mine: null, outcome: "pending", reason: "", voters: 0, resolved: false, hidden: false, votes: [] };
    const never = new Promise<never>(() => {});
    const screeningRead = vi.fn(() =>
      // After the mark no answer comes: the text must not wait for one.
      marked ? never : Promise.resolve({
        title: review.title,
        me: "a".repeat(24),
        sources: [{ id: "s1", name: "PubMed", date: "", format: "ris", found: 1 }],
        reasons: [],
        records: [
          {
            id: "r1",
            note: "ar",
            article: { title: article.title, key: "", year: null, doi: "", missing: false, guarded: false, held: false },
            sources: [],
            duplicate: false,
            same_as: null,
            ta: stage,
            ft: null,
          },
        ],
        prisma: {
          sources: [], identified: 1, duplicates: 0, screened: 1, ta_excluded: 0, ta_pending: 1, sought: 0, not_retrieved: 0,
          assessed: 0, ft_excluded: [], ft_excluded_total: 0, ft_pending: 0, included: 0,
        },
        blind: false,
        reviewers: [],
        ta: { records: 1, revealed: true },
        ft: { records: 0, revealed: true },
        agreement: [],
      } as ScreeningView),
    );
    const { api: base } = guardedVault();
    const api = fakeApi({
      ...base,
      notes: () => Promise.resolve([review, article]),
      screeningRead,
      screeningAbstracts: () => (marked ? never : Promise.resolve({ r1: "Relato de uma paciente." })),
      setNoteSensitive: () => {
        marked = true;
        return Promise.resolve({ ...article, sensitive: true, guarded: true });
      },
      setFolderSensitive: () => {
        marked = true;
        return Promise.resolve({ ...folderB, sensitive: true });
      },
    });
    render(<App api={api} />);
    fireEvent.click((await screen.findAllByShadowText("Revisão do sono"))[0]);
    expect(await screen.findByShadowText("Relato de uma paciente.")).toBeTruthy();
    fireEvent.contextMenu((await screen.findAllByShadowText(target))[0]);
    fireEvent.click(await screen.findByShadowText("Marcar como sensível"));
    if (target === "Pasta B") await confirmFolderMark();
    await waitFor(() => expect(screen.queryByShadowText("Relato de uma paciente.")).toBeNull());
  });

  it("asks for a search again when the drawer closes, and drops its passages at once", async () => {
    let drawer = true;
    const [notice, close] = closingNotice();
    const search = vi
      .fn()
      // Any hit's passage goes: the window cannot tell which came from a
      // guarded note's words, and Rust's new answer is held here, so only
      // the close itself can clear them.
      .mockResolvedValueOnce([{ note, snippet: "palavras do prontuário", meaning: false }])
      .mockReturnValue(new Promise(() => {}));
    const api = fakeApi({
      ...unlocked,
      notes: () => Promise.resolve([note]),
      sensitiveStatus: () => Promise.resolve(drawer),
      ...notice,
      search,
    } as Partial<Api>);
    render(<App api={api} />);
    fireEvent.input(await screen.findByShadowLabelText("Buscar notas"), { target: { value: "prontuário" } });
    expect(await screen.findByShadowText("palavras do prontuário")).toBeTruthy();
    const asked = search.mock.calls.length;
    drawer = false;
    close();
    await waitFor(() => expect(screen.queryByShadowText("palavras do prontuário")).toBeNull());
    expect(search.mock.calls.length).toBeGreaterThan(asked);
    // Asked as the window shows the drawer: closed, even if Rust's drawer
    // were still open after a close that failed on its way.
    expect(search).toHaveBeenLastCalledWith("prontuário", true);
  });

  it("takes a guarded note's row off a search when the drawer closes, and drops a search sent before", async () => {
    let drawer = true;
    const [notice, close] = closingNotice();
    let late: (hits: unknown) => void = () => {};
    const plain: NoteSummary = { ...note, id: "np", title: "Receita de bolo" };
    const first = [
      { note: secret, snippet: "pressão de Silva", meaning: false, page: 2 },
      { note: plain, snippet: "farinha", meaning: false },
    ];
    // The second query is sent while the drawer is open and answered only
    // after it closed; what is asked after the close never answers.
    const sentBefore = new Promise((ok) => (late = ok));
    let closedYet = false;
    const search = vi.fn((q: string) =>
      closedYet ? new Promise(() => {}) : q === "pressão" ? Promise.resolve(first) : sentBefore,
    );
    const api = fakeApi({
      ...unlocked,
      notes: () => Promise.resolve([plain]),
      sensitiveStatus: () => Promise.resolve(drawer),
      ...notice,
      search,
    } as Partial<Api>);
    render(<App api={api} />);
    const box = await screen.findByShadowLabelText("Buscar notas");
    fireEvent.input(box, { target: { value: "pressão" } });
    expect(await screen.findByShadowText("farinha")).toBeTruthy();
    expect(screen.getAllByShadowText("Prontuário").length).toBeGreaterThan(0);
    fireEvent.input(box, { target: { value: "pressão de" } });
    await waitFor(() => expect(search).toHaveBeenCalledWith("pressão de", false));

    drawer = false;
    closedYet = true;
    close();
    await waitFor(() => expect(screen.queryByShadowText("Prontuário")).toBeNull());
    expect(screen.getByShadowText("Receita de bolo")).toBeTruthy();
    // The search sent before the close comes back with the guarded words:
    // it is out of date, and nothing of it shows.
    await act(async () => late([{ note: secret, snippet: "pressão de Silva, 180", meaning: false }]));
    expect(screen.queryByShadowText("Prontuário")).toBeNull();
    expect(screen.queryByShadowText("pressão de Silva, 180")).toBeNull();
  });

  it("keeps an open note guarded after its marked folder is deleted while another folder is shown", async () => {
    const folderA: Folder = { ...folderB, id: "fa", name: "Pasta A", sensitive: true };
    const inA: NoteSummary = { ...note, id: "na", title: "Nota da pasta A", folder_id: "fa", guarded: true };
    let drawer = false;
    let folders = [folderA, folderB];
    let closed: () => void = () => {};
    const api = fakeApi({
      ...unlocked,
      notes: (folder: string | null) => Promise.resolve(folder === "fb" ? [inB] : [inA]),
      folders: () => Promise.resolve(folders),
      readNote: () => Promise.resolve({ note: inA, body: "Consulta em março", version: "v0" }),
      sensitiveStatus: () => Promise.resolve(drawer),
      sensitiveUnlock: () => {
        drawer = true;
        return Promise.resolve();
      },
      onSensitiveClosed: (cb: () => void) => {
        closed = cb;
        return Promise.resolve(() => undefined);
      },
      deleteFolder: () => {
        folders = [folderB];
        return Promise.resolve();
      },
      // Rust moved it to the top level with the folder's guard as its own mark.
      noteLinkTitles: () => Promise.resolve([{ ...inA, folder_id: null, sensitive: true }]),
    } as Partial<Api>);
    render(<App api={api} />);
    fireEvent.click((await screen.findAllByShadowText("Pasta A"))[0]);
    fireEvent.click(await screen.findByShadowText("Nota da pasta A"));
    await openDrawer(await screen.findByShadowRole("form", { name: "Abrir nota sensível" }));
    expect(await screen.findByShadowRole("button", { name: "Fechar agora" })).toBeTruthy();
    // Another folder is shown; the note stays open beside it, off its list.
    fireEvent.click((await screen.findAllByShadowText("Pasta B"))[0]);
    expect(await screen.findByShadowText("Nota da pasta B")).toBeTruthy();
    fireEvent.contextMenu((await screen.findAllByShadowText("Pasta A"))[0]);
    fireEvent.click(await screen.findByShadowText("Apagar pasta"));
    const dialog = await findDialog();
    fireEvent.click(await within(dialog).findByShadowRole("button", { name: "Apagar pasta" }));
    await waitFor(() => expect(screen.queryAllByShadowText("Pasta A")).toHaveLength(0));
    // The drawer runs out: the note's text goes with it.
    drawer = false;
    act(() => closed());
    expect(await screen.findByShadowRole("form", { name: "Abrir nota sensível" })).toBeTruthy();
  });

  it("hides a note's words as soon as its folder is marked, before the list is read again", async () => {
    const words = { ...inB, excerpt: "palavras da nota" };
    let reads = 0;
    const api = fakeApi({
      ...unlocked,
      // The list is read again after the mark only when the test lets it.
      notes: () => (reads++ === 0 ? Promise.resolve([words]) : new Promise<NoteSummary[]>(() => {})),
      folders: vi
        .fn<() => Promise<Folder[]>>()
        .mockResolvedValueOnce([folderB])
        .mockReturnValue(new Promise<Folder[]>(() => {})),
      setFolderSensitive: vi.fn(() => Promise.resolve({ ...folderB, sensitive: true })),
      sensitiveStatus: () => Promise.resolve(false),
      onSensitiveClosed: () => Promise.resolve(() => undefined),
    });
    render(<App api={api} />);
    expect(await screen.findByShadowText("palavras da nota")).toBeTruthy();
    fireEvent.contextMenu((await screen.findAllByShadowText("Pasta B"))[0]);
    fireEvent.click(await screen.findByShadowText("Marcar como sensível"));
    // Not on the first click: the person is told what it does.
    await findDialog();
    expect(screen.getByShadowText("palavras da nota")).toBeTruthy();
    expect(api.setFolderSensitive).not.toHaveBeenCalled();
    await confirmFolderMark();
    await waitFor(() => expect(screen.queryByShadowText("palavras da nota")).toBeNull());
    expect(screen.getByShadowRole("img", { name: "Nota sensível" })).toBeTruthy();
  });

  /** The drawer's closing notice, sent from Rust when the test calls the
   * second item: the first goes into the fake API. */
  function closingNotice(): [Pick<Api, "onSensitiveClosed">, () => void] {
    let closed: () => void = () => {};
    const hook = {
      onSensitiveClosed: (cb: () => void) => {
        closed = cb;
        return Promise.resolve(() => undefined);
      },
    };
    return [hook, () => act(() => closed())];
  }

  /** The words "O que o servidor vê" shows for the note, loaded from Rust. */
  const LOOK_WORDS = "Palavras carregadas na prévia";

  /** Rust's answer for "O que o servidor vê" on note `ns`: the note's words, nothing sealed. */
  const lookAnswer = vi.fn(() =>
    Promise.resolve({
      note_id: "ns",
      title: "Prontuário",
      body: LOOK_WORDS,
      doc: "ab".repeat(16),
      account: "cd".repeat(16),
      held: null,
      sealed: null,
      checks: null,
      sync_on: false,
      cloud_on: false,
    }),
  );

  /** Opens "O que o servidor vê" on the open note and waits for the note's words in it. */
  async function openLook() {
    fireEvent.click(await screen.findByShadowRole("button", { name: "O que o servidor vê" }));
    expect(await findDialog("O que o servidor vê desta nota")).toBeTruthy();
    expect(await screen.findByShadowText(LOOK_WORDS)).toBeTruthy();
  }

  /** Waits until "O que o servidor vê" is no longer open and its words are gone. */
  async function lookGone() {
    await waitFor(() =>
      expect([...document.querySelectorAll("md-dialog[open]")].some((d) => d.textContent?.includes("servidor vê desta nota"))).toBe(false),
    );
    expect(screen.queryByShadowText(LOOK_WORDS)).toBeNull();
  }

  it("closes the look at what the server sees when its note was marked after it opened", async () => {
    const plain = { ...secret, sensitive: false, guarded: false };
    let listed = plain;
    const setNoteSensitive = vi.fn(() => {
      listed = { ...plain, sensitive: true, guarded: true };
      return Promise.resolve(listed);
    });
    let drawer = true;
    const [notice, shut] = closingNotice();
    const api = fakeApi({
      ...unlocked,
      ...notice,
      notes: () => Promise.resolve([listed]),
      readNote: () => Promise.resolve({ note: plain, body: "Consulta em março", version: "v0" }),
      notePlayground: lookAnswer,
      setNoteSensitive,
      sensitiveStatus: () => Promise.resolve(drawer),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Prontuário"));
    await openLook();
    // The look was opened on the unmarked note; the mark comes after.
    fireEvent.contextMenu((await screen.findAllByShadowText("Prontuário"))[0]);
    fireEvent.click(await screen.findByShadowText("Marcar como sensível"));
    await waitFor(() => expect(setNoteSensitive).toHaveBeenCalledWith("ns", true));
    expect(await screen.findByShadowRole("img", { name: "Nota sensível" })).toBeTruthy();
    drawer = false;
    shut();
    await lookGone();
  });

  it("closes the look at what the server sees when the drawer closes by itself", async () => {
    const { api: base } = guardedVault();
    const [notice, shut] = closingNotice();
    const api = fakeApi({ ...base, ...notice, notePlayground: lookAnswer });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Prontuário"));
    await openDrawer(await screen.findByShadowRole("form", { name: "Abrir nota sensível" }));
    await openLook();
    expect(lookAnswer).toHaveBeenCalledWith("ns");
    shut();
    await lookGone();
  });

  it("closes the look at what the server sees of a manuscript when the drawer closes", async () => {
    // The manuscript itself is not marked, but its versions keep their
    // chapters' text, and a chapter may be sensitive.
    const thesis: NoteSummary = { ...secret, id: "m1", title: "Tese", kind: "manuscript", sensitive: false, guarded: false };
    let drawer = true;
    const [notice, shut] = closingNotice();
    const manuscriptRead = vi.fn(() =>
      Promise.resolve({ title: "Tese", goal: 0, words: 0, sections: [], versions: [], thesis: NO_THESIS }),
    );
    // The look answers for the manuscript itself.
    const look = vi.fn(async () => ({ ...(await lookAnswer()), note_id: "m1", title: "Tese" }));
    const api = fakeApi({
      ...unlocked,
      ...notice,
      notes: () => Promise.resolve([thesis]),
      readNote: () => Promise.resolve({ note: thesis, body: "", version: "v0" }),
      manuscriptRead,
      notePlayground: look,
      sensitiveStatus: () => Promise.resolve(drawer),
    } as Partial<Api>);
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Tese"));
    await waitFor(() => expect(manuscriptRead).toHaveBeenCalled());
    await screen.findByShadowRole("button", { name: "O que o servidor vê" }, { timeout: 5000 });
    await openLook();
    expect(look).toHaveBeenCalledWith("m1");
    drawer = false;
    shut();
    await lookGone();
  });

  /** A dashboard in folder C, opened from folder B's library (so the list
   * beside it never shows it), whose saves answer `answers` in turn and
   * whose fresh read answers `fresh`; the drawer is open until `shut`. */
  async function boardFromLibrary(
    answers: Partial<NoteSummary>[],
    fresh: Partial<NoteSummary> | (() => Promise<Partial<NoteSummary>>),
  ) {
    const board: NoteSummary = { ...note, id: "nc", title: "Painel da subpasta", kind: "dashboard", folder_id: "fc" };
    const folderC: Folder = { ...folderB, id: "fc", parent_id: "fb", name: "Pasta C" };
    const reference = {
      title: "Painel da subpasta",
      title_from_file: false,
      authors: [],
      journal: "",
      year: null,
      doi: "",
      doi_invalid: false,
      study: null,
      volume: "",
      issue: "",
      pages: "",
      publisher: "",
    };
    let drawer = true;
    const [notice, close] = closingNotice();
    const dashboardApply = vi.fn();
    for (const a of answers) dashboardApply.mockResolvedValueOnce({ ...board, ...a });
    const read = typeof fresh === "function" ? fresh : () => Promise.resolve(fresh);
    const noteLinkTitles = vi.fn(async () => [{ ...board, ...(await read()) }]);
    const api = fakeApi({
      ...unlocked,
      ...notice,
      folders: () => Promise.resolve([folderB, folderC]),
      notes: (folder: string | null) => Promise.resolve(folder === "fb" ? [inB] : [note]),
      libraryList: () => Promise.resolve([{ note: board, reference, pdfs: 0, held: false }]),
      readNote: (id: string) => Promise.resolve({ note: id === "nc" ? board : note, body: "", version: "v0" }),
      dashboardRead: () => Promise.resolve({ title: "Painel da subpasta", blocks: [] }),
      dashboardApply,
      noteLinkTitles,
      tasksList: () => Promise.resolve({ tasks: [], projects: [], day: { start: "08:00", end: "18:00" }, focus_min: {} } as never),
      trashed: () => Promise.resolve([]),
      sensitiveStatus: () => Promise.resolve(drawer),
    } as Partial<Api>);
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Pasta B"));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Ver como biblioteca" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Painel da subpasta" }));
    const rename = async (title: string, calls: number) => {
      const name = await screen.findByShadowLabelText("Nome do painel");
      fireEvent.focus(name);
      fireEvent.change(name, { target: { value: title } });
      fireEvent.blur(name);
      await waitFor(() => expect(dashboardApply).toHaveBeenCalledTimes(calls));
    };
    const shut = () => {
      drawer = false;
      close();
    };
    return { rename, shut, noteLinkTitles };
  }

  const locked = () => screen.findByShadowRole("form", { name: "Abrir nota sensível" });
  const marked = { sensitive: true, guarded: true };

  it("locks a note opened from a folder inside this one once a save marks it and the drawer closes", async () => {
    // As a sketch gives its board the mark of the note it came from.
    const { rename, shut } = await boardFromLibrary([{ title: "Novo", ...marked }], marked);
    await rename("Novo", 1);
    expect(screen.queryByShadowRole("form", { name: "Abrir nota sensível" })).toBeNull();
    shut();
    expect(await locked()).toBeTruthy();
    expect(screen.queryByShadowLabelText("Nome do painel")).toBeNull();
  });

  it("keeps the mark when an older save's answer arrives after it, until a fresh read lifts it", async () => {
    // The second answer left Rust before the mark did: it is read again.
    const { rename, shut, noteLinkTitles } = await boardFromLibrary(
      [{ title: "Novo", ...marked }, { title: "Outro" }],
      marked,
    );
    await rename("Novo", 1);
    await rename("Outro", 2);
    await waitFor(() => expect(noteLinkTitles).toHaveBeenCalledWith(["nc"]));
    shut();
    expect(await locked()).toBeTruthy();
  });

  it("goes by the newest fresh read when an older one answers last", async () => {
    // Two saves without the mark; the first read answers last, from before
    // the note was marked again.
    const later: ((n: Partial<NoteSummary>) => void)[] = [];
    const { rename, shut, noteLinkTitles } = await boardFromLibrary(
      [{ title: "Novo", ...marked }, { title: "Outro" }, { title: "Mais um" }],
      () => new Promise((resolve) => later.push(resolve)),
    );
    await rename("Novo", 1);
    await rename("Outro", 2);
    await rename("Mais um", 3);
    await waitFor(() => expect(noteLinkTitles).toHaveBeenCalledTimes(2));
    await act(async () => later[1](marked));
    await act(async () => later[0]({}));
    shut();
    expect(await locked()).toBeTruthy();
  });

  it("lifts the mark a save takes off once a fresh read agrees", async () => {
    const { rename, shut, noteLinkTitles } = await boardFromLibrary(
      [{ title: "Novo", ...marked }, { title: "Outro" }],
      {},
    );
    await rename("Novo", 1);
    await rename("Outro", 2);
    await waitFor(() => expect(noteLinkTitles).toHaveBeenCalledWith(["nc"]));
    await act(async () => undefined);
    shut();
    expect(await screen.findByShadowLabelText("Nome do painel")).toBeTruthy();
    expect(screen.queryByShadowRole("form", { name: "Abrir nota sensível" })).toBeNull();
  });

  it("asks for a search as closed when closing fails and Rust's answer is lost too", async () => {
    // The window can only show the drawer closed; Rust may still hold it
    // open. Like a porter who could not hear whether the door locked: he
    // hands out only what a locked door would let through.
    const { api: base } = guardedVault();
    let lost = false;
    const search = vi.fn().mockResolvedValue([]);
    const api = fakeApi({
      ...base,
      search,
      sensitiveLock: vi.fn(() => Promise.reject({ code: "io", message: "x" })),
      sensitiveStatus: () => (lost ? Promise.reject({ code: "io", message: "x" }) : Promise.resolve(false)),
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Prontuário"));
    await openDrawer(await screen.findByShadowRole("form", { name: "Abrir nota sensível" }));
    fireEvent.input(await screen.findByShadowLabelText("Buscar notas"), { target: { value: "consulta" } });
    await waitFor(() => expect(search).toHaveBeenLastCalledWith("consulta", false));
    lost = true;
    fireEvent.click(await screen.findByShadowRole("button", { name: "Fechar agora" }));
    expect(await screen.findByShadowRole("form", { name: "Abrir nota sensível" })).toBeTruthy();
    await waitFor(() => expect(search).toHaveBeenLastCalledWith("consulta", true));
  });

  it("never shows an assistant draft of a guarded note that arrives after the drawer closed", async () => {
    // The answer is written under the drawer's lock, but handed to the
    // window after it; by then the note's screen is the password box, and
    // the dialog that would have shown the draft is gone with it.
    const { api: base } = guardedVault();
    const [notice, shut] = closingNotice();
    let finish: (v: { text: string; cut: boolean }) => void = () => {};
    const noteTool = vi.fn(() => new Promise<{ text: string; cut: boolean }>((r) => (finish = r)));
    const api = fakeApi({ ...base, ...notice, noteTool } as Partial<Api>);
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Prontuário"));
    await openDrawer(await screen.findByShadowRole("form", { name: "Abrir nota sensível" }));
    fireEvent.click(await screen.findByShadowRole("button", { name: "Assistente" }));
    const go = await screen.findByShadowRole("button", { name: "Escrever" });
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
    fireEvent.click(go);
    await waitFor(() => expect(noteTool).toHaveBeenCalledWith("ns", "summary", null, expect.any(Number)));
    shut();
    expect(await screen.findByShadowRole("form", { name: "Abrir nota sensível" })).toBeTruthy();
    await act(async () => finish({ text: "Resumo da consulta guardada", cut: false }));
    expect(screen.queryByShadowText("Resumo da consulta guardada")).toBeNull();
    expect(screen.queryByShadowRole("button", { name: "Inserir na nota" })).toBeNull();
  });
});

describe("a new note", () => {
  /** A vault whose new notes are "Nova"; the note open is "Pauta". */
  function creating() {
    const fresh: NoteSummary = { ...note, id: "new1", title: "Nova" };
    let there = false;
    const createNote = vi.fn((_folder: string | null, _kind: string) => {
      there = true;
      return Promise.resolve(fresh);
    });
    const readNote = vi.fn((id: string) => Promise.resolve({ note: id === "new1" ? fresh : note, body: "Texto", version: "v0" }));
    const api = fakeApi({ ...unlocked, notes: () => Promise.resolve(there ? [fresh, note] : [note]), createNote, readNote });
    return { api, createNote, readNote };
  }
  const ctrlN = (more: KeyboardEventInit = {}) => fireEvent.keyDown(document.activeElement ?? document.body, { key: "n", ctrlKey: true, ...more });

  it("is one button away on the empty screen, which names the key too", async () => {
    const { api, createNote, readNote } = creating();
    render(<App api={api} />);
    expect(await screen.findByShadowText(/crie uma nova \(Ctrl\+N\)/)).toBeTruthy();
    const button = [...document.querySelectorAll("md-filled-button")].find((b) => b.textContent?.includes("Nova nota"))!;
    fireEvent.click(button);
    await waitFor(() => expect(createNote).toHaveBeenCalledWith(null, "doc"));
    await waitFor(() => expect(readNote).toHaveBeenCalledWith("new1"));
  });

  it("comes with Ctrl+N from a screen without notes, once for a key held down", async () => {
    const { api, createNote, readNote } = creating();
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("QR code"));
    // The keydown is taken from the webview, which would open a window.
    expect(ctrlN()).toBe(false);
    ctrlN({ repeat: true });
    ctrlN({ shiftKey: true });
    await waitFor(() => expect(readNote).toHaveBeenCalledWith("new1"));
    expect(createNote.mock.calls).toEqual([[null, "doc"]]);
  });

  it("stays listed when the person moved on while it was made", async () => {
    const { api, createNote, readNote } = creating();
    const make = createNote.getMockImplementation()!;
    let done = () => {};
    createNote.mockImplementation((f, k) => new Promise((r) => (done = () => void make(f, k).then(r))));
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("QR code"));
    ctrlN();
    await waitFor(() => expect(createNote).toHaveBeenCalled());
    fireEvent.click(screen.getByShadowText("Tarefas"));
    await act(async () => done());
    expect(await screen.findByShadowText("Nota nova criada: ela está na lista de notas.")).toBeTruthy();
    expect(readNote).not.toHaveBeenCalledWith("new1");
  });

  it("waits while a dialog covers the screen, which gets the key", async () => {
    const { api, createNote } = creating();
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowRole("button", { name: "Nova pasta" }));
    const dialog = (await findDialog()).closest("md-dialog") as (HTMLElement & { open: boolean }) | null;
    expect(dialog?.open).toBe(true);
    const heard = vi.fn();
    dialog!.addEventListener("keydown", heard);
    expect(fireEvent.keyDown(dialog!, { key: "n", ctrlKey: true })).toBe(false);
    expect(heard).toHaveBeenCalledTimes(1);
    await act(async () => undefined);
    expect(createNote).not.toHaveBeenCalled();
  });
});

/** A write to note `id` still on its way; what it returns ends it. */
function slowWrite(id: string) {
  let stored = () => {};
  void noteSaves.during(id, new Promise<void>((r) => (stored = r)));
  return () => act(async () => stored());
}

/** Drops note `id` of the list on the folder of that name. */
async function dropOn(name: string, id: string) {
  const folder = (await screen.findAllByShadowText(name))[0].closest<HTMLElement>("[role=button]")!;
  fireEvent.drop(folder, { dataTransfer: { types: [NOTE_DRAG_TYPE], getData: () => id, dropEffect: "none" } });
}

describe("a new note left behind", () => {
  /** A vault that makes note "new1"; `gone` is what Rust says of it. */
  function leaving(gone: boolean, readNote = (id: string) => Promise.resolve({ note: { ...note, id }, body: "", version: "v0" })) {
    const blank: NoteSummary = { ...note, id: "new1", title: "" };
    let listed = [note, inB];
    const discardNote = vi.fn((_id: string) => {
      if (gone) listed = [note, inB];
      return Promise.resolve(gone);
    });
    const api = fakeApi({
      ...unlocked,
      notes: vi.fn(() => Promise.resolve(listed)),
      createNote: vi.fn(() => {
        listed = [blank, note, inB];
        return Promise.resolve(blank);
      }),
      readNote: vi.fn(readNote),
      discardNote,
    });
    return { api, discardNote };
  }
  const make = async (api: Api) => {
    render(<App api={api} />);
    await screen.findByShadowText("Pauta");
    fireEvent.keyDown(document.body, { key: "n", ctrlKey: true });
    await waitFor(() => expect(api.readNote).toHaveBeenCalledWith("new1"));
  };
  const openPauta = async (api: Api) => {
    fireEvent.click(screen.getByShadowText("Pauta"));
    await waitFor(() => expect(api.readNote).toHaveBeenCalledWith("n1"));
  };
  // The new note left with a write to it still on its way.
  const leftWriting = async () => {
    const { api, discardNote } = leaving(false);
    await make(api);
    const end = slowWrite("new1");
    await openPauta(api);
    return { discardNote, end };
  };

  it("goes away when nothing was put in it, and only then is it asked about", async () => {
    const { api, discardNote } = leaving(true);
    await make(api);
    expect(await screen.findByShadowText("Sem título")).toBeTruthy();
    expect(discardNote).not.toHaveBeenCalled();
    fireEvent.click(screen.getByShadowText("Pauta"));
    await waitFor(() => expect(discardNote.mock.calls).toEqual([["new1", null]]));
    await waitFor(() => expect(screen.queryByShadowText("Sem título")).toBeNull());
    // A note that was here before is never asked about.
    fireEvent.click(screen.getByShadowText("Nota da pasta B"));
    await waitFor(() => expect(api.readNote).toHaveBeenCalledWith("nb"));
    expect(discardNote).toHaveBeenCalledTimes(1);
  });

  it("waits for a write still on its way before asking", async () => {
    const { discardNote, end } = await leftWriting();
    await act(async () => undefined);
    expect(discardNote).not.toHaveBeenCalled();
    await end();
    await waitFor(() => expect(discardNote).toHaveBeenCalledWith("new1", null));
  });

  it("stays when it is opened again or put in a folder before the last write ends", async () => {
    const { api, discardNote } = leaving(false);
    api.moveNote = vi.fn((id: string, folder_id: string | null) => Promise.resolve({ ...note, id, folder_id, title: "" }));
    await make(api);
    const leave = async () => {
      fireEvent.click(screen.getByShadowText("Pauta"));
      await waitFor(() => expect(document.querySelector(".cm-content")?.textContent).toContain("Consulta"));
    };
    vi.mocked(api.readNote).mockImplementation((id) =>
      Promise.resolve({ note: { ...note, id }, body: id === "n1" ? "Consulta" : "", version: "v0" }),
    );
    let end = slowWrite("new1");
    await leave();
    fireEvent.click(screen.getByShadowText("Sem título"));
    await end();
    expect(discardNote).not.toHaveBeenCalled();
    // Opened again it is as new as before; leaving it for a folder keeps it.
    end = slowWrite("new1");
    await leave();
    await dropOn("Pasta B", "new1");
    await waitFor(() => expect(api.moveNote).toHaveBeenCalledWith("new1", "fb"));
    await end();
    expect(discardNote).not.toHaveBeenCalled();
  });

  it("is asked about again when left after it was opened again", async () => {
    const { discardNote, end } = await leftWriting();
    fireEvent.click(screen.getByShadowText("Sem título"));
    await end();
    expect(discardNote).not.toHaveBeenCalled();
    fireEvent.click(screen.getByShadowText("Pauta"));
    await waitFor(() => expect(discardNote.mock.calls).toEqual([["new1", null]]));
  });

  it("stays when what was put in it was lost", async () => {
    const { api, discardNote } = leaving(true);
    await make(api);
    act(() => {
      noteSaves.pushed("new1");
      noteSaves.refuse("new1");
    });
    await openPauta(api);
    await act(async () => undefined);
    expect(discardNote).not.toHaveBeenCalled();
  });

  it("opens with all the room for writing, and a note from the list keeps its preview", async () => {
    const { api } = leaving(true);
    await make(api);
    const pressed = (name: string) => screen.findByShadowRole("button", { name }).then((b) => b.getAttribute("aria-pressed"));
    expect(await pressed("Editar")).toBe("true");
    await openPauta(api);
    await waitFor(async () => expect(await pressed("Dividir")).toBe("true"));
  });
});

describe("Ctrl+S", () => {
  const pautaOpen = async () => {
    const { api, readNote } = vault(() => Promise.resolve([]));
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Pauta"));
    await waitFor(() => expect(readNote).toHaveBeenCalledWith("n1"));
  };

  it("says the note is saved once what was typed is stored, and not when it was refused", async () => {
    await pautaOpen();
    const end = slowWrite("n1");
    const save = () => fireEvent.keyDown(document.body, { key: "s", ctrlKey: true });
    // Taken from the webview, which would save the page.
    expect(save()).toBe(false);
    await act(async () => undefined);
    expect(screen.queryByShadowText(/Está tudo salvo/)).toBeNull();
    await end();
    expect(await screen.findByShadowText(/Está tudo salvo/)).toBeTruthy();
    const notice = screen.getByShadowText(/Está tudo salvo/).closest<HTMLElement>("[role=status], [role=alert]")!;
    fireEvent.click(within(notice).getByShadowRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByShadowText(/Está tudo salvo/)).toBeNull());
    act(() => {
      noteSaves.pushed("n1");
      noteSaves.refuse("n1");
    });
    save();
    await act(async () => undefined);
    expect(screen.queryByShadowText(/Está tudo salvo/)).toBeNull();
  });

  it("does not call saved what another open note, or one picked meanwhile, has yet to keep", async () => {
    await pautaOpen();
    const save = async () => {
      fireEvent.keyDown(document.body, { key: "s", ctrlKey: true });
      await act(async () => undefined);
    };
    const said = () => screen.queryByShadowText(/Está tudo salvo/);
    // A card's note open beside a board signs in as any editor does.
    const card = { flush: () => Promise.resolve(), pending: false };
    noteSaves.join("card", card);
    act(() => noteSaves.refuse("card"));
    await save();
    expect(said()).toBeNull();
    act(() => noteSaves.discard("card"));
    // Pressed on this note; the other one is changed while it is stored.
    const first = slowWrite("n1");
    await save();
    const second = slowWrite("card");
    await first();
    expect(said()).toBeNull();
    act(() => noteSaves.refuse("card"));
    await second();
    expect(said()).toBeNull();
    // A refusal in a note nobody has open does not silence the answer.
    await act(async () => noteSaves.leave("card", card));
    await save();
    expect(said()).toBeTruthy();
  });

  it("keeps the table cell being typed first, and does not call a refused value saved", async () => {
    const table: NoteSummary = { ...note, kind: "table", title: "Leituras" };
    const tableApply = vi.fn(() => Promise.resolve(table));
    const api = fakeApi({
      ...unlocked,
      notes: vi.fn(() => Promise.resolve([table])),
      tableRead: vi.fn(() =>
        Promise.resolve({
          title: "Leituras",
          columns: [{ id: "y", name: "Ano", type: "number" as const, options: [] }],
          rows: [{ id: "r1", cells: { y: 7 } }],
        }),
      ),
      tableApply,
    });
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Leituras"));
    const type = async (text: string) => {
      fireEvent.click(await screen.findByShadowRole("button", { name: /^Célula da coluna Ano/ }));
      const field = screen.getByShadowRole("textbox", { name: "Célula da coluna Ano" });
      field.focus();
      fireEvent.change(field, { target: { value: text } });
      fireEvent.keyDown(field, { key: "s", ctrlKey: true });
    };
    await type("abc");
    await act(async () => undefined);
    expect(tableApply).not.toHaveBeenCalled();
    expect(screen.queryByShadowText(/Está tudo salvo/)).toBeNull();
    await type("8");
    expect(await screen.findByShadowText(/Está tudo salvo/)).toBeTruthy();
    expect(tableApply).toHaveBeenCalledWith("n1", [{ op: "setCell", row: "r1", col: "y", value: 8 }]);
  });
});

describe("a note dropped on a folder", () => {
  // The app open with folders A and B, each move answered by `moveNote`.
  const twoFolders = async (moveNote: Api["moveNote"]) => {
    const { api } = vault(() => Promise.resolve([]));
    api.moveNote = moveNote;
    api.folders = () => Promise.resolve([folderB, { ...folderB, id: "fa", name: "Pasta A" }]);
    render(<App api={api} />);
    await screen.findByShadowText("Pauta");
  };

  it("moves there, with a way back", async () => {
    const moveNote = vi.fn((id: string, folder_id: string | null) => Promise.resolve({ ...note, id, folder_id }));
    const { api } = vault(() => Promise.resolve([]));
    api.moveNote = moveNote;
    render(<App api={api} />);
    await screen.findByShadowText("Pauta");
    const folder = (await screen.findAllByShadowText("Pasta B"))[0].closest<HTMLElement>("[role=button]")!;
    const carry = (types: string[]) => ({ dataTransfer: { types, getData: () => "n1", dropEffect: "none" } });
    // A file or a text dragged over a folder is not a note.
    expect(fireEvent.dragOver(folder, carry(["Files"]))).toBe(true);
    const note1 = carry([NOTE_DRAG_TYPE]);
    expect(fireEvent.dragOver(folder, note1)).toBe(false);
    expect(note1.dataTransfer.dropEffect).toBe("move");
    expect(folder.classList.contains("qn-drop-here")).toBe(true);
    fireEvent.drop(folder, note1);
    await waitFor(() => expect(moveNote.mock.calls).toEqual([["n1", "fb"]]));
    expect(folder.classList.contains("qn-drop-here")).toBe(false);
    expect(await screen.findByShadowText("Nota movida para “Pasta B”.")).toBeTruthy();
    fireEvent.click(await screen.findByShadowRole("button", { name: "Desfazer" }));
    await waitFor(() => expect(moveNote.mock.calls).toEqual([["n1", "fb"], ["n1", null]]));
  });

  it("gives each move the whole time to undo", async () => {
    await twoFolders(vi.fn((id: string, folder_id: string | null) => Promise.resolve({ ...note, id, folder_id })));
    const drop = async (name: string) => {
      await dropOn(name, "n1");
      return (await screen.findByShadowText(`Nota movida para “${name}”.`)).closest(".qn-snackbar");
    };
    const first = await drop("Pasta B");
    const second = await drop("Pasta A");
    // A notice of its own, whose time starts now.
    expect(second).not.toBe(first);
    expect(first?.isConnected).toBe(false);
  });

  it("takes the way back off once the note is moved again", async () => {
    let answer: () => void = () => {};
    await twoFolders(
      vi
        .fn<Api["moveNote"]>()
        .mockImplementationOnce((id, folder_id) => Promise.resolve({ ...note, id, folder_id }))
        .mockImplementationOnce((id, folder_id) => new Promise((r) => (answer = () => r({ ...note, id, folder_id })))),
    );
    await dropOn("Pasta B", "n1");
    expect(await screen.findByShadowRole("button", { name: "Desfazer" })).toBeTruthy();
    // The second move is still on its way: undoing the first would fight it.
    await dropOn("Pasta A", "n1");
    await waitFor(() => expect(screen.queryByShadowRole("button", { name: "Desfazer" })).toBeNull());
    await act(async () => answer());
    expect(await screen.findByShadowText("Nota movida para “Pasta A”.")).toBeTruthy();
  });

  it("offers the way back of the last one, whichever ends first", async () => {
    const answers: Record<string, () => void> = {};
    await twoFolders((id, folder_id) => new Promise((r) => (answers[folder_id!] = () => r({ ...note, id, folder_id }))));
    await dropOn("Pasta B", "n1");
    await dropOn("Pasta A", "n1");
    await waitFor(() => expect(Object.keys(answers)).toEqual(["fb", "fa"]));
    await act(async () => answers.fa());
    expect(await screen.findByShadowText("Nota movida para “Pasta A”.")).toBeTruthy();
    await act(async () => answers.fb());
    expect(screen.queryByShadowText("Nota movida para “Pasta B”.")).toBeNull();
    expect(screen.getByShadowText("Nota movida para “Pasta A”.")).toBeTruthy();
  });
});

describe("a search typed from a screen without notes", () => {
  it("keeps the cursor when the open note comes back beside it", async () => {
    const { api } = vault(() => Promise.resolve([]));
    render(<App api={api} />);
    fireEvent.click(await screen.findByShadowText("Pauta"));
    await waitFor(() => expect(document.querySelector(".cm-content")?.textContent).toContain("Consulta"));
    fireEvent.click(await screen.findByShadowText("QR code"));
    await waitFor(() => expect(document.querySelector(".cm-content")).toBeNull());
    const field = await findLabelled("input", "Buscar notas");
    field.focus();
    fireEvent.input(field, { target: { value: "l" } });
    // The note opens again beside the results; the next letters are still the search's.
    await waitFor(() => expect(document.querySelector(".cm-content")?.textContent).toContain("Consulta"));
    expect(document.activeElement).toBe(field);
  });
});
