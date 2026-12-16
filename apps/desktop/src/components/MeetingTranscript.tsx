// "Quem falou" (phase 20, deliverable 6): a meeting's transcript, line by
// line with its time and who spoke. Who spoke comes from the channel: the
// microphone is the person, the computer's sound is the others. Their names
// are the person's to give, here, and are never guessed. While the meeting
// is being recorded, new lines arrive as they are written to the vault.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, TextField } from "../ui";
import { errorText } from "../lib/api";
import { useApi } from "../lib/context";
import { useT } from "../i18n";
import type { MeetingLine, MeetingSource } from "../lib/types";
import { clock } from "../lib/clock";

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

/** One channel's name field: saved when it loses focus or on Enter, and only when it changed. */
function SpeakerField({ meetingId, source, saved, onSaved, onError }: { meetingId: string; source: MeetingSource; saved: string; onSaved: (source: MeetingSource, name: string) => void; onError: (e: string | null) => void }) {
  const api = useApi();
  const { t } = useT();
  const [draft, setDraft] = useState(saved);
  // A name read or saved after the field opened shows in it, unless the
  // person is typing a different one.
  const typed = useRef(false);
  useEffect(() => {
    if (!typed.current) setDraft(saved);
  }, [saved]);
  const save = () => {
    typed.current = false;
    const name = draft.trim();
    if (name === saved) return;
    api.meetingSpeakerName(meetingId, source, name).then(
      () => {
        onError(null);
        onSaved(source, name);
      },
      (e) => onError(errorText(e)),
    );
  };
  return (
    <TextField
      label={source === 0 ? t("meeting:speaker_mic") : t("meeting:speaker_system")}
      placeholder={source === 0 ? t("meeting:speaker_you") : t("meeting:speaker_others")}
      value={draft}
      maxLength={MAX_NAME}
      onValue={(v) => {
        typed.current = true;
        setDraft(v);
      }}
      onBlur={save}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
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
          // Without the listener, the lines are still in the read below and
          // in the next one.
          .catch(() => {})
      : Promise.resolve();
    void listening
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
  }, [api, meetingId, live]);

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
          <SpeakerField meetingId={meetingId} source={0} saved={names[0]} onSaved={onSaved} onError={setError} />
          {systemSound && <SpeakerField meetingId={meetingId} source={1} saved={names[1]} onSaved={onSaved} onError={setError} />}
        </div>
      )}
      {error && <Alert severity="error">{error}</Alert>}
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
