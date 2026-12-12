// Alerts for retracted articles (phase 15, deliverable 5), the part of
// "Conferir referências" that compares the cited works with the
// Retraction Watch database.
//
// Nothing is downloaded until the person says yes here, after reading what
// goes out: one request for a public file, the same for everyone, with no
// list of articles. The comparison then runs on this computer, at each
// check, like a pharmacy that keeps the regulator's list of recalled
// medicines and checks its own shelves instead of phoning about each box.
// The database can be updated (it changes each working day) or deleted.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, List, ListItem } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { usePolledStatus } from "../lib/polledStatus";
import { announceRetractionRevision, useRetractionRevision } from "../lib/retractionRevision";
import { parseIso, todayIso } from "../lib/tasks";
import { useT, type I18n } from "../i18n";
import { DownloadProgress } from "./modelRows";
import { megabytes } from "./SemanticDialog";
import type { CitationCheck, RetractionNature, RetractionNotice } from "../lib/types";

/** A section's heading, as the checker draws its own. */
const HEADING = { fontSize: 14, fontWeight: 650, margin: "16px 0 4px" } as const;

/** Each kind of notice, in words. Literal calls, so the translation check
 * sees every key. */
function natureLabels(t: I18n["t"]): Record<RetractionNature, string> {
  return {
    retraction: t("citecheck:nature_retraction"),
    expression_of_concern: t("citecheck:nature_expression_of_concern"),
    reinstatement: t("citecheck:nature_reinstatement"),
  };
}

/** A "2023-03-04" day written the way `locale` writes dates. */
function dayText(day: string, locale: string): string {
  return parseIso(day).toLocaleDateString(locale, { year: "numeric", month: "short", day: "numeric" });
}

/** One notice in a line: what it is, when, and the reasons published. */
export function noticeText(t: I18n["t"], locale: string, n: RetractionNotice): string {
  const parts = [natureLabels(t)[n.nature]];
  if (n.date) parts.push(dayText(n.date, locale));
  if (n.reasons.length > 0) parts.push(t("citecheck:retraction_reasons", { reasons: n.reasons.join("; ") }));
  if (n.notice_doi) parts.push(`DOI ${n.notice_doi}`);
  return parts.join(" · ");
}

/** The notices about one reference, as an alert; shared by the checker and
 * the reference's card. */
function NoticeList({ notices }: { notices: RetractionNotice[] }) {
  const { t, locale } = useT();
  return (
    <ul className="qn-text" style={{ margin: "4px 0 0", paddingLeft: 20 }}>
      {notices.map((n) => (
        <li key={n.record}>{noticeText(t, locale, n)}</li>
      ))}
    </ul>
  );
}

/** The warning on a reference's card when the saved database has notices
 * about it; nothing when it has none, or there is no database. Read again
 * when `version` changes (the record may have a new DOI) and when the
 * database is downloaded, replaced or deleted. */
export function RetractionAlert({ noteId, version }: { noteId: string; version: number }) {
  const api = useApi();
  const { t } = useT();
  const [notices, setNotices] = useState<RetractionNotice[]>([]);
  // Read again at each revision, the first one included: the read made
  // before it may have seen an older database, and a read started after
  // the revision is known can only see that one or a newer one (which the
  // next revision then brings).
  const revision = useRetractionRevision(() => api.retractionStatus());
  useEffect(() => {
    let alive = true;
    setNotices([]);
    api.retractionNotices(noteId).then(
      (n) => alive && setNotices(n),
      // A card that cannot be checked shows no warning; the checker says why.
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api, noteId, version, revision]);
  if (notices.length === 0) return null;
  return (
    <Alert severity="error" style={{ margin: "4px 0" }}>
      <span data-testid="retraction-alert">{t("citecheck:retraction_card")}</span>
      <NoticeList notices={notices} />
    </Alert>
  );
}

/** The retraction part of the checker for `check`. `onBaseChanged` runs the
 * check again once a database arrives or is deleted; `onOpen` opens a note. */
export function RetractionSection({
  open,
  check,
  onBaseChanged,
  onOpen,
}: {
  open: boolean;
  check: CitationCheck;
  onBaseChanged: () => void;
  onOpen: (id: string) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  const { status, statusError, actionError, act } = usePolledStatus(open, () => api.retractionStatus());
  // Whether the person opened the "what goes out" panel before saying yes.
  const [asking, setAsking] = useState(false);

  // When the saved database is not the one the check used (a download
  // ended, it was deleted, or another window replaced it, even on the same
  // day, and even before this section first looked), the check runs again so
  // its flags match it, and the cards in this window hear of it. The check
  // carries the revision it read with the index, so the two are compared
  // directly; the day is the fallback for a check that has none.
  const base = status?.base?.fetched ?? null;
  const revision = status?.revision ?? null;
  const busy = Boolean(status?.downloading);
  const checked = check.retraction_revision;
  const checkedBase = check.retraction_base;
  const changed = useRef(onBaseChanged);
  changed.current = onBaseChanged;
  const lastRevision = useRef<number | null>(null);
  useEffect(() => {
    if (revision === null || busy) return;
    const moved = lastRevision.current !== null && lastRevision.current !== revision;
    lastRevision.current = revision;
    if (moved) announceRetractionRevision(revision);
    const stale = checked === null ? moved || base !== checkedBase : checked !== revision;
    if (stale) changed.current();
  }, [revision, busy, base, checked, checkedBase]);

  // A note behind a shared key is only a possibility, counted apart.
  const possible = check.retracted.filter((r) => r.shared).length;
  const definite = check.retracted.length - possible;
  const downloading = status?.downloading ?? null;
  const download = () => {
    setAsking(false);
    void act(api.retractionDownload(todayIso()));
  };

  return (
    <section aria-label={t("citecheck:retraction")}>
      <h3 className="qn-text" style={HEADING}>{t("citecheck:retraction")}</h3>
      {definite > 0 && (
        <Alert severity="error" style={{ marginBottom: 8 }}>
          {t("citecheck:retracted_found", { count: definite })}
        </Alert>
      )}
      {possible > 0 && (
        <Alert severity="warning" style={{ marginBottom: 8 }}>
          {t("citecheck:retracted_possible", { count: possible })}
        </Alert>
      )}
      {check.retracted.length > 0 && (
        <List>
          {check.retracted.map((r) => (
            <div key={r.note} data-testid={r.shared ? "retracted-possible" : "retracted-found"}>
              <ListItem
                dense
                headline={r.title || t("citecheck:untitled")}
                supporting={r.shared ? t("citecheck:retraction_shared_key", { key: r.key }) : r.key}
                aria-label={t("citecheck:open", { title: r.title || r.key })}
                onClick={() => onOpen(r.note)}
              />
              <NoticeList notices={r.notices} />
            </div>
          ))}
        </List>
      )}
      {check.retraction_base && check.retracted.length === 0 && check.uses > 0 && (
        <p className="qn-text qn-muted">{t("citecheck:retraction_none")}</p>
      )}
      {status?.base ? (
        <p className="qn-text qn-muted" data-testid="retraction-base">
          {t("citecheck:retraction_base", {
            day: dayText(status.base.fetched, locale),
            count: status.base.notices,
          })}
        </p>
      ) : (
        status && !downloading && <p className="qn-text qn-muted">{t("citecheck:retraction_intro")}</p>
      )}
      {asking && (
        <Alert severity="info" style={{ marginTop: 8 }}>
          <span data-testid="retraction-consent">{t("citecheck:retraction_consent")}</span>
          <div style={{ display: "flex", gap: 8, marginTop: 8 }}>
            <Button variant="filled" onClick={download}>
              {t("citecheck:retraction_yes")}
            </Button>
            <Button variant="text" onClick={() => setAsking(false)}>
              {t("citecheck:retraction_not_now")}
            </Button>
          </div>
        </Alert>
      )}
      {downloading && (
        <>
          <DownloadProgress
            done={downloading.done}
            total={downloading.total ?? 0}
            text={
              downloading.total
                ? t("citecheck:retraction_downloading", {
                    done: megabytes(downloading.done, locale),
                    total: megabytes(downloading.total, locale),
                  })
                : t("citecheck:retraction_downloading_unknown", { done: megabytes(downloading.done, locale) })
            }
            label={t("citecheck:retraction_download_label")}
          />
          <Button variant="text" onClick={() => void act(api.retractionCancel())}>
            {t("citecheck:retraction_cancel")}
          </Button>
        </>
      )}
      {status && !downloading && !asking && (
        <div style={{ display: "flex", gap: 8, marginTop: 8 }}>
          <Button variant="tonal" onClick={() => setAsking(true)}>
            {status.base ? t("citecheck:retraction_update") : t("citecheck:retraction_download")}
          </Button>
          {status.base && (
            <Button variant="text" tone="error" onClick={() => void act(api.retractionForget())}>
              {t("citecheck:retraction_forget")}
            </Button>
          )}
        </div>
      )}
      {status?.error && (
        <Alert severity="error" style={{ marginTop: 8 }}>
          {errorText(status.error)}
        </Alert>
      )}
      {actionError && (
        <Alert severity="error" style={{ marginTop: 8 }}>
          {actionError}
        </Alert>
      )}
      {statusError && !status && <p className="qn-text qn-muted">{t("citecheck:retraction_status_failed")}</p>}
    </section>
  );
}
