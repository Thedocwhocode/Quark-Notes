// The notice that stays on screen for as long as a meeting is being
// recorded (phase 20, deliverable 5): a red dot, the time recorded, whether
// the computer's sound is in it, what went wrong if anything did, and the
// button to stop. Like the "on air" light over a studio door, it is there
// the whole time, not only when someone looks for it.
import { useCallback, useEffect, useRef, useState } from "react";
import { Button } from "../ui";
import type { Api } from "../lib/api";
import { type AppMessage, showMessage, useT } from "../i18n";
import type { MeetingNow } from "../lib/types";
import { clock } from "../lib/clock";

/** How often the notice reads the meeting again while one is recorded. */
const WATCH_MS = 2000;

/**
 * The meeting being recorded, read when the window opens and every two
 * seconds while one is recorded (to show trouble, and to drop the notice
 * when the lock ends it); `refresh` reads it again now. Only the newest
 * read may update it, so a late answer cannot bring back a stopped meeting.
 */
export function useMeetingNow(api: Api): { now: MeetingNow | null; refresh: () => void } {
  const [now, setNow] = useState<MeetingNow | null>(null);
  const latest = useRef(0);
  const refresh = useCallback(() => {
    const request = ++latest.current;
    api.meetingStatus().then(
      (s) => {
        if (request === latest.current) setNow(s.recording);
      },
      () => undefined,
    );
  }, [api]);
  useEffect(() => refresh(), [refresh]);
  const recording = now !== null;
  useEffect(() => {
    if (!recording) return;
    const timer = setInterval(refresh, WATCH_MS);
    return () => clearInterval(timer);
  }, [recording, refresh]);
  return { now, refresh };
}

/** Seconds since `startedAt`, ticking once a second. */
function useElapsed(startedAt: number): number {
  const [tick, setTick] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setTick(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return (tick - startedAt) / 1000;
}

/** The notice itself; `onOpen` shows the meetings window, `onStop` ends the recording. */
export function MeetingBanner({
  now,
  onOpen,
  onStop,
  stopping = false,
}: {
  now: MeetingNow;
  onOpen: () => void;
  onStop: () => void;
  /** A stop was asked and is not answered yet: the button waits. */
  stopping?: boolean;
}) {
  const { t, locale } = useT();
  const elapsed = useElapsed(now.startedAt);
  // Every trouble shows, the sound's first: lost sound weighs more than
  // lost lines, and lost lines more than voices not told apart.
  const warning = [now.trouble, now.transcriptTrouble, now.voicesTrouble]
    .filter((m): m is AppMessage => m !== null)
    .map((m) => showMessage(m, locale))
    .join(" · ");
  return (
    <div
      role="status"
      aria-label={t("meeting:banner_label")}
      style={{
        position: "fixed",
        top: 8,
        left: "50%",
        transform: "translateX(-50%)",
        zIndex: 1000,
        display: "flex",
        alignItems: "center",
        gap: 10,
        padding: "6px 8px 6px 14px",
        borderRadius: 999,
        background: "var(--md-sys-color-error-container)",
        color: "var(--md-sys-color-on-error-container)",
        boxShadow: "0 2px 8px rgba(0, 0, 0, 0.25)",
        maxWidth: "calc(100vw - 32px)",
      }}
    >
      <span aria-hidden style={{ width: 10, height: 10, borderRadius: "50%", background: "var(--md-sys-color-error)", flex: "none" }} />
      <button
        type="button"
        onClick={onOpen}
        className="qn-meeting-open"
      >
        {now.systemSound ? t("meeting:banner_both", { time: clock(elapsed) }) : t("meeting:banner_mic", { time: clock(elapsed) })}
      </button>
      {warning && (
        <span className="qn-text" style={{ fontSize: 13, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {warning}
        </span>
      )}
      <Button tone="error" onClick={onStop} disabled={stopping}>
        {t("meeting:stop")}
      </Button>
    </div>
  );
}
