// Fitting the review schedule to the person's memory (phase 16,
// deliverable 4b). FSRS starts with weights fitted to many people's answers;
// once there are enough answers here (answers to cards seen before, some
// time after the last one), the person can have FSRS learn their own pace
// from them, and set it back to the defaults at any time. The fit runs in
// Rust and is kept in the vault, so every device schedules the same way.
//
// Analogy: a running coach who starts everyone on the book's plan, then,
// after a few weeks of your times, rewrites the plan for your legs.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button, Progress } from "../ui";
import { useT } from "../i18n";
import { errorText } from "../lib/api";
import { useApi } from "../lib/context";
import { useAlive } from "../lib/alive";
import type { ReviewWeights } from "../lib/types";

/** What the last fit or reset came to, said once under the buttons. */
type Outcome = "fit_done" | "fit_short" | "reset_done";

/** The panels on screen, each with what reads it and its tab again. A fit
 * takes seconds and can outlast the panel that asked for it (the person
 * left the tab and opened it again meanwhile): the panel on screen then
 * learns of it here. */
const watchers = new Set<() => void>();

/** The panel. `stamp` changes when the queue changed (an answer kept, a
 * sync): how many answers can teach a fit is read again. `cards` is how
 * many cards there are: with none and no fit, the panel stays out of the
 * way, but fitted weights can always be set back. `onChanged` is called
 * after the weights changed, so the queue is read with them. */
export function ReviewWeightsPanel({ stamp, cards, onChanged }: { stamp: unknown; cards: number; onChanged: () => void }) {
  const { t, fmt } = useT();
  const api = useApi();
  const [weights, setWeights] = useState<ReviewWeights | null>(null);
  const [error, setError] = useState<string | null>(null);
  // "fit" while a fit runs (seconds), "reset" while the defaults come back.
  const [busy, setBusy] = useState<"fit" | "reset" | null>(null);
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  // Numbers each read and each change: only the newest one's answer is
  // shown, so a read that started before a fit cannot undo what it shows.
  const latest = useRef(0);
  // Cleared when the tab closes, so a late answer sets nothing.
  const mounted = useAlive();

  /** Reads where the weights stand. A failed read leaves the panel out: it
   * is an extra, and the queue says what went wrong with the vault. */
  const load = useCallback(() => {
    const mine = ++latest.current;
    api.reviewWeights().then(
      (w) => {
        if (mounted.current && mine === latest.current) setWeights(w);
      },
      () => {
        if (mounted.current && mine === latest.current) setWeights(null);
      },
    );
  }, [api, mounted]);

  useEffect(() => load(), [load, stamp]);

  /** Reads the weights and the queue again. */
  const refresh = useCallback(() => {
    load();
    onChanged();
  }, [load, onChanged]);
  useEffect(() => {
    watchers.add(refresh);
    return () => {
      watchers.delete(refresh);
    };
  }, [refresh]);

  /** Fits the weights, or sets them back; one change at a time. A fit that
   * kept nothing (too little history, or the weights were set back while
   * it ran) leaves the weights as they were and says so. */
  async function change(kind: "fit" | "reset") {
    const mine = ++latest.current;
    const before = weights?.fitted_at ?? null;
    let done = false;
    setBusy(kind);
    setError(null);
    setOutcome(null);
    try {
      const after = kind === "fit" ? await api.reviewFit() : await api.reviewResetWeights();
      done = true;
      if (mounted.current) {
        if (mine === latest.current) setWeights(after);
        setOutcome(kind === "reset" ? "reset_done" : after.fitted_at !== null && after.fitted_at !== before ? "fit_done" : "fit_short");
        onChanged();
      }
    } catch (e) {
      if (mounted.current) setError(errorText(e));
    } finally {
      if (mounted.current) setBusy(null);
      // The other panels on screen read again (this one closed and opened
      // again while the change ran). After a failure this one does too:
      // the change may have been kept before reading where it stands failed.
      // A watcher only schedules a read, so the set does not change while
      // it is walked here.
      for (const watcher of watchers) if (!done || watcher !== refresh) watcher();
    }
  }

  if (!weights || (cards === 0 && weights.fitted_at === null)) return null;
  const enough = weights.usable >= weights.needed;
  return (
    <section aria-label={t("review:weights_title")} style={{ display: "flex", flexDirection: "column", gap: 8, paddingTop: 16, borderTop: "1px solid var(--md-sys-color-outline-variant)" }}>
      <span className="qn-title">{t("review:weights_title")}</span>
      <p className="qn-text" style={{ margin: 0 }}>
        {weights.fitted_at === null
          ? t("review:weights_default")
          : t("review:weights_fitted", {
              when: fmt.date(weights.fitted_at, { dateStyle: "medium" }),
              count: weights.fitted_answers,
            })}
      </p>
      <p className="qn-caption qn-muted" style={{ margin: 0 }}>
        {enough
          ? t("review:weights_ready", { count: weights.usable })
          : t("review:weights_needed", { needed: weights.needed, usable: weights.usable })}
      </p>
      {error && (
        <Alert severity="error" onClose={() => setError(null)}>
          {error}
        </Alert>
      )}
      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
        <Button variant="tonal" disabled={!enough || busy !== null} onClick={() => void change("fit")}>
          {t("review:fit")}
        </Button>
        {weights.fitted_at !== null && (
          <Button variant="text" disabled={busy !== null} onClick={() => void change("reset")}>
            {t("review:reset")}
          </Button>
        )}
        {busy === "fit" && <Progress kind="circular" size={24} aria-label={t("review:fitting")} />}
      </div>
      {outcome && (
        <p className="qn-caption" role="status" style={{ margin: 0 }}>
          {t(`review:${outcome}`)}
        </p>
      )}
    </section>
  );
}
