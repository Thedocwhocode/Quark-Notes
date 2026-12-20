// The extraction matrix filled by the model (phase 16, deliverable 2b):
// "Preencher pelo modelo" hands the matrix's articles to the assistant's
// model one at a time. For each, Rust reads the first pages of the
// article's PDF and asks only the variables whose cell is still empty;
// an answer is kept only when its excerpt is printed on the page it cites
// (crates/qn-ask/src/extract.rs), and it goes under what the person
// wrote, never over it. What the page did not back up stays empty.
//
// One article at a time, so "Parar" stops the one being read and the
// rest are never sent, and each article's answers show as soon as they
// are kept.
//
// Analogy: a research assistant who works through the pile of articles
// one by one, clipping the photocopied line to each answer; the
// supervisor can stop them between two articles, and every slip already
// filed stays filed.
import { useEffect, useRef, useState } from "react";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { canAsk } from "../lib/jobs";
import { isCancelled, useAskEvents, useModelJob } from "../lib/modelJob";
import { useT } from "../i18n";
import type { AskStatus, MatrixColumn, MatrixRow, NoteSummary } from "../lib/types";

/** Whether the model has anything to do in row `r`: its article can be
 * read and one of `columns` has no cell in it yet. */
export function fillable(r: MatrixRow, columns: MatrixColumn[]): boolean {
  return !r.article.missing && columns.some((c) => !(c.id in r.cells));
}

/** What a fill did, in lines for the notice: how many empty cells got an
 * answer, and per article what the page did not back up, what the pages
 * do not mention, what the model could not answer in a form that can be
 * checked, and what went wrong. */
interface FillReport {
  kind: "success" | "warning" | "error";
  lines: string[];
  /** A line names a sensitive article: hidden while the drawer is closed. */
  guarded: boolean;
  /** The article notes the lines name, so a mark set on one after the
   * fill hides the report too (the editor checks them as they stand). */
  notes: string[];
}

/** What `useMatrixFill` gives the editor. */
export interface MatrixFill {
  /** No model can answer now (also while its state is not known yet). */
  noModel: boolean;
  /** The cloud is on: the pages go to the cloud's model. */
  cloud: boolean;
  /** A fill runs (from the first click, while the person's edits are
   * stored too): no second one starts. */
  running: boolean;
  /** The title of the article being read, or null when nothing runs. */
  reading: string | null;
  /** The article being read is sensitive: its title is not shown while
   * the drawer is closed (phase 20, 8b2b). */
  readingGuarded: boolean;
  /** The article note being read, or null: a mark set on it while it is
   * read hides its title too. */
  readingNote: string | null;
  /** The model is being loaded into memory. */
  loading: boolean;
  report: FillReport | null;
  clearReport: () => void;
  /** Fills `rows` (those with something to fill), one after the other. */
  fill: (rows: MatrixRow[], columns: MatrixColumn[]) => Promise<void>;
  /** Stops the article being read; the rest are not sent. */
  stop: () => void;
}

/** The model's fill of matrix `noteId`: `flush` stores the person's edits
 * first (so Rust sees the cells they filled), `reload` reads the matrix
 * again after each article, `name` names a row's article. `models` goes up
 * when a model may have been chosen or removed, so whether one can answer
 * is read again. */
export function useMatrixFill({
  noteId,
  readOnly,
  models = 0,
  flush,
  reload,
  onSummary,
  name,
}: {
  noteId: string;
  readOnly: boolean;
  models?: number;
  flush: () => Promise<boolean>;
  reload: () => Promise<boolean>;
  onSummary: (n: NoteSummary) => void;
  name: (r: MatrixRow) => string;
}): MatrixFill {
  const api = useApi();
  const { t, fmt } = useT();
  const [status, setStatus] = useState<AskStatus | null>(null);
  const [reading, setReading] = useState<string | null>(null);
  const [readingGuarded, setReadingGuarded] = useState(false);
  const [readingNote, setReadingNote] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [report, setReport] = useState<FillReport | null>(null);
  const [running, setRunning] = useState(false);
  // Held at once on a click, before any await, so a second click (or the
  // row's button) cannot start a fill beside the first.
  const busy = useRef(false);
  const { mounted, stopped, stop, begin, end } = useModelJob(api);

  useEffect(() => {
    if (readOnly) return;
    let alive = true;
    api.askStatus().then(
      (s) => alive && setStatus(s),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api, readOnly, models]);

  useAskEvents(api, reading !== null, setLoading);

  const fill = async (rows: MatrixRow[], columns: MatrixColumn[]) => {
    const todo = rows.filter((r) => fillable(r, columns));
    if (todo.length === 0 || busy.current) return;
    busy.current = true;
    setRunning(true);
    // A "Parar" of an earlier fill does not stop this one.
    stopped.current = false;
    try {
      await run(todo, columns);
    } finally {
      busy.current = false;
      if (mounted.current) setRunning(false);
    }
  };

  /** The body of `fill`, for the rows `todo` that have something to fill. */
  const run = async (todo: MatrixRow[], columns: MatrixColumn[]) => {
    setReport(null);
    // The person's last edits go first, so the cells they filled are not
    // asked; a refused edit stops the fill, as it stops an export.
    if (!(await flush())) {
      setReport({ kind: "error", lines: [t("matrix:fill_refused")], guarded: false, notes: [] });
      return;
    }
    const names = (ids: string[]) => fmt.list(ids.map((id) => columns.find((c) => c.id === id)?.name || t("matrix:variable_untitled")));
    const lines: string[] = [];
    let asked = 0;
    let found = 0;
    let read = 0;
    let failed = false;
    // Some line names a sensitive article; the articles the lines name.
    let guarded = false;
    const named: string[] = [];
    for (const r of todo) {
      // "Parar" between two articles: the rest are not sent.
      if (stopped.current || !mounted.current) break;
      const title = name(r);
      setReading(title);
      setReadingGuarded(r.article.guarded);
      setReadingNote(r.note);
      const before = lines.length;
      const tag = begin();
      try {
        const out = await api.matrixFill(noteId, r.id, tag);
        onSummary(out.summary);
        read += 1;
        asked += out.asked;
        found += out.found.length;
        if (out.dropped.length > 0) lines.push(t("matrix:fill_dropped", { article: title, variables: names(out.dropped) }));
        if (out.absent.length > 0) lines.push(t("matrix:fill_absent", { article: title, variables: names(out.absent) }));
        if (out.failed.length > 0) lines.push(t("matrix:fill_failed", { article: title, variables: names(out.failed) }));
      } catch (e) {
        if (isCancelled(e) || stopped.current) break;
        failed = true;
        lines.push(t("matrix:fill_error", { article: title, error: errorText(e) }));
      } finally {
        end();
      }
      if (lines.length > before) {
        named.push(r.note);
        if (r.article.guarded) guarded = true;
      }
      // Each article's answers show as soon as they are kept.
      if (mounted.current) await reload();
    }
    if (!mounted.current) return;
    setReading(null);
    setReadingGuarded(false);
    setReadingNote(null);
    setLoading(false);
    if (read === 0 && lines.length === 0) return;
    const head = t("matrix:fill_done", { found, asked, count: read });
    const kind = failed && read === 0 ? "error" : lines.length > 0 ? "warning" : "success";
    setReport({ kind, lines: read > 0 ? [head, ...lines] : lines, guarded, notes: named });
  };

  return {
    noModel: !status || !canAsk(status),
    cloud: !!status?.cloud,
    running,
    reading,
    readingGuarded,
    readingNote,
    loading,
    report,
    clearReport: () => setReport(null),
    fill,
    stop,
  };
}
