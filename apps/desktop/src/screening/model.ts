// The screening's rules on the screen side (phase 16, deliverable 3): a
// change shown at once the way the vault will keep it, which records each
// list shows, and the moves of the reasons for excluding.
//
// The vault checks every change again and alone works out where a record
// stands once more than one reviewer decided, and the PRISMA counts
// (crates/qn-core/src/screening.rs). So after a change that moves a count
// (a decision, a duplicate, a search or a reason removed) the screening is
// read again (`needsReload`); what is shown before that is only this
// reviewer's own decision.
//
// In a blind screening (deliverable 3b) the vault also withholds every
// outcome of a stage until each reviewer has finished it, so a decision
// shown at once never takes an outcome the vault hid.
//
// Analogy: the screening log of a systematic review. These functions are
// the reviewer's pencil marks on their own copy; the coordinator (the
// vault) adds up everyone's sheets and draws the flow diagram.
import type {
  ScreeningOp,
  ScreeningRecord,
  ScreeningReviewer,
  ScreeningStage,
  ScreeningStageState,
  ScreeningVerdict,
  ScreeningView,
} from "../lib/types";
import { dropped, moved, placed, shifted } from "../lib/placed";

/** Limits the vault keeps (same values as in screening.rs). */
export const MAX_TITLE = 200;
export const MAX_REASONS = 40;
export const MAX_REASON_LABEL = 120;
export const MAX_SOURCES = 50;
export const MAX_SOURCE_NAME = 120;

/** Longest name a reviewer goes by (same value as in screening.rs). */
export const MAX_REVIEWER_NAME = 80;

/** Which records a stage's list shows: those this reviewer has yet to
 * decide, those the reviewers disagree on (settled or not), or all. */
export type Show = "todo" | "conflict" | "all";

/** Stage `s` after this reviewer decided `verdict` (none: took it back).
 * When nobody else decided and the stage shows, the outcome is this
 * decision; otherwise it waits for the vault, which alone sees the
 * others' decisions and whether a blind stage may show. */
function decided(s: ScreeningStageState, verdict: ScreeningVerdict | undefined, reason: string): ScreeningStageState {
  const mine = verdict ? { verdict, reason: verdict === "exclude" ? reason : "" } : null;
  const others = s.voters - (s.mine ? 1 : 0);
  const voters = others + (mine ? 1 : 0);
  if (others > 0 || s.hidden) return { ...s, mine, voters };
  return { ...s, mine, outcome: verdict ?? "pending", reason: mine?.reason ?? "", voters, resolved: false, votes: [] };
}

/** The screening with stage `stage` hidden, as the vault hides it after a
 * change that may close a blind stage (blindness turned on, "finished"
 * or a decision taken back): each record keeps only this reviewer's own
 * decision, and the first stage hidden takes the full text with it. Only
 * the read that follows shows a stage again, so a read that fails never
 * leaves the others' decisions on screen. */
function concealed(v: ScreeningView, stage: ScreeningStage): ScreeningView {
  const hide = (s: ScreeningStageState): ScreeningStageState => ({
    ...s,
    outcome: "pending",
    reason: "",
    voters: s.mine ? 1 : 0,
    resolved: false,
    hidden: true,
    votes: [],
  });
  if (stage === "ta") {
    return {
      ...v,
      ta: { ...v.ta, revealed: false },
      ft: { records: 0, revealed: false },
      agreement: [],
      records: v.records.map((r) => ({ ...r, ta: hide(r.ta), ft: null })),
    };
  }
  return {
    ...v,
    ft: { ...v.ft, revealed: false },
    agreement: v.agreement.filter((a) => a.stage !== "ft"),
    records: v.records.map((r) => (r.ft ? { ...r, ft: hide(r.ft) } : r)),
  };
}

/** The reviewers after this reviewer (`me`) changed their own entry with
 * `change`. */
function mineChanged(v: ScreeningView, change: (r: ScreeningReviewer) => ScreeningReviewer): ScreeningReviewer[] {
  return v.reviewers.map((r) => (r.id === v.me ? change(r) : r));
}

/** The screening after one change, as the vault will keep it (counts and
 * the others' decisions come with the read that follows). */
export function applyOp(v: ScreeningView, op: ScreeningOp): ScreeningView {
  const edit = (id: string, change: (r: ScreeningRecord) => ScreeningRecord, on = v) => ({
    ...on,
    records: on.records.map((r) => (r.id === id ? change(r) : r)),
  });
  switch (op.op) {
    case "setTitle":
      return { ...v, title: op.title };
    case "addReason":
      return { ...v, reasons: placed(v.reasons, { id: op.id, label: op.label }, op.after) };
    case "setReason":
      return { ...v, reasons: v.reasons.map((x) => (x.id === op.id ? { ...x, label: op.label } : x)) };
    case "moveReason":
      return { ...v, reasons: moved(v.reasons, op.id, op.after) };
    case "removeReason":
      return { ...v, reasons: dropped(v.reasons, op.id) };
    case "decide":
      // A decision taken back in a blind screening leaves the stage
      // undecided by this reviewer, which hides it again.
      return edit(op.record, (r) => {
        if (op.stage === "ft") return r.ft ? { ...r, ft: decided(r.ft, op.verdict, op.reason ?? "") } : r;
        const ta = decided(r.ta, op.verdict, op.reason ?? "");
        // The full text opens once the title and abstract let it through.
        // A stage this screen hid may still hold decisions the vault kept
        // (an inclusion taken back and given again), so it opens only with
        // the read that follows, never as undecided.
        const ft = ta.outcome === "include" ? r.ft : null;
        return { ...r, ta, ft };
      }, v.blind && !op.verdict ? concealed(v, op.stage) : v);
    case "markDuplicate":
      return edit(op.record, (r) => ({ ...r, duplicate: op.duplicate }));
    case "setSource":
      return {
        ...v,
        sources: v.sources.map((s) => (s.id === op.id ? { ...s, name: op.name, date: op.date ?? "" } : s)),
      };
    case "removeSource":
      // A record only that search found leaves the screening with it.
      return {
        ...v,
        sources: dropped(v.sources, op.id),
        records: v.records
          .map((r) => ({ ...r, sources: r.sources.filter((s) => s !== op.id) }))
          .filter((r) => r.sources.length > 0),
      };
    case "setBlind":
      // Turned on, everything hides until the vault says what still shows;
      // turned off, what shows again comes with the read that follows.
      return op.blind ? concealed({ ...v, blind: true }, "ta") : { ...v, blind: false };
    case "setName":
      return { ...v, reviewers: mineChanged(v, (r) => ({ ...r, name: op.name.trim() })) };
    case "finish": {
      const mine = { ...v, reviewers: mineChanged(v, (r) => ({ ...r, [op.stage]: { ...r[op.stage], finished: op.done } })) };
      // "Not finished yet" hides a blind stage again; "finished" shows it
      // only with the read that follows.
      return v.blind && !op.done ? concealed(mine, op.stage) : mine;
    }
    case "resolve":
      // Where a settled record stands, and what it opens, comes with the
      // read that follows.
      return v;
  }
}

/** The changes that move nothing the vault works out. */
const LOCAL: ReadonlySet<ScreeningOp["op"]> = new Set(["setTitle", "addReason", "setName"]);

/** Whether the vault must be read again after `ops`: every change but a
 * new title, a new reason or a reviewer's name moves a count of the
 * diagram, a record's outcome, the records listed or whether a blind
 * stage shows. */
export function needsReload(ops: ScreeningOp[]): boolean {
  return ops.some((op) => !LOCAL.has(op.op));
}

/** The change that moves reason `id` one place up (`by` -1) or down (`by`
 * 1); `null` at either end. */
export function shiftReason(v: ScreeningView, id: string, by: -1 | 1): ScreeningOp | null {
  const to = shifted(v.reasons, id, by);
  return to && { op: "moveReason", id, after: to.after };
}

/** The records of `records` that stage `stage`'s list shows under `show`. Title and abstract
 * lists every record (a duplicate too, so its mark can be taken off);
 * full text only those that passed the first stage and are not
 * duplicates. "todo" keeps those this reviewer has yet to decide. */
export function listed(records: ScreeningRecord[], stage: ScreeningStage, show: Show): ScreeningRecord[] {
  return records.filter((r) => {
    const s = stage === "ta" ? r.ta : r.ft;
    if (!s || (stage === "ft" && r.duplicate)) return false;
    if (show === "todo") return !r.duplicate && !s.mine;
    if (show === "conflict") return s.outcome === "conflict" || s.resolved;
    return true;
  });
}

/** Whether `s` is a day the vault takes for a search: empty, or a real
 * `YYYY-MM-DD` (no 31 of February). */
export function validDay(s: string): boolean {
  if (s === "") return true;
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(s);
  if (!m) return false;
  const d = new Date(Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3])));
  return d.getUTCFullYear() === Number(m[1]) && d.getUTCMonth() === Number(m[2]) - 1 && d.getUTCDate() === Number(m[3]);
}

/** The day typed as a search's date, as the vault keeps it (`YYYY-MM-DD`),
 * or null when it is not one. Besides that form it takes the numbers in
 * the order `locale` writes them ("24/12/2026" in Portuguese), or in the
 * other order when only that one is a day. The year needs its four digits. */
export function readDay(typed: string, locale: string): string | null {
  const s = typed.trim();
  if (s === "") return "";
  const parts = s.split(/[-/.]/);
  if (parts.length !== 3 || !parts.every((p) => /^\d+$/.test(p))) return null;
  /** The day of these parts, when there is one. */
  const day = (y: string, m: string, d: string) => {
    const iso = `${y}-${m.padStart(2, "0")}-${d.padStart(2, "0")}`;
    return validDay(iso) ? iso : null;
  };
  const [a, b, c] = parts;
  if (a.length === 4) return day(a, b, c);
  const order = new Intl.DateTimeFormat(locale).formatToParts(0).map((p) => p.type);
  const monthFirst = order.indexOf("month") < order.indexOf("day");
  return (monthFirst ? day(c, a, b) : day(c, b, a)) ?? (monthFirst ? day(c, b, a) : day(c, a, b));
}

/** The name each reviewer shows under: the one they gave, "you" for this
 * reviewer, else "Reviewer N" in the reviewers' order (`you` and
 * `numbered` give the words). */
export function reviewerNames(
  v: Pick<ScreeningView, "me" | "reviewers">,
  you: string,
  numbered: (n: number) => string,
): Map<string, string> {
  return new Map(v.reviewers.map((r, i) => [r.id, r.id === v.me ? (r.name ? `${r.name} (${you})` : you) : r.name || numbered(i + 1)]));
}

/** What Cohen's kappa `k` says of an agreement, in the bands of Landis
 * and Koch (1977): poor below 0, then slight, fair, moderate,
 * substantial and almost perfect at each fifth. */
export type KappaBand = "poor" | "slight" | "fair" | "moderate" | "substantial" | "perfect";

/** The band of kappa `k` (see [`KappaBand`]). */
export function kappaBand(k: number): KappaBand {
  if (k < 0) return "poor";
  const bands: KappaBand[] = ["slight", "fair", "moderate", "substantial", "perfect"];
  return bands[Math.min(4, Math.max(0, Math.ceil(k * 5) - 1))];
}

/** The screening as a closed drawer shows it (phase 20, 8b2b): a record
 * whose article is sensitive keeps its searches and decisions, which are
 * the screening's own, but none of the library's record of the article.
 * For the moment between the drawer closing and the vault's own answer,
 * which then names it by its note's title. `all`: every record is held,
 * for a view read open, which may miss a mark made since. */
export function heldScreening(v: ScreeningView, all = false): ScreeningView {
  const hold = (r: ScreeningView["records"][number]) => (all || r.article.guarded) && !r.article.held;
  if (!v.records.some(hold)) return v;
  return {
    ...v,
    records: v.records.map((r) =>
      hold(r)
        ? { ...r, article: { ...r.article, title: "", key: "", year: null, doi: "", held: true } }
        : r,
    ),
  };
}
