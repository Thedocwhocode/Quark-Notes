// The "Reunião" window and the notice on screen (phase 20, deliverable 5):
// the consent explanation comes first, the computer's sound needs its own
// confirmation for each meeting, the sound is discarded unless kept, and
// saving a kept meeting warns that the copy leaves the vault.
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen, within } from "shadow-dom-testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Api } from "../lib/api";
import { ApiContext } from "../lib/context";
import type { Meeting, MeetingNow, MeetingStatus } from "../lib/types";
import { t } from "../i18n";
import { flip } from "../test/switch";
import { MeetingBanner, useMeetingNow } from "./MeetingBanner";
import { MeetingDialog, clock } from "./MeetingDialog";

const ready: MeetingStatus = {
  recording: null,
  explained: true,
  microphone: true,
  systemSound: true,
  dictating: false,
  maxSeconds: 4 * 3600,
  maxKeepDays: 90,
};

const now: MeetingNow = { id: "m1", startedAt: Date.UTC(2026, 11, 16, 14, 0), systemSound: true, keepDays: 7, trouble: null };

const kept: Meeting = {
  id: "m0",
  startedAt: Date.UTC(2026, 11, 15, 9, 0),
  endedAt: Date.UTC(2026, 11, 15, 9, 42, 5),
  microphone: true,
  systemSound: true,
  consent: "{}",
  kept: true,
  deleteAfter: Date.UTC(2026, 11, 22, 9, 42, 5),
  seconds: 2525,
};

/** The window open with `status` and `list`, and `extra` as the app's other calls. */
function show(status: MeetingStatus, list: Meeting[] = [], extra: Partial<Api> = {}, onChanged: () => void = () => {}) {
  const api = { meetingStatus: () => Promise.resolve(status), meetingList: vi.fn().mockResolvedValue(list), ...extra } as unknown as Api;
  render(
    <ApiContext.Provider value={api}>
      <MeetingDialog open onClose={() => {}} onChanged={onChanged} />
    </ApiContext.Provider>,
  );
  return api;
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
    await waitFor(() => expect(meetingStart).toHaveBeenCalledWith({ systemSound: false, systemConfirmed: false, keepDays: null }));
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
    await waitFor(() => expect(meetingStart).toHaveBeenCalledWith({ systemSound: true, systemConfirmed: true, keepDays: 7 }));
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
