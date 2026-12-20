import { describe, expect, it, vi } from "vitest";
import { CompletionContext, type Completion, type CompletionResult } from "@codemirror/autocomplete";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import type { CitedReference } from "../lib/types";
import {
  citeIdSource,
  citeRange,
  forgetCiteToken,
  plausibleId,
  replaceCiteToken,
  type CiteAsk,
  type CiteIdDeps,
} from "./citeById";

const known: CitedReference = { note_id: "r1", key: "moreira2019sono", title: "Sono e memória", added: false };

function editor(doc: string, readOnly = false) {
  return new EditorView({
    state: EditorState.create({ doc, extensions: [citeRange, EditorState.readOnly.of(readOnly)] }),
  });
}

function deps(found: CitedReference | null) {
  const asked: CiteAsk[] = [];
  const d: CiteIdDeps = {
    find: vi.fn(async () => found),
    ask: (a) => asked.push(a),
    pause: 0,
    t: (key, vars) => `${key}:${Object.values(vars ?? {}).join(",")}`,
  };
  return { d, asked };
}

async function offer(view: EditorView, d: CiteIdDeps): Promise<CompletionResult | null> {
  const pos = view.state.doc.length;
  return citeIdSource(d)(new CompletionContext(view.state, pos, false));
}

function choose(view: EditorView, res: CompletionResult, option: Completion) {
  (option.apply as (v: EditorView, c: Completion, f: number, t: number) => void)(
    view,
    option,
    res.from,
    view.state.doc.length,
  );
}

describe("plausibleId", () => {
  it("lets through only what can be a DOI or a PMID", () => {
    expect(plausibleId("doi", "10.5555/sono.2019")).toBe(true);
    expect(plausibleId("doi", "https://doi.org/10.5555/sono.2019")).toBe(true);
    expect(plausibleId("doi", "doi:10.5555/sono.2019")).toBe(true);
    expect(plausibleId("doi", "10.55/x")).toBe(false);
    // A DOI buried in other text is no DOI.
    expect(plausibleId("doi", "xx10.5555/abc")).toBe(false);
    expect(plausibleId("doi", "https://example.org/10.5555/abc")).toBe(false);
    expect(plausibleId("pmid", "31234567")).toBe(true);
    expect(plausibleId("pmid", "031234567")).toBe(false);
    expect(plausibleId("pmid", "1234567890")).toBe(false);
    expect(plausibleId("pmid", "12a")).toBe(false);
  });
});

describe("citing by identifier", () => {
  it("cites a work the library has at once, asking nobody", async () => {
    const view = editor("Como visto @pmid:31234567");
    const { d, asked } = deps(known);
    const res = (await offer(view, d))!;
    expect(d.find).toHaveBeenCalledWith("pmid", "31234567");
    expect(res.options).toHaveLength(1);
    expect(res.options[0].displayLabel).toBe("editor:cite_with:moreira2019sono");
    choose(view, res, res.options[0]);
    expect(view.state.doc.toString()).toBe("Como visto .cite {moreira2019sono}");
    expect(asked).toEqual([]);
  });

  it("offers each service of the identifier's kind and only asks when one is chosen", async () => {
    const view = editor("@doi:10.5555/sono.2019");
    const { d, asked } = deps(null);
    const res = (await offer(view, d))!;
    expect(res.options.map((o) => o.displayLabel)).toEqual([
      "editor:cite_lookup_in:Crossref",
      "editor:cite_lookup_in:OpenAlex",
    ]);
    expect(asked).toEqual([]);
    choose(view, res, res.options[1]);
    expect(asked).toEqual([{ kind: "doi", id: "10.5555/sono.2019", service: "openalex", token: "@doi:10.5555/sono.2019" }]);
    // The token stays as typed until the person says yes.
    expect(view.state.doc.toString()).toBe("@doi:10.5555/sono.2019");
  });

  it("offers only PubMed for a PMID", async () => {
    const { d } = deps(null);
    const res = (await offer(editor("x @PMID:42"), d))!;
    expect(res.options.map((o) => o.displayLabel)).toEqual(["editor:cite_lookup_in:PubMed"]);
  });

  it("offers nothing for a malformed identifier, a locked note or text that is no token", async () => {
    const { d } = deps(known);
    expect(await offer(editor("@pmid:0123"), d)).toBeNull();
    expect(await offer(editor("@doi:10.5555/x", true), d)).toBeNull();
    expect(await offer(editor("mail@doi:10.5555/x"), d)).toBeNull();
    expect(d.find).not.toHaveBeenCalled();
  });

  it("finds a token of any length, and never a tail of a longer word", async () => {
    const { d } = deps(known);
    const huge = `10.5555/${"a".repeat(5000)}`;
    expect((await offer(editor(`Ver @doi:${huge}`), d))!.options).toHaveLength(1);
    expect(d.find).toHaveBeenCalledWith("doi", huge);
    // "x@doi:…" is not a token, however far back the "x" is.
    expect(await offer(editor(`Ver x@doi:${huge}`), d)).toBeNull();
    expect(await offer(editor(`x@doi:10.5555/${"a".repeat(1010)}`), d)).toBeNull();
  });

  it("reads a long word only after the pause, so typing along a long line stays cheap", async () => {
    const { d } = deps(known);
    const view = editor(`@doi:10.5555/${"a".repeat(5000)}`);
    const reads = vi.spyOn(view.state, "sliceDoc");
    const ctx = new CompletionContext(view.state, view.state.doc.length, false);
    const pending = citeIdSource(d)(ctx);
    // Before the pause only the block next to the cursor was read.
    expect(reads).toHaveBeenCalledTimes(1);
    // More typing replaced this query meanwhile: the long word is never read.
    vi.spyOn(ctx, "aborted", "get").mockReturnValue(true);
    expect(await pending).toBeNull();
    expect(reads).toHaveBeenCalledTimes(1);
    expect(d.find).not.toHaveBeenCalled();
  });

  it("finds a token longer than the editor's usual look-back", async () => {
    const { d } = deps(known);
    const id = `10.5555/${"a".repeat(300)}`;
    const res = (await offer(editor(`${"palavra ".repeat(60)}@doi:${id}`), d))!;
    expect(d.find).toHaveBeenCalledWith("doi", id);
    expect(res.options[0].displayLabel).toBe("editor:cite_with:moreira2019sono");
  });

  it("offers nothing when the library cannot be read, so nothing claims the work is missing", async () => {
    const view = editor("@pmid:42");
    const d: CiteIdDeps = {
      find: async () => {
        throw new Error("locked");
      },
      ask: () => undefined,
      t: (k) => k,
      pause: 0,
    };
    expect(await offer(view, d)).toBeNull();
  });

  it("says a sensitive note holds the work while the drawer is closed, and offers no lookup", async () => {
    const view = editor("@doi:10.5555/sono");
    const asked: CiteAsk[] = [];
    const d: CiteIdDeps = {
      find: async () => {
        throw { code: "sensitive_locked" };
      },
      ask: (a) => asked.push(a),
      t: (k) => k,
      pause: 0,
    };
    const res = (await offer(view, d))!;
    expect(res.options.map((o) => o.displayLabel)).toEqual(["editor:cite_sensitive"]);
    choose(view, res, res.options[0]);
    // Nothing written, nobody asked: the identifier stays here.
    expect(view.state.doc.toString()).toBe("@doi:10.5555/sono");
    expect(asked).toEqual([]);
  });
});

describe("replacing the token after the answer", () => {
  async function asked(doc: string) {
    const view = editor(doc);
    const { d, asked } = deps(null);
    const res = (await offer(view, d))!;
    choose(view, res, res.options[0]);
    return { view, ask: asked[0] };
  }

  it("follows the token when text is written before it", async () => {
    const { view, ask } = await asked("Ver @pmid:42");
    view.dispatch({ changes: { from: 0, insert: "Novo parágrafo. " } });
    expect(replaceCiteToken(view, ask.token, "lima2020")).toBe(true);
    expect(view.state.doc.toString()).toBe("Novo parágrafo. Ver .cite {lima2020}");
    expect(view.state.field(citeRange)).toBeNull();
  });

  it("leaves the text alone when the token was changed or removed", async () => {
    const { view, ask } = await asked("Ver @pmid:42");
    view.dispatch({ changes: { from: 4, to: view.state.doc.length, insert: "outra coisa" } });
    expect(replaceCiteToken(view, ask.token, "lima2020")).toBe(false);
    expect(view.state.doc.toString()).toBe("Ver outra coisa");
  });

  it("leaves the text alone when the identifier was extended while waiting", async () => {
    const { view, ask } = await asked("Ver @pmid:42");
    view.dispatch({ changes: { from: view.state.doc.length, insert: "3" } });
    expect(view.state.field(citeRange)).toBeNull();
    expect(replaceCiteToken(view, ask.token, "lima2020")).toBe(false);
    expect(view.state.doc.toString()).toBe("Ver @pmid:423");
  });

  it("forgets the place when the person says no", async () => {
    const { view, ask } = await asked("Ver @pmid:42");
    forgetCiteToken(view);
    expect(view.state.field(citeRange)).toBeNull();
    expect(replaceCiteToken(view, ask.token, "lima2020")).toBe(false);
    expect(view.state.doc.toString()).toBe("Ver @pmid:42");
  });
});
