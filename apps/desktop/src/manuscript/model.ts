// The manuscript's rules on the screen side (phase 17, deliverable 1): a
// change shown at once the way the vault will keep it, the moves and
// levels of sections, and how a typed word goal is read, so what the
// screen shows is what the vault stores.
//
// The vault checks every change again (crates/qn-core/src/manuscript.rs);
// these rules only spare a round trip. What the vault alone knows (a new
// section's title and words, read from its note) comes back by reading the
// manuscript again after the changes that need it (`needsReload`).
//
// Analogy: the ring binder of a thesis. These functions are the assistant
// who moves the tabbed dividers and pencils the page targets on them; the
// binder itself (the vault) counts the pages again before it closes.
import type { CompareParagraph, ManuscriptOp, ManuscriptSection, ManuscriptView, ThesisDetails } from "../lib/types";
import { dropped, moved, placed, shifted } from "../lib/placed";

/** Limits the vault keeps (same values as in manuscript.rs). */
export const MAX_SECTIONS = 500;
export const MAX_TITLE = 200;
export const MAX_DEPTH = 3;
export const MAX_WORD_GOAL = 10_000_000;
/** Versions a manuscript keeps, and the longest name of one. */
export const MAX_VERSIONS = 50;
export const MAX_VERSION_NAME = 120;
/** Thesis details the vault takes (same values as in thesis.rs): one-line
 * fields, the nature line, the catalogue card, the board and keywords. */
export const MAX_THESIS_FIELD = 300;
export const MAX_THESIS_NATURE = 1_000;
export const MAX_THESIS_FICHA = 3_000;
export const MAX_EXAMINERS = 10;
export const MAX_KEYWORDS = 12;
export const MAX_KEYWORD = 100;

/** The words of the sections the vault can read, as it counts the whole. */
function totalWords(sections: ManuscriptSection[]): number {
  return sections.reduce((sum, s) => sum + (s.state === "ready" ? s.words : 0), 0);
}

/** A section for note `note` before the vault has read the note. */
function newSection(id: string, note: string, depth: number): ManuscriptSection {
  return { id, note, depth, goal: 0, title: "", words: 0, state: "ready", part: "texto", guarded: false };
}

/** The manuscript as a closed drawer shows it (phase 20, 8b2b): each
 * sensitive section keeps its place and its note's title but none of its
 * words, and reads as held. For the moment between the drawer closing and
 * the vault's own answer for a closed drawer. `all`: every section is
 * held, for a view read open, which may miss a mark made since. */
export function heldManuscript(v: ManuscriptView, all = false): ManuscriptView {
  const hold = (s: ManuscriptSection) => (all || s.guarded) && s.state === "ready";
  if (!v.sections.some(hold)) return v;
  const sections = v.sections.map((s): ManuscriptSection => (hold(s) ? { ...s, words: 0, state: "held" } : s));
  return { ...v, sections, words: totalWords(sections) };
}

/** The manuscript after one change, as the vault will keep it. */
export function applyOp(v: ManuscriptView, op: ManuscriptOp): ManuscriptView {
  const edit = (id: string, change: (s: ManuscriptSection) => ManuscriptSection) => ({
    ...v,
    sections: v.sections.map((s) => (s.id === id ? change(s) : s)),
  });
  switch (op.op) {
    case "setTitle":
      return { ...v, title: op.title };
    case "setGoal":
      return { ...v, goal: op.words };
    case "addSection":
      return { ...v, sections: placed(v.sections, newSection(op.id, op.note, op.depth ?? 1), op.after) };
    case "moveSection":
      return { ...v, sections: moved(v.sections, op.id, op.after) };
    case "setDepth":
      return edit(op.id, (s) => ({ ...s, depth: op.depth }));
    case "setSectionGoal":
      return edit(op.id, (s) => ({ ...s, goal: op.words }));
    case "removeSection": {
      const sections = dropped(v.sections, op.id);
      return { ...v, sections, words: totalWords(sections) };
    }
    case "renameVersion":
      return { ...v, versions: v.versions.map((x) => (x.id === op.id ? { ...x, name: op.name } : x)) };
    case "removeVersion":
      return { ...v, versions: v.versions.filter((x) => x.id !== op.id) };
    case "setThesis":
      return { ...v, thesis: mergeThesis(v.thesis, op.details, op.before) };
    case "setPart":
      return edit(op.id, (s) => ({ ...s, part: op.part }));
  }
}

/** A thesis field as the vault stores it, for comparing two values: an
 * empty kind and "tese" are the same stored default. */
function storedThesis(details: ThesisDetails, key: keyof ThesisDetails): string {
  return JSON.stringify(key === "kind" ? details.kind || "tese" : details[key]);
}

/** `now` with the fields of `details` that differ from `before` (all of
 * them without a `before`), as the vault applies a thesis change: a field
 * the dialog did not touch keeps what another device wrote meanwhile. */
export function mergeThesis(now: ThesisDetails, details: ThesisDetails, before?: ThesisDetails): ThesisDetails {
  if (!before) return details;
  const merged: ThesisDetails = { ...now };
  for (const key of Object.keys(details) as (keyof ThesisDetails)[]) {
    if (storedThesis(details, key) !== storedThesis(before, key)) {
      Object.assign(merged, { [key]: details[key] });
    }
  }
  return merged;
}

/** Whether the vault must be read again after `ops`: a new section's
 * title and words are read from its note there. */
export function needsReload(ops: ManuscriptOp[]): boolean {
  return ops.some((op) => op.op === "addSection");
}

/** The change that moves section `id` one place up (`by` -1) or down
 * (`by` 1); `null` at either end. */
export function shiftSection(v: ManuscriptView, id: string, by: -1 | 1): ManuscriptOp | null {
  const to = shifted(v.sections, id, by);
  return to && { op: "moveSection", id, after: to.after };
}

/** The change that takes section `s` one level deeper (`by` 1: a chapter
 * becomes a section) or shallower (`by` -1); `null` past level 1 or
 * {@link MAX_DEPTH}. */
export function shiftDepth(s: ManuscriptSection, by: -1 | 1): ManuscriptOp | null {
  const depth = s.depth + by;
  return depth >= 1 && depth <= MAX_DEPTH ? { op: "setDepth", id: s.id, depth } : null;
}

/** One section per text note in `notes`, in that order, after the last
 * section, each a chapter with a fresh id from `newId`. Notes the
 * manuscript already has are skipped, and no more are added than
 * {@link MAX_SECTIONS} allows. */
export function addSections(v: ManuscriptView, notes: string[], newId: () => string): ManuscriptOp[] {
  const have = new Set(v.sections.map((s) => s.note));
  let after = v.sections.at(-1)?.id;
  const ops: ManuscriptOp[] = [];
  for (const note of notes) {
    if (have.has(note) || v.sections.length + ops.length >= MAX_SECTIONS) continue;
    have.add(note);
    const id = newId();
    ops.push(after === undefined ? { op: "addSection", id, note } : { op: "addSection", id, note, after });
    after = id;
  }
  return ops;
}

/** A manuscript without thesis details, as the vault reads one. */
export const NO_THESIS: ThesisDetails = {
  kind: "",
  subtitle: "",
  author: "",
  institution: "",
  unit: "",
  city: "",
  year: "",
  nature: "",
  advisor: "",
  coadvisor: "",
  examiners: [],
  approvalDate: "",
  keywords: [],
  keywordsEn: [],
  sans: false,
  ficha: "",
};

/** The thesis details as typed in their dialog: every field as text, the
 * board one examiner a line and the keywords separated by semicolons (or
 * lines), as they are printed. */
export type ThesisForm = Omit<ThesisDetails, "examiners" | "keywords" | "keywordsEn"> & {
  examiners: string;
  keywords: string;
  keywordsEn: string;
};

/** The one-line fields, in the order the dialog shows them. */
export const THESIS_LINES = [
  "subtitle",
  "author",
  "institution",
  "unit",
  "city",
  "year",
  "nature",
  "advisor",
  "coadvisor",
  "approvalDate",
] as const satisfies readonly (keyof ThesisDetails)[];

/** Which list the vault would refuse, for the dialog to name it. */
export type ThesisProblem = "examiners" | "keywords" | "keywordsEn";

/** The dialog's text for `d`. */
export function thesisForm(d: ThesisDetails): ThesisForm {
  return { ...d, examiners: d.examiners.join("\n"), keywords: d.keywords.join("; "), keywordsEn: d.keywordsEn.join("; ") };
}

/** Characters as the vault counts them (code points, not UTF-16 units). */
const chars = (s: string) => [...s].length;

/** A one-line field as the vault takes it: tabs and other control
 * characters (a pasted line break) become spaces, ends trimmed. */
function oneLine(s: string): string {
  return s.replace(/\p{Cc}+/gu, " ").trim();
}

/** A list typed one item a line (the board, the keywords) as the vault
 * keeps it: each item made one line and trimmed, blank ones dropped.
 * Keywords may also be separated by semicolons, as they are printed. */
export function readLines(text: string, semicolons = false): string[] {
  const parts = semicolons ? text.split(/[\n;]/u) : text.split("\n");
  return parts.map(oneLine).filter((p) => p !== "");
}

/** The details typed in `f` as the vault will keep them, and the list it
 * would refuse (too many items, or one too long), if any. The one-line
 * fields cannot be too long: their fields stop at the vault's limit. A
 * field left as `opened` showed it keeps its stored value exactly, not
 * the value tidied: a keyword with a semicolon in it is not split, and a
 * city stored with spaces around it is not trimmed, so the field does
 * not count as changed and a newer value from another device survives. */
export function readThesis(f: ThesisForm, opened?: ThesisDetails): { details: ThesisDetails; problem: ThesisProblem | null } {
  const details: ThesisDetails = {
    ...f,
    examiners: readLines(f.examiners),
    keywords: readLines(f.keywords, true),
    keywordsEn: readLines(f.keywordsEn, true),
    // The catalogue card keeps its lines; any other control character
    // (a tab, a carriage return) becomes a space.
    ficha: f.ficha.replace(/\r\n?/gu, "\n").replace(/[^\P{Cc}\n]/gu, " ").trimEnd(),
  };
  for (const key of THESIS_LINES) details[key] = oneLine(f[key]);
  if (opened) {
    const shown = thesisForm(opened);
    const kept = details as Record<keyof ThesisDetails, unknown>;
    for (const key of Object.keys(shown) as (keyof ThesisDetails)[]) if (f[key] === shown[key]) kept[key] = opened[key];
  }
  const over = (list: string[], most: number, longest: number) => list.length > most || list.some((x) => chars(x) > longest);
  const problem: ThesisProblem | null = over(details.examiners, MAX_EXAMINERS, MAX_THESIS_FIELD)
    ? "examiners"
    : over(details.keywords, MAX_KEYWORDS, MAX_KEYWORD)
      ? "keywords"
      : over(details.keywordsEn, MAX_KEYWORDS, MAX_KEYWORD)
        ? "keywordsEn"
        : null;
  return { details, problem };
}

/** A word goal as typed: a whole number from 0 (no goal) to
 * {@link MAX_WORD_GOAL}, an empty field read as 0, or `null` for anything
 * else. Dots, commas and spaces between digits are taken as thousands
 * separators, since "80.000" is how a goal is written in Portuguese. */
export function readGoal(s: string): number | null {
  // No lookbehind: older WebKit, which some systems still ship to the
  // app's window, does not know it.
  const t = s.trim().replace(/(\d)[.,\s](?=\d{3}(?:\D|$))/gu, "$1");
  if (t === "") return 0;
  if (!/^\d{1,8}$/u.test(t)) return null;
  const n = Number(t);
  return n <= MAX_WORD_GOAL ? n : null;
}

/** How far `words` go towards `goal`, from 0 to 1 (1 past the goal); 0
 * without a goal. */
export function reached(words: number, goal: number): number {
  return goal > 0 ? Math.min(1, words / goal) : 0;
}

/** A comparison as the screen lays it out: every paragraph that changed,
 * and each run of unchanged paragraphs folded into one line that counts
 * them (and opens to show them), so a long text with a few edits shows
 * the edits rather than pages of the same words. A single unchanged
 * paragraph between changes stays in view, as the context they sit in. */
export type CompareRow =
  | { kind: "paragraph"; paragraph: CompareParagraph }
  | { kind: "folded"; texts: string[] };

/** The rows of a comparison's `paragraphs`, in order, as described above. */
export function compareRows(paragraphs: CompareParagraph[]): CompareRow[] {
  const rows: CompareRow[] = [];
  let same: string[] = [];
  const close = () => {
    if (same.length === 1) rows.push({ kind: "paragraph", paragraph: { kind: "same", text: same[0] } });
    else if (same.length > 1) rows.push({ kind: "folded", texts: same });
    same = [];
  };
  for (const p of paragraphs) {
    if (p.kind === "same") {
      same.push(p.text);
      continue;
    }
    close();
    rows.push({ kind: "paragraph", paragraph: p });
  }
  close();
  return rows;
}
