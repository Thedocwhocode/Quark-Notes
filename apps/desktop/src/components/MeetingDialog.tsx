// "Reunião" (phase 20, deliverable 5): records a meeting from the microphone
// and, when chosen and confirmed for that meeting, the computer's sound (what
// the others say in a call), each on its own channel. The first time, the
// window explains that recording other people needs their consent. The sound
// is thrown away at the end unless the person chooses to keep it; kept sound
// is encrypted in the vault and erases itself after the days chosen.
// When asked (deliverable 6), what is said is written down as it is said,
// each line with its channel; the transcript stays in the vault even when
// the sound is thrown away, and goes with the meeting when it is erased.
// With a transcript, "Resumir numa nota" (deliverable 7) has the local model
// write the minutes (summary, decisions, tasks with the moment each was
// said) into a new note; the transcript never goes to the cloud.
// Ideas from Meetily and OpenWhispr (credited in the CHANGELOG); no code.
import { useCallback, useEffect, useRef, useState, type MutableRefObject } from "react";
import { Alert, Button, Checkbox, Dialog, Select, Switch } from "../ui";
import { errorText } from "../lib/api";
import { isCancelled, useModelJob } from "../lib/modelJob";
import { useApi } from "../lib/context";
import { usePolledStatus } from "../lib/polledStatus";
import { showMessage, useT } from "../i18n";
import type { Meeting, MeetingBegan, MeetingStatus, NoteSummary } from "../lib/types";
import { todayIso } from "../lib/tasks";
import { clock, dayAndTime as when } from "../lib/clock";
import { useAlive } from "../lib/alive";
import { MeetingTranscriptView } from "./MeetingTranscript";

/** The choices for how long kept sound stays, in days (cut to the app's maximum). */
const KEEP_DAYS = [1, 7, 30, 90] as const;
/** The longest wait a browser timer takes (about 24.8 days); a farther day is waited for in steps. */
const MAX_TIMER_MS = 2 ** 31 - 1;

/**
 * How long to wait before reading the list again when it still shows a kept
 * sound or transcript past its day (read just before the day, or the
 * clean-up not done yet): soon, but not in a tight loop if the clean-up
 * keeps failing.
 */
const OVERDUE_RETRY_MS = 5_000;

/**
 * The moment to read the list again: the nearest day after `now` when a
 * listed meeting's kept sound or transcript goes, or a short wait when one
 * still listed as kept is already past its day; none when nothing is due.
 */
export function nextDeadline(meetings: Meeting[], now: number): number | null {
  let next: number | null = null;
  for (const m of meetings) {
    if (m.endedAt === null) continue;
    for (const day of [m.kept ? m.deleteAfter : null, m.transcriptKept ? m.transcriptDeleteAfter : null]) {
      if (day === null) continue;
      const at = day > now ? day : now + OVERDUE_RETRY_MS;
      if (next === null || at < next) next = at;
    }
  }
  return next;
}

/**
 * Whether the moment `at` has come, turning true by itself when it does
 * (a farther moment is waited for in steps, the timer's limit). Lets a row
 * stop offering what its deadline took without waiting for the list to be
 * read again, which may fail.
 */
function usePast(at: number | null): boolean {
  const [now, setNow] = useState(() => Date.now());
  const past = at !== null && at <= now;
  useEffect(() => {
    if (at === null || past) return;
    const timer = setTimeout(() => setNow(Date.now()), Math.min(at - Date.now(), MAX_TIMER_MS));
    return () => clearTimeout(timer);
  }, [at, past, now]);
  return past;
}

/** The deadlines a transcript may be given, in days (cut to the app's maximum); none keeps it. */
const TRANSCRIPT_DAYS = [7, 30, 90, 365] as const;



/** A file name stamp that sorts and has no characters a file system refuses: "2026-12-16 14h30". */
function stamp(ms: number): string {
  const d = new Date(ms);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}h${two(d.getMinutes())}`;
}

/**
 * When a meeting began on this device's calendar: the day ("YYYY-MM-DD")
 * and the milliseconds since that day's midnight. The minutes write each
 * task with the day it was said, so "amanhã" counts from the meeting.
 */
function meetingBegan(startedAt: number): MeetingBegan {
  const at = new Date(startedAt);
  const midnight = new Date(at.getFullYear(), at.getMonth(), at.getDate()).getTime();
  return { day: todayIso(at), msOfDay: startedAt - midnight };
}

/**
 * "Resumir numa nota" for one meeting: the local model writes its minutes
 * into a new note, handed to what `onMinutesStart` gave when the work began
 * (so the workspace judges the hand-over by where the person was then);
 * "Parar" stops it. A note made as
 * the stop came in is still handed over, and so is one made after the row
 * or the window closed: a note that exists is never made unseen. Each part
 * waits for its own owner to be on screen: the row's state for the row,
 * the hand-over for `owner` (the window's holder, there while the window is
 * closed and gone only with the whole page).
 */
function useMinutes(
  meeting: Meeting,
  title: string,
  onMinutesStart: () => (made: NoteSummary) => void,
  owner: MutableRefObject<boolean>,
) {
  const api = useApi();
  const { t, locale } = useT();
  const job = useModelJob(api);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const start = async () => {
    const tag = job.begin();
    const handOver = onMinutesStart();
    setRunning(true);
    setError(null);
    try {
      const made = await api.meetingSummarize(
        meeting.id,
        t("meeting:minutes_title", { date: title }),
        locale,
        meetingBegan(meeting.startedAt),
        tag,
      );
      job.end();
      if (owner.current) handOver(made);
    } catch (e) {
      // A stop on purpose is no error to report.
      if (job.end() && !job.stopped.current && !isCancelled(e)) setError(errorText(e));
    } finally {
      if (job.mounted.current) setRunning(false);
    }
  };
  return { running, error, start: () => void start(), stop: job.stop };
}

/** One meeting in the list, with its buttons to sum it up in a note, save the kept sound or erase it. */
function MeetingRow({
  meeting,
  onAct,
  onSaved,
  onMinutesStart,
  owner,
}: {
  meeting: Meeting;
  onAct: (p: Promise<void>) => void;
  onSaved: (path: string) => void;
  onMinutesStart: () => (made: NoteSummary) => void;
  /** Whether the window's holder is still there, to hand a note to (see [`useMinutes`]). */
  owner: MutableRefObject<boolean>;
}) {
  const api = useApi();
  const { t, locale } = useT();
  // Saving leaves the vault: the warning is shown first, and the file is
  // written only after "Salvar" in it.
  const [confirming, setConfirming] = useState(false);
  const recording = meeting.endedAt === null;
  const length = meeting.endedAt === null ? null : clock((meeting.endedAt - meeting.startedAt) / 1000);
  const title = when(meeting.startedAt, locale);
  const sources = meeting.systemSound ? t("meeting:sources_both") : t("meeting:sources_mic");
  const sound = recording
    ? t("meeting:row_recording")
    : meeting.kept && meeting.deleteAfter !== null
      ? t("meeting:row_kept", { date: when(meeting.deleteAfter, locale) })
      : t("meeting:row_discarded");
  const canSave = !recording && meeting.kept && meeting.seconds > 0;
  // A transcript given a deadline says until when, or that it went.
  const textDeadline =
    meeting.transcriptDeleteAfter === null
      ? null
      : meeting.transcriptKept
        ? t("meeting:row_text_until", { date: when(meeting.transcriptDeleteAfter, locale) })
        : t("meeting:row_text_erased");
  // The transcript opens under the row on demand; a meeting being recorded
  // shows its own above the list.
  const [reading, setReading] = useState(false);
  // Past its day, the transcript is no longer offered or shown, even
  // before the list read again says it went.
  const textGone = usePast(meeting.transcriptKept ? meeting.transcriptDeleteAfter : null);
  const canRead = !recording && meeting.lines > 0 && !textGone;
  const minutes = useMinutes(meeting, title, onMinutesStart, owner);
  const save = () => {
    setConfirming(false);
    onAct(
      api.meetingSaveWav(meeting.id, t("meeting:file_name", { date: stamp(meeting.startedAt) })).then(onSaved),
    );
  };
  return (
    <div role="group" aria-label={title} style={{ display: "flex", flexDirection: "column", gap: 6, padding: "8px 0", borderBottom: "1px solid var(--md-sys-color-outline-variant)" }}>
      <div style={{ display: "flex", flexDirection: "row", gap: 8, alignItems: "center" }}>
        <div style={{ flex: 1, minWidth: 0 }}>
          <p className="qn-text" style={{ fontWeight: 650 }}>
            {title}
            {length && ` · ${length}`}
          </p>
          <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
            {sources} · {sound}
            {canRead && ` · ${t("meeting:row_lines", { count: meeting.lines })}`}
            {!recording && meeting.transcriptIncomplete && ` · ${t("meeting:row_incomplete")}`}
            {!recording && textDeadline && ` · ${textDeadline}`}
          </p>
        </div>
        {canRead && (
          <Button variant="text" onClick={() => setReading((r) => !r)}>
            {reading ? t("meeting:transcript_hide") : t("meeting:transcript_show")}
          </Button>
        )}
        {/* A job already running keeps its stop, even when the transcript
            went meanwhile: only a new job needs lines to read. */}
        {minutes.running ? (
          <Button variant="text" onClick={minutes.stop}>
            {t("meeting:minutes_stop")}
          </Button>
        ) : (
          canRead && (
            <Button variant="tonal" onClick={minutes.start}>
              {t("meeting:minutes_make")}
            </Button>
          )
        )}
        {canSave && (
          <Button variant="outlined" onClick={() => setConfirming(true)}>
            {t("meeting:save")}
          </Button>
        )}
        <Button tone="error" onClick={() => onAct(api.meetingDelete(meeting.id))}>
          {t("meeting:delete")}
        </Button>
      </div>
      {minutes.running && (
        <p className="qn-text qn-muted" role="status" style={{ fontSize: 13 }}>
          {t("meeting:minutes_running")}
        </p>
      )}
      {minutes.error && <Alert severity="error">{minutes.error}</Alert>}
      {confirming && (
        <Alert severity="warning">
          <span style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <span>{t("meeting:save_warning")}</span>
            <span style={{ display: "flex", flexDirection: "row", gap: 8 }}>
              <Button variant="tonal" onClick={save}>
                {t("meeting:save_confirm")}
              </Button>
              <Button variant="text" onClick={() => setConfirming(false)}>
                {t("meeting:cancel")}
              </Button>
            </span>
          </span>
        </Alert>
      )}
      {reading && canRead && <MeetingTranscriptView meetingId={meeting.id} systemSound={meeting.systemSound} live={false} />}
    </div>
  );
}

/** The start form: the computer's sound (confirmed for this meeting) and whether to keep the sound. */
function StartForm({ status, onStart }: { status: MeetingStatus; onStart: (p: Promise<void>) => void }) {
  const api = useApi();
  const { t } = useT();
  const [system, setSystem] = useState(false);
  const [confirmed, setConfirmed] = useState(false);
  const [keep, setKeep] = useState(false);
  const [transcribe, setTranscribe] = useState(false);
  const days = KEEP_DAYS.filter((d) => d <= status.maxKeepDays);
  const [keepDays, setKeepDays] = useState<number>(days.includes(7) ? 7 : days[0] ?? 1);
  const textDays = TRANSCRIPT_DAYS.filter((d) => d <= status.maxTranscriptDays);
  // "" keeps the transcript until the person deletes the meeting, as before.
  const [transcriptDays, setTranscriptDays] = useState<string>("");
  const writing = transcribe && status.transcriber;
  const ready = status.microphone && !status.dictating && (!system || confirmed);
  const start = () =>
    onStart(
      api
        .meetingStart({
          systemSound: system,
          systemConfirmed: system && confirmed,
          keepDays: keep ? keepDays : null,
          // A model removed since the switch was turned on asks for no transcript.
          transcribe: writing,
          transcriptDays: writing && transcriptDays !== "" ? Number(transcriptDays) : null,
        })
        .then(() => undefined),
    );
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      <Switch
        checked={system}
        disabled={!status.systemSound}
        label={t("meeting:system_switch")}
        onChange={(on) => {
          setSystem(on);
          // Each meeting is confirmed on its own: turning the sound off and
          // on again asks again.
          setConfirmed(false);
        }}
      />
      {!status.systemSound && (
        <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
          {t("meeting:system_unavailable")}
        </p>
      )}
      {system && <Checkbox checked={confirmed} label={t("meeting:system_confirm")} onChange={setConfirmed} />}
      <Switch checked={keep} label={t("meeting:keep_switch")} onChange={setKeep} />
      {keep && (
        <Select<string>
          label={t("meeting:keep_days_label")}
          value={String(keepDays)}
          style={{ maxWidth: 260 }}
          options={days.map((d) => ({ value: String(d), label: t("meeting:keep_days", { count: d }) }))}
          onChange={(d) => setKeepDays(Number(d))}
        />
      )}
      <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
        {keep ? t("meeting:keep_hint", { count: keepDays }) : t("meeting:discard_hint")}
      </p>
      <Switch checked={writing} disabled={!status.transcriber} label={t("meeting:transcribe_switch")} onChange={setTranscribe} />
      <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
        {status.transcriber ? t("meeting:transcribe_hint") : t("meeting:transcribe_no_model")}
      </p>
      {writing && (
        <>
          <Select<string>
            label={t("meeting:transcript_days_label")}
            value={transcriptDays}
            style={{ maxWidth: 260 }}
            options={[
              { value: "", label: t("meeting:transcript_days_never") },
              ...textDays.map((d) => ({ value: String(d), label: t("meeting:keep_days", { count: d }) })),
            ]}
            onChange={setTranscriptDays}
          />
          {transcriptDays !== "" && (
            <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
              {t("meeting:transcript_days_hint", { count: Number(transcriptDays) })}
            </p>
          )}
        </>
      )}
      {system && writing && (
        <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
          {status.voices ? t("meeting:voices_hint") : t("meeting:voices_no_model")}
        </p>
      )}
      {!status.microphone && <Alert severity="info">{t("meeting:no_mic")}</Alert>}
      {status.dictating && <Alert severity="info">{t("meeting:dictating")}</Alert>}
      <div>
        <Button variant="filled" disabled={!ready} onClick={start}>
          {t("meeting:start")}
        </Button>
      </div>
    </div>
  );
}

/**
 * "Reunião": the first-use explanation, then the start form or, while one
 * is being recorded, its time and the button to stop it; below, the
 * meetings on this device. `onChanged` runs after a start, stop or erase,
 * so the notice on screen follows; `onMinutesStart` runs when a meeting's
 * minutes begin and gives what receives the note they are written into.
 */
export function MeetingDialog({
  open,
  onClose,
  onChanged,
  onMinutesStart,
}: {
  open: boolean;
  onClose: () => void;
  onChanged: () => void;
  onMinutesStart: () => (made: NoteSummary) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  // This component stays while the window is closed (only the dialog's
  // content goes), so it is the owner a finished summary reports to.
  const owner = useAlive();
  const { status, statusError, actionError, act } = usePolledStatus<MeetingStatus>(open, () => api.meetingStatus());
  const [meetings, setMeetings] = useState<Meeting[] | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  // Kept apart from the buttons' errors: a list read that worked clears it,
  // so an older read's failure never stays beside a newer list.
  const [listError, setListError] = useState<string | null>(null);
  const recording = status?.recording ?? null;
  // The list is read when the window opens and when a meeting starts or
  // stops, not every second: it only changes through this window or the lock.
  const recordingId = recording?.id ?? null;
  // Each read of the list gets a number, and a list is shown only when no
  // newer read was shown already: a slow older answer never overwrites a
  // newer list, and a newer read that failed still lets an older one show
  // (like tickets at a counter: a ticket called after a later one is void).
  const listAsked = useRef(0);
  const listShown = useRef(0);
  /** Reads the list; `onError` runs only when nothing newer was shown. */
  const readList = useCallback(
    (onError: (e: unknown) => void) => {
      const id = ++listAsked.current;
      return api.meetingList().then(
        (list) => {
          if (id <= listShown.current) return;
          listShown.current = id;
          setMeetings(list);
          setListError(null);
        },
        (e) => {
          if (id > listShown.current) onError(e);
        },
      );
    },
    [api],
  );
  useEffect(() => {
    if (open) void readList((e) => setListError(errorText(e)));
  }, [open, recordingId, readList]);
  useEffect(() => {
    if (!open) return;
    const asked = listAsked;
    const shown = listShown;
    // Closing the window voids every read still on its way. A meeting that
    // starts or stops with the window open voids nothing: the older read
    // still shows if the newer one fails.
    return () => {
      shown.current = asked.current;
      setListError(null);
    };
  }, [open]);
  // A kept sound or transcript whose day comes while the window is open is
  // read again at that moment: the read cleans up first, so the row says it
  // went and its buttons go, instead of offering what is no longer there.
  // A read that fails counts as a new try: the list, still showing what is
  // past its day, is read again after the short wait for overdue entries.
  const [deadlineTry, setDeadlineTry] = useState(0);
  useEffect(() => {
    if (!open || !meetings) return;
    const due = nextDeadline(meetings, Date.now());
    if (due === null) return;
    const timer = setTimeout(
      () => void readList(() => setDeadlineTry((n) => n + 1)),
      Math.min(due - Date.now(), MAX_TIMER_MS),
    );
    return () => clearTimeout(timer);
  }, [open, meetings, readList, deadlineTry]);
  /** Runs a button's call, then reads the list again and tells the notice. */
  const change = (p: Promise<void>) =>
    void act(p).then(() => {
      onChanged();
      return readList(() => undefined);
    });
  const error = actionError ?? listError ?? statusError;
  return (
    <Dialog open={open} onClose={onClose} size="sm" title={t("meeting:title")} actions={<Button onClick={onClose}>{t("meeting:close")}</Button>}>
      <div style={{ display: "flex", flexDirection: "column", gap: 16, paddingTop: 8 }}>
        {status && !status.explained && (
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <p className="qn-text" style={{ fontSize: 14, fontWeight: 650 }}>
              {t("meeting:explain_title")}
            </p>
            <p className="qn-text" style={{ fontSize: 14 }}>
              {t("meeting:explain_consent")}
            </p>
            <p className="qn-text" style={{ fontSize: 14 }}>
              {t("meeting:explain_sound")}
            </p>
            <div>
              <Button variant="filled" onClick={() => change(api.meetingExplained())}>{t("meeting:explain_ok")}</Button>
            </div>
          </div>
        )}
        {status?.explained && (
          <p className="qn-text qn-muted" style={{ fontSize: 14 }}>
            {t("meeting:intro")}
          </p>
        )}
        {status?.explained && recording && (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <p className="qn-text" style={{ fontSize: 14 }}>
              {recording.systemSound
                ? t("meeting:recording_both", { time: when(recording.startedAt, locale) })
                : t("meeting:recording_mic", { time: when(recording.startedAt, locale) })}
            </p>
            {recording.trouble && <Alert severity="warning">{showMessage(recording.trouble, locale)}</Alert>}
            {recording.transcriptTrouble && <Alert severity="warning">{showMessage(recording.transcriptTrouble, locale)}</Alert>}
            {recording.voicesTrouble && <Alert severity="info">{showMessage(recording.voicesTrouble, locale)}</Alert>}
            {recording.transcribing && <MeetingTranscriptView meetingId={recording.id} systemSound={recording.systemSound} live />}
            <div>
              <Button tone="error" onClick={() => change(api.meetingStop().then(() => undefined))}>
                {t("meeting:stop")}
              </Button>
            </div>
          </div>
        )}
        {status?.explained && !recording && <StartForm status={status} onStart={change} />}
        {saved && <Alert severity="success">{t("meeting:saved", { path: saved })}</Alert>}
        {error && <Alert severity="error">{error}</Alert>}
        {status?.explained && meetings && (
          <div style={{ display: "flex", flexDirection: "column" }}>
            <p className="qn-text" style={{ fontSize: 14, fontWeight: 650 }}>
              {t("meeting:list_title")}
            </p>
            {meetings.length === 0 && (
              <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
                {t("meeting:list_empty")}
              </p>
            )}
            {meetings.map((m) => (
              <MeetingRow key={m.id} meeting={m} onAct={change} onSaved={setSaved} onMinutesStart={onMinutesStart} owner={owner} />
            ))}
          </div>
        )}
      </div>
    </Dialog>
  );
}
