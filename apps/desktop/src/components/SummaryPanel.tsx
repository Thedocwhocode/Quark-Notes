// The structured summary of a reference note, under its article record.
// "Resumir pelo PDF" has the assistant's model read the first pages of the
// note's PDF into the fields of an outline (PICOT for a trial, PECO for an
// observational study, and so on); Rust keeps only what the pages print,
// each field with the page and the words it came from, so the person can
// check it against the article. A field the pages do not show reads "não
// encontrado", never a guess.
//
// The person can correct any field. A new reading in the same outline
// leaves their corrections as they are; another outline starts over, so
// the panel asks before it throws corrections away.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Icon, IconButton, Progress, Select, TextField, Tooltip } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { nextJob } from "../lib/jobs";
import { isAppMessage, useT, type Vars } from "../i18n";
import type { Outline, SummaryMade, SummaryView } from "../lib/types";

const OUTLINES: Outline[] = ["picot", "peco", "pird", "spider", "pcc", "omrc"];
/** The longest text a field keeps (the core clips at the same length). */
export const MAX_FIELD_TEXT = 600;

type Choice = Outline | "auto";

/** The keys, by name, as one list in the window's language. */
function keyList(keys: string[], t: (k: string) => string, locale: string): string {
  const names = keys.map((k) => t(`summary:name_${k}`));
  try {
    return new Intl.ListFormat(locale, { type: "conjunction" }).format(names);
  } catch {
    return names.join(", ");
  }
}

/** What a reading did, in words. */
export function madeText(m: SummaryMade, t: (key: string, vars?: Vars) => string, locale: string): string {
  const found = m.summary.fields.filter((f) => f.text.trim() !== "").length;
  const parts = [t("summary:made", { found, total: m.summary.fields.length, outline: t(`summary:outline_${m.summary.outline}`) })];
  if (m.dropped.length > 0) parts.push(t("summary:dropped", { fields: keyList(m.dropped, t, locale) }));
  if (m.kept_yours.length > 0) parts.push(t("summary:kept_yours", { fields: keyList(m.kept_yours, t, locale) }));
  return parts.join(" ");
}

export function SummaryPanel({
  noteId,
  version,
  readOnly,
  canRead,
  noModel,
  cloud,
  disabled,
  onRunning,
  onStudy,
}: {
  noteId: string;
  /** Bumped when the note changed, so the summary is read again. */
  version: number;
  readOnly?: boolean;
  /** The note has a PDF to read. */
  canRead: boolean;
  /** No model can answer now (or its state is not known yet). */
  noModel: boolean;
  /** The cloud is on: the pages go to the cloud's model. */
  cloud: boolean;
  /** Another job on the record holds the model. */
  disabled: boolean;
  /** A reading started or ended, so the record keeps its own jobs back. */
  onRunning: (running: boolean) => void;
  /** The reading put the kind of study on the record, which had none. */
  onStudy: () => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  const [summary, setSummary] = useState<SummaryView | null>(null);
  const [choice, setChoice] = useState<Choice>("auto");
  const [open, setOpen] = useState(false);
  const [running, setRunning] = useState(false);
  const [loading, setLoading] = useState(false);
  // The question before corrections are thrown away is on screen.
  const [confirming, setConfirming] = useState(false);
  // The field being corrected, and the text typed so far.
  const [editing, setEditing] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const mounted = useRef(true);
  const busy = useRef(false);
  const job = useRef(0);
  const stopped = useRef(false);
  // Each read is numbered, so one that ends late never replaces the
  // summary a newer one, or a reading or a correction, brought.
  const reads = useRef(0);
  // A reading or a correction is kept whatever was read meanwhile (a sync
  // of this note reads it again), as long as the note is still this one.
  const shown = useRef(noteId);
  shown.current = noteId;
  const report = useRef(onRunning);
  report.current = onRunning;
  const studied = useRef(onStudy);
  studied.current = onStudy;

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      // Nobody could press "Parar" once the note is closed.
      if (busy.current) void api.askCancel(job.current).catch(() => undefined);
    };
  }, [api]);

  useEffect(() => {
    const read = ++reads.current;
    api.summaryGet(noteId).then(
      (s) => {
        if (!mounted.current || read !== reads.current) return;
        setSummary(s);
        // A new reading follows the outline already there, so corrections stay.
        setChoice(s ? s.outline : "auto");
      },
      () => {
        if (mounted.current && read === reads.current) setSummary(null);
      },
    );
  }, [api, noteId, version]);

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

  if (!summary && (!canRead || readOnly)) return null;

  const corrected = summary ? summary.fields.filter((f) => f.by_person).map((f) => f.key) : [];
  // Another outline starts over: the person's corrections would be lost.
  const discards = !!summary && choice !== "auto" && choice !== summary.outline && corrected.length > 0;
  const canMake = canRead && !readOnly && !running && !disabled && !editing;
  const found = summary ? summary.fields.filter((f) => f.text.trim() !== "").length : 0;

  const make = async () => {
    setConfirming(false);
    busy.current = true;
    stopped.current = false;
    job.current = nextJob();
    setRunning(true);
    report.current(true);
    setResult(null);
    setError(null);
    const of = noteId;
    try {
      const out = await api.summaryMake(of, choice === "auto" ? null : choice, job.current);
      // The record changed either way, even with the panel closed by now.
      if (out.study) studied.current();
      if (!mounted.current || stopped.current || shown.current !== of) return;
      // A read still on its way would bring the summary from before.
      reads.current++;
      setSummary(out.summary);
      setChoice(out.summary.outline);
      setOpen(true);
      setResult(madeText(out, t, locale));
    } catch (e) {
      const cancelled = isAppMessage(e) && e.code === "question_cancelled";
      if (mounted.current && !cancelled && !stopped.current && shown.current === of) setError(errorText(e));
    } finally {
      busy.current = false;
      report.current(false);
      if (mounted.current) {
        setRunning(false);
        setLoading(false);
      }
    }
  };

  const start = () => {
    if (discards) setConfirming(true);
    else void make();
  };

  const stop = () => {
    stopped.current = true;
    void api.askCancel(job.current).catch(() => undefined);
  };

  const edit = (key: string, text: string) => {
    setEditing(key);
    setDraft(text);
    setResult(null);
    setError(null);
  };

  const save = async () => {
    if (!editing) return;
    setSaving(true);
    setError(null);
    const of = noteId;
    try {
      const out = await api.summaryCorrect(of, editing, draft);
      if (!mounted.current || shown.current !== of) return;
      reads.current++;
      setSummary(out);
      setEditing(null);
    } catch (e) {
      if (mounted.current && shown.current === of) setError(errorText(e));
    } finally {
      if (mounted.current) setSaving(false);
    }
  };

  const options = [
    ...(summary ? [] : [{ value: "auto" as Choice, label: t("summary:outline_auto") }]),
    ...OUTLINES.map((o) => ({ value: o as Choice, label: t(`summary:outline_${o}`) })),
  ];
  const hint = cloud ? t("summary:make_hint_cloud") : t("summary:make_hint");

  return (
    <section aria-label={t("summary:title")} style={{ marginTop: 2 }}>
      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
        <Icon name="checklist" size={18} />
        <span className="qn-text" style={{ fontWeight: 500 }}>
          {t("summary:title")}
        </span>
        {summary && (
          <span className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
            {t("summary:count", { found, total: summary.fields.length, outline: t(`summary:outline_${summary.outline}`) })}
          </span>
        )}
        <span style={{ flex: 1 }} />
        {canRead && !readOnly && !running && (
          <>
            <Select<Choice>
              dense
              aria-label={t("summary:outline")}
              value={choice}
              options={options}
              disabled={!canMake}
              onChange={(c) => {
                setConfirming(false);
                setChoice(c);
              }}
            />
            <Tooltip title={noModel ? t("tools:no_model") : hint}>
              <Button variant="text" icon="checklist" disabled={!canMake || noModel || confirming} onClick={start}>
                {t("summary:make")}
              </Button>
            </Tooltip>
          </>
        )}
        {running && (
          <>
            <Progress kind="circular" size={18} aria-label={t("summary:reading")} />
            <span className="qn-text" style={{ fontSize: 12 }}>
              {loading ? t("reference:loading_model") : t("summary:reading")}
            </span>
            <Button variant="text" onClick={stop}>
              {t("reference:stop")}
            </Button>
          </>
        )}
        {summary && (
          <Tooltip title={open ? t("summary:hide") : t("summary:show")}>
            <IconButton
              size="small"
              icon="keyboard_arrow_down"
              label={open ? t("summary:hide") : t("summary:show")}
              aria-expanded={open}
              onClick={() => setOpen((o) => !o)}
              style={{ transform: open ? "rotate(180deg)" : undefined }}
            />
          </Tooltip>
        )}
      </div>
      {confirming && discards && summary && (
        <div role="group" aria-label={t("summary:make")} style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 4 }}>
          <span className="qn-text" style={{ fontSize: 13 }}>
            {t("summary:discard_ask", {
              outline: t(`summary:outline_${choice}`),
              fields: keyList(corrected, t, locale),
            })}
          </span>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <Button variant="outlined" tone="error" disabled={!canMake} onClick={() => void make()}>
              {t("summary:discard_yes")}
            </Button>
            <Button variant="text" onClick={() => setConfirming(false)}>
              {t("summary:discard_no")}
            </Button>
          </div>
        </div>
      )}
      {open && summary && (
        <dl style={{ display: "grid", gridTemplateColumns: "max-content 1fr", gap: "4px 12px", margin: "4px 0 2px" }}>
          {summary.fields.map((f) => (
            <div key={f.key} style={{ display: "contents" }}>
              <dt className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
                {t(`summary:field_${f.key}`)}
              </dt>
              <dd className="qn-text" data-key={f.key} style={{ margin: 0, fontSize: 13, overflowWrap: "anywhere", whiteSpace: "pre-line" }}>
                {editing === f.key ? (
                  <form
                    onSubmit={(e) => {
                      e.preventDefault();
                      void save();
                    }}
                    style={{ display: "flex", flexDirection: "column", gap: 4 }}
                  >
                    <TextField
                      label={t(`summary:field_${f.key}`)}
                      helperText={t("summary:edit_hint")}
                      multiline
                      rows={3}
                      autoFocus
                      value={draft}
                      onValue={setDraft}
                      maxLength={MAX_FIELD_TEXT}
                      disabled={saving}
                    />
                    <div style={{ display: "flex", gap: 8 }}>
                      <Button type="submit" variant="outlined" disabled={saving}>
                        {t("summary:edit_save")}
                      </Button>
                      <Button variant="text" disabled={saving} onClick={() => setEditing(null)}>
                        {t("summary:edit_cancel")}
                      </Button>
                    </div>
                  </form>
                ) : (
                  <div style={{ display: "flex", alignItems: "flex-start", gap: 6 }}>
                    <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 2 }}>
                      <span style={{ color: f.text.trim() ? undefined : "var(--md-sys-color-on-surface-variant)" }}>
                        {f.text.trim() ? f.text : t("summary:not_found")}
                        {f.by_person && (
                          <span style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
                            {" "}
                            {t("summary:by_person")}
                          </span>
                        )}
                      </span>
                      {f.page !== null && f.quote && (
                        <span style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
                          {t("summary:source", { page: f.page, quote: f.quote })}
                        </span>
                      )}
                    </div>
                    {!readOnly && (
                      <Tooltip title={t("summary:edit")}>
                        <IconButton
                          size="small"
                          icon="edit"
                          label={t("summary:edit_field", { field: t(`summary:name_${f.key}`) })}
                          disabled={running || !!editing}
                          onClick={() => edit(f.key, f.text)}
                        />
                      </Tooltip>
                    )}
                  </div>
                )}
              </dd>
            </div>
          ))}
        </dl>
      )}
      <div role="status" aria-live="polite">
        {result && <Alert severity="success">{result}</Alert>}
      </div>
      {error && <Alert severity="error">{error}</Alert>}
    </section>
  );
}
