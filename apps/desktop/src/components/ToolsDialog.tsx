// "Assistente": the text tools of the model on this computer, for the open
// note. It sums the note up, lists the tasks it asks for, or writes a
// passage the person asks for. The draft is shown first and changes
// nothing until the person picks where it goes: into the note, as one
// edit of the editor's own that Ctrl+Z takes back, or into a new note
// beside this one, which names it on its last line.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, Progress, Segmented, TextField } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { nextJob } from "../lib/jobs";
import { isAppMessage, useT } from "../i18n";
import type { AskStatus, NoteSummary, TextTool } from "../lib/types";

/** The longest request for a passage, as the core counts it (characters). */
export const REQUEST_CHARS = 400;

export function ToolsDialog({
  noteId,
  canInsert,
  onClose,
  onInsert,
  onNoteMade,
}: {
  /** The note the tools read; the dialog is open while it is set. */
  noteId: string | null;
  /** False for a note you may only read: the draft can then only become a new note. */
  canInsert: boolean;
  onClose: () => void;
  /** Puts the draft in the open note. */
  onInsert: (text: string) => void;
  /** A new note was made from the draft. */
  onNoteMade: (made: NoteSummary) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  const open = !!noteId;
  const [tool, setTool] = useState<TextTool>("summary");
  const [request, setRequest] = useState("");
  const [status, setStatus] = useState<AskStatus | null>(null);
  const [running, setRunning] = useState(false);
  const [saving, setSaving] = useState(false);
  const [loading, setLoading] = useState(false);
  const [draft, setDraft] = useState<{ text: string; cut: boolean; tool: TextTool } | null>(null);
  const [error, setError] = useState<string | null>(null);
  // A draft belongs to the opening it started in; leaving the screen while
  // one is written stops it, since nobody could press "Parar" any more.
  const opening = useRef(0);
  const mounted = useRef(true);
  const busy = useRef(false);
  const job = useRef(0);
  // Set by "Parar": what comes back after it is dropped.
  const stopped = useRef(false);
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
    setDraft(null);
    setLoading(false);
    let alive = true;
    api.askStatus().then(
      (s) => alive && setStatus(s),
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [api, open]);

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
  const requestText = request.trim();
  const requestTooLong = [...requestText].length > REQUEST_CHARS;
  const needsRequest = tool === "passage";
  const canWrite = !!status && !noModel && (!needsRequest || (requestText !== "" && !requestTooLong));

  const write = async () => {
    if (!noteId) return;
    const mine = opening.current;
    const current = () => mounted.current && mine === opening.current;
    busy.current = true;
    stopped.current = false;
    job.current = nextJob();
    setRunning(true);
    setError(null);
    setDraft(null);
    try {
      const out = await api.noteTool(noteId, tool, needsRequest ? requestText : null, job.current);
      if (current() && !stopped.current) setDraft({ text: out.text, cut: out.cut, tool });
    } catch (e) {
      const cancelled = isAppMessage(e) && e.code === "question_cancelled";
      if (current() && !cancelled) setError(errorText(e));
    } finally {
      busy.current = false;
      if (mounted.current) {
        setRunning(false);
        setLoading(false);
      }
    }
  };

  const save = async () => {
    if (!noteId || !draft) return;
    const mine = opening.current;
    setSaving(true);
    setError(null);
    try {
      const made = await api.noteToolSave(noteId, draft.tool, draft.text, locale);
      if (mounted.current && mine === opening.current) onNoteMade(made);
    } catch (e) {
      if (mounted.current && mine === opening.current) setError(errorText(e));
    } finally {
      if (mounted.current) setSaving(false);
    }
  };

  const options = (["summary", "tasks", "passage"] as const).map((v) => ({
    value: v,
    text: t(`tools:tool_${v}`),
    disabled: running,
  }));

  return (
    <Dialog
      open={open}
      // While a draft is written the dialog stays up; "Parar" ends it first.
      onClose={running || saving ? undefined : onClose}
      title={t("tools:title")}
      actions={
        running ? (
          <Button variant="outlined" onClick={stop}>
            {t("tools:stop")}
          </Button>
        ) : draft ? (
          <>
            <Button disabled={saving} onClick={() => setDraft(null)}>
              {t("tools:again")}
            </Button>
            <Button variant="outlined" disabled={saving} onClick={() => void save()}>
              {t("tools:new_note")}
            </Button>
            <Button variant="filled" disabled={saving || !canInsert} onClick={() => onInsert(draft.text)}>
              {t("tools:insert")}
            </Button>
          </>
        ) : (
          <>
            <Button onClick={onClose}>{t("tools:close")}</Button>
            <Button variant="filled" disabled={!canWrite} onClick={() => void write()}>
              {t("tools:write")}
            </Button>
          </>
        )
      }
    >
      {draft ? (
        <>
          <p className="qn-text qn-muted" style={{ marginBottom: 8 }}>
            {canInsert ? t("tools:draft_intro") : t("tools:draft_intro_read_only")}
          </p>
          <pre
            className="qn-text"
            aria-label={t("tools:draft_label")}
            style={{
              whiteSpace: "pre-wrap",
              maxHeight: 320,
              overflow: "auto",
              padding: 12,
              borderRadius: 8,
              background: "var(--md-sys-color-surface-container)",
              fontFamily: "inherit",
              margin: 0,
            }}
          >
            {draft.text}
          </pre>
          {draft.cut && (
            <Alert severity="info" style={{ marginTop: 12 }}>
              {t("tools:cut")}
            </Alert>
          )}
        </>
      ) : (
        <>
          <p className="qn-text qn-muted" style={{ marginBottom: 16 }}>
            {t("tools:intro")}
          </p>
          {noModel && (
            <Alert severity="info" style={{ marginBottom: 16 }}>
              {t("tools:no_model")}
            </Alert>
          )}
          <Segmented<TextTool>
            value={tool}
            onChange={setTool}
            options={options}
            aria-label={t("tools:tool_label")}
          />
          {needsRequest && (
            <TextField
              label={t("tools:request")}
              value={request}
              onValue={setRequest}
              disabled={running}
              multiline
              rows={3}
              error={requestTooLong}
              errorText={t("tools:request_too_long", { max: REQUEST_CHARS })}
              helperText={t("tools:request_hint")}
              style={{ width: "100%", marginTop: 16 }}
            />
          )}
          {running && (
            <div style={{ marginTop: 16 }} role="status">
              <Progress aria-label={t("tools:progress_label")} />
              <p className="qn-text qn-muted" style={{ fontSize: 13, marginTop: 8 }}>
                {loading ? t("tools:loading") : t("tools:writing")}
              </p>
            </div>
          )}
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
