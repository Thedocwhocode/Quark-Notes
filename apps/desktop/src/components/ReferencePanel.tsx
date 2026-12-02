// The article record of a reference note, in a row above its text: how
// many of its fields are filled, the fields themselves on demand, and
// "Preencher pelo PDF", where the assistant's model reads the first two
// pages of the note's PDF and fills the empty fields with what those pages
// print. Rust checks every value against the pages and never changes a
// field the record already has; the window only shows what happened.
//
// With a DOI on the record, "Buscar na internet" looks it up in Crossref
// or OpenAlex. That sends the DOI out, and the DOI says what the person is
// reading, so the panel asks first, every time, naming the DOI and letting
// them pick the service; nothing else of the note is sent.
//
// With the person's own GROBID server set, "Ler com o GROBID" sends it a
// copy of the PDF's first two pages, stripped of notes and metadata, and
// fills the empty fields with what Rust finds the pages print. A server on
// this computer is used straight away; one on another machine is named in
// a question first, every time.
//
// Under the record, the note's structured summary (SummaryPanel). The
// record and the summary share the model, one job at a time.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Icon, IconButton, Progress, Tooltip } from "../ui";
import { GrobidPanel } from "./GrobidPanel";
import { SummaryPanel } from "./SummaryPanel";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { canAsk, nextJob } from "../lib/jobs";
import { isAppMessage, useT, type Vars } from "../i18n";
import type {
  AskStatus,
  GrobidView,
  LookupService,
  ReferenceField,
  ReferenceFilled,
  ReferenceView,
  StudyType,
} from "../lib/types";

const FIELDS: ReferenceField[] = ["title", "authors", "journal", "year", "doi", "study"];
/** What only a registry fills: shown once there, not counted in the summary. */
const EXTRAS: ReferenceField[] = ["volume", "issue", "pages", "publisher"];
/** What a lookup can bring (a registry knows no kind of study). */
const LOOKED_UP: ReferenceField[] = ["title", "authors", "journal", "year", ...EXTRAS];
/** Each service's own name, the same in every language. */
const SERVICE_NAME: Record<LookupService, string> = { crossref: "Crossref", openalex: "OpenAlex" };
/** What GROBID reads from an article's first pages (it knows no kind of study). */
const HEADER: ReferenceField[] = ["title", "authors", "journal", "year", "doi"];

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
    case "volume":
    case "issue":
    case "pages":
    case "publisher":
      return r[f] !== "";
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

/** What a GROBID reading did, in words. */
export function grobidText(
  r: ReferenceFilled,
  t: (key: string, vars?: Vars) => string,
  locale: string,
): string {
  const parts: string[] = [];
  if (r.set.length > 0) parts.push(t("reference:grobid_filled", { fields: fieldList(r.set, t, locale) }));
  if (r.dropped.length > 0) parts.push(t("reference:dropped", { fields: fieldList(r.dropped, t, locale) }));
  return parts.length > 0 ? parts.join(" ") : t("reference:grobid_nothing_new");
}

/** What a lookup did, in words. */
export function lookedUpText(
  r: ReferenceFilled,
  service: LookupService,
  t: (key: string, vars?: Vars) => string,
  locale: string,
): string {
  const name = SERVICE_NAME[service];
  return r.set.length > 0
    ? t("reference:looked_up", { service: name, fields: fieldList(r.set, t, locale) })
    : t("reference:lookup_nothing_new", { service: name });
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
  // The question before a lookup is on screen.
  const [asking, setAsking] = useState(false);
  // The service a lookup is waiting on.
  const [looking, setLooking] = useState<LookupService | null>(null);
  // The GROBID server set on this device, if any.
  const [grobid, setGrobid] = useState<GrobidView | null>(null);
  // The question before the pages go to a server on another machine.
  const [grobidAsking, setGrobidAsking] = useState(false);
  // A GROBID reading is under way.
  const [grobidReading, setGrobidReading] = useState(false);
  // The summary under the record is being read from the PDF.
  const [summarizing, setSummarizing] = useState(false);
  // Bumped when the summary's reading put the kind of study on the record.
  const [refreshed, setRefreshed] = useState(0);
  const mounted = useRef(true);
  const busy = useRef(false);
  const job = useRef(0);
  // Set by "Parar": what comes back after it is dropped.
  const stopped = useRef(false);
  // Each read, filling, DOI confirmation and lookup is numbered, so one that ends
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
  }, [api, noteId, version, refreshed]);

  useEffect(() => {
    let alive = true;
    api.grobidGet().then(
      (s) => alive && setGrobid(s),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api]);

  const canFill = !!record && hasPdf && !readOnly && !FIELDS.every((f) => has(record, f));
  const canSummarize = !!record && hasPdf && !readOnly;
  const needsModel = canFill || canSummarize;

  useEffect(() => {
    if (!needsModel) return;
    let alive = true;
    api.askStatus().then(
      (s) => alive && setStatus(s),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api, needsModel, models]);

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
  const canLookup = !readOnly && has(record, "doi") && LOOKED_UP.some((f) => !has(record, f));
  const filled = FIELDS.filter((f) => has(record, f)).length;
  const canGrobid = !!grobid && hasPdf && !readOnly && !HEADER.every((f) => has(record, f));
  // One job on the record at a time.
  const idle = !running && !looking && !grobidReading && !summarizing;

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
      // The record changed either way, even with the panel closed by now:
      // the list and the editor read it again.
      if (out.set.length > 0) onChanged(noteId);
      if (!mounted.current || stopped.current) return;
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
      const added = out.set.includes("doi");
      if (added) onChanged(noteId);
      if (!mounted.current) return;
      if (read !== reads.current) return;
      setRecord(out.reference);
      setResult(
        added ? t("reference:doi_added", { doi: out.reference.doi }) : t("reference:doi_kept", { doi: out.reference.doi }),
      );
    } catch (e) {
      if (mounted.current && read === reads.current) setError(errorText(e));
    }
  };

  const lookup = async (service: LookupService) => {
    setAsking(false);
    setLooking(service);
    setResult(null);
    setError(null);
    const read = ++reads.current;
    try {
      // The DOI the question showed: Rust sends nothing if the record's is another by now.
      const out = await api.referenceLookup(noteId, service, record.doi);
      if (out.set.length > 0) onChanged(noteId);
      if (!mounted.current) return;
      if (read !== reads.current) return;
      setRecord(out.reference);
      setResult(lookedUpText(out, service, t, locale));
    } catch (e) {
      if (mounted.current && read === reads.current) setError(errorText(e));
    } finally {
      if (mounted.current) setLooking(null);
    }
  };

  const readGrobid = async (server: GrobidView) => {
    setGrobidAsking(false);
    setGrobidReading(true);
    setResult(null);
    setError(null);
    setToCheck(null);
    const read = ++reads.current;
    try {
      // For another machine, the host the question named: Rust sends nothing
      // if the server set by now is another.
      const out = await api.referenceGrobid(noteId, server.local ? null : server.host);
      if (out.set.length > 0) onChanged(noteId);
      if (!mounted.current) return;
      if (read !== reads.current) return;
      setRecord(out.reference);
      setResult(grobidText(out, t, locale));
      setToCheck(out.doi_to_check);
    } catch (e) {
      if (mounted.current && read === reads.current) setError(errorText(e));
    } finally {
      if (mounted.current) setGrobidReading(false);
    }
  };

  const startGrobid = () => {
    if (!grobid) return;
    if (grobid.local) void readGrobid(grobid);
    else setGrobidAsking(true);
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
      case "volume":
      case "issue":
      case "pages":
      case "publisher":
        return record[f];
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
        {canGrobid && idle && !grobidAsking && (
          <Tooltip
            title={
              grobid.local
                ? t("reference:grobid_hint_local")
                : t("reference:grobid_hint_remote", { host: grobid.host })
            }
          >
            <Button variant="text" icon="picture_as_pdf" onClick={startGrobid}>
              {t("reference:grobid")}
            </Button>
          </Tooltip>
        )}
        {grobidReading && (
          <>
            <Progress kind="circular" size={18} aria-label={t("reference:grobid_reading")} />
            <span className="qn-text" style={{ fontSize: 12 }}>
              {t("reference:grobid_reading")}
            </span>
          </>
        )}
        {canLookup && idle && !asking && (
          <Tooltip title={t("reference:lookup_hint")}>
            <Button variant="text" icon="manage_search" onClick={() => setAsking(true)}>
              {t("reference:lookup")}
            </Button>
          </Tooltip>
        )}
        {looking && (
          <>
            <Progress kind="circular" size={18} aria-label={t("reference:looking", { service: SERVICE_NAME[looking] })} />
            <span className="qn-text" style={{ fontSize: 12 }}>
              {t("reference:looking", { service: SERVICE_NAME[looking] })}
            </span>
          </>
        )}
        {canFill && idle && (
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
          {[...FIELDS, ...EXTRAS.filter((f) => has(record, f))].map((f) => (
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
      {open && !readOnly && (
        <GrobidPanel
          server={grobid}
          onChanged={(s) => {
            // A question about the old server would answer for a new one.
            setGrobidAsking(false);
            setGrobid(s);
          }}
          disabled={!idle}
        />
      )}
      {grobidAsking && grobid && !grobid.local && canGrobid && idle && (
        <div
          role="group"
          aria-label={t("reference:grobid")}
          style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 4 }}
        >
          <span className="qn-text" style={{ fontSize: 13, overflowWrap: "anywhere" }}>
            {t("reference:grobid_ask", { host: grobid.host })}
          </span>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <Button variant="outlined" onClick={() => void readGrobid(grobid)}>
              {t("reference:grobid_send", { host: grobid.host })}
            </Button>
            <Button variant="text" onClick={() => setGrobidAsking(false)}>
              {t("reference:grobid_cancel")}
            </Button>
          </div>
        </div>
      )}
      {asking && canLookup && idle && (
        <div
          role="group"
          aria-label={t("reference:lookup")}
          style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 4 }}
        >
          <span className="qn-text" style={{ fontSize: 13, overflowWrap: "anywhere" }}>
            {t("reference:lookup_ask", { doi: record.doi })}
          </span>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            {(["crossref", "openalex"] as const).map((s) => (
              <Button key={s} variant="outlined" onClick={() => void lookup(s)}>
                {t("reference:lookup_in", { service: SERVICE_NAME[s] })}
              </Button>
            ))}
            <Button variant="text" onClick={() => setAsking(false)}>
              {t("reference:lookup_cancel")}
            </Button>
          </div>
        </div>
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
      <SummaryPanel
        noteId={noteId}
        version={version}
        readOnly={readOnly}
        canRead={hasPdf}
        noModel={!status || noModel}
        cloud={!!status?.cloud}
        disabled={!idle && !summarizing}
        onRunning={setSummarizing}
        onStudy={() => {
          onChanged(noteId);
          setRefreshed((n) => n + 1);
        }}
      />
    </section>
  );
}
