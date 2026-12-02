// The article record of a reference note, in a row above its text: how
// many of its fields are filled, the fields themselves on demand, and
// "Preencher pelo PDF", where the assistant's model reads the first two
// pages of the note's PDF and fills the empty fields with what those pages
// print. Rust checks every value against the pages and never changes a
// field the record already has; the window only shows what happened.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Icon, IconButton, Progress, Tooltip } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { canAsk, nextJob } from "../lib/jobs";
import { isAppMessage, useT, type Vars } from "../i18n";
import type { AskStatus, ReferenceField, ReferenceFilled, ReferenceView, StudyType } from "../lib/types";

const FIELDS: ReferenceField[] = ["title", "authors", "journal", "year", "doi", "study"];

/** A kind of study's name. ("study_other" would read as a plural form.) */
function studyName(s: StudyType, t: (key: string) => string): string {
  switch (s) {
    case "intervention":
      return t("reference:study_intervention");
    case "observational":
      return t("reference:study_observational");
    case "diagnostic":
      return t("reference:study_diagnostic");
    case "qualitative":
      return t("reference:study_qualitative");
    case "scoping-review":
      return t("reference:study_scoping-review");
    case "systematic-review":
      return t("reference:study_systematic-review");
    case "other":
      return t("reference:study_unlisted");
  }
}

/** Whether the record has a value for `f`. */
function has(r: ReferenceView, f: ReferenceField): boolean {
  switch (f) {
    case "title":
      return r.title !== "" && !r.title_from_file;
    case "authors":
      return r.authors.length > 0;
    case "journal":
      return r.journal !== "";
    case "year":
      return r.year !== null;
    case "doi":
      return r.doi !== "" && !r.doi_invalid;
    case "study":
      return r.study !== null;
  }
}

/** The fields, by name, as one list in the window's language. */
function fieldList(fields: ReferenceField[], t: (k: string) => string, locale: string): string {
  const names = fields.map((f) => t(`reference:name_${f}`));
  try {
    return new Intl.ListFormat(locale, { type: "conjunction" }).format(names);
  } catch {
    return names.join(", ");
  }
}

/** What a filling did, in words. */
export function filledText(
  r: ReferenceFilled,
  t: (key: string, vars?: Vars) => string,
  locale: string,
): string {
  const parts: string[] = [];
  if (r.set.length > 0) parts.push(t("reference:filled", { fields: fieldList(r.set, t, locale) }));
  if (r.dropped.length > 0) parts.push(t("reference:dropped", { fields: fieldList(r.dropped, t, locale) }));
  if (parts.length > 0) return parts.join(" ");
  return FIELDS.every((f) => has(r.reference, f)) ? t("reference:complete") : t("reference:nothing_new");
}

export function ReferencePanel({
  noteId,
  version,
  readOnly,
  models = 0,
  onChanged,
}: {
  noteId: string;
  /** Bumped when the note's PDFs or text changed, so the record is read again. */
  version: number;
  readOnly?: boolean;
  /** Bumped when a model may have been chosen or removed, so whether one can answer is read again. */
  models?: number;
  /** The record (and maybe the note's text) changed: the editor and the list read it again. */
  onChanged: (noteId: string) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  const [record, setRecord] = useState<ReferenceView | null>(null);
  const [hasPdf, setHasPdf] = useState(false);
  const [status, setStatus] = useState<AskStatus | null>(null);
  const [open, setOpen] = useState(false);
  const [running, setRunning] = useState(false);
  const [loading, setLoading] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // A DOI the pages print, waiting for the person to say it is this article's.
  const [toCheck, setToCheck] = useState<string | null>(null);
  const mounted = useRef(true);
  const busy = useRef(false);
  const job = useRef(0);
  // Set by "Parar": what comes back after it is dropped.
  const stopped = useRef(false);
  // Each read, filling and DOI confirmation is numbered, so one that ends
  // late never replaces the record a newer one brought.
  const reads = useRef(0);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      // Nobody could press "Parar" once the note is closed: the reading
      // stops, and nothing is written.
      if (busy.current) void api.askCancel(job.current).catch(() => undefined);
    };
  }, [api]);

  useEffect(() => {
    const read = ++reads.current;
    const current = () => mounted.current && read === reads.current;
    Promise.all([api.referenceGet(noteId), api.attachments(noteId)]).then(
      ([r, list]) => {
        if (!current()) return;
        setRecord(r);
        setHasPdf(list.length > 0);
      },
      () => {
        // A note that cannot be read shows no record; the editor says why.
        if (current()) setRecord(null);
      },
    );
  }, [api, noteId, version]);

  const canFill = !!record && hasPdf && !readOnly && !FIELDS.every((f) => has(record, f));

  useEffect(() => {
    if (!canFill) return;
    let alive = true;
    api.askStatus().then(
      (s) => alive && setStatus(s),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api, canFill, models]);

  useEffect(() => {
    if (!running) return;
    let off: (() => void) | undefined;
    let alive = true;
    void api
      .onAsk((e) => {
        if (e.tipo === "carregando") setLoading(true);
        else if (e.tipo === "pronto") setLoading(false);
      })
      .then((f) => {
        if (alive) off = f;
        else f();
      });
    return () => {
      alive = false;
      off?.();
    };
  }, [api, running]);

  if (!record) return null;

  const noModel = !!status && !canAsk(status);
  const filled = FIELDS.filter((f) => has(record, f)).length;

  const fill = async () => {
    busy.current = true;
    stopped.current = false;
    job.current = nextJob();
    setRunning(true);
    setResult(null);
    setError(null);
    setToCheck(null);
    const read = ++reads.current;
    try {
      const out = await api.referenceRead(noteId, job.current);
      if (!mounted.current || stopped.current) return;
      // The record changed either way: the list and the editor read it again.
      if (out.set.length > 0) onChanged(noteId);
      if (read !== reads.current) return;
      setRecord(out.reference);
      setResult(filledText(out, t, locale));
      setToCheck(out.doi_to_check);
    } catch (e) {
      const cancelled = isAppMessage(e) && e.code === "question_cancelled";
      if (mounted.current && !cancelled && !stopped.current && read === reads.current) setError(errorText(e));
    } finally {
      busy.current = false;
      if (mounted.current) {
        setRunning(false);
        setLoading(false);
      }
    }
  };

  const confirmDoi = async (doi: string) => {
    setToCheck(null);
    setError(null);
    const read = ++reads.current;
    try {
      const out = await api.referenceUseDoi(noteId, doi);
      if (!mounted.current) return;
      const added = out.set.includes("doi");
      if (added) onChanged(noteId);
      if (read !== reads.current) return;
      setRecord(out.reference);
      setResult(
        added ? t("reference:doi_added", { doi: out.reference.doi }) : t("reference:doi_kept", { doi: out.reference.doi }),
      );
    } catch (e) {
      if (mounted.current && read === reads.current) setError(errorText(e));
    }
  };

  const stop = () => {
    stopped.current = true;
    void api.askCancel(job.current).catch(() => undefined);
  };

  const value = (f: ReferenceField): string => {
    if (!has(record, f)) {
      if (f === "title" && record.title_from_file) return `${record.title} ${t("reference:title_from_file")}`;
      if (f === "doi" && record.doi_invalid) return `${record.doi} ${t("reference:doi_invalid")}`;
      return t("reference:empty");
    }
    switch (f) {
      case "title":
        return record.title;
      case "authors":
        return record.authors.join("; ");
      case "journal":
        return record.journal;
      case "year":
        return String(record.year);
      case "doi":
        return record.doi;
      case "study":
        return record.study ? studyName(record.study, t) : t("reference:empty");
    }
  };

  const hint = status?.cloud ? t("reference:fill_hint_cloud") : t("reference:fill_hint");
  return (
    <section
      aria-label={t("reference:title")}
      style={{ padding: "4px 12px 6px", borderBottom: "1px solid var(--md-sys-color-outline-variant)" }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
        <Icon name="notes" size={18} />
        <span className="qn-text" style={{ fontWeight: 500 }}>
          {t("reference:title")}
        </span>
        <span className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
          {t("reference:summary", { filled, total: FIELDS.length })}
        </span>
        <span style={{ flex: 1 }} />
        {canFill && !running && (
          <Tooltip title={noModel ? t("tools:no_model") : hint}>
            <Button variant="text" icon="wand_stars" disabled={!status || noModel} onClick={() => void fill()}>
              {t("reference:fill")}
            </Button>
          </Tooltip>
        )}
        {running && (
          <>
            <Progress kind="circular" size={18} aria-label={t("reference:reading")} />
            <span className="qn-text" style={{ fontSize: 12 }}>
              {loading ? t("reference:loading_model") : t("reference:reading")}
            </span>
            <Button variant="text" onClick={stop}>
              {t("reference:stop")}
            </Button>
          </>
        )}
        <Tooltip title={open ? t("reference:hide") : t("reference:show")}>
          <IconButton
            size="small"
            icon="keyboard_arrow_down"
            label={open ? t("reference:hide") : t("reference:show")}
            aria-expanded={open}
            onClick={() => setOpen((o) => !o)}
            style={{ transform: open ? "rotate(180deg)" : undefined }}
          />
        </Tooltip>
      </div>
      {open && (
        <dl
          style={{ display: "grid", gridTemplateColumns: "max-content 1fr", gap: "2px 12px", margin: "4px 0 2px" }}
        >
          {FIELDS.map((f) => (
            <div key={f} style={{ display: "contents" }}>
              <dt className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
                {t(`reference:field_${f}`)}
              </dt>
              <dd
                className="qn-text"
                data-field={f}
                style={{ margin: 0, fontSize: 13, overflowWrap: "anywhere", color: has(record, f) ? undefined : "var(--md-sys-color-on-surface-variant)" }}
              >
                {value(f)}
              </dd>
            </div>
          ))}
        </dl>
      )}
      <div role="status" aria-live="polite">
        {result && <Alert severity="success">{result}</Alert>}
      </div>
      {toCheck && !readOnly && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap", marginTop: 4 }}>
          <span className="qn-text" style={{ fontSize: 13, overflowWrap: "anywhere" }}>
            {t("reference:doi_to_check", { doi: toCheck })}
          </span>
          <Button variant="outlined" onClick={() => void confirmDoi(toCheck)}>
            {t("reference:use_doi")}
          </Button>
        </div>
      )}
      {error && <Alert severity="error">{error}</Alert>}
    </section>
  );
}
