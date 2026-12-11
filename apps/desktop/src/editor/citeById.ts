/**
 * Citing by identifier in the note editor. Typing `@doi:10.…` or
 * `@pmid:123…` offers to cite that work as `.cite {key}`.
 *
 * The library is asked first, on this computer: a work it already has is
 * offered at once. A work it lacks gets one option per service that knows
 * that kind of identifier (Crossref or OpenAlex for a DOI, PubMed for a
 * PMID), and choosing one only asks the window to ask the person: nothing
 * leaves the computer until they say yes in that dialog, every time.
 *
 * While the dialog waits, the typed token's place is kept in a state field
 * and moved along with every edit, so the answer replaces the token only
 * when it is still there, unchanged.
 */
import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { StateEffect, StateField } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import type { CiteIdKind, CitedReference, IdService } from "../lib/types";

/** The services that can look up each kind of identifier, in the order offered. */
const ID_SERVICES: Record<CiteIdKind, IdService[]> = {
  doi: ["crossref", "openalex"],
  pmid: ["pubmed"],
};

/** Each service's own name, the same in every language. */
export const ID_SERVICE_NAME: Record<IdService, string> = {
  crossref: "Crossref",
  openalex: "OpenAlex",
  pubmed: "PubMed",
};

/** A lookup waiting on the person's yes: what was typed, and where it was sent. */
export interface CiteAsk {
  kind: CiteIdKind;
  /** The identifier as typed after `@doi:` or `@pmid:`. */
  id: string;
  service: IdService;
  /** The whole token as typed ("@pmid:31234567"), to find it again. */
  token: string;
}

/** What the completion source needs from the window. */
export interface CiteIdDeps {
  /** The library's reference with this identifier, or null (on this computer). */
  find: (kind: CiteIdKind, id: string) => Promise<CitedReference | null>;
  /** Opens the dialog that asks before `ask.id` is sent to `ask.service`. */
  ask: (ask: CiteAsk) => void;
  /** The phrase for `key` in the person's language (named t so the phrase check sees each key). */
  t: (key: string, vars?: Record<string, string>) => string;
  /** How long typing must stop before the library is asked, in ms (tests use 0). */
  pause?: number;
}

// Asking the library reads every reference, so it waits for a pause in the
// typing instead of running on each keystroke of a long DOI.
const PAUSE_MS = 250;

// `@doi:` or `@pmid:` at the start of a line or after a space, up to the cursor.
const TOKEN = /(?:^|\s)@(doi|pmid):(\S+)$/i;
// A DOI somewhere in what was typed (a doi.org link counts). The vault
// checks it fully; this only keeps a useless offer away.
const DOI = /10\.\d{4,9}\/\S+/;
// A PMID: up to nine digits, no leading zero.
const PMID = /^[1-9]\d{0,8}$/;

/** Whether `id` can be a `kind` at all, checked before anything is asked. */
export function plausibleId(kind: CiteIdKind, id: string): boolean {
  return kind === "doi" ? DOI.test(id) : PMID.test(id);
}

/** The citation text for a reference's key. */
export function citeText(key: string): string {
  return `.cite {${key}}`;
}

// Marks (or forgets, with null) the typed token's place while the dialog waits.
const setCiteRange = StateEffect.define<{ from: number; to: number } | null>();

/** The typed token's place, moved along with every edit until the answer comes. */
export const citeRange = StateField.define<{ from: number; to: number } | null>({
  create: () => null,
  update(range, tr) {
    for (const e of tr.effects) if (e.is(setCiteRange)) return e.value;
    if (!range || !tr.docChanged) return range;
    const from = tr.changes.mapPos(range.from, 1);
    const to = tr.changes.mapPos(range.to, -1);
    return to < from ? null : { from, to };
  },
});

/**
 * Puts `.cite {key}` where `token` was typed, when it is still there and the
 * editor can be written. False when the token moved away or changed, or the
 * note is locked: the window then tells the person the key instead.
 */
export function replaceCiteToken(view: EditorView, token: string, key: string): boolean {
  const range = view.state.field(citeRange, false);
  const fits =
    !!range && !view.state.readOnly && view.state.sliceDoc(range.from, range.to) === token;
  view.dispatch({
    effects: setCiteRange.of(null),
    ...(fits && range ? { changes: { from: range.from, to: range.to, insert: citeText(key) } } : {}),
  });
  return fits;
}

/** Forgets the token's place: the person said no, so nothing will replace it. */
export function forgetCiteToken(view: EditorView): void {
  if (view.state.field(citeRange, false)) view.dispatch({ effects: setCiteRange.of(null) });
}

/**
 * The completion source for `@doi:` and `@pmid:`. Asks the library (local)
 * and offers "Citar {key}" when it has the work, or one lookup per service
 * when it does not. A malformed identifier, a locked note or a failed
 * library read offers nothing.
 */
export function citeIdSource(deps: CiteIdDeps) {
  return async (ctx: CompletionContext): Promise<CompletionResult | null> => {
    if (ctx.state.readOnly) return null;
    const m = ctx.matchBefore(TOKEN);
    if (!m) return null;
    const at = m.text.indexOf("@");
    const parts = TOKEN.exec(m.text)!;
    const kind = parts[1].toLowerCase() as CiteIdKind;
    const id = parts[2];
    if (!plausibleId(kind, id)) return null;
    // A query that more typing replaced meanwhile is aborted: nothing is asked.
    await new Promise((done) => setTimeout(done, deps.pause ?? PAUSE_MS));
    if (ctx.aborted) return null;
    const found = await deps.find(kind, id).catch(() => null);
    if (ctx.aborted) return null;
    const from = m.from + at;
    const token = m.text.slice(at);
    if (found) {
      const option: Completion = {
        label: token,
        displayLabel: deps.t("editor:cite_with", { key: found.key }),
        detail: found.title,
        apply: (view: EditorView, _c: Completion, f: number, t: number) =>
          view.dispatch({ changes: { from: f, to: t, insert: citeText(found.key) } }),
      };
      return { from, options: [option], filter: false };
    }
    const options = ID_SERVICES[kind].map(
      (service): Completion => ({
        label: `${token} ${service}`,
        displayLabel: deps.t("editor:cite_lookup_in", { service: ID_SERVICE_NAME[service] }),
        apply: (view: EditorView, _c: Completion, f: number, t: number) => {
          view.dispatch({ effects: setCiteRange.of({ from: f, to: t }) });
          deps.ask({ kind, id, service, token: view.state.sliceDoc(f, t) });
        },
      }),
    );
    return { from, options, filter: false };
  };
}
