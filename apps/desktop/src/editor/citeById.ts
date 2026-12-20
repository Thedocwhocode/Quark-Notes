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
import { StateEffect, StateField, type EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import type { CiteIdKind, CitedReference, IdService } from "../lib/types";
import { isSensitiveLocked } from "../lib/sensitive";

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

// A whole word that is `@doi:` or `@pmid:` and an identifier.
const TOKEN = /^@(doi|pmid):(\S+)$/i;
// How much of the line is read at a time while looking back for the
// space before the cursor's word.
const CHUNK = 1024;
// A DOI as typed: "10.", the registrant and a suffix, after at most a
// link or "doi:" prefix. The vault checks it fully; this keeps an offer
// away from what can never be one.
const DOI = /^(?:https?:\/\/)?(?:www\.)?(?:dx\.)?(?:doi\.org\/)?(?:doi:)?10\.\d{4,9}(?:\.\d+)*\/\S+$/i;
// A PMID: up to nine digits, no leading zero.
const PMID = /^[1-9]\d{0,8}$/;

/**
 * The word that ends at `pos`: from the line's start or the last space
 * before `pos`, up to `pos`. It is read back in chunks, so the work grows
 * with the word, never with the rest of the line, and a word of any length
 * is found whole. With `maxChunks`, it gives up (null) once the word runs
 * past that many chunks.
 */
function wordBefore(
  state: EditorState,
  pos: number,
  maxChunks = Infinity,
): { from: number; text: string } | null {
  const line = state.doc.lineAt(pos);
  let from = pos;
  for (let chunks = 0; from > line.from; chunks++) {
    // Past the allowed blocks the word is long: the caller decides later.
    if (chunks >= maxChunks) return null;
    const start = Math.max(line.from, from - CHUNK);
    const space = state.sliceDoc(start, from).search(/\s\S*$/);
    if (space >= 0) {
      from = start + space + 1;
      break;
    }
    from = start;
  }
  return { from, text: state.sliceDoc(from, pos) };
}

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
    // An edit inside the token or right against it (a digit added to the
    // identifier) makes it another token: it is never replaced.
    if (tr.changes.touchesRange(range.from, range.to)) return null;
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
 * library read offers nothing: "not in the library" is said only when the
 * library answered so.
 */
export function citeIdSource(deps: CiteIdDeps) {
  return async (ctx: CompletionContext): Promise<CompletionResult | null> => {
    if (ctx.state.readOnly) return null;
    // A query that more typing replaced meanwhile is aborted: nothing is asked.
    const pause = async () => {
      await new Promise((done) => setTimeout(done, deps.pause ?? PAUSE_MS));
      return !ctx.aborted;
    };
    // The cursor's whole word (matchBefore would look only 250 characters
    // back). A short word is read at once; a word longer than one block is
    // read in full only after the pause, so typing along a long line with no
    // spaces never rescans it on every key.
    let word = wordBefore(ctx.state, ctx.pos, 1);
    let paused = false;
    if (!word) {
      if (!(await pause())) return null;
      paused = true;
      word = wordBefore(ctx.state, ctx.pos);
    }
    if (!word) return null;
    const { from, text: token } = word;
    const parts = TOKEN.exec(token);
    if (!parts) return null;
    const kind = parts[1].toLowerCase() as CiteIdKind;
    const id = parts[2];
    if (!plausibleId(kind, id)) return null;
    if (!paused && !(await pause())) return null;
    let found: CitedReference | null;
    try {
      found = await deps.find(kind, id);
    } catch (e) {
      // The library holds the work in a sensitive note and the drawer is
      // closed (phase 20, 8b2b): it says so, and offers no lookup, so the
      // identifier never leaves for a work the vault already has.
      if (isSensitiveLocked(e) && !ctx.aborted) {
        const held: Completion = {
          label: token,
          displayLabel: deps.t("editor:cite_sensitive"),
          apply: () => {},
        };
        return { from, options: [held], filter: false };
      }
      // The library could not be read (locked vault, say): no offer, so
      // nothing claims the work is missing from it.
      return null;
    }
    if (ctx.aborted) return null;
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
