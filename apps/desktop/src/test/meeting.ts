// The "Reunião" window's answers that several tests share: the recorder
// ready with nothing being recorded, and one meeting that already ended.
import type { Meeting, MeetingStatus } from "../lib/types";

/** The recorder explained and ready, with both sources and nothing being recorded. */
export const meetingReady: MeetingStatus = {
  recording: null,
  explained: true,
  microphone: true,
  systemSound: true,
  dictating: false,
  transcriber: false,
  maxSeconds: 4 * 3600,
  maxKeepDays: 90,
  maxTranscriptDays: 365,
  voices: false,
};

/** A meeting of 42 minutes that ended, with its sound kept for a week and no transcript. */
export const keptMeeting: Meeting = {
  id: "m0",
  startedAt: Date.UTC(2026, 11, 15, 9, 0),
  endedAt: Date.UTC(2026, 11, 15, 9, 42, 5),
  microphone: true,
  systemSound: true,
  consent: "{}",
  kept: true,
  deleteAfter: Date.UTC(2026, 11, 22, 9, 42, 5),
  seconds: 2525,
  lines: 0,
  transcriptIncomplete: false,
  transcriptDeleteAfter: null,
  transcriptKept: true,
};
