// The Pomodoro tab (phase 13, deliverable 4; docs/PLANEJADOR.md, section
// 10): the clock in big numbers, the phase it is in, the buttons to start a
// focus or a break (the one the tab suggests stands out), to pause, resume
// and stop, a focus linked to one open task, what was focused today, and the
// four times. The clock itself is the vault's (`usePomodoro`, held by the
// workspace so it keeps going while another tab is open); this tab only
// shows it and sends what the person pressed.
//
// Analogy: the tab is the kitchen timer's face and buttons; the gears are in
// the vault, so closing the face does not stop the timer.
import { type FormEvent, useEffect, useMemo, useState } from "react";
import { Alert, Button, Progress, Select, TextField } from "../ui";
import { useT } from "../i18n";
import { formatClock, type Pomodoro, useMsLeft } from "../lib/pomodoro";
import { useTaskList } from "../lib/taskList";
import type { PomodoroPhase, PomodoroSettings } from "../lib/types";

/** The phases in the order the buttons show them. */
const PHASES: PomodoroPhase[] = ["focus", "short", "long"];

/** Each time's field, with the range the vault keeps it in. */
const FIELDS: { key: keyof PomodoroSettings; min: number; max: number }[] = [
  { key: "focus_min", min: 1, max: 180 },
  { key: "short_min", min: 1, max: 60 },
  { key: "long_min", min: 1, max: 120 },
  { key: "long_every", min: 2, max: 12 },
];

/** The four times as the fields hold them, as text while typed. */
type Draft = Record<keyof PomodoroSettings, string>;

/** The fields' text for a set of times. */
function draftOf(s: PomodoroSettings): Draft {
  return {
    focus_min: String(s.focus_min),
    short_min: String(s.short_min),
    long_min: String(s.long_min),
    long_every: String(s.long_every),
  };
}

/** The times the fields hold, or null while one is not a whole number in its range. */
export function settingsOf(draft: Draft): PomodoroSettings | null {
  const out: Partial<PomodoroSettings> = {};
  for (const { key, min, max } of FIELDS) {
    const text = draft[key].trim();
    const n = Number(text);
    if (!/^\d+$/.test(text) || n < min || n > max) return null;
    out[key] = n;
  }
  return out as PomodoroSettings;
}

/** The minutes a phase lasts with the times chosen. */
function minutesOf(s: PomodoroSettings, phase: PomodoroPhase): number {
  return phase === "focus" ? s.focus_min : phase === "short" ? s.short_min : s.long_min;
}

/** The Pomodoro tab. `version` is the sync version, so the list of tasks to
 * focus on is read again when another device changed it. */
export function PomodoroView({ pomodoro, version }: { pomodoro: Pomodoro; version: number }) {
  const { t } = useT();
  const { view, countdown, error, setError, start, pause, resume, stop, saveSettings } = pomodoro;
  const { list, error: listError, reload } = useTaskList(version);
  const left = useMsLeft(countdown);
  const [task, setTask] = useState("");
  const [draft, setDraft] = useState<Draft | null>(null);
  const [busy, setBusy] = useState(false);

  // Only open tasks can take a focus, in the list's own order.
  const open = useMemo(() => (list?.tasks ?? []).filter((x) => !x.done_on && !x.trashed_on), [list]);
  // A task chosen and then completed or trashed elsewhere is let go.
  useEffect(() => {
    if (task && list && !open.some((x) => x.id === task)) setTask("");
  }, [open, list, task]);

  if (!view) {
    return (
      <div style={{ padding: 24 }}>
        {error ? <Alert severity="error">{error}</Alert> : <Progress />}
      </div>
    );
  }

  const timer = view.timer;
  const settings = view.settings;
  const shown = draft ?? draftOf(settings);
  const chosen = settingsOf(shown);
  const changed = !!chosen && FIELDS.some(({ key }) => chosen[key] !== settings[key]);
  const phase = timer?.phase ?? view.next;
  const length = (timer?.length_min ?? minutesOf(settings, view.next)) * 60_000;
  const clock = timer ? left : length;
  const linked = timer?.task ? open.find((x) => x.id === timer.task)?.title : undefined;

  /** Runs one press at a time, so a double click never sends two starts.
   * The times' fields are locked meanwhile, so nothing typed during a save
   * is lost when the save clears the draft. */
  const press = async (action: () => Promise<boolean>) => {
    if (busy) return;
    setBusy(true);
    try {
      await action();
    } finally {
      setBusy(false);
    }
  };

  const save = (e: FormEvent) => {
    e.preventDefault();
    if (!chosen) return;
    void press(async () => {
      const ok = await saveSettings(chosen);
      if (ok) setDraft(null);
      return ok;
    });
  };

  return (
    <div style={{ height: "100%", overflow: "auto", padding: 24, display: "flex", flexDirection: "column", gap: 24, maxWidth: 640 }}>
      <h1 className="qn-headline" style={{ margin: 0 }}>
        {t("pomodoro:title")}
      </h1>
      {error && (
        <Alert severity="error" onClose={() => setError(null)}>
          {error}
        </Alert>
      )}
      {/* The tasks to focus on could not be read: said apart from the clock,
          so an empty list is never mistaken for no open tasks. */}
      {listError && (
        <Alert severity="warning">
          <span style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            {t("pomodoro:tasks_failed", { error: listError })}
            <Button onClick={() => void reload()}>{t("pomodoro:tasks_retry")}</Button>
          </span>
        </Alert>
      )}

      <section aria-label={t("pomodoro:clock_label")} style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 8 }}>
        <span className="qn-title qn-muted">
          {t(`pomodoro:phase_${phase}`)}
          {timer?.paused ? ` · ${t("pomodoro:paused")}` : ""}
        </span>
        <span role="timer" aria-live="off" style={{ fontSize: 72, fontVariantNumeric: "tabular-nums", lineHeight: 1 }}>
          {formatClock(clock)}
        </span>
        <Progress value={timer ? 1 - clock / length : 0} style={{ width: "100%" }} aria-label={t("pomodoro:progress_label")} />
        {timer?.task && (
          <span className="qn-text">{linked ? t("pomodoro:focusing_on", { title: linked }) : t("pomodoro:task_gone")}</span>
        )}
      </section>

      {timer ? (
        <div style={{ display: "flex", gap: 8, justifyContent: "center" }}>
          {timer.paused ? (
            <Button variant="filled" icon="play_arrow" disabled={busy} onClick={() => void press(resume)}>
              {t("pomodoro:resume")}
            </Button>
          ) : (
            <Button variant="filled" icon="pause" disabled={busy} onClick={() => void press(pause)}>
              {t("pomodoro:pause")}
            </Button>
          )}
          <Button variant="outlined" icon="stop_fill" disabled={busy} onClick={() => void press(stop)}>
            {t("pomodoro:stop")}
          </Button>
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 12, alignItems: "center" }}>
          <Select
            label={t("pomodoro:task")}
            value={task}
            onChange={setTask}
            options={[{ value: "", label: t("pomodoro:no_task") }, ...open.map((x) => ({ value: x.id, label: x.title }))]}
            style={{ width: "100%" }}
          />
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", justifyContent: "center" }}>
            {PHASES.map((p) => (
              <Button
                key={p}
                variant={p === view.next ? "filled" : "tonal"}
                icon="play_arrow"
                disabled={busy}
                onClick={() => void press(() => start(p, p === "focus" && task ? task : null))}
              >
                {t(`pomodoro:start_${p}`, { count: minutesOf(settings, p) })}
              </Button>
            ))}
          </div>
        </div>
      )}

      <section aria-label={t("pomodoro:today_label")} className="qn-text" style={{ display: "flex", flexDirection: "column", gap: 4 }}>
        <span>{t("pomodoro:today", { count: view.today.count, minutes: view.today.minutes })}</span>
        <span className="qn-muted">{t("pomodoro:streak", { count: view.streak, every: settings.long_every })}</span>
      </section>

      <form onSubmit={save} aria-label={t("pomodoro:settings_label")} style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <span className="qn-title">{t("pomodoro:settings")}</span>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(140px, 1fr))", gap: 12 }}>
          {FIELDS.map(({ key, min, max }) => (
            <TextField
              key={key}
              type="number"
              label={t(`pomodoro:${key}`)}
              helperText={t("pomodoro:range", { min, max })}
              value={shown[key]}
              disabled={busy}
              onValue={(v) => setDraft({ ...shown, [key]: v })}
            />
          ))}
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <Button type="submit" variant="tonal" disabled={!changed || busy}>
            {t("pomodoro:save")}
          </Button>
          {draft && (
            <Button onClick={() => setDraft(null)} disabled={busy}>
              {t("pomodoro:discard")}
            </Button>
          )}
        </div>
        {!chosen && <span className="qn-caption" style={{ color: "var(--md-sys-color-error)" }}>{t("pomodoro:invalid")}</span>}
        {timer && changed && <span className="qn-caption qn-muted">{t("pomodoro:next_time")}</span>}
      </form>
    </div>
  );
}
