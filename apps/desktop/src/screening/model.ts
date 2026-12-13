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
// Analogy: the screening log of a systematic review. These functions are
// the reviewer's pencil marks on their own copy; the coordinator (the
// vault) adds up everyone's sheets and draws the flow diagram.
import type {
  ScreeningOp,
  ScreeningRecord,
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

/** Which records a stage's list shows: those this reviewer has yet to
 * decide, those the reviewers disagree on, or all. */
export type Show = "todo" | "conflict" | "all";

/** Stage `s` after this reviewer decided `verdict` (none: took it back).
 * When nobody else decided, the outcome is this decision; otherwise it
 * waits for the vault, which alone sees the others' decisions. */
function decided(s: ScreeningStageState, verdict: ScreeningVerdict | undefined, reason: string): ScreeningStageState {
  const mine = verdict ? { verdict, reason: verdict === "exclude" ? reason : "" } : null;
  const others = s.voters - (s.mine ? 1 : 0);
  if (others > 0) return { ...s, mine };
  return { mine, outcome: verdict ?? "pending", reason: mine?.reason ?? "", voters: mine ? 1 : 0 };
}

/** The screening after one change, as the vault will keep it (counts and
 * the others' decisions come with the read that follows). */
export function applyOp(v: ScreeningView, op: ScreeningOp): ScreeningView {
  const edit = (id: string, change: (r: ScreeningRecord) => ScreeningRecord) => ({
    ...v,
    records: v.records.map((r) => (r.id === id ? change(r) : r)),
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
      return edit(op.record, (r) => {
        if (op.stage === "ft") return r.ft ? { ...r, ft: decided(r.ft, op.verdict, op.reason ?? "") } : r;
        const ta = decided(r.ta, op.verdict, op.reason ?? "");
        // The full text opens once the title and abstract let it through.
        // A stage this screen hid may still hold decisions the vault kept
        // (an inclusion taken back and given again), so it opens only with
        // the read that follows, never as undecided.
        const ft = ta.outcome === "include" ? r.ft : null;
        return { ...r, ta, ft };
      });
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
  }
}

/** Whether the vault must be read again after `ops`: every change but a
 * new title or a new reason moves a count of the diagram, a record's
 * outcome or the records listed. */
export function needsReload(ops: ScreeningOp[]): boolean {
  return ops.some((op) => op.op !== "setTitle" && op.op !== "addReason");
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
    if (show === "conflict") return s.outcome === "conflict";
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
