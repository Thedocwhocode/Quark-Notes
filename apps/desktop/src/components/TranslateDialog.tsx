// "Traduzir nota": the open note in another language, written by the same
// model on this computer that answers "Pergunte às notas". The result is a
// new note beside the original, which names it on its last line; the
// original is never touched. Formulas, code, function calls and link
// addresses are kept out of the model's reach, so they come back as they
// were.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, Progress, Select } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { LOCALES, LOCALE_NAMES, isAppMessage, useT, type I18n, type Locale } from "../i18n";
import type { AskStatus, NoteSummary } from "../lib/types";

// The tag of the last translation started here. A stop names the
// translation it is for, so one that arrives after that translation ended
// cannot stop a question that took the model meanwhile.
let lastJob = 0;

/** The language a note is most likely wanted in: not the one the app is in. */
export function defaultTarget(locale: Locale): Locale {
  return locale === "en" ? "pt-BR" : "en";
}

/**
 * What to say when the translation is done. The new note is said to be
 * open only when it was: if another note or place was picked meanwhile,
 * the new note is in the list and that pick stays.
 */
export function doneNotice(t: I18n["t"], kept: number, opened: boolean): string {
  if (opened) {
    return kept > 0 ? t("translate:done_kept", { count: kept }) : t("translate:done");
  }
  return kept > 0 ? t("translate:saved_kept", { count: kept }) : t("translate:saved");
}

export function TranslateDialog({
  note,
  onClose,
  onDone,
}: {
  /** The note to translate; the dialog is open while it is set. */
  note: NoteSummary | null;
  onClose: () => void;
  /** The new note, and how many lines stayed in their own language. */
  onDone: (noteId: string, kept: number) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  const open = !!note;
  const [target, setTarget] = useState<Locale>(() => defaultTarget(locale));
  const [status, setStatus] = useState<AskStatus | null>(null);
  const [running, setRunning] = useState(false);
  const [loading, setLoading] = useState(false);
  const [progress, setProgress] = useState<[number, number] | null>(null);
  const [error, setError] = useState<string | null>(null);
  // A translation belongs to the opening it started in: what an older one
  // reports after the dialog closed and opened again is not shown.
  const opening = useRef(0);
  // Whether the dialog is still on screen, and whether a translation it
  // started is still running. Leaving the screen stops the translation:
  // nobody could see it or press "Parar" any more.
  const mounted = useRef(true);
  const busy = useRef(false);
  // The tag of the translation this dialog has running.
  const job = useRef(0);
  const stop = () => void api.askCancel(job.current).catch(() => undefined);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      if (busy.current) void api.askCancel(job.current).catch(() => undefined);
    };
  }, [api]);

  useEffect(() => {
    if (!open) return;
    opening.current += 1;
    setError(null);
    setProgress(null);
    setLoading(false);
    setTarget(defaultTarget(locale));
    let alive = true;
    api.askStatus().then(
      (s) => alive && setStatus(s),
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
    // The language picked is reset only when the dialog opens, not when
    // the app's language changes while it is up.
  }, [api, open]);

  useEffect(() => {
    if (!open) return;
    let off: (() => void) | undefined;
    let alive = true;
    void api
      .onAsk((e) => {
        if (e.tipo === "carregando") setLoading(true);
        else if (e.tipo === "pronto") setLoading(false);
        else if (e.tipo === "traduzindo") {
          setLoading(false);
          setProgress([e.feito, e.total]);
        }
      })
      .then((f) => {
        if (alive) off = f;
        else f();
      });
    return () => {
      alive = false;
      off?.();
    };
  }, [api, open]);

  const noModel = !!status && (!status.chosen || !status.server_found || !status.cpu_ok);

  const start = async () => {
    if (!note) return;
    const mine = opening.current;
    const current = () => mounted.current && mine === opening.current;
    busy.current = true;
    job.current = ++lastJob;
    setRunning(true);
    setError(null);
    setProgress(null);
    try {
      const out = await api.noteTranslate(note.id, target, job.current);
      if (current()) onDone(out.note_id, out.kept);
    } catch (e) {
      // Stopped on purpose: nothing to report.
      const stopped = isAppMessage(e) && e.code === "question_cancelled";
      if (current() && !stopped) setError(errorText(e));
    } finally {
      busy.current = false;
      if (mounted.current) {
        setRunning(false);
        setLoading(false);
      }
    }
  };

  const share = progress && progress[1] > 0 ? progress[0] / progress[1] : undefined;

  return (
    <Dialog
      open={open}
      // A running translation keeps the dialog up; "Parar" ends it first.
      onClose={running ? undefined : onClose}
      title={t("translate:title", { title: note?.title || t("translate:untitled") })}
      actions={
        running ? (
          <Button variant="outlined" onClick={stop}>
            {t("translate:stop")}
          </Button>
        ) : (
          <>
            <Button onClick={onClose}>{t("translate:close")}</Button>
            <Button variant="filled" disabled={noModel || !status} onClick={() => void start()}>
              {t("translate:submit")}
            </Button>
          </>
        )
      }
    >
      <p className="qn-text qn-muted" style={{ marginBottom: 16 }}>
        {t("translate:intro")}
      </p>
      {noModel && (
        <Alert severity="info" style={{ marginBottom: 16 }}>
          {t("translate:no_model")}
        </Alert>
      )}
      <Select<Locale>
        label={t("translate:target")}
        value={target}
        disabled={running}
        onChange={setTarget}
        options={LOCALES.map((l) => ({ value: l, label: LOCALE_NAMES[l] }))}
        style={{ width: "100%" }}
      />
      {running && (
        <div style={{ marginTop: 16 }} role="status">
          <Progress value={loading ? undefined : share} aria-label={t("translate:progress_label")} />
          <p className="qn-text qn-muted" style={{ fontSize: 13, marginTop: 8 }}>
            {loading || !progress
              ? t("translate:loading")
              : t("translate:progress", {
                  done: Math.min(progress[0] + 1, progress[1]),
                  total: progress[1],
                })}
          </p>
        </div>
      )}
      {error && (
        <Alert severity="error" style={{ marginTop: 16 }}>
          {error}
        </Alert>
      )}
    </Dialog>
  );
}
