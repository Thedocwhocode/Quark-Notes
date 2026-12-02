import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { Outline, SummaryField, SummaryMade, SummaryView } from "../lib/types";
import { t } from "../i18n";
import { SummaryPanel, madeText } from "./SummaryPanel";

function field(key: string, text = "", page: number | null = null, quote = "", by_person = false): SummaryField {
  return { key, text, page, quote, by_person };
}

const picot: SummaryView = {
  outline: "picot",
  fields: [
    field("population", "Adults with septic shock", 1, "adults with septic shock"),
    field("intervention", "Early vasopressin", 1, "early vasopressin"),
    field("comparison"),
    field("outcome", "28-day mortality", 2, "28-day mortality"),
    field("time"),
  ],
};

const made = (summary: SummaryView, extra: Partial<SummaryMade> = {}): SummaryMade => ({
  summary,
  dropped: [],
  kept_yours: [],
  study: null,
  ...extra,
});

function panel(
  extra: Partial<Api>,
  {
    summary = null as SummaryView | null,
    canRead = true,
    readOnly = false,
    noModel = false,
    disabled = false,
  } = {},
) {
  const onRunning = vi.fn();
  const onStudy = vi.fn();
  const api = {
    summaryGet: vi.fn().mockResolvedValue(summary),
    askCancel: vi.fn().mockResolvedValue(undefined),
    onAsk: () => Promise.resolve(() => {}),
    ...extra,
  } as unknown as Api;
  const view = render(
    <ApiContext.Provider value={api}>
      <SummaryPanel
        noteId="n1"
        version={0}
        readOnly={readOnly}
        canRead={canRead}
        noModel={noModel}
        cloud={false}
        disabled={disabled}
        onRunning={onRunning}
        onStudy={onStudy}
      />
    </ApiContext.Provider>,
  );
  return { api, view, onRunning, onStudy };
}

async function makeButton() {
  const b = await screen.findByShadowRole("button", { name: t("summary:make") });
  await waitFor(() => expect(b.hasAttribute("disabled")).toBe(false));
  return b;
}

/** Picks `value` in the outline select (jsdom has no menu to pick from). */
async function pick(container: HTMLElement, value: Outline) {
  const el = container.querySelector("md-outlined-select") as HTMLElement & { value: string; updateComplete: Promise<boolean> };
  await el.updateComplete;
  let current = value as string;
  Object.defineProperty(el, "value", { configurable: true, get: () => current, set: (v: string) => (current = v) });
  act(() => {
    el.dispatchEvent(new Event("change", { bubbles: true }));
  });
  delete (el as { value?: string }).value;
}

describe("structured summary panel", () => {
  it("shows nothing without a summary or a PDF to read", async () => {
    const summaryGet = vi.fn().mockResolvedValue(null);
    const { view } = panel({ summaryGet }, { canRead: false });
    await waitFor(() => expect(summaryGet).toHaveBeenCalledWith("n1"));
    expect(view.container.textContent).toBe("");
  });

  it("reads the PDF by the kind of study, and shows each field with where it came from", async () => {
    let finish: (m: SummaryMade) => void = () => {};
    const summaryMake = vi.fn(() => new Promise<SummaryMade>((r) => (finish = r)));
    const { onRunning, onStudy } = panel({ summaryMake });
    fireEvent.click(await makeButton());
    // No summary yet: the outline is left to the kind of study.
    expect(summaryMake).toHaveBeenCalledWith("n1", null, expect.any(Number));
    expect(onRunning).toHaveBeenLastCalledWith(true);
    expect(await screen.findByShadowText(t("summary:reading"))).toBeTruthy();

    const out = made(picot, { dropped: ["time"], study: "intervention" });
    await act(async () => finish(out));
    expect(onRunning).toHaveBeenLastCalledWith(false);
    // The kind of study went on the record: it is read again.
    expect(onStudy).toHaveBeenCalledTimes(1);
    expect(await screen.findByShadowText(madeText(out, t, "pt-BR"))).toBeTruthy();
    expect(screen.getByShadowText("Adults with septic shock")).toBeTruthy();
    expect(screen.getByShadowText(t("summary:source", { page: 2, quote: "28-day mortality" }))).toBeTruthy();
    expect(screen.getAllByShadowText(t("summary:not_found"))).toHaveLength(2);
  });

  it("says what the pages did not back up and what stayed as the person corrected it", () => {
    const text = madeText(made(picot, { dropped: ["time"], kept_yours: ["population"] }), t, "pt-BR");
    expect(text).toContain(t("summary:made", { found: 3, total: 5, outline: t("summary:outline_picot") }));
    expect(text).toContain(t("summary:dropped", { fields: t("summary:name_time") }));
    expect(text).toContain(t("summary:kept_yours", { fields: t("summary:name_population") }));
  });

  it("a new reading follows the outline already there, so corrections stay", async () => {
    const summaryMake = vi.fn().mockResolvedValue(made(picot));
    const { onStudy } = panel({ summaryMake }, { summary: picot });
    expect(await screen.findByShadowText(t("summary:count", { found: 3, total: 5, outline: t("summary:outline_picot") }))).toBeTruthy();
    fireEvent.click(await makeButton());
    expect(summaryMake).toHaveBeenCalledWith("n1", "picot", expect.any(Number));
    await screen.findByShadowText(madeText(made(picot), t, "pt-BR"));
    expect(onStudy).not.toHaveBeenCalled();
  });

  it("asks before another outline throws the person's corrections away", async () => {
    const corrected: SummaryView = {
      ...picot,
      fields: picot.fields.map((f) => (f.key === "population" ? { ...f, text: "Adults over 65", by_person: true } : f)),
    };
    const omrc: SummaryView = { outline: "omrc", fields: ["objective", "method", "results", "conclusion"].map((k) => field(k)) };
    const summaryMake = vi.fn().mockResolvedValue(made(omrc));
    const { view } = panel({ summaryMake }, { summary: corrected });
    await makeButton();
    await pick(view.container, "omrc");
    fireEvent.click(await makeButton());
    const ask = t("summary:discard_ask", { outline: t("summary:outline_omrc"), fields: t("summary:name_population") });
    expect(await screen.findByShadowText(ask)).toBeTruthy();
    expect(summaryMake).not.toHaveBeenCalled();

    fireEvent.click(screen.getByShadowRole("button", { name: t("summary:discard_no") }));
    await waitFor(() => expect(screen.queryByShadowText(ask)).toBeNull());
    expect(summaryMake).not.toHaveBeenCalled();

    fireEvent.click(await makeButton());
    fireEvent.click(await screen.findByShadowRole("button", { name: t("summary:discard_yes") }));
    await waitFor(() => expect(summaryMake).toHaveBeenCalledWith("n1", "omrc", expect.any(Number)));
  });

  it("another outline without corrections is read straight away", async () => {
    const summaryMake = vi.fn().mockResolvedValue(made(picot));
    const { view } = panel({ summaryMake }, { summary: picot });
    await makeButton();
    await pick(view.container, "peco");
    fireEvent.click(await makeButton());
    await waitFor(() => expect(summaryMake).toHaveBeenCalledWith("n1", "peco", expect.any(Number)));
  });

  it("keeps the person's correction of a field", async () => {
    const after: SummaryView = {
      ...picot,
      fields: picot.fields.map((f) => (f.key === "comparison" ? { ...f, text: "Norepinephrine alone", by_person: true } : f)),
    };
    const summaryCorrect = vi.fn().mockResolvedValue(after);
    panel({ summaryCorrect }, { summary: picot });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("summary:show") }));
    const name = t("summary:edit_field", { field: t("summary:name_comparison") });
    fireEvent.click(await screen.findByShadowRole("button", { name }));
    // Nothing else can start while a field is being corrected.
    expect((await screen.findByShadowRole("button", { name: t("summary:make") })).hasAttribute("disabled")).toBe(true);
    const box = (await screen.findAllByShadowRole("textbox")).at(-1) as HTMLTextAreaElement;
    fireEvent.input(box, { target: { value: "Norepinephrine alone" } });
    fireEvent.click(screen.getByShadowRole("button", { name: t("summary:edit_save") }));
    await waitFor(() => expect(summaryCorrect).toHaveBeenCalledWith("n1", "comparison", "Norepinephrine alone"));
    expect(await screen.findByShadowText("Norepinephrine alone")).toBeTruthy();
    expect(screen.getByShadowText(t("summary:by_person"))).toBeTruthy();
  });

  it("stops the reading, and what comes back after the stop is dropped", async () => {
    let finish: (m: SummaryMade) => void = () => {};
    const summaryMake = vi.fn(() => new Promise<SummaryMade>((r) => (finish = r)));
    const { api, onStudy } = panel({ summaryMake });
    fireEvent.click(await makeButton());
    const job = (summaryMake.mock.calls[0] as unknown as [string, null, number])[2];
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:stop") }));
    expect(api.askCancel).toHaveBeenCalledWith(job);
    await act(async () => finish(made(picot, { study: "intervention" })));
    // Rust may still have put the kind of study on the record.
    expect(onStudy).toHaveBeenCalledTimes(1);
    expect(screen.queryByShadowText("Adults with septic shock")).toBeNull();
    expect(await makeButton()).toBeTruthy();
  });

  it("a reading that ends after the note was read again is still shown", async () => {
    let finish: (m: SummaryMade) => void = () => {};
    const summaryMake = vi.fn(() => new Promise<SummaryMade>((r) => (finish = r)));
    const { api, view } = panel({ summaryMake });
    fireEvent.click(await makeButton());
    // A sync of this note arrives while the model reads: the panel reads
    // the summary again, which is still the one from before.
    const props = { readOnly: false, canRead: true, noModel: false, cloud: false, disabled: false, onRunning: vi.fn(), onStudy: vi.fn() };
    view.rerender(
      <ApiContext.Provider value={api}>
        <SummaryPanel noteId="n1" version={1} {...props} />
      </ApiContext.Provider>,
    );
    await waitFor(() => expect(api.summaryGet).toHaveBeenCalledTimes(2));
    const out = made(picot);
    await act(async () => finish(out));
    expect(await screen.findByShadowText(madeText(out, t, "pt-BR"))).toBeTruthy();
    expect(screen.getByShadowText("Adults with septic shock")).toBeTruthy();
  });

  it("a reading of a note no longer shown is dropped", async () => {
    let finish: (m: SummaryMade) => void = () => {};
    const summaryMake = vi.fn(() => new Promise<SummaryMade>((r) => (finish = r)));
    const { api, view } = panel({ summaryMake });
    fireEvent.click(await makeButton());
    const props = { readOnly: false, canRead: true, noModel: false, cloud: false, disabled: false, onRunning: vi.fn(), onStudy: vi.fn() };
    view.rerender(
      <ApiContext.Provider value={api}>
        <SummaryPanel noteId="n2" version={0} {...props} />
      </ApiContext.Provider>,
    );
    await waitFor(() => expect(api.summaryGet).toHaveBeenCalledWith("n2"));
    await act(async () => finish(made(picot)));
    expect(screen.queryByShadowText("Adults with septic shock")).toBeNull();
  });

  it("a correction shows the lines the person wrote", async () => {
    const lines: SummaryView = {
      ...picot,
      fields: picot.fields.map((f) => (f.key === "comparison" ? { ...f, text: "Norepinephrine\nFour sites", by_person: true } : f)),
    };
    panel({}, { summary: lines });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("summary:show") }));
    const dd = (await screen.findByShadowText(/Norepinephrine/)).closest("dd") as HTMLElement;
    expect(dd.style.whiteSpace).toBe("pre-line");
  });

  it("says why a reading failed", async () => {
    const summaryMake = vi.fn().mockRejectedValue({ code: "summary_no_text" });
    panel({ summaryMake });
    fireEvent.click(await makeButton());
    expect(await screen.findByShadowText(t("errors:summary_no_text"))).toBeTruthy();
  });

  it("cannot start while the model is out of reach or busy with the record", async () => {
    panel({}, { noModel: true });
    const b = await screen.findByShadowRole("button", { name: t("summary:make") });
    expect(b.hasAttribute("disabled")).toBe(true);
  });

  it("a note you may only read shows the summary, with nothing to change", async () => {
    panel({}, { summary: picot, readOnly: true });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("summary:show") }));
    expect(await screen.findByShadowText("Early vasopressin")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: t("summary:make") })).toBeNull();
    expect(screen.queryByShadowRole("button", { name: t("summary:edit_field", { field: t("summary:name_population") }) })).toBeNull();
  });
});
