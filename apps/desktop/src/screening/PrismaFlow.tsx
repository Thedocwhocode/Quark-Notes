// The PRISMA 2020 flow diagram on screen (phase 16, deliverable 3): the
// same boxes, words and counts as the SVG the vault saves (prisma_svg in
// crates/qn-core/src/screening.rs), drawn as HTML so a screen reader reads
// it as text and it follows the window's light or dark theme. The counts
// come from the vault, which works them out so that they always close.
//
// Analogy: the flow chart pinned on the review team's wall. Each box is a
// tally the coordinator keeps; the arrows say where the records went.
import type { Prisma, PrismaLabels } from "../lib/types";

/** `words (n = N)`, the way PRISMA writes a count. */
function counted(words: string, n: number): string {
  // i18n-ignore: PRISMA's own way of writing a count, in every language
  return `${words} (n = ${n})`;
}

/** A box's lines; one that starts with two spaces is a sub-count, set in. */
function Lines({ lines }: { lines: string[] }) {
  return lines.map((line, i) => (
    <p key={`${i}:${line}`} className={line.startsWith("  ") ? "qn-sc-sub" : undefined}>
      {line.trim()}
    </p>
  ));
}

/** One row of the diagram: the box records go through, and the box of
 * those that left at that step. */
function Step({ phase, main, side }: { phase?: string; main: string[]; side: string[] }) {
  return (
    <>
      <div className="qn-sc-phase">{phase}</div>
      <div className="qn-sc-box">
        <Lines lines={main} />
      </div>
      <div className="qn-sc-arrow" aria-hidden="true">
        →
      </div>
      <div className="qn-sc-box qn-sc-box-side">
        <Lines lines={side} />
      </div>
    </>
  );
}

/** The diagram of counts `p` in words `l`. A "still to decide" line shows
 * only while some record waits, as in the saved image. */
export function PrismaFlow({ p, l, label }: { p: Prisma; l: PrismaLabels; label: string }) {
  const pending = (n: number) => (n > 0 ? [counted(l.pending, n)] : []);
  const reasons = p.ft_excluded.map((r) => `  ${counted(r.label.trim() || l.noReason, r.count)}`);
  return (
    <section className="qn-sc-prisma" aria-label={label}>
      <Step
        phase={l.identification}
        main={[l.identified, counted(l.databases, p.identified), ...p.sources.map((s) => `  ${counted(s.name, s.found)}`)]}
        side={[l.removed, counted(l.duplicates, p.duplicates)]}
      />
      <Step
        phase={l.screening}
        main={[counted(l.screened, p.screened)]}
        side={[counted(l.excluded, p.ta_excluded), ...pending(p.ta_pending)]}
      />
      <Step main={[counted(l.sought, p.sought)]} side={[counted(l.notRetrieved, p.not_retrieved)]} />
      <Step main={[counted(l.assessed, p.assessed)]} side={[l.reportsExcluded, ...reasons, ...pending(p.ft_pending)]} />
      <div className="qn-sc-phase">{l.includedPhase}</div>
      <div className="qn-sc-box qn-sc-box-final">
        <p>{counted(l.included, p.included)}</p>
      </div>
    </section>
  );
}
