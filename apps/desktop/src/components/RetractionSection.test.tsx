import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { CitationCheck, RetractionNotice, RetractionStatus } from "../lib/types";
import { fakeApi } from "../test/app";
import { t } from "../i18n";
import { todayIso } from "../lib/tasks";
import { announceRetractionRevision } from "../lib/retractionRevision";
import { RetractionAlert, RetractionSection, noticeText } from "./RetractionSection";

const notice: RetractionNotice = {
  doi: "10.5555/abc",
  nature: "retraction",
  date: "2023-03-04",
  reasons: ["Fake Peer Review", "Duplication of Image"],
  notice_doi: "10.5555/aviso",
  record: 1,
};

const check = (over: Partial<CitationCheck> = {}): CitationCheck => ({
  uses: 1,
  keys: 1,
  unknown: [],
  shared: [],
  incomplete: [],
  uncited: [],
  formatted: [],
  format_error: null,
  retracted: [],
  retraction_base: null,
  retraction_revision: null,
  held: 0,
  ...over,
});

const noBase: RetractionStatus = { base: null, revision: 0, downloading: null, error: null };
const withBase: RetractionStatus = {
  base: { fetched: "2026-12-11", notices: 67845 },
  revision: 1,
  downloading: null,
  error: null,
};

/** The section over a fake API whose status is read from `status()`. */
function show(c: CitationCheck, status: () => RetractionStatus, extra: Partial<Api> = {}) {
  const retractionStatus = vi.fn(() => Promise.resolve(status()));
  const retractionDownload = vi.fn(() => Promise.resolve());
  const retractionCancel = vi.fn(() => Promise.resolve());
  const retractionForget = vi.fn(() => Promise.resolve());
  const onBaseChanged = vi.fn();
  const onOpen = vi.fn();
  const api = fakeApi({ retractionStatus, retractionDownload, retractionCancel, retractionForget, ...extra });
  const view = render(
    <ApiContext.Provider value={api}>
      <RetractionSection open check={c} onBaseChanged={onBaseChanged} onOpen={onOpen} />
    </ApiContext.Provider>,
  );
  return { retractionStatus, retractionDownload, retractionCancel, retractionForget, onBaseChanged, onOpen, view };
}

describe("a retraction notice in words", () => {
  it("names what it is, when, the reasons published and the notice's DOI", () => {
    expect(noticeText(t, "pt-BR", notice)).toBe(
      "Retratado · 4 de mar. de 2023 · motivos publicados: Fake Peer Review; Duplication of Image · DOI 10.5555/aviso",
    );
    expect(noticeText(t, "pt-BR", { nature: "expression_of_concern", reasons: [], record: 2 })).toBe(
      "Manifestação de preocupação",
    );
  });
});

describe("retraction section of the checker", () => {
  it("downloads nothing until the person reads what goes out and says yes", async () => {
    const { retractionDownload } = show(check(), () => noBase);
    fireEvent.click(await screen.findByShadowRole("button", { name: t("citecheck:retraction_download") }));
    expect(screen.getByShadowTestId("retraction-consent").textContent).toBe(t("citecheck:retraction_consent"));
    expect(retractionDownload).not.toHaveBeenCalled();
    // "Agora não" closes the question and sends nothing.
    fireEvent.click(await screen.findByShadowRole("button", { name: t("citecheck:retraction_not_now") }));
    expect(screen.queryByShadowTestId("retraction-consent")).toBeNull();
    expect(retractionDownload).not.toHaveBeenCalled();

    fireEvent.click(await screen.findByShadowRole("button", { name: t("citecheck:retraction_download") }));
    fireEvent.click(await screen.findByShadowRole("button", { name: t("citecheck:retraction_yes") }));
    await waitFor(() => expect(retractionDownload).toHaveBeenCalledWith(todayIso()));
  });

  it("lists each flagged work with its notices and opens its note", async () => {
    const c = check({
      retraction_base: "2026-12-11",
      retracted: [
        { note: "n1", key: "silva2021", title: "Sono e exercício", held: false, notices: [notice], shared: false },
        { note: "n2", key: "lima2019", title: "Manual", held: false, notices: [notice], shared: true },
      ],
    });
    const { onOpen, onBaseChanged } = show(c, () => withBase);
    expect(await screen.findByShadowText(t("citecheck:retracted_found", { count: 1 }))).toBeTruthy();
    // A note behind a shared key is counted and marked as a possibility.
    expect(screen.getByShadowText(t("citecheck:retracted_possible", { count: 1 }))).toBeTruthy();
    expect(screen.getByShadowText(t("citecheck:retraction_shared_key", { key: "lima2019" }))).toBeTruthy();
    expect(screen.getAllByShadowText(noticeText(t, "pt-BR", notice))).toHaveLength(2);
    await waitFor(() => expect(screen.getByShadowTestId("retraction-base").textContent).toContain("67.845"));
    fireEvent.click(screen.getByShadowRole("button", { name: t("citecheck:open", { title: "Sono e exercício" }) }));
    expect(onOpen).toHaveBeenCalledWith("n1");
    // The check already used this database: it is not run again.
    expect(onBaseChanged).not.toHaveBeenCalled();
  });

  it("says when no cited work is listed", async () => {
    show(check({ retraction_base: "2026-12-11" }), () => withBase);
    expect(await screen.findByShadowText(t("citecheck:retraction_none"))).toBeTruthy();
  });

  it("shows the download, stops it on request, and runs the check again once a database arrives", async () => {
    let status: RetractionStatus = {
      base: null,
      revision: 0,
      downloading: { done: 7_000_000, total: 70_000_000 },
      error: null,
    };
    const { retractionCancel, onBaseChanged } = show(check(), () => status);
    fireEvent.click(await screen.findByShadowRole("button", { name: t("citecheck:retraction_cancel") }));
    expect(retractionCancel).toHaveBeenCalled();
    expect(onBaseChanged).not.toHaveBeenCalled();
    status = withBase;
    await waitFor(() => expect(onBaseChanged).toHaveBeenCalled(), { timeout: 3000 });
  });

  it("runs the check again when the database is replaced on the same day", async () => {
    let status = withBase;
    const { onBaseChanged } = show(check({ retraction_base: "2026-12-11", retraction_revision: 1 }), () => status);
    await screen.findByShadowTestId("retraction-base");
    expect(onBaseChanged).not.toHaveBeenCalled();
    status = { ...withBase, revision: 2 };
    await waitFor(() => expect(onBaseChanged).toHaveBeenCalledTimes(1), { timeout: 3000 });
  });

  it("runs the check again when the database changed before the section first looked", async () => {
    // The check read revision 1; by the first status read it is already 2,
    // on the same day.
    const { onBaseChanged } = show(check({ retraction_base: "2026-12-11", retraction_revision: 1 }), () => ({
      ...withBase,
      revision: 2,
    }));
    await waitFor(() => expect(onBaseChanged).toHaveBeenCalledTimes(1));
  });

  it("leaves a check alone that used the database in place", async () => {
    const { onBaseChanged } = show(check({ retraction_base: "2026-12-11", retraction_revision: 1 }), () => withBase);
    await screen.findByShadowTestId("retraction-base");
    expect(onBaseChanged).not.toHaveBeenCalled();
  });

  it("deletes the database on request and shows why a download failed", async () => {
    const failed: RetractionStatus = { ...withBase, error: { code: "retraction_unreachable" } };
    const { retractionForget } = show(check({ retraction_base: "2026-12-11" }), () => failed);
    expect(await screen.findByShadowText(t("errors:retraction_unreachable"))).toBeTruthy();
    fireEvent.click(screen.getByShadowRole("button", { name: t("citecheck:retraction_forget") }));
    await waitFor(() => expect(retractionForget).toHaveBeenCalled());
  });
});

describe("retraction warning on a reference's card", () => {
  // Shows the warning for note n1 with the given (fake) API.
  function showAlert(api: Api) {
    return render(
      <ApiContext.Provider value={api}>
        <RetractionAlert noteId="n1" version={0} />
      </ApiContext.Provider>,
    );
  }

  it("warns with the notices, and says nothing when there are none", async () => {
    const retractionNotices = vi.fn().mockResolvedValueOnce([notice]).mockResolvedValue([]);
    const api = fakeApi({ retractionNotices } as Partial<Api>);
    const view = showAlert(api);
    expect(await screen.findByShadowTestId("retraction-alert")).toBeTruthy();
    expect(screen.getByShadowText(noticeText(t, "pt-BR", notice))).toBeTruthy();
    view.rerender(
      <ApiContext.Provider value={api}>
        <RetractionAlert noteId="n2" version={0} />
      </ApiContext.Provider>,
    );
    await waitFor(() => expect(screen.queryByShadowTestId("retraction-alert")).toBeNull());
    expect(retractionNotices).toHaveBeenLastCalledWith("n2");
  });

  it("appears without reopening the card once a database arrives", async () => {
    // Empty at the first read and at the first revision; the database
    // arrives only with the announced one.
    const retractionNotices = vi.fn().mockResolvedValueOnce([]).mockResolvedValueOnce([]).mockResolvedValue([notice]);
    const retractionStatus = vi.fn(() => Promise.resolve(noBase));
    const api = fakeApi({ retractionNotices, retractionStatus } as Partial<Api>);
    showAlert(api);
    await waitFor(() => expect(retractionStatus).toHaveBeenCalled());
    await waitFor(() => expect(retractionNotices).toHaveBeenCalledTimes(2));
    expect(screen.queryByShadowTestId("retraction-alert")).toBeNull();
    announceRetractionRevision(1);
    expect(await screen.findByShadowTestId("retraction-alert")).toBeTruthy();
  });

  it("reads again at the first revision, in case the first read saw an older database", async () => {
    // The first read answers from the old database; by the first status
    // read the new one (revision 1) is in place, and nothing is announced.
    const retractionNotices = vi.fn().mockResolvedValueOnce([]).mockResolvedValue([notice]);
    const retractionStatus = vi.fn(() => Promise.resolve(withBase));
    const api = fakeApi({ retractionNotices, retractionStatus } as Partial<Api>);
    showAlert(api);
    expect(await screen.findByShadowTestId("retraction-alert")).toBeTruthy();
    expect(retractionNotices).toHaveBeenCalledTimes(2);
  });
});
