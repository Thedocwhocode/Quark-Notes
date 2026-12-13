// One stage's list of records (phase 16, deliverable 3): each article with
// where it was found, where it stands with all reviewers, and this
// reviewer's decision (include, exclude with a reason, not sure yet, and
// at the full text "could not get it"). A record found twice the import
// missed can be marked a duplicate, which takes it out of the screening.
//
// A long search brings thousands of records, so the list shows them a page
// at a time; "to decide" keeps only those this reviewer has not decided,
// so the list empties as the work is done.
//
// Analogy: a pile of index cards with a stamp pad. Each card gets the
// reviewer's stamp; a card whose stamps disagree is set aside for the
// team to talk over.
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
  ScreeningVerdict,
} from "../lib/types";
import { listed, type Show } from "./model";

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
 * a change, `onOpenNote` opens an article's note. */
export function RecordList({
  stage,
  records,
  reasons,
  sources,
  readOnly,
  write,
  onOpenNote,
  onReasons,
}: {
  stage: ScreeningStage;
  /** Every record of the screening; the stage picks its own. */
  records: ScreeningRecord[];
  reasons: ScreeningReason[];
  sources: ScreeningSource[];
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
  const names = new Map(sources.map((s) => [s.id, s.name]));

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
              stage={stage}
              reasons={reasons}
              found={r.sources.map((s) => names.get(s) ?? "").filter(Boolean)}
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
  stage,
  reasons,
  found,
  readOnly,
  excluding,
  onExcluding,
  write,
  onOpen,
  onReasons,
}: {
  record: ScreeningRecord;
  stage: ScreeningStage;
  reasons: ScreeningReason[];
  found: string[];
  readOnly: boolean;
  excluding: boolean;
  onExcluding: (on: boolean) => void;
  write: (op: ScreeningOp) => void;
  onOpen?: () => void;
  onReasons: () => void;
}) {
  const { t } = useT();
  const s = (stage === "ta" ? r.ta : r.ft) ?? r.ta;
  const name = r.article.title || t("matrix:article_untitled");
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
      <div className="qn-sc-record-tools">
        {r.duplicate ? (
          <Chip label={t("screening:duplicate")} icon="content_copy" />
        ) : (
          <Chip
            label={[
              t(`screening:outcome_${s.outcome}`),
              s.outcome === "exclude" && reasonName,
              s.voters > 1 && t("screening:voters", { count: s.voters }),
            ]
              .filter(Boolean)
              .join(" · ")}
            tone={TONE[s.outcome]}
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
    </li>
  );
}
