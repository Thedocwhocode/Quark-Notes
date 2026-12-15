import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { AttachmentInfo, GrobidView, ReferenceFilled, ReferenceView, SummaryMade } from "../lib/types";
import { t } from "../i18n";
import { ReferencePanel, filledText, grobidText, lookedUpText } from "./ReferencePanel";
import { ready } from "../test/askStatus";

const fromFile: ReferenceView = {
  title: "statins_trial",
  title_from_file: true,
  authors: [],
  journal: "",
  year: null,
  doi: "",
  doi_invalid: false,
  study: null,
  volume: "",
  issue: "",
  pages: "",
  publisher: "",
};

const whole: ReferenceView = {
  title: "Statins after stroke",
  title_from_file: false,
  authors: ["Maria Silva", "Joao Costa"],
  journal: "Journal of Vascular Tests",
  year: 2021,
  doi: "10.5555/statins.2021",
  doi_invalid: false,
  study: "intervention",
  volume: "",
  issue: "",
  pages: "",
  publisher: "",
};

const pdf: AttachmentInfo = { id: "a1", note_id: "n1", name: "statins_trial.pdf", size: 1000, mime: "application/pdf", doi: null, created_at: 0 };

function panel(
  extra: Partial<Api>,
  { record = fromFile as ReferenceView | null, pdfs = [pdf], readOnly = false, status = ready } = {},
) {
  const onChanged = vi.fn();
  const api = {
    referenceGet: vi.fn().mockResolvedValue(record),
    attachments: vi.fn().mockResolvedValue(pdfs),
    askStatus: vi.fn().mockResolvedValue(status),
    askCancel: vi.fn().mockResolvedValue(undefined),
    grobidGet: vi.fn().mockResolvedValue(null),
    summaryGet: vi.fn().mockResolvedValue(null),
    retractionNotices: vi.fn().mockResolvedValue([]),
    onAsk: () => Promise.resolve(() => {}),
    ...extra,
  } as unknown as Api;
  const ui = (models: number, version = 0) => (
    <ApiContext.Provider value={api}>
      <ReferencePanel noteId="n1" version={version} readOnly={readOnly} models={models} onChanged={onChanged} />
    </ApiContext.Provider>
  );
  const view = render(ui(0));
  return { api, onChanged, view, ui };
}

async function fillButton() {
  const b = await screen.findByShadowRole("button", { name: t("reference:fill") });
  await waitFor(() => expect(b.hasAttribute("disabled")).toBe(false));
  return b;
}

describe("article record panel", () => {
  it("shares the model with the summary: one job at a time", async () => {
    let finish: (m: SummaryMade) => void = () => {};
    const summaryMake = vi.fn(() => new Promise<SummaryMade>((r) => (finish = r)));
    const referenceGet = vi.fn().mockResolvedValue(fromFile);
    const { onChanged } = panel({ summaryMake, referenceGet });
    await fillButton();
    const make = await screen.findByShadowRole("button", { name: t("summary:make") });
    await waitFor(() => expect(make.hasAttribute("disabled")).toBe(false));
    fireEvent.click(make);
    // The record's own reading waits while the summary holds the model.
    await waitFor(() => expect(screen.queryByShadowRole("button", { name: t("reference:fill") })).toBeNull());
    const summary = { outline: "picot" as const, fields: [] };
    await act(async () => finish({ summary, dropped: [], kept_yours: [], study: "intervention" }));
    expect(await fillButton()).toBeTruthy();
    // The kind of study went on the record: it is read again, and the editor hears of it.
    expect(onChanged).toHaveBeenCalledWith("n1");
    await waitFor(() => expect(referenceGet).toHaveBeenCalledTimes(2));
  });

  it("shows nothing for a note without a record", async () => {
    const referenceGet = vi.fn().mockResolvedValue(null);
    const { view } = panel({ referenceGet });
    await waitFor(() => expect(referenceGet).toHaveBeenCalledWith("n1"));
    expect(view.container.textContent).toBe("");
  });

  it("counts the filled fields and shows them when asked", async () => {
    panel({}, { record: { ...fromFile, year: 2021 } });
    expect(await screen.findByShadowText(t("reference:summary", { filled: 1, total: 6 }))).toBeTruthy();
    expect(screen.queryByShadowText(t("reference:field_journal"))).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: t("reference:show") }));
    expect(await screen.findByShadowText(t("reference:field_journal"))).toBeTruthy();
    // A title that is only the file's name says so.
    expect(screen.getByShadowText(`statins_trial ${t("reference:title_from_file")}`)).toBeTruthy();
    expect(screen.getByShadowText("2021")).toBeTruthy();
  });

  it("counts a DOI that does not read as one as missing, and still offers the filling", async () => {
    panel({}, { record: { ...whole, doi: "pending", doi_invalid: true } });
    expect(await screen.findByShadowText(t("reference:summary", { filled: 5, total: 6 }))).toBeTruthy();
    expect(await fillButton()).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: t("reference:show") }));
    expect(await screen.findByShadowText(`pending ${t("reference:doi_invalid")}`)).toBeTruthy();
  });

  it("fills from the PDF and says what was filled and what was left out", async () => {
    let finish: (r: ReferenceFilled) => void = () => {};
    const referenceRead = vi.fn(() => new Promise<ReferenceFilled>((r) => (finish = r)));
    const { onChanged } = panel({ referenceRead });
    fireEvent.click(await fillButton());
    expect(referenceRead).toHaveBeenCalledWith("n1", expect.any(Number));
    expect(await screen.findByShadowText(t("reference:reading"))).toBeTruthy();
    finish({ set: ["title", "authors", "year"], dropped: ["journal"], reference: { ...whole, journal: "", doi: "", study: null }, doi_to_check: null });
    const text = await screen.findByShadowText(
      `${t("reference:filled", { fields: "título, autores e ano" })} ${t("reference:dropped", { fields: "periódico" })}`,
    );
    expect(text).toBeTruthy();
    expect(onChanged).toHaveBeenCalledWith("n1");
    expect(screen.getByShadowText(t("reference:summary", { filled: 3, total: 6 }))).toBeTruthy();
  });

  it("does not report a change when nothing was set", async () => {
    const referenceRead = vi.fn().mockResolvedValue({ set: [], dropped: ["doi"], reference: fromFile, doi_to_check: null });
    const { onChanged } = panel({ referenceRead });
    fireEvent.click(await fillButton());
    expect(await screen.findByShadowText(t("reference:dropped", { fields: "DOI" }))).toBeTruthy();
    expect(onChanged).not.toHaveBeenCalled();
  });

  it("shows why a reading failed", async () => {
    const referenceRead = vi.fn().mockRejectedValue({ code: "reference_no_text" });
    panel({ referenceRead });
    fireEvent.click(await fillButton());
    expect(await screen.findByShadowText(t("errors:reference_no_text"))).toBeTruthy();
  });

  it("offers no filling without a PDF, on a note to read only, or with every field there", async () => {
    // An image alone is no PDF to read.
    const image: AttachmentInfo = { ...pdf, id: "a2", name: "figura.png", mime: "image/png" };
    for (const opts of [{ pdfs: [] }, { pdfs: [image] }, { readOnly: true }, { record: whole }]) {
      const { view, api } = panel({}, opts);
      await waitFor(() => expect(api.referenceGet).toHaveBeenCalled());
      expect(await screen.findByShadowText(t("reference:title"))).toBeTruthy();
      expect(screen.queryByShadowRole("button", { name: t("reference:fill") })).toBeNull();
      view.unmount();
    }
    // A PDF beside the image is still read.
    panel({}, { pdfs: [image, pdf] });
    expect(await fillButton()).toBeTruthy();
  });

  it("holds the button while no model can answer", async () => {
    panel({}, { status: { ...ready, chosen: null } });
    const b = await screen.findByShadowRole("button", { name: t("reference:fill") });
    await new Promise((r) => setTimeout(r, 0));
    expect(b.hasAttribute("disabled")).toBe(true);
  });

  it("reads again whether a model can answer once one may have been chosen", async () => {
    const askStatus = vi
      .fn()
      .mockResolvedValueOnce({ ...ready, chosen: null })
      .mockResolvedValue(ready);
    const { view, ui } = panel({ askStatus });
    const b = await screen.findByShadowRole("button", { name: t("reference:fill") });
    await waitFor(() => expect(askStatus).toHaveBeenCalledTimes(1));
    await new Promise((r) => setTimeout(r, 0));
    expect(b.hasAttribute("disabled")).toBe(true);
    view.rerender(ui(1));
    await waitFor(() => expect(askStatus).toHaveBeenCalledTimes(2));
    await fillButton();
  });

  it("offers the DOI the pages print and adds it only when the person confirms", async () => {
    const referenceRead = vi.fn().mockResolvedValue({
      set: ["title"],
      dropped: [],
      reference: { ...whole, doi: "" },
      doi_to_check: "10.5555/statins.2021",
    });
    const referenceUseDoi = vi.fn().mockResolvedValue({
      set: ["doi"],
      dropped: [],
      reference: whole,
      doi_to_check: null,
    });
    const { onChanged } = panel({ referenceRead, referenceUseDoi });
    fireEvent.click(await fillButton());
    expect(await screen.findByShadowText(t("reference:doi_to_check", { doi: "10.5555/statins.2021" }))).toBeTruthy();
    expect(referenceUseDoi).not.toHaveBeenCalled();
    fireEvent.click(screen.getByShadowRole("button", { name: t("reference:use_doi") }));
    expect(await screen.findByShadowText(t("reference:doi_added", { doi: "10.5555/statins.2021" }))).toBeTruthy();
    expect(referenceUseDoi).toHaveBeenCalledWith("n1", "10.5555/statins.2021");
    expect(onChanged).toHaveBeenCalledTimes(2);
    expect(screen.queryByShadowRole("button", { name: t("reference:use_doi") })).toBeNull();
  });

  it("drops a DOI confirmation that ends after the record was read again", async () => {
    const referenceRead = vi.fn().mockResolvedValue({
      set: ["title"],
      dropped: [],
      reference: { ...whole, doi: "" },
      doi_to_check: "10.5555/statins.2021",
    });
    let finish: (r: ReferenceFilled) => void = () => {};
    const referenceUseDoi = vi.fn(() => new Promise<ReferenceFilled>((r) => (finish = r)));
    const { api, onChanged, view, ui } = panel({ referenceRead, referenceUseDoi });
    fireEvent.click(await fillButton());
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:use_doi") }));
    // A sync brings a newer record while the confirmation is on its way.
    vi.mocked(api.referenceGet).mockResolvedValue({ ...whole, doi: "10.7777/newer.2022" });
    view.rerender(ui(0, 1));
    fireEvent.click(screen.getByShadowRole("button", { name: t("reference:show") }));
    expect(await screen.findByShadowText("10.7777/newer.2022")).toBeTruthy();
    finish({ set: ["doi"], dropped: [], reference: whole, doi_to_check: null });
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(2));
    expect(screen.queryByShadowText(t("reference:doi_added", { doi: "10.5555/statins.2021" }))).toBeNull();
    expect(screen.getByShadowText("10.7777/newer.2022")).toBeTruthy();
  });

  it("drops a filling that ends after the record was read again", async () => {
    let finish: (r: ReferenceFilled) => void = () => {};
    const referenceRead = vi.fn(() => new Promise<ReferenceFilled>((r) => (finish = r)));
    const { api, onChanged, view, ui } = panel({ referenceRead });
    fireEvent.click(await fillButton());
    vi.mocked(api.referenceGet).mockResolvedValue({ ...whole, title: "Newer title from a sync" });
    view.rerender(ui(0, 1));
    fireEvent.click(screen.getByShadowRole("button", { name: t("reference:show") }));
    expect(await screen.findByShadowText("Newer title from a sync")).toBeTruthy();
    finish({ set: ["title"], dropped: [], reference: { ...whole, doi: "" }, doi_to_check: "10.5555/statins.2021" });
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
    expect(screen.getByShadowText("Newer title from a sync")).toBeTruthy();
    expect(screen.queryByShadowRole("button", { name: t("reference:use_doi") })).toBeNull();
  });

  it("stops the reading, and what comes back after the stop is dropped", async () => {
    let finish: (r: ReferenceFilled) => void = () => {};
    const referenceRead = vi.fn(() => new Promise<ReferenceFilled>((r) => (finish = r)));
    const { api, onChanged } = panel({ referenceRead });
    fireEvent.click(await fillButton());
    const job = (referenceRead.mock.calls[0] as unknown[])[1];
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:stop") }));
    expect(api.askCancel).toHaveBeenCalledWith(job);
    finish({ set: ["title"], dropped: [], reference: whole, doi_to_check: null });
    await waitFor(() => expect(screen.queryByShadowText(t("reference:reading"))).toBeNull());
    // The stop came too late to keep Rust from writing: the list and the
    // editor read the note again, but the panel shows nothing of it.
    expect(onChanged).toHaveBeenCalledTimes(1);
    expect(screen.queryByShadowText(t("reference:filled", { fields: "título" }))).toBeNull();
  });

  it("stops a reading when the note is closed", async () => {
    const referenceRead = vi.fn(() => new Promise<ReferenceFilled>(() => {}));
    const { api, view } = panel({ referenceRead });
    fireEvent.click(await fillButton());
    const job = (referenceRead.mock.calls[0] as unknown[])[1];
    view.unmount();
    expect(api.askCancel).toHaveBeenCalledWith(job);
  });

  it("asks before every lookup, naming the DOI, and sends nothing until a service is chosen", async () => {
    const referenceLookup = vi.fn().mockResolvedValue({
      set: ["volume", "pages"],
      dropped: [],
      reference: { ...whole, volume: "12", pages: "101-110" },
      doi_to_check: null,
    });
    const { onChanged } = panel({ referenceLookup }, { record: whole });
    const ask = t("reference:lookup_ask", { doi: "10.5555/statins.2021" });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:lookup") }));
    expect(await screen.findByShadowText(ask)).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: t("reference:lookup_cancel") }));
    expect(screen.queryByShadowText(ask)).toBeNull();
    expect(referenceLookup).not.toHaveBeenCalled();

    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:lookup") }));
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:lookup_in", { service: "Crossref" }) }));
    expect(referenceLookup).toHaveBeenCalledWith("n1", "crossref", "10.5555/statins.2021");
    expect(
      await screen.findByShadowText(t("reference:looked_up", { service: "Crossref", fields: "volume e páginas" })),
    ).toBeTruthy();
    expect(onChanged).toHaveBeenCalledWith("n1");
    expect(screen.queryByShadowText(ask)).toBeNull();
    // What a registry filled shows in the record, beside the counted fields.
    fireEvent.click(screen.getByShadowRole("button", { name: t("reference:show") }));
    expect(await screen.findByShadowText("101-110")).toBeTruthy();
    expect(screen.queryByShadowText(t("reference:field_issue"))).toBeNull();
    expect(screen.getByShadowText(t("reference:summary", { filled: 6, total: 6 }))).toBeTruthy();

    // Issue and publisher are still empty: the next lookup asks again.
    fireEvent.click(screen.getByShadowRole("button", { name: t("reference:lookup") }));
    expect(await screen.findByShadowText(ask)).toBeTruthy();
    expect(referenceLookup).toHaveBeenCalledTimes(1);
  });

  it("offers no lookup without a DOI, on a note to read only, or with nothing a registry could add", async () => {
    const full = { ...whole, volume: "12", issue: "3", pages: "101-110", publisher: "Vascular Press" };
    for (const opts of [{ record: fromFile }, { record: whole, readOnly: true }, { record: full }]) {
      const { view, api } = panel({}, opts);
      await waitFor(() => expect(api.referenceGet).toHaveBeenCalled());
      expect(await screen.findByShadowText(t("reference:title"))).toBeTruthy();
      expect(screen.queryByShadowRole("button", { name: t("reference:lookup") })).toBeNull();
      view.unmount();
    }
  });

  it("shows why a lookup failed, and that nothing new came", async () => {
    const referenceLookup = vi.fn().mockRejectedValue({ code: "reference_lookup_busy", params: { service: "OpenAlex" } });
    panel({ referenceLookup }, { record: whole });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:lookup") }));
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:lookup_in", { service: "OpenAlex" }) }));
    expect(await screen.findByShadowText(t("errors:reference_lookup_busy", { service: "OpenAlex" }))).toBeTruthy();
    expect(
      lookedUpText({ set: [], dropped: [], reference: whole, doi_to_check: null }, "openalex", t, "pt-BR"),
    ).toBe(t("reference:lookup_nothing_new", { service: "OpenAlex" }));
  });

  it("drops a lookup that ends after the record was read again", async () => {
    let finish: (r: ReferenceFilled) => void = () => {};
    const referenceLookup = vi.fn(() => new Promise<ReferenceFilled>((r) => (finish = r)));
    const { api, onChanged, view, ui } = panel({ referenceLookup }, { record: whole });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:lookup") }));
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:lookup_in", { service: "Crossref" }) }));
    expect(await screen.findByShadowText(t("reference:looking", { service: "Crossref" }))).toBeTruthy();
    vi.mocked(api.referenceGet).mockResolvedValue({ ...whole, title: "Newer title from a sync" });
    view.rerender(ui(0, 1));
    fireEvent.click(screen.getByShadowRole("button", { name: t("reference:show") }));
    expect(await screen.findByShadowText("Newer title from a sync")).toBeTruthy();
    finish({ set: ["volume"], dropped: [], reference: { ...whole, volume: "12" }, doi_to_check: null });
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(screen.queryByShadowText(t("reference:looking", { service: "Crossref" }))).toBeNull());
    expect(screen.getByShadowText("Newer title from a sync")).toBeTruthy();
    expect(screen.queryByShadowText(t("reference:looked_up", { service: "Crossref", fields: "volume" }))).toBeNull();
  });

  it("has the note read again when a lookup or a DOI ends after the panel closed", async () => {
    let finish: (r: ReferenceFilled) => void = () => {};
    const referenceLookup = vi.fn(() => new Promise<ReferenceFilled>((r) => (finish = r)));
    const looked = panel({ referenceLookup }, { record: whole });
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:lookup") }));
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:lookup_in", { service: "Crossref" }) }));
    expect(await screen.findByShadowText(t("reference:looking", { service: "Crossref" }))).toBeTruthy();
    looked.view.unmount();
    finish({ set: ["volume"], dropped: [], reference: { ...whole, volume: "12" }, doi_to_check: null });
    await waitFor(() => expect(looked.onChanged).toHaveBeenCalledWith("n1"));

    const referenceRead = vi.fn().mockResolvedValue({
      set: [],
      dropped: [],
      reference: { ...whole, doi: "" },
      doi_to_check: "10.5555/statins.2021",
    });
    const referenceUseDoi = vi.fn(() => new Promise<ReferenceFilled>((r) => (finish = r)));
    const confirmed = panel({ referenceRead, referenceUseDoi });
    fireEvent.click(await fillButton());
    fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:use_doi") }));
    confirmed.view.unmount();
    finish({ set: ["doi"], dropped: [], reference: whole, doi_to_check: null });
    await waitFor(() => expect(confirmed.onChanged).toHaveBeenCalledWith("n1"));
  });

  it("says when the record was already whole or the model found nothing new", () => {
    expect(filledText({ set: [], dropped: [], reference: whole, doi_to_check: null }, t, "pt-BR")).toBe(t("reference:complete"));
    expect(filledText({ set: [], dropped: [], reference: fromFile, doi_to_check: null }, t, "pt-BR")).toBe(t("reference:nothing_new"));
  });

  describe("reading with GROBID", () => {
    const local: GrobidView = { url: "http://localhost:8070", host: "localhost:8070", local: true };
    const remote: GrobidView = { url: "https://grobid.example.org", host: "grobid.example.org", local: false };
    const readByGrobid: ReferenceFilled = {
      set: ["title", "authors"],
      dropped: ["journal"],
      reference: { ...fromFile, title: "Statins after stroke", title_from_file: false, authors: ["Maria Silva"] },
      doi_to_check: "10.5555/statins.2021",
    };
    const button = () => screen.findByShadowRole("button", { name: t("reference:grobid") });

    it("reads at once with a server on this computer, and offers the DOI the pages print", async () => {
      const referenceGrobid = vi.fn().mockResolvedValue(readByGrobid);
      const { onChanged } = panel({ grobidGet: vi.fn().mockResolvedValue(local), referenceGrobid });
      fireEvent.click(await button());
      expect(referenceGrobid).toHaveBeenCalledWith("n1", null);
      expect(await screen.findByShadowText(grobidText(readByGrobid, t, "pt-BR"))).toBeTruthy();
      expect(grobidText(readByGrobid, t, "pt-BR")).toBe(
        `${t("reference:grobid_filled", { fields: "título e autores" })} ${t("reference:dropped", { fields: "periódico" })}`,
      );
      expect(onChanged).toHaveBeenCalledWith("n1");
      expect(screen.getByShadowText(t("reference:doi_to_check", { doi: "10.5555/statins.2021" }))).toBeTruthy();
      expect(grobidText({ set: [], dropped: [], reference: whole, doi_to_check: null }, t, "pt-BR")).toBe(
        t("reference:grobid_nothing_new"),
      );
    });

    it("names a server on another machine before every reading, and sends nothing until it is confirmed", async () => {
      const referenceGrobid = vi.fn().mockResolvedValue(readByGrobid);
      panel({ grobidGet: vi.fn().mockResolvedValue(remote), referenceGrobid });
      const ask = t("reference:grobid_ask", { host: "grobid.example.org" });
      fireEvent.click(await button());
      expect(await screen.findByShadowText(ask)).toBeTruthy();
      fireEvent.click(screen.getByShadowRole("button", { name: t("reference:grobid_cancel") }));
      expect(screen.queryByShadowText(ask)).toBeNull();
      expect(referenceGrobid).not.toHaveBeenCalled();

      fireEvent.click(await button());
      fireEvent.click(
        await screen.findByShadowRole("button", { name: t("reference:grobid_send", { host: "grobid.example.org" }) }),
      );
      expect(referenceGrobid).toHaveBeenCalledWith("n1", "grobid.example.org");
      expect(await screen.findByShadowText(grobidText(readByGrobid, t, "pt-BR"))).toBeTruthy();
      expect(screen.queryByShadowText(ask)).toBeNull();
    });

    it("offers no reading without a server, a PDF, a note that can take it, or anything left to read", async () => {
      const cases: [GrobidView | null, Parameters<typeof panel>[1]][] = [
        [null, {}],
        [local, { pdfs: [] }],
        [local, { readOnly: true }],
        [local, { record: whole }],
      ];
      for (const [grobid, opts] of cases) {
        const grobidGet = vi.fn().mockResolvedValue(grobid);
        const { view } = panel({ grobidGet }, opts);
        await waitFor(() => expect(grobidGet).toHaveBeenCalled());
        expect(await screen.findByShadowText(t("reference:title"))).toBeTruthy();
        expect(screen.queryByShadowRole("button", { name: t("reference:grobid") })).toBeNull();
        view.unmount();
      }
      // A note shared to read only does not offer the server's setting either.
      panel({ grobidGet: vi.fn().mockResolvedValue(null) }, { readOnly: true });
      fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:show") }));
      expect(await screen.findByShadowText(t("reference:field_title"))).toBeTruthy();
      expect(screen.queryByShadowLabelText(t("reference:grobid_url_label"))).toBeNull();
    });

    it("drops the question about a server once another is set", async () => {
      const grobidSet = vi.fn().mockResolvedValueOnce(null).mockResolvedValueOnce(local);
      const referenceGrobid = vi.fn().mockResolvedValue(readByGrobid);
      panel({ grobidGet: vi.fn().mockResolvedValue(remote), grobidSet, referenceGrobid });
      const ask = t("reference:grobid_ask", { host: "grobid.example.org" });
      fireEvent.click(await button());
      expect(await screen.findByShadowText(ask)).toBeTruthy();
      fireEvent.click(screen.getByShadowRole("button", { name: t("reference:show") }));
      fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:grobid_forget") }));
      await waitFor(() => expect(screen.queryByShadowText(ask)).toBeNull());
      const field = await screen.findByShadowLabelText(t("reference:grobid_url_label"));
      fireEvent.input(field, { target: { value: "http://localhost:8070" } });
      fireEvent.click(screen.getByShadowRole("button", { name: t("reference:grobid_save") }));
      // The button is back for the new server, and the old question stays gone.
      fireEvent.click(await button());
      expect(referenceGrobid).toHaveBeenCalledWith("n1", null);
      expect(screen.queryByShadowText(ask)).toBeNull();
    });

    it("says why a reading brought nothing, naming the server", async () => {
      const referenceGrobid = vi
        .fn()
        .mockRejectedValue({ code: "reference_grobid_unreachable", params: { server: "localhost:8070" } });
      panel({ grobidGet: vi.fn().mockResolvedValue(local), referenceGrobid });
      fireEvent.click(await button());
      expect(
        await screen.findByShadowText(t("errors:reference_grobid_unreachable", { server: "localhost:8070" })),
      ).toBeTruthy();
    });

    it("drops a reading that ends after the record was read again", async () => {
      let finish: (r: ReferenceFilled) => void = () => {};
      const referenceGrobid = vi.fn(() => new Promise<ReferenceFilled>((r) => (finish = r)));
      const { api, onChanged, view, ui } = panel({ grobidGet: vi.fn().mockResolvedValue(local), referenceGrobid });
      fireEvent.click(await button());
      expect(await screen.findByShadowText(t("reference:grobid_reading"))).toBeTruthy();
      // While it reads, nothing else runs on the record.
      expect(screen.queryByShadowRole("button", { name: t("reference:fill") })).toBeNull();
      vi.mocked(api.referenceGet).mockResolvedValue({ ...fromFile, title: "Newer title from a sync", title_from_file: false });
      view.rerender(ui(0, 1));
      fireEvent.click(screen.getByShadowRole("button", { name: t("reference:show") }));
      expect(await screen.findByShadowText("Newer title from a sync")).toBeTruthy();
      finish(readByGrobid);
      await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
      await waitFor(() => expect(screen.queryByShadowText(t("reference:grobid_reading"))).toBeNull());
      expect(screen.getByShadowText("Newer title from a sync")).toBeTruthy();
      expect(screen.queryByShadowText(grobidText(readByGrobid, t, "pt-BR"))).toBeNull();
    });

    it("still hears of a server kept after the settings were closed mid-save", async () => {
      let keep: (s: GrobidView | null) => void = () => {};
      const grobidSet = vi.fn(() => new Promise<GrobidView | null>((r) => (keep = r)));
      panel({ grobidSet });
      fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:show") }));
      const field = await screen.findByShadowLabelText(t("reference:grobid_url_label"));
      fireEvent.input(field, { target: { value: "http://localhost:8070" } });
      fireEvent.click(screen.getByShadowRole("button", { name: t("reference:grobid_save") }));
      await waitFor(() => expect(grobidSet).toHaveBeenCalled());
      // The record panel closes, and the settings with it, before the vault answers.
      const toggle = new RegExp(`^(${t("reference:show")}|${t("reference:hide")})$`);
      fireEvent.click(screen.getByShadowRole("button", { name: toggle }));
      await waitFor(() => expect(screen.queryByShadowLabelText(t("reference:grobid_url_label"))).toBeNull());
      expect(screen.queryByShadowLabelText(t("reference:grobid_url_label"))).toBeNull();
      await act(async () => keep(local));
      // The reading button, which lives outside the settings, follows the vault.
      expect(await button()).toBeTruthy();
    });

    it("keeps and forgets the server's address, showing why one is turned down", async () => {
      const grobidSet = vi
        .fn()
        .mockRejectedValueOnce({ code: "grobid_url_needs_https", params: {} })
        .mockResolvedValueOnce(local)
        .mockResolvedValueOnce(null);
      const referenceGrobid = vi.fn();
      panel({ grobidSet, referenceGrobid });
      fireEvent.click(await screen.findByShadowRole("button", { name: t("reference:show") }));
      const field = await screen.findByShadowLabelText(t("reference:grobid_url_label"));
      fireEvent.input(field, { target: { value: "http://grobid.example.org" } });
      fireEvent.click(screen.getByShadowRole("button", { name: t("reference:grobid_save") }));
      expect(grobidSet).toHaveBeenCalledWith("http://grobid.example.org");
      expect(await screen.findByShadowText(t("errors:grobid_url_needs_https"))).toBeTruthy();

      fireEvent.input(field, { target: { value: "http://localhost:8070" } });
      fireEvent.click(screen.getByShadowRole("button", { name: t("reference:grobid_save") }));
      expect(
        await screen.findByShadowText(t("reference:grobid_current_local", { url: "http://localhost:8070" })),
      ).toBeTruthy();
      // The button follows the server just kept; keeping it sent nothing.
      expect(await button()).toBeTruthy();
      expect(referenceGrobid).not.toHaveBeenCalled();

      fireEvent.click(screen.getByShadowRole("button", { name: t("reference:grobid_forget") }));
      expect(grobidSet).toHaveBeenLastCalledWith(null);
      expect(await screen.findByShadowLabelText(t("reference:grobid_url_label"))).toBeTruthy();
      expect(screen.queryByShadowRole("button", { name: t("reference:grobid") })).toBeNull();
    });
  });
});
