// "Quem falou" (phase 20, deliverable 6): a meeting's transcript, line by
// line with its time and who spoke. Who spoke comes from the channel: the
// microphone is the person, the computer's sound is the others. Their names
// are the person's to give, here, and are never guessed. While the meeting
// is being recorded, new lines arrive as they are written to the vault.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button, TextField } from "../ui";
import { errorText } from "../lib/api";
import { useApi } from "../lib/context";
import { useT } from "../i18n";
import type { MeetingLine, MeetingSource } from "../lib/types";
import { clock } from "../lib/clock";
import { useAlive } from "../lib/alive";

/** The longest name a speaker can have, as the vault accepts it. */
const MAX_NAME = 80;

/** What tells two lines apart: a channel says one thing at one time. */
function key(l: MeetingLine): string {
  return `${l.source}:${l.startMs}:${l.endMs}:${l.text}`;
}

/**
 * `have` with the lines of `more` it does not hold yet, in the order they
 * were said (the person first on a tie, as the vault orders them). A line
 * that came both live and in the read shows once.
 */
export function mergeLines(have: MeetingLine[], more: MeetingLine[]): MeetingLine[] {
  const seen = new Set(have.map(key));
  const fresh = more.filter((l) => {
    const k = key(l);
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
  if (fresh.length === 0) return have;
  return [...have, ...fresh].sort((a, b) => a.startMs - b.startMs || a.source - b.source);
}

/**
 * Speaker names on their way to the vault, by meeting. Each save waits for
 * the one before it, so they land in the order the person asked, and a
 * transcript read waits for them all: a view closed and opened again
 * before a save landed still reads the new name, like a letter posted
 * before the mailbox is checked.
 */
const pendingNames = new Map<string, Promise<void>>();

/** Runs `save` after the names already on their way for `meetingId`. */
function queueName(meetingId: string, save: () => Promise<void>): Promise<void> {
  const before = pendingNames.get(meetingId) ?? Promise.resolve();
  const mine = before.then(save);
  const settled = mine.catch(() => {});
  pendingNames.set(meetingId, settled);
  void settled.then(() => {
    if (pendingNames.get(meetingId) === settled) pendingNames.delete(meetingId);
  });
  return mine;
}

/** Resolves once every name save asked for `meetingId` so far has landed or failed. */
function namesSettled(meetingId: string): Promise<void> {
  return pendingNames.get(meetingId) ?? Promise.resolve();
}

/**
 * One channel's name field: saved when it loses focus or on Enter (not
 * while a character is still being composed), and only when it differs
 * from the last name sent. Its own save error shows under it.
 */
function SpeakerField({ meetingId, source, saved, onSaved }: { meetingId: string; source: MeetingSource; saved: string; onSaved: (source: MeetingSource, name: string) => void }) {
  const api = useApi();
  const { t } = useT();
  const [draft, setDraft] = useState(saved);
  const [error, setError] = useState<string | null>(null);
  const typed = useRef(false);
  // The last name sent for this channel; null after a failure, so the same
  // name is sent again.
  const asked = useRef<string | null>(saved);
  // Saves of this field not answered yet.
  const waiting = useRef(0);
  // A save answered after the field closed (the window shut, another
  // meeting opened) changes nothing on screen.
  const alive = useAlive();
  // A name read or saved after the field opened shows in it, unless the
  // person is typing a different one or another save is still on its way.
  useEffect(() => {
    if (typed.current || waiting.current > 0) return;
    setDraft(saved);
    asked.current = saved;
  }, [saved]);
  const save = () => {
    typed.current = false;
    const name = draft.trim();
    if (name === asked.current) return;
    asked.current = name;
    waiting.current += 1;
    queueName(meetingId, () => api.meetingSpeakerName(meetingId, source, name)).then(
      () => {
        waiting.current -= 1;
        if (!alive.current) return;
        setError(null);
        onSaved(source, name);
      },
      (e) => {
        waiting.current -= 1;
        asked.current = null;
        if (!alive.current) return;
        setError(errorText(e));
      },
    );
  };
  return (
    <TextField
      label={source === 0 ? t("meeting:speaker_mic") : t("meeting:speaker_system")}
      placeholder={source === 0 ? t("meeting:speaker_you") : t("meeting:speaker_others")}
      value={draft}
      maxLength={MAX_NAME}
      error={error !== null}
      errorText={error ?? undefined}
      onValue={(v) => {
        typed.current = true;
        setDraft(v);
      }}
      onBlur={save}
      onKeyDown={(e) => {
        if (e.key === "Enter" && !e.nativeEvent.isComposing) {
          e.preventDefault();
          save();
        }
      }}
    />
  );
}

/**
 * The transcript of meeting `meetingId`, with a name field for each
 * channel it recorded (`systemSound` adds the computer's). `live` while it
 * is being recorded: new lines join as they come, and the list follows the
 * last one unless the person scrolled up to read.
 */
export function MeetingTranscriptView({ meetingId, systemSound, live }: { meetingId: string; systemSound: boolean; live: boolean }) {
  const api = useApi();
  const { t } = useT();
  const [lines, setLines] = useState<MeetingLine[]>([]);
  const [names, setNames] = useState<Record<MeetingSource, string>>({ 0: "", 1: "" });
  const [read, setRead] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Live lines could not be listened for: the person can try again.
  const [deaf, setDeaf] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const box = useRef<HTMLDivElement | null>(null);
  // The list follows new lines only while it is scrolled to the bottom.
  const atEnd = useRef(true);

  useEffect(() => {
    let gone = false;
    let off: (() => void) | undefined;
    setLines([]);
    setNames({ 0: "", 1: "" });
    setRead(false);
    setError(null);
    setDeaf(null);
    // Listening starts before the read, so a line written in between is
    // not lost; one that comes both ways shows once.
    const listening = live
      ? api
          .onVoice((e) => {
            if (e.kind === "meeting_lines" && e.meeting === meetingId) setLines((have) => mergeLines(have, e.lines));
          })
          .then((f) => {
            if (gone) f();
            else off = f;
          })
          // Without the listener the lines are still written down and in
          // the read below; the person is told and can listen again.
          .catch((e: unknown) => {
            if (!gone) setDeaf(errorText(e));
          })
      : Promise.resolve();
    void listening
      .then(() => namesSettled(meetingId))
      .then(() => api.meetingTranscript(meetingId))
      .then(
        (tr) => {
          if (gone) return;
          setLines((have) => mergeLines(have, tr.lines));
          const given: Record<MeetingSource, string> = { 0: "", 1: "" };
          for (const [source, name] of tr.speakers) given[source] = name;
          setNames(given);
          setRead(true);
        },
        (e) => {
          if (!gone) setError(errorText(e));
        },
      );
    return () => {
      gone = true;
      off?.();
    };
  }, [api, meetingId, live, attempt]);

  useEffect(() => {
    const el = box.current;
    if (live && el && atEnd.current) el.scrollTop = el.scrollHeight;
  }, [lines, live]);

  const onSaved = useCallback((source: MeetingSource, name: string) => setNames((n) => ({ ...n, [source]: name })), []);
  /** Who spoke a line: the name given, or "Você" / "Os outros". */
  const who = (source: MeetingSource) => names[source] || (source === 0 ? t("meeting:speaker_you") : t("meeting:speaker_others"));

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      {read && (
        <div style={{ display: "flex", flexDirection: "row", flexWrap: "wrap", gap: 8 }}>
          <SpeakerField meetingId={meetingId} source={0} saved={names[0]} onSaved={onSaved} />
          {systemSound && <SpeakerField meetingId={meetingId} source={1} saved={names[1]} onSaved={onSaved} />}
        </div>
      )}
      {error && <Alert severity="error">{error}</Alert>}
      {deaf && (
        <Alert severity="warning">
          <span style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <span>{t("meeting:transcript_live_failed", { cause: deaf })}</span>
            <span>
              <Button variant="text" onClick={() => setAttempt((n) => n + 1)}>
                {t("meeting:transcript_retry")}
              </Button>
            </span>
          </span>
        </Alert>
      )}
      <div
        ref={box}
        role="log"
        aria-label={t("meeting:transcript_label")}
        onScroll={(e) => {
          const el = e.currentTarget;
          atEnd.current = el.scrollHeight - el.scrollTop - el.clientHeight < 8;
        }}
        style={{ maxHeight: 240, overflowY: "auto", display: "flex", flexDirection: "column", gap: 4 }}
      >
        {lines.length === 0 && read && (
          <p className="qn-text qn-muted" style={{ fontSize: 13 }}>
            {live ? t("meeting:transcript_waiting") : t("meeting:transcript_empty")}
          </p>
        )}
        {lines.map((l) => (
          <p key={key(l)} className="qn-text" style={{ fontSize: 14 }}>
            <span className="qn-muted">{clock(l.startMs / 1000)}</span> <strong>{who(l.source)}:</strong> {l.text}
          </p>
        ))}
      </div>
    </div>
  );
}
