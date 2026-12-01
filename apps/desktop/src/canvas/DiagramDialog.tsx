// "Diagrama": puts a flowchart on the board as ordinary shapes, arrows and
// text, which can then be moved and edited like anything drawn by hand.
// It comes either from a note, sketched by the model on this computer, or
// from Mermaid text pasted in. Either way the canvas's own reader checks
// it first, and the whole diagram lands as one step: Ctrl+Z takes it away.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, Progress, Segmented, Select, TextField } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { nextJob } from "../lib/jobs";
import { isAppMessage, useT, type I18n } from "../i18n";
import type { AskStatus, NoteSummary } from "../lib/types";

/** What the board made of the diagram. */
export type InsertResult = { ok: true; count: number } | { ok: false; code: string; line: number | null };

type Mode = "note" | "paste";

/** The reader's complaint, in the window's language, with its line if it has one. */
export function problemText(t: I18n["t"], code: string, line: number | null): string {
  const known = [
    "diagram_empty",
    "diagram_too_long",
    "diagram_not_flowchart",
    "diagram_syntax",
    "diagram_too_many_nodes",
    "diagram_too_many_edges",
    "diagram_label_too_long",
    "diagram_busy",
    "diagram_unclosed",
  ];
  const what = known.includes(code) ? t(`diagram:${code}`) : t("diagram:diagram_unknown");
  return line == null ? what : t("diagram:at_line", { line, what });
}

export function DiagramDialog({
  open,
  boardId,
  onClose,
  onInsert,
  onDone,
}: {
  open: boolean;
  /** The drawing itself, left out of the notes to pick from. */
  boardId: string;
  onClose: () => void;
  /** Puts the diagram on the board (or says why it cannot). */
  onInsert: (mermaid: string) => InsertResult;
  /** Called once a diagram is on the board; `cut` says the model read only the start of the note. */
  onDone: (count: number, cut: boolean) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const [mode, setMode] = useState<Mode>("note");
  const [notes, setNotes] = useState<NoteSummary[] | null>(null);
  const [picked, setPicked] = useState("");
  const [source, setSource] = useState("");
  const [status, setStatus] = useState<AskStatus | null>(null);
  const [running, setRunning] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // A sketch belongs to the opening it started in; leaving the screen
  // while one runs stops it, since nobody could press "Parar" any more.
  const opening = useRef(0);
  const mounted = useRef(true);
  const busy = useRef(false);
  // The tag of the sketch running here: a stop reaches that one only.
  const job = useRef(0);
  // Set by "Parar": whatever the sketch brings back after that is dropped,
  // even if it was already on its way, so nothing lands after a stop.
  const stopped = useRef(false);
  // The model's text, handed to the paste field when the board could not
  // take it, came from a note it read only the start of: the notice goes
  // with it while the field holds that text or a fix of it, and is dropped
  // once the field is emptied for something else.
  const cut = useRef(false);
  const stop = () => {
    stopped.current = true;
    void api.askCancel(job.current).catch(() => undefined);
  };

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
    setLoading(false);
    let alive = true;
    Promise.all([api.notes(null), api.askStatus()]).then(
      ([list, s]) => {
        if (!alive) return;
        const docs = list.filter((n) => n.kind === "doc" && n.id !== boardId);
        setNotes(docs);
        setPicked((p) => (docs.some((n) => n.id === p) ? p : (docs[0]?.id ?? "")));
        setStatus(s);
      },
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [api, open, boardId]);

  useEffect(() => {
    if (!open) return;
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
  }, [api, open]);

  const noModel = !!status && (!status.chosen || !status.server_found || !status.cpu_ok);

  const place = (mermaid: string, cut: boolean): boolean => {
    const r = onInsert(mermaid);
    if (r.ok) {
      onDone(r.count, cut);
      return true;
    }
    setError(problemText(t, r.code, r.line));
    return false;
  };

  const sketch = async () => {
    if (!picked) return;
    const mine = opening.current;
    const current = () => mounted.current && mine === opening.current;
    busy.current = true;
    stopped.current = false;
    job.current = nextJob();
    setRunning(true);
    setError(null);
    try {
      const out = await api.noteDiagram(picked, job.current);
      if (!current() || stopped.current) return;
      if (!place(out.mermaid, out.cut)) {
        // Shown as text, so it can be fixed by hand and tried again.
        cut.current = out.cut;
        setSource(out.mermaid);
        setMode("paste");
      }
    } catch (e) {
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

  const insert = () => {
    setError(null);
    if (place(source, cut.current)) cut.current = false;
  };

  return (
    <Dialog
      open={open}
      onClose={running ? undefined : onClose}
      title={t("diagram:title")}
      actions={
        running ? (
          <Button variant="outlined" onClick={stop}>
            {t("diagram:stop")}
          </Button>
        ) : (
          <>
            <Button onClick={onClose}>{t("diagram:close")}</Button>
            {mode === "note" ? (
              <Button variant="filled" disabled={noModel || !status || !picked} onClick={() => void sketch()}>
                {t("diagram:make")}
              </Button>
            ) : (
              <Button variant="filled" disabled={!source.trim()} onClick={insert}>
                {t("diagram:insert")}
              </Button>
            )}
          </>
        )
      }
    >
      <Segmented<Mode>
        aria-label={t("diagram:source")}
        value={mode}
        onChange={(m) => {
          if (running) return;
          setMode(m);
          setError(null);
        }}
        options={[
          { value: "note", text: t("diagram:from_note"), icon: "wand_stars", disabled: running },
          { value: "paste", text: t("diagram:from_mermaid"), icon: "code", disabled: running },
        ]}
        style={{ marginBottom: 16 }}
      />
      {mode === "note" ? (
        <>
          <p className="qn-text qn-muted" style={{ marginBottom: 16 }}>
            {t("diagram:note_intro")}
          </p>
          {noModel && (
            <Alert severity="info" style={{ marginBottom: 16 }}>
              {t("diagram:no_model")}
            </Alert>
          )}
          {notes && notes.length === 0 ? (
            <p className="qn-text qn-muted">{t("diagram:no_notes")}</p>
          ) : (
            <Select<string>
              label={t("diagram:note")}
              value={picked}
              disabled={running || !notes}
              onChange={setPicked}
              options={(notes ?? []).map((n) => ({ value: n.id, label: n.title || t("diagram:untitled") }))}
              style={{ width: "100%" }}
            />
          )}
          {running && (
            <div style={{ marginTop: 16 }} role="status">
              <Progress aria-label={t("diagram:progress_label")} />
              <p className="qn-text qn-muted" style={{ fontSize: 13, marginTop: 8 }}>
                {loading ? t("diagram:loading") : t("diagram:working")}
              </p>
            </div>
          )}
        </>
      ) : (
        <>
          <p className="qn-text qn-muted" style={{ marginBottom: 16 }}>
            {t("diagram:paste_intro")}
          </p>
          <TextField
            label={t("diagram:mermaid")}
            value={source}
            onValue={(v) => {
              if (!v.trim()) cut.current = false;
              setSource(v);
            }}
            multiline
            rows={8}
            mono
            spellCheck={false}
            placeholder={t("diagram:placeholder")}
            style={{ width: "100%" }}
          />
        </>
      )}
      {error && (
        <Alert severity="error" style={{ marginTop: 16 }}>
          {error}
        </Alert>
      )}
    </Dialog>
  );
}
