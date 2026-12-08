// "Assistente": the text tools of the model on this computer, for the open
// note. It sums the note up, lists the tasks it asks for, or writes a
// passage the person asks for. The draft is shown first and changes
// nothing until the person picks where it goes: into the note, as one
// edit of the editor's own that Ctrl+Z takes back, or into a new note
// beside this one, which names it on its last line. A task list can also
// become real tasks, linked to the note (phase 13, deliverable 5).
import { useState } from "react";
import { Alert, Button, Dialog, Segmented, TextField } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useModelDialog } from "../lib/modelJob";
import { JobProgress } from "./JobProgress";
import { useT } from "../i18n";
import type { NoteSummary, TextTool } from "../lib/types";

/** The longest request for a passage, as the core counts it (characters). */
export const REQUEST_CHARS = 400;

/** "Assistente": the local model's text tools for note `noteId`. The draft changes nothing
 * until the person puts it in the note or keeps it as a new note. */
export function ToolsDialog({
  noteId,
  canInsert,
  onClose,
  onInsert,
  onNoteMade,
  onTasks,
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
  /** Turns a task-list draft into real tasks linked to the note; no button without it.
   * It rejects when nothing was made, and the draft then stays for another try. */
  onTasks?: (text: string) => Promise<void>;
}) {
  const api = useApi();
  const { t, locale } = useT();
  const open = !!noteId;
  const [tool, setTool] = useState<TextTool>("summary");
  const [request, setRequest] = useState("");
  const [saving, setSaving] = useState(false);
  const [draft, setDraft] = useState<{ text: string; cut: boolean; tool: TextTool } | null>(null);
  // A draft belongs to the opening it started in; leaving the screen while
  // one is written stops it, since nobody could press "Parar" any more.
  const { status, noModel, running, loading, error, setError, opening, mounted, stop, run } = useModelDialog(
    api,
    open,
    { opened: () => setDraft(null) },
  );
  const requestText = request.trim();
  const requestTooLong = [...requestText].length > REQUEST_CHARS;
  const needsRequest = tool === "passage";
  const canWrite = !!status && !noModel && (!needsRequest || (requestText !== "" && !requestTooLong));

  const write = async () => {
    if (!noteId) return;
    setDraft(null);
    await run(
      (tag) => api.noteTool(noteId, tool, needsRequest ? requestText : null, tag),
      (out) => setDraft({ text: out.text, cut: out.cut, tool }),
    );
  };

  // Runs one step that takes the draft somewhere, with the buttons locked while it
  // runs and its error shown here. `still()` says whether the dialog is still the
  // opening the step started in (closed or reopened since: its answer is dropped).
  const keep = async (step: (still: () => boolean) => Promise<void>) => {
    const mine = opening.current;
    const still = () => mounted.current && mine === opening.current;
    setSaving(true);
    setError(null);
    try {
      await step(still);
    } catch (e) {
      if (still()) setError(errorText(e));
    } finally {
      if (mounted.current) setSaving(false);
    }
  };

  const save = () => {
    if (!noteId || !draft) return;
    void keep(async (still) => {
      const made = await api.noteToolSave(noteId, draft.tool, draft.text, locale);
      if (still()) onNoteMade(made);
    });
  };

  // The draft stays if no task could be made, so the person can try again.
  const makeTasks = () => {
    if (!onTasks || !draft) return;
    void keep(() => onTasks(draft.text));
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
            <Button variant="outlined" disabled={saving} onClick={save}>
              {t("tools:new_note")}
            </Button>
            {onTasks && draft.tool === "tasks" && (
              <Button variant="outlined" disabled={saving} onClick={makeTasks}>
                {t("tools:make_tasks")}
              </Button>
            )}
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
            <JobProgress label={t("tools:progress_label")} text={loading ? t("tools:loading") : t("tools:writing")} />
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
