// A note's own tasks (phase 13, deliverable 5; docs/PLANEJADOR.md,
// section 11), in a row above its text: how many of the tasks linked to
// the note are done, the tasks themselves on demand (tick to complete, a
// line to add one more), and "Criar das caixas", which turns the note's
// open boxes ("- [ ] ...") into linked tasks in one click. Boxes the note
// already has as tasks are skipped, so a second click makes nothing new;
// the note's text is never changed.
//
// The tasks live in the vault's task list like any other, so they also
// show in the Tasks and Today tabs; `version` changes when sync or another
// part of the window changed that list.
import { useRef, useState, type FormEvent } from "react";
import { Alert, Button, Checkbox, Chip, Icon, IconButton, TextField } from "../ui";
import { useApi } from "../lib/context";
import { useDayLabel, useTaskList } from "../lib/taskList";
import { todayIso } from "../lib/tasks";
import { getLocale, useT, type I18n } from "../i18n";
import type { NoteTasksAdded } from "../lib/types";

/** The longest title the vault takes. */
const MAX_TITLE = 500;

/** What turning boxes into tasks did, in one sentence for the person. */
export function madeText(t: I18n["t"], made: NoteTasksAdded): string {
  const parts = [
    made.added.length > 0 ? t("notetasks:made", { count: made.added.length }) : t("notetasks:made_none"),
  ];
  if (made.skipped > 0) parts.push(t("notetasks:skipped", { count: made.skipped }));
  if (made.over > 0) parts.push(t("notetasks:over", { count: made.over }));
  return parts.join(" ");
}

/** The tasks linked to note `noteId`, above its text. `readText` gives the note as the
 * editor shows it and `flush` runs a step once the typing reached the vault. */
export function NoteTasks({
  noteId,
  version,
  readText,
  flush,
}: {
  noteId: string;
  /** Goes up when the task list changed elsewhere. */
  version: number;
  /** The note's text as it is on the screen. */
  readText: () => string;
  /** Runs `then` once what was typed reached the vault. */
  flush: (then: () => void) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const { list, error, setError, today, run } = useTaskList(version);
  const dayLabel = useDayLabel();
  const [open, setOpen] = useState(false);
  const [line, setLine] = useState("");
  const [result, setResult] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // One new task at a time: a second Enter while the first is saved would make two.
  const adding = useRef(false);
  const [saving, setSaving] = useState(false);

  // Only the open list: a task in the trash is no longer the note's.
  const linked = (list?.tasks ?? []).filter((task) => task.link === noteId && !task.trashed_on);
  const done = linked.filter((task) => task.done_on).length;

  const fromBoxes = () =>
    flush(() => {
      setBusy(true);
      setResult(null);
      let made: NoteTasksAdded | null = null;
      void run(async () => {
        made = await api.tasksFromNote(noteId, readText(), todayIso(), getLocale());
      }).then((ok) => {
        setBusy(false);
        if (ok && made) {
          setResult(madeText(t, made));
          if (made.added.length > 0) setOpen(true);
        }
      });
    });

  const add = async (e: FormEvent) => {
    e.preventDefault();
    const sent = line;
    const text = sent.trim();
    if (!text || adding.current) return;
    adding.current = true;
    setSaving(true);
    const ok = await run(() => api.tasksAdd(text, todayIso(), getLocale(), { note: noteId }));
    adding.current = false;
    setSaving(false);
    // What was typed while it saved is kept; only the line that was sent is cleared.
    if (ok) setLine((now) => (now === sent ? "" : now));
  };

  return (
    <section
      aria-label={t("notetasks:title")}
      style={{ padding: "4px 12px 6px", borderBottom: "1px solid var(--md-sys-color-outline-variant)" }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
        <Icon name="task_alt" size={18} />
        <span className="qn-text" style={{ fontWeight: 500 }}>
          {t("notetasks:title")}
        </span>
        <span className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
          {linked.length > 0 ? t("notetasks:summary", { done, total: linked.length }) : t("notetasks:none")}
        </span>
        <span style={{ flex: 1 }} />
        <Button variant="text" icon="checklist" disabled={busy} onClick={fromBoxes}>
          {t("notetasks:from_boxes")}
        </Button>
        <IconButton
          size="small"
          icon={open ? "keyboard_arrow_up" : "keyboard_arrow_down"}
          label={open ? t("notetasks:hide") : t("notetasks:show")}
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
        />
      </div>
      <p aria-live="polite" className="qn-caption qn-muted" style={{ margin: result ? "2px 0 0" : 0 }}>
        {result}
      </p>
      {error && (
        <Alert severity="error" onClose={() => setError(null)} style={{ marginTop: 6 }}>
          {error}
        </Alert>
      )}
      {open && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 6 }}>
          {linked.length > 0 && (
            <ul aria-label={t("notetasks:list_label")} style={{ listStyle: "none", margin: 0, padding: 0, display: "flex", flexDirection: "column", gap: 2 }}>
              {linked.map((task) => (
                <li key={task.id} style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <Checkbox
                    checked={!!task.done_on}
                    aria-label={task.done_on ? t("tasks:reopen_label", { title: task.title }) : t("tasks:complete_label", { title: task.title })}
                    onChange={(on) => void run(() => (on ? api.tasksComplete(task.id, todayIso()) : api.tasksReopen(task.id)))}
                  />
                  <span className="qn-text" style={{ flex: 1, minWidth: 0, textDecoration: task.done_on ? "line-through" : undefined, opacity: task.done_on ? 0.7 : 1 }}>
                    {task.title}
                  </span>
                  {task.due && <Chip label={dayLabel(task.due, today) + (task.at ? ` ${task.at}` : "")} outlined />}
                </li>
              ))}
            </ul>
          )}
          <form onSubmit={add} style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <TextField
              label={t("notetasks:add_label")}
              placeholder={t("tasks:quick_placeholder")}
              value={line}
              onValue={setLine}
              maxLength={MAX_TITLE}
              style={{ flex: 1 }}
            />
            <Button type="submit" disabled={saving || !line.trim()}>
              {t("tasks:add")}
            </Button>
          </form>
        </div>
      )}
    </section>
  );
}
