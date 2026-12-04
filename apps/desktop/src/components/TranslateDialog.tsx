// "Traduzir nota": the open note in another language, written by the same
// model on this computer that answers "Pergunte às notas". The result is a
// new note beside the original, which names it on its last line; the
// original is never touched. Formulas, code, function calls and link
// addresses are kept out of the model's reach, so they come back as they
// were.
import { useState } from "react";
import { Alert, Button, Dialog, Select } from "../ui";
import { useApi } from "../lib/context";
import { useModelDialog } from "../lib/modelJob";
import { JobProgress } from "./JobProgress";
import { LOCALES, LOCALE_NAMES, useT, type I18n, type Locale } from "../i18n";
import type { NoteSummary } from "../lib/types";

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

/** "Traduzir nota": translates `note` with the local model into a new note beside it;
 * the original is never touched. */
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
  const [progress, setProgress] = useState<[number, number] | null>(null);
  // A translation belongs to the opening it started in: what an older one
  // reports after the dialog closed and opened again is not shown. Leaving
  // the screen stops it: nobody could see it or press "Parar" any more.
  // The language is reset when the dialog opens, not when the app's
  // language changes.
  const { status, noModel, running, loading, setLoading, error, stop, run } = useModelDialog(api, open, {
    opened: () => {
      setProgress(null);
      setTarget(defaultTarget(locale));
    },
    other: (e) => {
      if (e.tipo === "traduzindo") {
        setLoading(false);
        setProgress([e.feito, e.total]);
      }
    },
  });

  const start = async () => {
    if (!note) return;
    setProgress(null);
    // Whatever comes back for this opening is shown, even after "Parar".
    await run(
      (tag) => api.noteTranslate(note.id, target, tag),
      (out) => onDone(out.note_id, out.kept),
      { keepAfterStop: true },
    );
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
        <JobProgress
          label={t("translate:progress_label")}
          value={loading ? undefined : share}
          text={
            loading || !progress
              ? t("translate:loading")
              : t("translate:progress", {
                  done: Math.min(progress[0] + 1, progress[1]),
                  total: progress[1],
                })
          }
        />
      )}
      {error && (
        <Alert severity="error" style={{ marginTop: 16 }}>
          {error}
        </Alert>
      )}
    </Dialog>
  );
}
