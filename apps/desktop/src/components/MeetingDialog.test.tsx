// The "Reunião" window and the notice on screen (phase 20, deliverable 5):
// the consent explanation comes first, the computer's sound needs its own
// confirmation for each meeting, the sound is discarded unless kept, and
// saving a kept meeting warns that the copy leaves the vault. And
// deliverable 6: what is said is written down only with a model, lines
// arrive live and show once, and the speakers' names are the person's.
import { act, cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Api } from "../lib/api";
import { ApiContext } from "../lib/context";
import type { Meeting, MeetingLine, MeetingNow, MeetingStatus, MeetingTranscript, NoteSummary, VoiceEvent } from "../lib/types";
import { t } from "../i18n";
import { flip } from "../test/switch";
import { pickSelect } from "../test/select";
import { keptMeeting, meetingReady } from "../test/meeting";
import { MeetingBanner, useMeetingNow } from "./MeetingBanner";
import { MeetingDialog, nextDeadline } from "./MeetingDialog";
import { mergeLines, voicesOf } from "./MeetingTranscript";
import { clock } from "../lib/clock";
import { parseIso } from "../lib/tasks";

/** Lets every save already queued go out: one full turn of the event loop. */
async function settle(): Promise<void> {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0));
  });
}

const ready = meetingReady;

const now: MeetingNow = {
  id: "m1",
  startedAt: Date.UTC(2026, 11, 16, 14, 0),
  systemSound: true,
  keepDays: 7,
  trouble: null,
  transcribing: false,
  transcriptTrouble: null,
  voicesTrouble: null,
};

const kept = keptMeeting;
/** The window open with `status` and `list`, and `extra` as the app's other calls. */
function show(
  status: MeetingStatus,
  list: Meeting[] = [],
  extra: Partial<Api> = {},
  onChanged: () => void = () => {},
  onMinutesStart: () => (made: NoteSummary) => void = () => () => {},
) {
  const api = { meetingStatus: () => Promise.resolve(status), meetingList: vi.fn().mockResolvedValue(list), ...extra } as unknown as Api;
  /** The window as the workspace holds it: always there, open or not. */
  const page = (open: boolean) => (
    <ApiContext.Provider value={api}>
      <MeetingDialog open={open} onClose={() => {}} onChanged={onChanged} onMinutesStart={onMinutesStart} />
    </ApiContext.Provider>
  );
  const { rerender } = render(page(true));
  /** Closes the window the way the workspace does, to the end of its closing animation. */
  const close = () => {
    rerender(page(false));
    const dialog = document.querySelector("md-dialog");
    if (!dialog) throw new Error("the meeting window is not on the page");
    fireEvent(dialog, new Event("closed"));
  };
  return Object.assign(api, { close });
}

const startButton = () => screen.findByShadowRole("button", { name: t("meeting:start") });

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("meeting window", () => {
  it("explains consent the first time and starts nothing until it is read", async () => {
    const meetingExplained = vi.fn().mockResolvedValue(undefined);
    show({ ...ready, explained: false }, [], { meetingExplained });
    await screen.findByShadowText(t("meeting:explain_consent"));
    expect(screen.queryByShadowRole("button", { name: t("meeting:start") })).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: t("meeting:explain_ok") }));
    await waitFor(() => expect(meetingExplained).toHaveBeenCalled());
  });

  it("records only the microphone and discards the sound by default", async () => {
    const meetingStart = vi.fn().mockResolvedValue(now);
    const onChanged = vi.fn();
    show(ready, [], { meetingStart }, onChanged);
    await screen.findByShadowText(t("meeting:discard_hint"));
    fireEvent.click(await startButton());
    await waitFor(() => expect(meetingStart).toHaveBeenCalledWith({ systemSound: false, systemConfirmed: false, keepDays: null, transcribe: false, transcriptDays: null }));
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
  });

  it("asks for this meeting's confirmation before the computer's sound, and keeps the days chosen", async () => {
    const meetingStart = vi.fn().mockResolvedValue(now);
    show(ready, [], { meetingStart });
    flip(await screen.findByShadowRole("switch", { name: t("meeting:system_switch") }), true);
    const confirm = await screen.findByShadowRole("checkbox", { name: t("meeting:system_confirm") });
    expect(((await startButton()) as HTMLButtonElement).disabled).toBe(true);
    flip(screen.getByShadowRole("switch", { name: t("meeting:keep_switch") }), true);
    await screen.findByShadowText(t("meeting:keep_hint", { count: 7 }));
    fireEvent.click(confirm);
    await waitFor(async () => expect(((await startButton()) as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(await startButton());
    await waitFor(() => expect(meetingStart).toHaveBeenCalledWith({ systemSound: true, systemConfirmed: true, keepDays: 7, transcribe: false, transcriptDays: null }));
  });

  it("cannot pick the computer's sound where this build has none, nor start during a dictation", async () => {
    show({ ...ready, systemSound: false, dictating: true });
    await screen.findByShadowText(t("meeting:system_unavailable"));
    await screen.findByShadowText(t("meeting:dictating"));
    expect(((await startButton()) as HTMLButtonElement).disabled).toBe(true);
  });

  it("shows the meeting being recorded, what went wrong, and stops it", async () => {
    const meetingStop = vi.fn().mockResolvedValue(null);
    const trouble = { code: "system_sound_none" };
    show({ ...ready, recording: { ...now, trouble } }, [], { meetingStop });
    await screen.findByShadowText(t("errors:system_sound_none"));
    expect(screen.queryByShadowRole("button", { name: t("meeting:start") })).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: t("meeting:stop") }));
    await waitFor(() => expect(meetingStop).toHaveBeenCalled());
  });

  it("lists kept and erased meetings, warns before saving outside the vault, and deletes", async () => {
    const meetingSaveWav = vi.fn().mockResolvedValue("/home/eu/Downloads/Reunião.wav");
    const meetingDelete = vi.fn().mockResolvedValue(undefined);
    const erased: Meeting = { ...kept, id: "m9", systemSound: false, kept: false, deleteAfter: null, seconds: 0 };
    show(ready, [kept, erased], { meetingSaveWav, meetingDelete });
    await screen.findByShadowText(t("meeting:list_title"));
    const rows = screen.getAllByShadowRole("group");
    const [first, second] = rows.filter((r) => r.getAttribute("aria-label"));
    expect(within(first).getByShadowText(/42:05/)).toBeTruthy();
    // An erased meeting has nothing to save.
    expect(within(second).queryByShadowRole("button", { name: t("meeting:save") })).toBeNull();
    within(second).getByShadowText(new RegExp(t("meeting:row_discarded")));
    fireEvent.click(within(first).getByShadowRole("button", { name: t("meeting:save") }));
    await screen.findByShadowText(t("meeting:save_warning"));
    expect(meetingSaveWav).not.toHaveBeenCalled();
    fireEvent.click(screen.getByShadowRole("button", { name: t("meeting:save_confirm") }));
    await waitFor(() => expect(meetingSaveWav).toHaveBeenCalledWith("m0", expect.stringMatching(/^Reunião \d{4}-\d{2}-\d{2} \d{2}h\d{2}$/)));
    await screen.findByShadowText(t("meeting:saved", { path: "/home/eu/Downloads/Reunião.wav" }));
    fireEvent.click(within(second).getByShadowRole("button", { name: t("meeting:delete") }));
    await waitFor(() => expect(meetingDelete).toHaveBeenCalledWith("m9"));
  });

  it("shows the newest list even when an older read answers last", async () => {
    const erased: Meeting = { ...kept, id: "m9", systemSound: false, kept: false, deleteAfter: null, seconds: 0 };
    let late: (list: Meeting[]) => void = () => {};
    const meetingList = vi
      .fn()
      .mockResolvedValueOnce([kept, erased])
      // The read after the first erase is slow and comes back with a list
      // that the second erase already made old.
      .mockReturnValueOnce(new Promise<Meeting[]>((r) => (late = r)))
      .mockResolvedValue([]);
    show(ready, [], { meetingList, meetingDelete: vi.fn().mockResolvedValue(undefined) });
    await screen.findByShadowText(t("meeting:list_title"));
    const [first, second] = screen.getAllByShadowRole("group").filter((r) => r.getAttribute("aria-label"));
    fireEvent.click(within(second).getByShadowRole("button", { name: t("meeting:delete") }));
    await waitFor(() => expect(meetingList).toHaveBeenCalledTimes(2));
    fireEvent.click(within(first).getByShadowRole("button", { name: t("meeting:delete") }));
    await waitFor(() => expect(meetingList).toHaveBeenCalledTimes(3));
    await waitFor(() => expect(screen.queryAllByShadowRole("group").filter((r) => r.getAttribute("aria-label"))).toHaveLength(0));
    await act(async () => late([kept]));
    expect(screen.queryAllByShadowRole("group").filter((r) => r.getAttribute("aria-label"))).toHaveLength(0);
  });

  it("keeps an older list when the read after a meeting starts fails", async () => {
    // The window opens before the status arrives: the first read goes out,
    // then the status shows a meeting being recorded and a second read goes
    // out and fails. The first answer, when it comes, is still shown.
    let late: (list: Meeting[]) => void = () => {};
    const meetingList = vi
      .fn()
      .mockReturnValueOnce(new Promise<Meeting[]>((r) => (late = r)))
      .mockRejectedValue(new Error("disk busy"));
    show({ ...ready, recording: now }, [], { meetingList });
    await waitFor(() => expect(meetingList).toHaveBeenCalledTimes(2));
    await act(async () => late([kept]));
    expect(await screen.findByShadowText(t("meeting:list_title"))).toBeTruthy();
    expect(screen.getAllByShadowRole("group").filter((r) => r.getAttribute("aria-label"))).toHaveLength(1);
  });

  it("clears an older read's error once a newer list arrives", async () => {
    // The first read fails while the second, sent when the status shows a
    // meeting being recorded, is still on its way; its list then replaces
    // the error.
    let fail: (e: Error) => void = () => {};
    let late: (list: Meeting[]) => void = () => {};
    const meetingList = vi
      .fn()
      .mockReturnValueOnce(new Promise<Meeting[]>((_, no) => (fail = no)))
      .mockReturnValueOnce(new Promise<Meeting[]>((r) => (late = r)));
    show({ ...ready, recording: now }, [], { meetingList });
    await waitFor(() => expect(meetingList).toHaveBeenCalledTimes(2));
    await act(async () => fail(new Error("disk busy")));
    expect(await screen.findByShadowText("disk busy")).toBeTruthy();
    await act(async () => late([kept]));
    expect(await screen.findByShadowText(t("meeting:list_title"))).toBeTruthy();
    expect(screen.queryByShadowText("disk busy")).toBeNull();
  });
});

/** A line said on `source` at `second`, by voice `speaker` (0, the channel as a whole, unless told apart). */
const line = (source: 0 | 1, second: number, text: string, speaker = 0): MeetingLine => ({ source, speaker, startMs: second * 1000, endMs: second * 1000 + 900, text });

/** The app's events, which a test sends by hand with the returned function. */
function voice() {
  let send: (e: VoiceEvent) => void = () => {};
  const onVoice = vi.fn((cb: (e: VoiceEvent) => void) => {
    send = cb;
    return Promise.resolve(() => {});
  });
  return { onVoice, send: (e: VoiceEvent) => act(async () => send(e)) };
}

/** The transcript's lines as shown, in order. */
async function shownLines() {
  const log = await screen.findByShadowRole("log", { name: t("meeting:transcript_label") });
  return Array.from(log.querySelectorAll("p")).map((p) => p.textContent);
}

/** Opens the saved one-line transcript of the kept meeting, with names saved through `meetingSpeakerName`. */
async function openOneLine(meetingSpeakerName: Api["meetingSpeakerName"]) {
  const meetingTranscript = vi.fn().mockResolvedValue({ lines: [line(0, 1, "oi")], speakers: [] });
  show(ready, [{ ...kept, lines: 1 }], { meetingTranscript, meetingSpeakerName });
  fireEvent.click(await screen.findByShadowRole("button", { name: t("meeting:transcript_show") }));
}

/** The kept meeting with two lines whose transcript's day is `day`, as listed before it went. */
const dueOn = (day: number): Meeting[] => [{ ...kept, lines: 2, deleteAfter: day + 600_000, transcriptDeleteAfter: day }];
/** The same meeting as listed after its day erased the transcript. */
const erasedOn = (day: number): Meeting[] => [{ ...kept, lines: 0, deleteAfter: day + 600_000, transcriptDeleteAfter: day, transcriptKept: false }];

/** Runs `body` with timers the test moves, which also follow the real clock; real ones come back after. */
async function withClock(body: () => Promise<void>) {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  try {
    await body();
  } finally {
    vi.useRealTimers();
  }
}

/** Lets the effects waiting to run arm their timers, then moves the clock `ms` on. */
async function advance(ms: number) {
  await act(async () => {});
  await act(async () => vi.advanceTimersByTime(ms));
}

/** Waits until the first row says its transcript went. */
async function rowSaysErased() {
  const row = (await screen.findAllByShadowRole("group"))[0];
  await waitFor(() => within(row).getByShadowText(new RegExp(t("meeting:row_text_erased"))));
}

describe("meeting transcript", () => {
  it("can't be asked for without a voice model, and is sent when asked", async () => {
    show(ready);
    const sw = await screen.findByShadowRole("switch", { name: t("meeting:transcribe_switch") });
    expect(sw.hasAttribute("disabled")).toBe(true);
    await screen.findByShadowText(t("meeting:transcribe_no_model"));
    cleanup();
    const meetingStart = vi.fn().mockResolvedValue(now);
    show({ ...ready, transcriber: true }, [], { meetingStart });
    await screen.findByShadowText(t("meeting:transcribe_hint"));
    flip(await screen.findByShadowRole("switch", { name: t("meeting:transcribe_switch") }), true);
    fireEvent.click(await startButton());
    await waitFor(() => expect(meetingStart).toHaveBeenCalledWith({ systemSound: false, systemConfirmed: false, keepDays: null, transcribe: true, transcriptDays: null }));
  });

  it("gives the transcript the deadline chosen, kept until the meeting is deleted by default", async () => {
    const meetingStart = vi.fn().mockResolvedValue(now);
    show({ ...ready, transcriber: true, maxTranscriptDays: 90 }, [], { meetingStart });
    expect(screen.queryByShadowText(t("meeting:transcript_days_label"))).toBeNull();
    flip(await screen.findByShadowRole("switch", { name: t("meeting:transcribe_switch") }), true);
    await waitFor(() => expect(document.body.querySelector("md-outlined-select")).not.toBeNull());
    await pickSelect(document.body, "30");
    await screen.findByShadowText(t("meeting:transcript_days_hint", { count: 30 }));
    fireEvent.click(await startButton());
    await waitFor(() =>
      expect(meetingStart).toHaveBeenCalledWith({ systemSound: false, systemConfirmed: false, keepDays: null, transcribe: true, transcriptDays: 30 }),
    );
  });

  it("shows the lines of the meeting being recorded as they come, each once, by who spoke", async () => {
    const { onVoice, send } = voice();
    const written: MeetingTranscript = { lines: [line(0, 0, "bom dia")], speakers: [{ source: 1, speaker: 0, name: "Equipe" }] };
    const meetingTranscript = vi.fn().mockResolvedValue(written);
    show({ ...ready, recording: { ...now, transcribing: true } }, [], { onVoice, meetingTranscript });
    await waitFor(() => expect(meetingTranscript).toHaveBeenCalledWith("m1"));
    expect(onVoice.mock.invocationCallOrder[0]).toBeLessThan(meetingTranscript.mock.invocationCallOrder[0]);
    await waitFor(async () => expect(await shownLines()).toEqual([`0:00 ${t("meeting:speaker_you")}: bom dia`]));
    // A line already read comes again live with a new one; another
    // meeting's lines are not this one's.
    await send({ kind: "meeting_lines", meeting: "m1", lines: [line(0, 0, "bom dia"), line(1, 3, "olá")] });
    await send({ kind: "meeting_lines", meeting: "m2", lines: [line(1, 4, "de outra")] });
    expect(await shownLines()).toEqual([`0:00 ${t("meeting:speaker_you")}: bom dia`, "0:03 Equipe: olá"]);
  });

  it("saves a speaker's name when the field is left, only when it changed", async () => {
    const meetingSpeakerName = vi.fn().mockResolvedValue(undefined);
    const meetingTranscript = vi.fn().mockResolvedValue({ lines: [line(0, 61, "pauta")], speakers: [] });
    const done: Meeting = { ...kept, lines: 1 };
    show(ready, [done], { meetingTranscript, meetingSpeakerName });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("meeting:transcript_show") }));
    expect(await shownLines()).toEqual([`1:01 ${t("meeting:speaker_you")}: pauta`]);
    within(screen.getAllByShadowRole("group")[0]).getByShadowText(new RegExp(t("meeting:row_lines", { count: 1 })));
    const field = await screen.findByShadowRole("textbox", { name: t("meeting:speaker_mic") });
    fireEvent.focusOut(field);
    expect(meetingSpeakerName).not.toHaveBeenCalled();
    fireEvent.input(field, { target: { value: "  Ana " } });
    fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() => expect(meetingSpeakerName).toHaveBeenCalledWith("m0", 0, 0, "Ana"));
    await waitFor(async () => expect(await shownLines()).toEqual(["1:01 Ana: pauta"]));
  });

  it("does not save a name on the Enter that ends a composed character", async () => {
    const meetingSpeakerName = vi.fn().mockResolvedValue(undefined);
    await openOneLine(meetingSpeakerName);
    const field = await screen.findByShadowRole("textbox", { name: t("meeting:speaker_mic") });
    fireEvent.input(field, { target: { value: "Jo" } });
    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    // A save goes out on a later turn of the event loop: waited for, so a
    // save the composing Enter wrongly queued would show here.
    await settle();
    expect(meetingSpeakerName).not.toHaveBeenCalled();
    fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() => expect(meetingSpeakerName).toHaveBeenCalledWith("m0", 0, 0, "Jo"));
    await settle();
    expect(meetingSpeakerName).toHaveBeenCalledTimes(1);
  });

  it("keeps each channel's save error to itself", async () => {
    const meetingSpeakerName = vi.fn((_: string, source: number) => (source === 0 ? Promise.reject(new Error("disco cheio")) : Promise.resolve()));
    await openOneLine(meetingSpeakerName);
    const mic = await screen.findByShadowRole("textbox", { name: t("meeting:speaker_mic") });
    fireEvent.input(mic, { target: { value: "Ana" } });
    fireEvent.keyDown(mic, { key: "Enter" });
    expect(await screen.findByShadowText("disco cheio")).toBeTruthy();
    const system = screen.getByShadowRole("textbox", { name: t("meeting:speaker_system") });
    fireEvent.input(system, { target: { value: "Equipe" } });
    fireEvent.keyDown(system, { key: "Enter" });
    await waitFor(() => expect(meetingSpeakerName).toHaveBeenCalledWith("m0", 1, 0, "Equipe"));
    await waitFor(async () => expect(await shownLines()).toEqual([`0:01 ${t("meeting:speaker_you")}: oi`]));
    expect(screen.getByShadowText("disco cheio")).toBeTruthy();
    // The failed name is sent again on the next Enter, though unchanged.
    fireEvent.keyDown(mic, { key: "Enter" });
    await waitFor(() => expect(meetingSpeakerName.mock.calls.filter((c) => c[1] === 0)).toHaveLength(2));
  });

  it("sends a name cleared while the one before is still being saved, in order", async () => {
    let land: () => void = () => {};
    const meetingSpeakerName = vi
      .fn()
      .mockImplementationOnce(() => new Promise<void>((r) => (land = r)))
      .mockResolvedValue(undefined);
    await openOneLine(meetingSpeakerName);
    const field = await screen.findByShadowRole("textbox", { name: t("meeting:speaker_mic") });
    fireEvent.input(field, { target: { value: "Ana" } });
    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.input(field, { target: { value: "" } });
    fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() => expect(meetingSpeakerName).toHaveBeenCalledTimes(1));
    expect((field as HTMLInputElement).value).toBe("");
    await act(async () => land());
    await waitFor(() => expect(meetingSpeakerName).toHaveBeenLastCalledWith("m0", 0, 0, ""));
    expect(meetingSpeakerName).toHaveBeenCalledTimes(2);
    await waitFor(async () => expect(await shownLines()).toEqual([`0:01 ${t("meeting:speaker_you")}: oi`]));
    expect((field as HTMLInputElement).value).toBe("");
  });

  it("reads a transcript opened again only after a name being saved has landed", async () => {
    let land: () => void = () => {};
    const meetingSpeakerName = vi.fn(() => new Promise<void>((r) => (land = r)));
    const meetingTranscript = vi.fn().mockResolvedValue({ lines: [line(0, 1, "oi")], speakers: [] });
    show(ready, [{ ...kept, lines: 1 }], { meetingTranscript, meetingSpeakerName });
    const toggle = async () => fireEvent.click(await screen.findByShadowRole("button", { name: new RegExp(`^(${t("meeting:transcript_show")}|${t("meeting:transcript_hide")})$`) }));
    await toggle();
    const field = await screen.findByShadowRole("textbox", { name: t("meeting:speaker_mic") });
    fireEvent.input(field, { target: { value: "Ana" } });
    fireEvent.keyDown(field, { key: "Enter" });
    await toggle();
    meetingTranscript.mockResolvedValue({ lines: [line(0, 1, "oi")], speakers: [{ source: 0, speaker: 0, name: "Ana" }] });
    await toggle();
    await act(async () => {});
    expect(meetingTranscript).toHaveBeenCalledTimes(1);
    await act(async () => land());
    await waitFor(() => expect(meetingTranscript).toHaveBeenCalledTimes(2));
    await waitFor(async () => expect(await shownLines()).toEqual(["0:01 Ana: oi"]));
  });

  it("says when new lines can't arrive live and listens again on request", async () => {
    const onVoice = vi.fn().mockRejectedValueOnce(new Error("sem canal")).mockResolvedValue(() => {});
    const meetingTranscript = vi.fn().mockResolvedValue({ lines: [], speakers: [] });
    show({ ...ready, recording: { ...now, transcribing: true } }, [], { onVoice, meetingTranscript });
    expect(await screen.findByShadowText(t("meeting:transcript_live_failed", { cause: "sem canal" }))).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: t("meeting:transcript_retry") }));
    await waitFor(() => expect(onVoice).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByShadowText(t("meeting:transcript_live_failed", { cause: "sem canal" }))).toBeNull());
  });

  it("says in the list until when a transcript is kept, and that it went", async () => {
    const until = Date.UTC(2027, 0, 10, 9, 0);
    show(ready, [
      { ...kept, id: "a", lines: 2, transcriptDeleteAfter: until },
      { ...kept, id: "b", startedAt: kept.startedAt - 1, transcriptDeleteAfter: until, transcriptKept: false },
    ]);
    const [a, b] = await screen.findAllByShadowRole("group");
    within(a).getByShadowText(new RegExp(t("meeting:row_text_until", { date: "DATE" }).replace("DATE", ".+")));
    expect(within(a).queryByShadowText(new RegExp(t("meeting:row_text_erased")))).toBeNull();
    within(b).getByShadowText(new RegExp(t("meeting:row_text_erased")));
    expect(within(b).queryByShadowRole("button", { name: t("meeting:transcript_show") })).toBeNull();
  });

  it("reads the list again when a transcript's day comes while the window is open", async () => {
    const soon = Date.now() + 150;
    const meetingList = vi
      .fn()
      .mockResolvedValueOnce([{ ...kept, lines: 2, deleteAfter: soon + 60_000, transcriptDeleteAfter: soon }])
      .mockResolvedValue([{ ...kept, lines: 0, deleteAfter: soon + 60_000, transcriptDeleteAfter: soon, transcriptKept: false }]);
    show(ready, [], { meetingList });
    await screen.findByShadowRole("button", { name: t("meeting:transcript_show") });
    await waitFor(() => expect(meetingList).toHaveBeenCalledTimes(2));
    const row = (await screen.findAllByShadowRole("group"))[0];
    await waitFor(() => within(row).getByShadowText(new RegExp(t("meeting:row_text_erased"))));
    expect(within(row).queryByShadowRole("button", { name: t("meeting:transcript_show") })).toBeNull();
  });

  it("finds the nearest day still to come among kept sounds and transcripts of ended meetings", () => {
    const now = 1_000;
    const live = { ...kept, endedAt: null, deleteAfter: 1_100 };
    const gone = { ...kept, kept: false, deleteAfter: 1_200, transcriptKept: false, transcriptDeleteAfter: 1_300 };
    expect(nextDeadline([live, gone], now)).toBeNull();
    expect(nextDeadline([gone, { ...kept, deleteAfter: 5_000, transcriptDeleteAfter: 2_000 }, { ...kept, deleteAfter: 3_000 }], now)).toBe(2_000);
    // One still listed as kept past its day is read again shortly, not never.
    const overdue = { ...kept, deleteAfter: 900_000, transcriptDeleteAfter: 950 };
    expect(nextDeadline([live, gone, overdue], now)).toBe(now + 5_000);
    expect(nextDeadline([overdue, { ...kept, deleteAfter: 2_000, transcriptDeleteAfter: 3_000 }], now)).toBe(2_000);
  });

  it("reads the list again when it still shows a transcript past its day", () =>
    withClock(async () => {
      const past = Date.now() - 1;
      const meetingList = vi.fn().mockResolvedValueOnce(dueOn(past)).mockResolvedValue(erasedOn(past));
      show(ready, [], { meetingList });
      await screen.findAllByShadowRole("group");
      // Past its day, it is not offered even before the list says it went.
      expect(screen.queryByShadowRole("button", { name: t("meeting:transcript_show") })).toBeNull();
      // The read again waits a moment, not the next day that never comes.
      await act(async () => {});
      expect(meetingList).toHaveBeenCalledTimes(1);
      await advance(5_000);
      await waitFor(() => expect(meetingList).toHaveBeenCalledTimes(2));
      await rowSaysErased();
    }));


  it("tries again when the read at a transcript's day fails", () =>
    withClock(async () => {
      const soon = Date.now() + 1_000;
      const meetingList = vi
        .fn()
        .mockResolvedValueOnce(dueOn(soon))
        .mockRejectedValueOnce(new Error("cofre ocupado"))
        .mockResolvedValue(erasedOn(soon));
      show(ready, [], { meetingList });
      await screen.findByShadowRole("button", { name: t("meeting:transcript_show") });
      await advance(1_000);
      await waitFor(() => expect(meetingList).toHaveBeenCalledTimes(2));
      await advance(5_000);
      await waitFor(() => expect(meetingList).toHaveBeenCalledTimes(3));
      await rowSaysErased();
    }));

  it("stops showing an open transcript when its day comes, even if the list can't be read again", () =>
    withClock(async () => {
      const soon = Date.now() + 1_000;
      const meetingList = vi
        .fn()
        .mockResolvedValueOnce([{ ...kept, lines: 1, deleteAfter: soon + 600_000, transcriptDeleteAfter: soon }])
        .mockRejectedValue(new Error("cofre ocupado"));
      const meetingTranscript = vi.fn().mockResolvedValue({ lines: [line(0, 1, "oi")], speakers: [] });
      show(ready, [], { meetingList, meetingTranscript });
      fireEvent.click(await screen.findByShadowRole("button", { name: t("meeting:transcript_show") }));
      expect(await shownLines()).toEqual(["0:01 Você: oi"]);
      await advance(1_000);
      await waitFor(() => expect(screen.queryByShadowRole("log", { name: t("meeting:transcript_label") })).toBeNull());
      expect(screen.queryByShadowRole("button", { name: t("meeting:transcript_show") })).toBeNull();
      expect(screen.queryByShadowRole("button", { name: t("meeting:minutes_make") })).toBeNull();
    }));

  it("marks in the list a transcript that lost lines", async () => {
    show(ready, [{ ...kept, lines: 3, transcriptIncomplete: true }]);
    const row = (await screen.findAllByShadowRole("group"))[0];
    within(row).getByShadowText(new RegExp(t("meeting:row_incomplete")));
  });

  it("says whether the computer's voices will be told apart, only for a transcribed meeting with its sound", async () => {
    show({ ...ready, transcriber: true });
    flip(await screen.findByShadowRole("switch", { name: t("meeting:transcribe_switch") }), true);
    expect(screen.queryByShadowText(t("meeting:voices_no_model"))).toBeNull();
    flip(screen.getByShadowRole("switch", { name: t("meeting:system_switch") }), true);
    expect(await screen.findByShadowText(t("meeting:voices_no_model"))).toBeTruthy();
    cleanup();
    show({ ...ready, transcriber: true, voices: true });
    flip(await screen.findByShadowRole("switch", { name: t("meeting:transcribe_switch") }), true);
    flip(screen.getByShadowRole("switch", { name: t("meeting:system_switch") }), true);
    expect(await screen.findByShadowText(t("meeting:voices_hint"))).toBeTruthy();
  });

  it("numbers the computer's voices as they were told apart and saves each one's name", async () => {
    const meetingSpeakerName = vi.fn().mockResolvedValue(undefined);
    const lines = [line(0, 1, "oi"), line(1, 2, "bom dia", 1), line(1, 5, "tudo bem", 2), line(1, 7, "curto")];
    const meetingTranscript = vi.fn().mockResolvedValue({ lines, speakers: [{ source: 1, speaker: 2, name: "Rui" }] });
    show(ready, [{ ...kept, lines: 4 }], { meetingTranscript, meetingSpeakerName });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("meeting:transcript_show") }));
    const other1 = t("meeting:speaker_other_n", { n: 1 });
    expect(await shownLines()).toEqual([`0:01 ${t("meeting:speaker_you")}: oi`, `0:02 ${other1}: bom dia`, "0:05 Rui: tudo bem", `0:07 ${t("meeting:speaker_others")}: curto`]);
    const field = screen.getByShadowRole("textbox", { name: other1 });
    fireEvent.input(field, { target: { value: "Bia" } });
    fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() => expect(meetingSpeakerName).toHaveBeenCalledWith("m0", 1, 1, "Bia"));
    await waitFor(async () => expect((await shownLines())[1]).toBe("0:02 Bia: bom dia"));
    expect((screen.getByShadowRole("textbox", { name: t("meeting:speaker_other_n", { n: 2 }) }) as HTMLInputElement).value).toBe("Rui");
  });

  it("shows while recording why the computer's voices are not told apart", async () => {
    const meetingTranscript = vi.fn().mockResolvedValue({ lines: [], speakers: [] });
    const trouble = { code: "meeting_voices_failed", cause: { code: "voices_load_failed", params: { detail: "arquivo corrompido" } } };
    const { onVoice } = voice();
    show({ ...ready, recording: { ...now, transcribing: true, voicesTrouble: trouble } }, [], { onVoice, meetingTranscript });
    expect(await screen.findByShadowText(new RegExp("arquivo corrompido"))).toBeTruthy();
  });

  it("gives a field to the microphone, the computer's sound and each voice heard or named on it", () => {
    const lines = [line(1, 1, "a", 3), line(0, 2, "b"), line(1, 3, "c", 1), line(1, 4, "d", 3)];
    expect(voicesOf(lines, ["1:5", "0:0"], true)).toEqual([
      { source: 0, speaker: 0 },
      { source: 1, speaker: 0 },
      { source: 1, speaker: 1 },
      { source: 1, speaker: 3 },
      { source: 1, speaker: 5 },
    ]);
    expect(voicesOf([line(0, 1, "a")], [], false)).toEqual([{ source: 0, speaker: 0 }]);
  });

  it("puts a line said live and read once in its place by time", () => {
    const a = line(0, 1, "a");
    const b = line(1, 1, "b");
    const c = line(0, 2, "c");
    expect(mergeLines([a, c], [b, a])).toEqual([a, b, c]);
    const same = [a];
    expect(mergeLines(same, [a])).toBe(same);
  });
});

describe("meeting minutes", () => {
  const made = { id: "n9", folder_id: null, title: "Reunião" } as unknown as NoteSummary;
  const transcribedMeeting: Meeting = { ...kept, lines: 4 };

  it("is offered only for an ended meeting with a transcript", async () => {
    show(ready, [kept, { ...transcribedMeeting, id: "m2", endedAt: null }]);
    await screen.findAllByShadowRole("group");
    expect(screen.queryByShadowRole("button", { name: t("meeting:minutes_make") })).toBeNull();
  });

  it("asks for the minutes with a title in the window's language and hands the new note over", async () => {
    const meetingSummarize = vi.fn().mockResolvedValue(made);
    const onNoteMade = vi.fn();
    show(ready, [transcribedMeeting], { meetingSummarize }, () => {}, () => onNoteMade);
    fireEvent.click(await screen.findByShadowRole("button", { name: t("meeting:minutes_make") }));
    await waitFor(() => expect(onNoteMade).toHaveBeenCalledWith(made));
    const [id, title, locale, began, tag] = meetingSummarize.mock.calls[0];
    expect(id).toBe("m0");
    expect(title).toMatch(new RegExp(`^${t("meeting:minutes_title", { date: "" }).replace(/\s+$/, "")}`));
    expect(typeof locale).toBe("string");
    // The day the meeting began on this device, and how far into it.
    expect(parseIso(began.day).getTime() + began.msOfDay).toBe(transcribedMeeting.startedAt);
    expect(began.msOfDay).toBeLessThan(25 * 3_600_000);
    expect(typeof tag).toBe("number");
  });

  /** Opens the window and starts the minutes, whose answer waits on the returned `settle`. */
  async function startMinutes() {
    let settle: { done: (n: NoteSummary) => void; fail: (e: unknown) => void } = { done: () => {}, fail: () => {} };
    const meetingSummarize = vi.fn().mockReturnValue(new Promise<NoteSummary>((done, fail) => (settle = { done, fail })));
    const askCancel = vi.fn().mockResolvedValue(undefined);
    const onNoteMade = vi.fn();
    const onMinutesStart = vi.fn(() => onNoteMade);
    const { close } = show(ready, [transcribedMeeting], { meetingSummarize, askCancel }, () => {}, onMinutesStart);
    fireEvent.click(await screen.findByShadowRole("button", { name: t("meeting:minutes_make") }));
    await waitFor(() => expect(meetingSummarize).toHaveBeenCalled());
    return { meetingSummarize, askCancel, onNoteMade, onMinutesStart, close, settle: () => settle };
  }

  it("asks the workspace for the hand-over when the minutes start, not when the note comes", async () => {
    // The workspace judges whether to open the note by where the person
    // was when the summary began, so its receiver is taken then, once.
    const { onMinutesStart, onNoteMade, settle } = await startMinutes();
    expect(onMinutesStart).toHaveBeenCalledTimes(1);
    await act(async () => settle().done(made));
    expect(onMinutesStart).toHaveBeenCalledTimes(1);
    expect(onNoteMade).toHaveBeenCalledWith(made);
  });

  it("stops the job it started, and a stop is no error", async () => {
    const { meetingSummarize, askCancel, onNoteMade, settle } = await startMinutes();
    screen.getByShadowText(t("meeting:minutes_running"));
    fireEvent.click(await screen.findByShadowRole("button", { name: t("meeting:minutes_stop") }));
    expect(askCancel).toHaveBeenCalledWith(meetingSummarize.mock.calls[0][4]);
    await act(async () => settle().fail({ code: "question_cancelled", params: {} }));
    await screen.findByShadowRole("button", { name: t("meeting:minutes_make") });
    expect(screen.queryByShadowRole("alert")).toBeNull();
    expect(onNoteMade).not.toHaveBeenCalled();
  });

  it("keeps the stop of a running job when the transcript goes meanwhile", () =>
    withClock(async () => {
      const soon = Date.now() + 1_000;
      const meeting = { ...transcribedMeeting, transcriptDeleteAfter: soon };
      const meetingList = vi
        .fn()
        .mockResolvedValueOnce([meeting])
        .mockResolvedValue([{ ...meeting, lines: 0, transcriptKept: false }]);
      const meetingSummarize = vi.fn().mockReturnValue(new Promise<NoteSummary>(() => {}));
      const askCancel = vi.fn().mockResolvedValue(undefined);
      show(ready, [], { meetingList, meetingSummarize, askCancel });
      fireEvent.click(await screen.findByShadowRole("button", { name: t("meeting:minutes_make") }));
      await waitFor(() => expect(meetingSummarize).toHaveBeenCalled());
      await advance(1_000);
      await waitFor(() => expect(meetingList).toHaveBeenCalledTimes(2));
      fireEvent.click(await screen.findByShadowRole("button", { name: t("meeting:minutes_stop") }));
      expect(askCancel).toHaveBeenCalledWith(meetingSummarize.mock.calls[0][4]);
    }));

  it("hands over a note made after the window closed", async () => {
    const { meetingSummarize, askCancel, onNoteMade, close, settle } = await startMinutes();
    // The window closes while the note is being written; the note is made all the same.
    close();
    expect(screen.queryByShadowRole("button", { name: t("meeting:minutes_stop") })).toBeNull();
    expect(askCancel).toHaveBeenCalledWith(meetingSummarize.mock.calls[0][4]);
    await act(async () => settle().done(made));
    expect(onNoteMade).toHaveBeenCalledWith(made);
  });

  it("hands nothing to a workspace that is gone", async () => {
    const { onNoteMade, settle } = await startMinutes();
    // The whole page goes (the vault locked): nobody is left to show the note.
    cleanup();
    await act(async () => settle().done(made));
    expect(onNoteMade).not.toHaveBeenCalled();
  });

  it("says why no note was made", async () => {
    const meetingSummarize = vi.fn().mockRejectedValue({ code: "minutes_nothing", params: {} });
    show(ready, [transcribedMeeting], { meetingSummarize });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("meeting:minutes_make") }));
    await screen.findByShadowText(t("errors:minutes_nothing"));
  });
});

describe("meeting clock", () => {
  it("counts minutes, and hours past the first", () => {
    expect(clock(0)).toBe("0:00");
    expect(clock(65.9)).toBe("1:05");
    expect(clock(3729)).toBe("1:02:09");
  });
});

/** The hook on a page that shows the notice while a meeting is recorded. */
function Page({ api }: { api: Api }) {
  const m = useMeetingNow(api);
  return m.now ? <MeetingBanner now={m.now} onOpen={() => {}} onStop={() => {}} /> : null;
}

describe("meeting notice", () => {
  it("stays on screen with the time recorded until the meeting ends", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
    vi.setSystemTime(now.startedAt + 65_000);
    const meetingStatus = vi
      .fn()
      .mockResolvedValueOnce({ ...ready, recording: now })
      .mockResolvedValue({ ...ready, recording: null });
    render(<Page api={{ meetingStatus } as unknown as Api} />);
    await act(async () => {});
    expect(screen.getByShadowText(t("meeting:banner_both", { time: "1:05" }))).toBeTruthy();
    await act(async () => {
      vi.advanceTimersByTime(1000);
    });
    expect(screen.getByShadowText(t("meeting:banner_both", { time: "1:06" }))).toBeTruthy();
    // The next read finds the meeting ended (the vault was locked): the notice goes.
    await act(async () => {
      vi.advanceTimersByTime(2000);
    });
    expect(screen.queryByShadowRole("status", { name: t("meeting:banner_label") })).toBeNull();
  });

  it("says when lines of the transcript are missing, after any trouble with the sound", async () => {
    const lost = { code: "transcription_failed" };
    const { rerender } = render(<MeetingBanner now={{ ...now, transcriptTrouble: lost }} onOpen={() => {}} onStop={() => {}} />);
    expect(await screen.findByShadowText(t("errors:transcription_failed"))).toBeTruthy();
    rerender(<MeetingBanner now={{ ...now, trouble: { code: "system_sound_none" }, transcriptTrouble: lost }} onOpen={() => {}} onStop={() => {}} />);
    // Both show, the sound's first.
    expect(await screen.findByShadowText(`${t("errors:system_sound_none")} · ${t("errors:transcription_failed")}`)).toBeTruthy();
  });

  it("puts the voices not told apart after the sound and the missing lines", async () => {
    const voices = { code: "meeting_voices_failed", cause: { code: "voices_load_failed", params: { detail: "x" } } };
    render(<MeetingBanner now={{ ...now, transcriptTrouble: { code: "transcription_failed" }, voicesTrouble: voices }} onOpen={() => {}} onStop={() => {}} />);
    const expected = `${t("errors:transcription_failed")} · ${t("errors:meeting_voices_failed", { cause: t("errors:voices_load_failed", { detail: "x" }) })}`;
    expect(await screen.findByShadowText(expected)).toBeTruthy();
  });

  it("lets the stop be pressed once until it is answered", async () => {
    const onStop = vi.fn();
    const { rerender } = render(<MeetingBanner now={now} onOpen={() => {}} onStop={onStop} stopping />);
    const stop = () => screen.findByShadowRole("button", { name: t("meeting:stop") });
    expect(((await stop()) as HTMLButtonElement).disabled).toBe(true);
    rerender(<MeetingBanner now={now} onOpen={() => {}} onStop={onStop} />);
    expect(((await stop()) as HTMLButtonElement).disabled).toBe(false);
    fireEvent.click(await stop());
    expect(onStop).toHaveBeenCalledTimes(1);
  });
});
