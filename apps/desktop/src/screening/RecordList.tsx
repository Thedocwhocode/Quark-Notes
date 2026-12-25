// One stage's list of records (phase 16, deliverable 3): each article with
// where it was found, its abstract (at the title-and-abstract stage), where
// it stands with all reviewers, and this reviewer's decision (include, exclude with a reason, not sure yet, and
// at the full text "could not get it"). A record found twice the import
// missed can be marked a duplicate, which takes it out of the screening.
//
// A long search brings thousands of records, so the list shows them a page
// at a time; "to decide" keeps only those this reviewer has not decided,
// so the list empties as the work is done.
//
// When the reviewers disagree and the stage shows (deliverable 3b: in a
// blind screening, once each reviewer finished it), the record shows
// everyone's decision side by side and the team's settlement of it.
//
// Analogy: a pile of index cards with a stamp pad. Each card gets the
// reviewer's stamp; a card whose stamps disagree is set aside for the
// team to talk over, and the decision they reach is written on it.
import { useState } from "react";
import { Button, Chip, IconButton, Segmented, Select, Tooltip } from "../ui";
import { useT } from "../i18n";
import type {
  ScreeningOp,
  ScreeningOutcome,
  ScreeningReason,
  ScreeningRecord,
  ScreeningSource,
  ScreeningStage,
  ScreeningStageState,
  ScreeningVerdict,
  ScreeningView,
} from "../lib/types";
import { useReviewerNames } from "./Reviewers";
import { listed, type Show } from "./model";
import { useAbstracts } from "./useAbstracts";

/** How many records a page of the list shows. */
const PAGE = 100;

/** The tone an outcome's chip takes. */
const TONE: Partial<Record<ScreeningOutcome, "primary" | "success" | "warning" | "error">> = {
  include: "success",
  exclude: "error",
  conflict: "warning",
  maybe: "primary",
  missing: "primary",
};

/** The records of `stage`, with this reviewer's decisions; `write` stores
 * a change, `onOpenNote` opens an article's note, `reviewers` holds
 * who the reviewers are, for their names. */
export function RecordList({
  noteId,
  version,
  stage,
  records,
  reasons,
  sources,
  reviewers,
  readOnly,
  write,
  onOpenNote,
  onReasons,
}: {
  /** The screening's note. */
  noteId: string;
  /** Goes up when the articles behind the records may have changed. */
  version: number;
  stage: ScreeningStage;
  /** Every record of the screening; the stage picks its own. */
  records: ScreeningRecord[];
  reasons: ScreeningReason[];
  sources: ScreeningSource[];
  reviewers: Pick<ScreeningView, "me" | "reviewers">;
  readOnly: boolean;
  write: (op: ScreeningOp) => void;
  onOpenNote?: (id: string) => void;
  /** Opens the reasons, when an exclusion needs one and none exists. */
  onReasons: () => void;
}) {
  const { t } = useT();
  const [show, setShow] = useState<Show>(readOnly ? "all" : "todo");
  const [limit, setLimit] = useState(PAGE);
  // The record whose full-text exclusion waits for its reason: at that
  // stage an exclusion needs one, so nothing is stored until it is picked.
  const [excluding, setExcluding] = useState<string | null>(null);
  const shown = listed(records, stage, show);
  const count = (s: Show) => listed(records, stage, s).length;
  const names = useReviewerNames(reviewers);
  // The full text is decided with the article open, not by its abstract.
  const byAbstract = stage === "ta" ? shown.slice(0, limit).filter((r) => !r.article.held && !r.article.missing) : [];
  const abstracts = useAbstracts(noteId, byAbstract.map((r) => r.id), version);
  const readable = new Set(byAbstract);
  const sourceNames = new Map(sources.map((s) => [s.id, s.name]));

  if (count("all") === 0) {
    return <p className="qn-mx-empty">{stage === "ta" ? t("screening:empty_ta") : t("screening:empty_ft")}</p>;
  }
  return (
    <>
      <Segmented<Show>
        dense
        className="qn-sc-show"
        aria-label={t("screening:show")}
        value={show}
        onChange={(s) => {
          setShow(s);
          setLimit(PAGE);
        }}
        options={(["todo", "conflict", "all"] as const).map((s) => ({
          value: s,
          text: t(`screening:show_${s}`, { count: count(s) }),
        }))}
      />
      {shown.length === 0 ? (
        <p className="qn-mx-empty">{t(`screening:none_${show}`)}</p>
      ) : (
        <ul className="qn-sc-records" aria-label={t(`screening:stage_${stage}`)}>
          {shown.slice(0, limit).map((r) => (
            <RecordRow
              key={r.id}
              record={r}
              abstract={readable.has(r) ? abstracts.get(r.id) : undefined}
              stage={stage}
              reasons={reasons}
              found={r.sources.map((s) => sourceNames.get(s) ?? "").filter(Boolean)}
              names={names}
              readOnly={readOnly}
              excluding={excluding === r.id}
              onExcluding={(on) => setExcluding(on ? r.id : null)}
              write={write}
              onOpen={onOpenNote && !r.article.missing ? () => onOpenNote(r.note) : undefined}
              onReasons={onReasons}
            />
          ))}
        </ul>
      )}
      {shown.length > limit && (
        <Button variant="text" onClick={() => setLimit((l) => l + PAGE)}>
          {t("screening:show_more", { count: Math.min(PAGE, shown.length - limit), left: shown.length - limit })}
        </Button>
      )}
    </>
  );
}

/** One record: its article, where it stands, and this reviewer's tools. */
function RecordRow({
  record: r,
  abstract,
  stage,
  reasons,
  found,
  names,
  readOnly,
  excluding,
  onExcluding,
  write,
  onOpen,
  onReasons,
}: {
  record: ScreeningRecord;
  /** Its abstract, as {@link useAbstracts} knows it; undefined shows nothing. */
  abstract: string | null | undefined;
  stage: ScreeningStage;
  reasons: ScreeningReason[];
  found: string[];
  names: Map<string, string>;
  readOnly: boolean;
  excluding: boolean;
  onExcluding: (on: boolean) => void;
  write: (op: ScreeningOp) => void;
  onOpen?: () => void;
  onReasons: () => void;
}) {
  const { t } = useT();
  const s = (stage === "ta" ? r.ta : r.ft) ?? r.ta;
  const name = r.article.title || (r.article.held ? t("matrix:article_sensitive") : t("matrix:article_untitled"));
  const meta = [r.article.key && `@${r.article.key}`, r.article.year, r.article.doi].filter(Boolean).join(" · ");
  const decide = (verdict?: ScreeningVerdict, reason = "") => {
    onExcluding(false);
    write({ op: "decide", stage, record: r.id, verdict, reason });
  };
  const verdicts: ScreeningVerdict[] = stage === "ta" ? ["include", "exclude", "maybe"] : ["include", "exclude", "maybe", "missing"];
  // At the full text an exclusion is stored only with its reason; at the
  // title and abstract the reason is optional.
  const pick = (v: ScreeningVerdict) => {
    if (v !== "exclude" || stage === "ta") return decide(v);
    if (reasons.length === 0) return onReasons();
    onExcluding(true);
  };
  const mine = excluding ? "exclude" : (s.mine?.verdict ?? null);
  const reason = s.mine?.verdict === "exclude" && reasons.some((x) => x.id === s.mine?.reason) ? s.mine.reason : "";
  const reasonName = reasons.find((x) => x.id === s.reason)?.label;
  return (
    <li className={r.duplicate ? "qn-sc-record qn-sc-dup" : "qn-sc-record"}>
      <div className="qn-sc-record-head">
        {onOpen ? (
          <button type="button" className="qn-mx-article-title" aria-label={t("matrix:open_article", { title: name })} onClick={onOpen}>
            {name}
          </button>
        ) : (
          <span className="qn-mx-article-title">{name}</span>
        )}
        <span className="qn-mx-article-meta">
          {meta && <span>{meta}</span>}
          {found.length > 0 && <span>{t("screening:found_in", { sources: found.join(" · ") })}</span>}
          {r.article.missing && <span className="qn-mx-missing">{t("matrix:article_missing")}</span>}
          {r.same_as && <span>{t("screening:same_work")}</span>}
          {/* The work is decided on the record this one repeats (with any decision left here before the two met). */}
          {r.same_as && s.voters > 0 && <span>{t("screening:same_work_counts", { outcome: t(`screening:outcome_${s.outcome}`) })}</span>}
        </span>
      </div>
      {abstract !== undefined && (
        <div className="qn-sc-abstract">
          {abstract ? (
            abstract.split(/\n{2,}/).map((p, i) => <p key={i}>{p}</p>)
          ) : (
            <p className="qn-muted">{abstract === null ? t("screening:abstract_failed") : t("screening:abstract_none")}</p>
          )}
        </div>
      )}
      <div className="qn-sc-record-tools">
        {r.duplicate ? (
          <Chip label={t("screening:duplicate")} icon="content_copy" />
        ) : (
          <Chip
            label={
              s.hidden
                ? t("screening:outcome_hidden")
                : [
                    t(`screening:outcome_${s.outcome}`),
                    s.outcome === "exclude" && reasonName,
                    s.resolved && t("screening:resolved"),
                    s.voters > 1 && t("screening:voters", { count: s.voters }),
                  ]
                    .filter(Boolean)
                    .join(" · ")
            }
            icon={s.hidden ? "visibility_off" : undefined}
            tone={s.hidden ? undefined : TONE[s.outcome]}
          />
        )}
        {!readOnly && !r.duplicate && (
          <Segmented<ScreeningVerdict>
            dense
            aria-label={t("screening:decision_for", { title: name })}
            value={mine}
            onChange={pick}
            options={verdicts.map((v) => ({ value: v, text: t(`screening:verdict_${v}`) }))}
          />
        )}
        {!readOnly && !r.duplicate && mine === "exclude" && (
          <Select
            dense
            aria-label={t("screening:reason_for", { title: name })}
            value={excluding ? "" : reason}
            onChange={(id) => (id || stage === "ta" ? decide("exclude", id) : undefined)}
            options={[
              { value: "", label: stage === "ta" ? t("screening:no_reason") : t("screening:pick_reason") },
              ...reasons.map((x) => ({ value: x.id, label: x.label })),
            ]}
          />
        )}
        {!readOnly && !r.duplicate && (s.mine || excluding) && (
          <Tooltip title={t("screening:undo")}>
            <IconButton size="small" icon="undo" label={t("screening:undo_for", { title: name })} onClick={() => (excluding ? onExcluding(false) : decide())} />
          </Tooltip>
        )}
        {!readOnly && stage === "ta" && !r.same_as && (
          <Tooltip title={r.duplicate ? t("screening:not_duplicate_hint") : t("screening:mark_duplicate_hint")}>
            <IconButton
              size="small"
              toggle
              selected={r.duplicate}
              icon="content_copy"
              label={r.duplicate ? t("screening:not_duplicate", { title: name }) : t("screening:mark_duplicate", { title: name })}
              onClick={() => write({ op: "markDuplicate", record: r.id, duplicate: !r.duplicate })}
            />
          </Tooltip>
        )}
      </div>
      {!r.duplicate && s.votes.length > 0 && (
        <Settle stage={stage} record={r.id} title={name} state={s} reasons={reasons} names={names} readOnly={readOnly} write={write} />
      )}
    </li>
  );
}

/** A choice of the settlement of a disagreement, as one value: the
 * verdict, and for an exclusion its reason after a colon. */
function settlementValue(verdict: ScreeningVerdict, reason: string): string {
  return verdict === "exclude" ? `exclude:${reason}` : verdict;
}

/** Everyone's decision on a record they disagree on, side by side, and
 * the team's settlement: one choice of a verdict (and for an exclusion
 * its reason), or none to take the settlement back. */
function Settle({
  stage,
  record,
  title,
  state: s,
  reasons,
  names,
  readOnly,
  write,
}: {
  stage: ScreeningStage;
  record: string;
  title: string;
  state: ScreeningStageState;
  reasons: ScreeningReason[];
  names: Map<string, string>;
  readOnly: boolean;
  write: (op: ScreeningOp) => void;
}) {
  const { t } = useT();
  const reasonName = (id: string) => reasons.find((x) => x.id === id)?.label;
  const said = s.votes
    .map((v) => {
      const verdict = [t(`screening:verdict_${v.verdict}`), v.verdict === "exclude" && reasonName(v.reason)].filter(Boolean).join(", ");
      return `${names.get(v.reviewer) ?? ""}: ${verdict}`;
    })
    .join(" · ");
  const verdicts: ScreeningVerdict[] = stage === "ta" ? ["include", "maybe"] : ["include", "maybe", "missing"];
  // At the full text an exclusion needs its reason, as for any decision.
  const exclusions = [
    ...(stage === "ta" ? [{ value: "exclude:", label: t("screening:verdict_exclude") }] : []),
    ...reasons.map((x) => ({ value: `exclude:${x.id}`, label: `${t("screening:verdict_exclude")}: ${x.label}` })),
  ];
  const value = s.resolved ? settlementValue(s.outcome as ScreeningVerdict, s.reason) : "";
  return (
    <div className="qn-sc-votes">
      <span>{said}</span>
      {!readOnly && (
        <Select
          dense
          aria-label={t("screening:settle_for", { title })}
          value={value}
          onChange={(v) => {
            if (!v) return write({ op: "resolve", stage, record });
            // The reason is all after the first colon, whatever it holds.
            const at = v.indexOf(":");
            const verdict = (at < 0 ? v : v.slice(0, at)) as ScreeningVerdict;
            write({ op: "resolve", stage, record, verdict, reason: at < 0 ? "" : v.slice(at + 1) });
          }}
          options={[
            { value: "", label: s.resolved ? t("screening:settle_undo") : t("screening:settle") },
            ...verdicts.map((v) => ({ value: v, label: t(`screening:verdict_${v}`) })),
            ...exclusions,
          ]}
        />
      )}
    </div>
  );
}
