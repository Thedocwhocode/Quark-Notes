import { describe, expect, it, vi } from "vitest";
import { CompletionContext, type Completion, type CompletionResult } from "@codemirror/autocomplete";
import { EditorSelection, EditorState } from "@codemirror/state";
import { EditorView, runScopeHandlers } from "@codemirror/view";
import type { NoteSummary } from "../lib/types";
import {
  MAX_LOOKUP,
  findLinks,
  forgetLinkTitles,
  linkText,
  linkTitleCache,
  noteCache,
  noteLinkSource,
  noteLinks,
  redrawLinks,
  type NoteLinkDeps,
} from "./noteLinks";

const A = "0b8f2c1e-5d4a-4f3b-9c2d-7e6a5b4c3d2e";
const B = "1c9e3d2f-6e5b-4a4c-8d3e-8f7b6c5d4e3f";
const SELF = "2d0f4e3a-7f6c-4b5d-9e4f-9a8c7d6e5f4a";

function summary(id: string, title: string): NoteSummary {
  return { id, folder_id: null, kind: "doc", title, excerpt: "", pinned: false, created_at: 0, updated_at: 0, trashed: false };
}

/** A title as the vault compares it for `[[` (lowercase, spaces collapsed). */
const key = (title: string) => title.trim().replace(/\s+/g, " ").toLowerCase();

const t = (key: string, vars?: Record<string, string>) => `${key}:${Object.values(vars ?? {}).join(",")}`;

function deps(found: NoteSummary[], over: Partial<NoteLinkDeps> = {}): NoteLinkDeps {
  return {
    search: vi.fn(async () => found),
    // Like the vault: never the open note, case and spaces aside.
    titled: vi.fn(async (title: string) => found.find((n) => n.id !== SELF && key(n.title) === key(title)) ?? null),
    create: vi.fn(async (title: string) => summary(B, title)),
    titles: linkTitleCache(async (ids) => found.filter((n) => ids.includes(n.id))),
    self: SELF,
    made: vi.fn(),
    failed: vi.fn(),
    t,
    pause: 0,
    ...over,
  };
}

function editor(doc: string, readOnly = false, cursor = doc.length) {
  return new EditorView({
    state: EditorState.create({ doc, selection: { anchor: cursor }, extensions: [EditorState.readOnly.of(readOnly)] }),
  });
}

async function offer(view: EditorView, d: NoteLinkDeps): Promise<CompletionResult | null> {
  const pos = view.state.selection.main.head;
  return noteLinkSource(d)(new CompletionContext(view.state, pos, false));
}

function choose(view: EditorView, res: CompletionResult, option: Completion) {
  const apply = option.apply as (v: EditorView, c: Completion, from: number, to: number) => void;
  apply(view, option, res.from, view.state.selection.main.head);
}

describe("link text", () => {
  it("finds whole links only, with their places", () => {
    const text = `a ${linkText(A)} b [[qn:${A.toUpperCase()}]] [[qn:${A}] ${linkText(B)}`;
    expect(findLinks(text).map((l) => l.id)).toEqual([A, B]);
    const first = findLinks(text)[0];
    expect(text.slice(first.from, first.to)).toBe(linkText(A));
  });
});

describe("linkTitleCache", () => {
  it("asks for each id once, in batches the vault takes, and says null for a note it lacks", async () => {
    const ids = Array.from({ length: MAX_LOOKUP + 3 }, (_, i) => `id-${i}`);
    const lookup = vi.fn(async (asked: string[]) => asked.filter((id) => id === "id-1").map((id) => summary(id, "Um")));
    const cache = linkTitleCache(lookup);
    const titles = await cache.titles([...ids, "id-1"]);
    expect(lookup).toHaveBeenCalledTimes(2);
    expect(lookup.mock.calls[0][0]).toHaveLength(MAX_LOOKUP);
    expect(titles.get("id-1")).toBe("Um");
    expect(titles.get("id-2")).toBeNull();
    await cache.titles(["id-1", "id-2"]);
    expect(lookup).toHaveBeenCalledTimes(2);
    cache.forget();
    expect(cache.get("id-1")).toBeUndefined();
  });

  it("keeps no answer asked for before a forget", async () => {
    let answer: (rows: NoteSummary[]) => void = () => undefined;
    const cache = linkTitleCache(() => new Promise((done) => (answer = done)));
    const asked = cache.titles([A, B]);
    cache.forget();
    answer([summary(A, "Antiga"), summary(B, "Outra")]);
    // The caller still gets what was read; the cache keeps none of it.
    expect((await asked).get(A)).toBe("Antiga");
    expect(cache.get(A)).toBeUndefined();

    const again = cache.titles([A, B]);
    answer([summary(A, "Nova"), summary(B, "Outra")]);
    await again;
    expect(cache.get(A)).toBe("Nova");
  });
});

describe("noteCache", () => {
  it("keeps the whole note, and null for one the vault lacks, reading each once", async () => {
    const lookup = vi.fn(async (ids: string[]) => [summary(A, "Método")].filter((n) => ids.includes(n.id)));
    const cache = noteCache(lookup);
    const read = await cache.read([A, B, A]);
    expect(read.get(A)?.title).toBe("Método");
    expect(read.get(B)).toBeNull();
    expect(lookup).toHaveBeenCalledWith([A, B]);
    await cache.read([B, A]);
    expect(lookup).toHaveBeenCalledTimes(1);
    cache.remember(summary(SELF, "Esta"));
    expect(cache.get(SELF)?.title).toBe("Esta");
  });
});

describe("noteLinkSource", () => {
  it("offers nothing before a title, in a locked note, or for a link written by hand", async () => {
    const d = deps([summary(A, "Método")]);
    expect(await offer(editor("Veja [["), d)).toBeNull();
    expect(await offer(editor("Veja [[Mét", true), d)).toBeNull();
    expect(await offer(editor(`Veja [[qn:${A.slice(0, 8)}`), d)).toBeNull();
    expect(await offer(editor("Veja Mét"), d)).toBeNull();
    expect(d.search).not.toHaveBeenCalled();
  });

  it("offers the notes found, never the open one, and puts the link over what was typed", async () => {
    const d = deps([summary(SELF, "Esta nota"), summary(A, "Método")]);
    const view = editor("Veja [[Mét]] e siga", false, "Veja [[Mét".length);
    const res = await offer(view, d);
    expect(d.search).toHaveBeenCalledWith("Mét");
    expect(res?.options.map((o) => o.label)).toEqual(["Método", "Mét"]);
    choose(view, res!, res!.options[0]);
    // The `]]` closeBrackets typed after the title goes too.
    expect(view.state.doc.toString()).toBe(`Veja ${linkText(A)} e siga`);
    expect(view.state.selection.main.head).toBe(`Veja ${linkText(A)}`.length);
    expect(d.titles.get(A)).toBe("Método");
  });

  it("offers to make the note when none has that title, and links it once made", async () => {
    const d = deps([]);
    const view = editor("Ver [[Conceito novo");
    const res = await offer(view, d);
    expect(res?.options).toHaveLength(1);
    expect(res?.options[0].displayLabel).toBe("editor:link_create:Conceito novo");
    choose(view, res!, res!.options[0]);
    await vi.waitFor(() => expect(view.state.doc.toString()).toBe(`Ver ${linkText(B)}`));
    expect(d.create).toHaveBeenCalledWith("Conceito novo");
    expect(d.made).toHaveBeenCalled();
    expect(d.titles.get(B)).toBe("Conceito novo");
  });

  it("does not offer to make a note that already has the title, unless only the open note has it", async () => {
    const res = await offer(editor("[[método"), deps([summary(A, "Método")]));
    expect(res?.options.map((o) => o.label)).toEqual(["Método"]);
    const own = await offer(editor("[[Esta nota"), deps([summary(SELF, "Esta nota")]));
    expect(own?.options.map((o) => o.displayLabel)).toEqual(["editor:link_create:Esta nota"]);
  });

  it("offers the note with that exact title first, however far the search ranks it, spaces aside", async () => {
    const others = Array.from({ length: 12 }, (_, i) => summary(`n-${i}`, `Revisão ${i}`));
    const exact = summary(A, "Revisão  Sistemática");
    const d = deps(others, { titled: vi.fn(async () => exact) });
    const res = await offer(editor("[[revisão   sistemática "), d);
    expect(d.titled).toHaveBeenCalledWith("revisão sistemática");
    expect(res?.options[0].label).toBe("Revisão  Sistemática");
    expect(res?.options).toHaveLength(8);
    expect(res?.options.some((o) => o.displayLabel?.startsWith("editor:link_create"))).toBe(false);
  });

  it("keeps what was typed meanwhile and says when the note could not be made", async () => {
    let finish: (n: NoteSummary) => void = () => undefined;
    const d = deps([], { create: vi.fn(() => new Promise<NoteSummary>((done) => (finish = done))) });
    const view = editor("[[Ideia");
    const res = await offer(view, d);
    choose(view, res!, res!.options[0]);
    // Text typed before the title moves it: the new note is kept, the text left alone.
    view.dispatch({ changes: { from: 0, insert: "Mais " } });
    finish(summary(B, "Ideia"));
    await vi.waitFor(() => expect(d.made).toHaveBeenCalled());
    expect(view.state.doc.toString()).toBe("Mais [[Ideia");

    // Typing onto the end of the title meanwhile keeps the text too.
    let last: (n: NoteSummary) => void = () => undefined;
    const longer = deps([], { create: vi.fn(() => new Promise<NoteSummary>((done) => (last = done))) });
    const end = editor("[[Ideia");
    const asked = await offer(end, longer);
    choose(end, asked!, asked!.options[0]);
    end.dispatch({ changes: { from: end.state.doc.length, insert: "s novas" } });
    last(summary(B, "Ideia"));
    await vi.waitFor(() => expect(longer.made).toHaveBeenCalled());
    expect(end.state.doc.toString()).toBe("[[Ideias novas");

    const failing = deps([], {
      create: vi.fn(async () => {
        throw new Error("locked");
      }),
    });
    const other = editor("[[Outra");
    const again = await offer(other, failing);
    choose(other, again!, again!.options[0]);
    await vi.waitFor(() => expect(failing.failed).toHaveBeenCalled());
    expect(other.state.doc.toString()).toBe("[[Outra");
  });

  it("offers nothing when the vault cannot be searched", async () => {
    const d = deps([], {
      search: vi.fn(async () => {
        throw new Error("locked");
      }),
    });
    expect(await offer(editor("[[Algo"), d)).toBeNull();
    const unsure = deps([], {
      titled: vi.fn(async () => {
        throw new Error("locked");
      }),
    });
    expect(await offer(editor("[[Algo"), unsure)).toBeNull();
  });
});

describe("noteLinks", () => {
  /** An editor on the page showing `doc`'s links with `titles`. */
  function mount(doc: string, cursor: number, deps: Parameters<typeof noteLinks>[0]) {
    const parent = document.createElement("div");
    document.body.append(parent);
    return new EditorView({
      parent,
      state: EditorState.create({ doc, selection: { anchor: cursor }, extensions: [noteLinks(deps)] }),
    });
  }

  function linked(doc: string, cursor: number, found: NoteSummary[], open = vi.fn()) {
    const titles = linkTitleCache(async (ids) => found.filter((n) => ids.includes(n.id)));
    return { view: mount(doc, cursor, { titles, open, t }), open };
  }

  it("shows each link as its note's title, and a note you don't have as such", async () => {
    const doc = `Veja ${linkText(A)} e ${linkText(B)} e ${linkText(SELF)}.`;
    const { view } = linked(doc, 0, [summary(A, "Método"), summary(SELF, "")]);
    await vi.waitFor(() => expect(view.dom.querySelectorAll(".qn-note-link")).toHaveLength(3));
    const chips = [...view.dom.querySelectorAll<HTMLElement>(".qn-note-link")];
    expect(chips[0].textContent).toBe("Método");
    expect(chips[1].textContent).toBe("editor:link_missing:");
    expect(chips[1].classList.contains("qn-note-link-missing")).toBe(true);
    // An untitled note is still a visible, working link.
    expect(chips[2].textContent).toBe("editor:link_untitled:");
    expect(chips[2].getAttribute("role")).toBe("link");
    // The text itself keeps the ids: only how it looks changes.
    expect(view.state.doc.toString()).toBe(doc);
    view.destroy();
  });

  it("shows a link's own text while the cursor is on it, and opens the note", async () => {
    const doc = `Veja ${linkText(A)}`;
    const { view, open } = linked(doc, 0, [summary(A, "Método")]);
    await vi.waitFor(() => expect(view.dom.querySelector(".qn-note-link")).not.toBeNull());
    view.dom.querySelector(".qn-note-link")!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    expect(open).toHaveBeenCalledWith(A);
    view.dispatch({ selection: EditorSelection.cursor(doc.length - 3) });
    expect(view.dom.querySelector(".qn-note-link")).toBeNull();
    expect(view.dom.textContent).toContain(linkText(A));
    const key = new KeyboardEvent("keydown", { key: "Enter", altKey: true });
    expect(runScopeHandlers(view, key, "editor")).toBe(true);
    expect(open).toHaveBeenCalledTimes(2);
    view.destroy();
  });

  it("reads the titles again when asked to forget them", async () => {
    let title = "Antes";
    const lookup = vi.fn(async (ids: string[]) => ids.map((id) => summary(id, title)));
    const view = mount("x " + linkText(A), 0, { titles: linkTitleCache(lookup), t });
    await vi.waitFor(() => expect(view.dom.querySelector(".qn-note-link")?.textContent).toBe("Antes"));
    title = "Depois";
    view.dispatch({ effects: forgetLinkTitles.of(null) });
    await vi.waitFor(() => expect(view.dom.querySelector(".qn-note-link")?.textContent).toBe("Depois"));
    expect(lookup).toHaveBeenCalledTimes(2);
    view.destroy();
  });

  it("lets a lookup from before a forget clear nothing a newer one is asking", async () => {
    const answers: ((rows: NoteSummary[]) => void)[] = [];
    const lookup = vi.fn(() => new Promise<NoteSummary[]>((done) => answers.push(done)));
    const view = mount("x " + linkText(A), 0, { titles: linkTitleCache(lookup), t });
    await vi.waitFor(() => expect(lookup).toHaveBeenCalledTimes(1));
    view.dispatch({ effects: forgetLinkTitles.of(null) });
    await vi.waitFor(() => expect(lookup).toHaveBeenCalledTimes(2));
    // The older answer comes in: nothing is kept, and A is not asked a third time.
    answers[0]([summary(A, "Antes")]);
    await new Promise((done) => setTimeout(done, 0));
    expect(lookup).toHaveBeenCalledTimes(2);
    answers[1]([summary(A, "Depois")]);
    await vi.waitFor(() => expect(view.dom.querySelector(".qn-note-link")?.textContent).toBe("Depois"));
    view.destroy();
  });

  it("draws the words for a missing note again when asked (the language changed)", async () => {
    let lang = "pt";
    const say = (k: string) => `${lang}:${k}`;
    const view = mount("x " + linkText(B), 0, { titles: linkTitleCache(async () => []), t: say });
    await vi.waitFor(() => expect(view.dom.querySelector(".qn-note-link")?.textContent).toBe("pt:editor:link_missing"));
    lang = "en";
    view.dispatch({ effects: redrawLinks.of(null) });
    expect(view.dom.querySelector(".qn-note-link")?.textContent).toBe("en:editor:link_missing");
    view.destroy();
  });
});
