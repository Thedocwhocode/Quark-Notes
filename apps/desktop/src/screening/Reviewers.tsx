// The screening's reviewers (phase 16, deliverable 3b): the switch that
// makes the screening blind, the name this reviewer goes by, each
// reviewer's progress at each stage, the "I finished" of this reviewer,
// and how far each pair agrees (Cohen's kappa, read in the bands of
// Landis and Koch). In a blind screening the vault withholds every
// outcome of a stage until each reviewer has finished it
// (crates/qn-core/src/screening.rs), so nobody is swayed by the other's
// decisions while screening.
//
// Analogy: two examiners grading the same papers in separate rooms. Each
// hands in their sheet when done; only when both sheets are in does the
// coordinator lay them side by side, mark where they differ and work out
// how often they agreed beyond luck.
import { useState } from "react";
import { Button, Switch, Tooltip } from "../ui";
import { TitleField } from "../components/TitleField";
import { useT } from "../i18n";
import type { ScreeningOp, ScreeningStage, ScreeningView } from "../lib/types";
import { MAX_REVIEWER_NAME, kappaBand, reviewerNames } from "./model";

/** The two stages, in order. */
const STAGES: ScreeningStage[] = ["ta", "ft"];

/** The name each reviewer of `view` shows under, in the window's words. */
export function useReviewerNames(view: Pick<ScreeningView, "me" | "reviewers">): Map<string, string> {
  const { t } = useT();
  return reviewerNames(view, t("screening:you"), (n) => t("screening:reviewer_n", { n }));
}

/** The line above a stage's list in a blind screening: how far this
 * reviewer got, whether the others' decisions show yet, and the button
 * that says this reviewer finished the stage (or takes it back). */
export function StageBar({
  view,
  stage,
  readOnly,
  write,
}: {
  view: ScreeningView;
  stage: ScreeningStage;
  readOnly: boolean;
  write: (op: ScreeningOp) => void;
}) {
  const { t } = useT();
  if (!view.blind) return null;
  const round = view[stage];
  const mine = view.reviewers.find((r) => r.id === view.me)?.[stage];
  const decided = mine?.decided ?? 0;
  // "Finished" as stored, which the button takes back, and whether it
  // still holds: a decision taken back since leaves work to do.
  const finished = mine?.finished ?? false;
  const done = finished && decided >= round.records;
  // The full text opens only once the first stage shows.
  const closed = stage === "ft" && !view.ta.revealed;
  const text = round.revealed
    ? t("screening:blind_revealed")
    : closed
      ? t("screening:blind_ft_waits")
      : done
        ? t("screening:blind_waiting")
        : t("screening:blind_progress", { count: decided, total: round.records });
  return (
    <div className="qn-sc-stagebar" role="status">
      <span>{text}</span>
      {!readOnly && !closed && (
        <Tooltip title={finished ? t("screening:finish_undo_hint") : t("screening:finish_hint")}>
          <Button
            variant={finished ? "text" : "tonal"}
            icon={finished ? "undo" : "task_alt"}
            disabled={!finished && decided < round.records}
            onClick={() => write({ op: "finish", stage, done: !finished })}
          >
            {finished ? t("screening:finish_undo") : t(`screening:finish_${stage}`)}
          </Button>
        </Tooltip>
      )}
    </div>
  );
}

/** The reviewers' tab: the blind switch, this reviewer's name, everyone's
 * progress and the agreement of each pair. */
export function ReviewersPanel({
  view,
  readOnly,
  write,
}: {
  view: ScreeningView;
  readOnly: boolean;
  write: (op: ScreeningOp) => void;
}) {
  const { t, fmt } = useT();
  const names = useReviewerNames(view);
  // Opening a blind screening whose stage is still hidden shows everyone's
  // decisions at once: it waits for a second press.
  const [opening, setOpening] = useState(false);
  const hidden = view.blind && !(view.ta.revealed && (view.ft.records === 0 || view.ft.revealed));
  const toggle = (on: boolean) => {
    if (!on && hidden && !opening) return setOpening(true);
    setOpening(false);
    write({ op: "setBlind", blind: on });
  };
  const me = view.reviewers.find((r) => r.id === view.me);
  return (
    <div className="qn-sc-panel">
      <p className="qn-mx-dialog-note">{t("screening:reviewers_body")}</p>
      <Switch
        checked={view.blind}
        disabled={readOnly}
        label={t("screening:blind")}
        onChange={toggle}
      />
      <p className="qn-mx-dialog-note">{t("screening:blind_body")}</p>
      {opening && (
        <div className="qn-sc-stagebar" role="alert">
          <span>{t("screening:blind_open_warning")}</span>
          <Button variant="text" tone="error" onClick={() => toggle(false)}>
            {t("screening:blind_open_confirm")}
          </Button>
          <Button variant="text" onClick={() => setOpening(false)}>
            {t("screening:cancel")}
          </Button>
        </div>
      )}
      <TitleField
        className="qn-sc-reason"
        value={me?.name ?? ""}
        readOnly={readOnly}
        maxLength={MAX_REVIEWER_NAME}
        label={t("screening:my_name")}
        placeholder={t("screening:my_name_placeholder")}
        onCommit={(name) => write({ op: "setName", name: name.trim() })}
      />
      <ul className="qn-sc-list" aria-label={t("screening:reviewers")}>
        {view.reviewers.map((r) => (
          <li key={r.id} className="qn-sc-item">
            <span className="qn-sc-item-text">
              <strong>{names.get(r.id)}</strong>
              <span className="qn-mx-article-meta">
                {STAGES.map((s) => {
                  const of = { stage: t(`screening:stage_${s}`), count: r[s].decided, total: view[s].records };
                  // A "finished" left over from before a decision was taken
                  // back no longer counts: the work left shows instead.
                  return r[s].finished && r[s].decided >= view[s].records
                    ? t("screening:reviewer_finished", of)
                    : t("screening:reviewer_progress", of);
                }).join(" · ")}
              </span>
            </span>
          </li>
        ))}
      </ul>
      <h3 className="qn-sc-heading">{t("screening:agreement")}</h3>
      {view.agreement.length === 0 ? (
        <p className="qn-mx-empty">{view.blind ? t("screening:agreement_blind") : t("screening:agreement_empty")}</p>
      ) : (
        <ul className="qn-sc-list" aria-label={t("screening:agreement")}>
          {view.agreement.map((a) => (
            <li key={`${a.stage}:${a.a}:${a.b}`} className="qn-sc-item">
              <span className="qn-sc-item-text">
                <strong>
                  {t(`screening:stage_${a.stage}`)}: {fmt.list([names.get(a.a) ?? "", names.get(a.b) ?? ""])}
                </strong>
                <span className="qn-mx-article-meta">
                  {[
                    t("screening:agreed", { count: a.agreed, total: a.records }),
                    a.kappa === null
                      ? t("screening:kappa_none")
                      : t("screening:kappa", {
                          kappa: fmt.number(a.kappa, { minimumFractionDigits: 2, maximumFractionDigits: 2 }),
                          band: t(`screening:kappa_${kappaBand(a.kappa)}`),
                        }),
                  ].join(" · ")}
                </span>
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
