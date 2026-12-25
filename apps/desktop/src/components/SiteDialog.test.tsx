import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Api } from "../lib/api";
import { ApiContext } from "../lib/context";
import { noteSaves } from "../lib/noteSaves";
import type { NoteSummary, SiteFile, SitePages } from "../lib/types";
import { SensitiveOpenContext } from "../lib/sensitive";
import { t } from "../i18n";
import { articles as folder, madeNote as note } from "../test/references";
import { SiteDialog } from "./SiteDialog";

/** The dialog open on the "Artigos" folder, with `extra` as the app's
 * calls and `onClose` as what closing it does. */
function show(extra: Partial<Api>, onClose: () => void = () => {}, drawer = false) {
  const api = extra as unknown as Api;
  render(
    <ApiContext.Provider value={api}>
      <SensitiveOpenContext.Provider value={drawer}>
        <SiteDialog folder={folder} onClose={onClose} />
      </SensitiveOpenContext.Provider>
    </ApiContext.Provider>,
  );
}

const canvas: NoteSummary = { ...note("quadro"), kind: "canvas" };
/** A page as the vault renders it, for the exports below. */
const PAGE = { file: "a.html", title: "A", html: "<p>a</p>", css: "" };

afterEach(() => {
  vi.restoreAllMocks();
  noteSaves.reset();
});

describe("site dialog", () => {
  it("offers only the folder's text notes, none ticked, with the warning", async () => {
    const notes = vi.fn().mockResolvedValue([note("Introdução"), canvas, { ...note("Velha"), trashed: true }]);
    show({ notes });
    expect(await screen.findByShadowRole("checkbox", { name: "Introdução" })).toBeTruthy();
    expect(notes).toHaveBeenCalledWith("f1");
    expect(screen.queryByShadowRole("checkbox", { name: "quadro" })).toBeNull();
    expect(screen.queryByShadowRole("checkbox", { name: "Velha" })).toBeNull();
    expect(screen.getByShadowText(t("site:warning"))).toBeTruthy();
    const go = screen.getByShadowRole("button", { name: t("site:export", { count: 0 }) }) as HTMLButtonElement;
    expect(go.disabled).toBe(true);
  });

  it("exports the ticked notes, builds the site with no script and says where it went", async () => {
    const notes = vi.fn().mockResolvedValue([note("a"), note("b"), note("c")]);
    const sitePages = vi.fn().mockResolvedValue({
      pages: [
        { file: "a.html", title: "A", html: `<p>a <a href="c.html">c</a></p><script>x()</script>`, css: "" },
        { file: "c.html", title: "C", html: "<p>c</p>", css: "" },
      ],
      leftOut: [],
    });
    const saveSite = vi.fn().mockResolvedValue("/home/eu/Downloads/site-quark-notes");
    show({ notes, sitePages, saveSite });
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: "c" }));
    fireEvent.click(screen.getByShadowRole("checkbox", { name: "a" }));
    fireEvent.click(screen.getByShadowRole("button", { name: t("site:export", { count: 2 }) }));
    await waitFor(() => expect(saveSite).toHaveBeenCalled());
    // In the list's order, with the fixed words for left-out links.
    expect(sitePages).toHaveBeenCalledWith(["a", "c"], t("site:unpublished"), t("site:untitled"), false);
    const files = saveSite.mock.calls[0][0] as SiteFile[];
    expect(files.map((f) => f.name)).toEqual(["index.html", "estilo.css", "a.html", "c.html", "icone.svg"]);
    for (const f of files) expect(f.text.toLowerCase()).not.toContain("<script");
    expect(files[2].text).toContain('<a href="c.html">c</a>');
    expect(await screen.findByShadowText(t("site:saved", { path: "/home/eu/Downloads/site-quark-notes" }))).toBeTruthy();
  });

  it("selects every note at once, and shows a failure", async () => {
    const notes = vi.fn().mockResolvedValue([note("a"), note("b")]);
    const sitePages = vi.fn().mockRejectedValue({ code: "invalid_input", vars: { detail: "x" } });
    show({ notes, sitePages });
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: t("site:all") }));
    fireEvent.click(screen.getByShadowRole("button", { name: t("site:export", { count: 2 }) }));
    await waitFor(() => expect(sitePages).toHaveBeenCalledWith(["a", "b"], t("site:unpublished"), t("site:untitled"), false));
    // The failure joins the warning that is always shown.
    await waitFor(() => expect(screen.getAllByShadowRole("alert")).toHaveLength(2));
  });

  it("stops when a chosen note has a refused change the person has not discarded", async () => {
    const notes = vi.fn().mockResolvedValue([note("a"), note("b")]);
    const sitePages = vi.fn();
    noteSaves.refuse("b");
    show({ notes, sitePages });
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: t("site:all") }));
    fireEvent.click(screen.getByShadowRole("button", { name: t("site:export", { count: 2 }) }));
    expect(await screen.findByShadowText(t("site:refused_block", { count: 1 }))).toBeTruthy();
    expect(sitePages).not.toHaveBeenCalled();
    // Only the person clears the mark.
    expect(noteSaves.refused("b")).toBe(true);
  });

  /** Shows a folder with "a" and the sensitive "Caso", drawer open, and
   * exports both: the first export leaves "Caso" out, and `then` gives
   * what the try with it answers. */
  function mixed(then: () => Promise<SitePages>) {
    const notes = vi.fn().mockResolvedValue([note("a"), { ...note("Caso"), guarded: true }]);
    const sitePages = vi.fn().mockResolvedValueOnce({ pages: [PAGE], leftOut: ["Caso"] }).mockImplementationOnce(then);
    const saveSite = vi.fn().mockResolvedValueOnce("/home/eu/Downloads/site-quark-notes").mockResolvedValueOnce("/home/eu/Downloads/site-quark-notes (2)");
    show({ notes, sitePages, saveSite }, () => {}, true);
    return { sitePages, saveSite };
  }

  /** Ticks every note, exports, and presses "include" once it can be pressed. */
  async function exportThenInclude(sitePages: ReturnType<typeof vi.fn>) {
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: t("site:all") }));
    fireEvent.click(screen.getByShadowRole("button", { name: t("site:export", { count: 2 }) }));
    expect(await screen.findByShadowText(t("site:left_out_guarded", { count: 1 }))).toBeTruthy();
    expect(sitePages).toHaveBeenLastCalledWith(["a", "Caso"], t("site:unpublished"), t("site:untitled"), false);
    const include = screen.getByShadowRole("button", { name: t("sensitive:include") });
    await waitFor(() => expect(include.hasAttribute("disabled")).toBe(false));
    fireEvent.click(include);
    await waitFor(() => expect(sitePages).toHaveBeenLastCalledWith(["a", "Caso"], t("site:unpublished"), t("site:untitled"), true));
  }

  it("says up front which notes are sensitive, leaves them out and puts them in when asked", async () => {
    const { sitePages, saveSite } = mixed(() => Promise.resolve({ pages: [PAGE, { ...PAGE, file: "caso.html", title: "Caso" }], leftOut: [] }));
    expect(await screen.findByShadowText(t("site:sensitive_hint", { count: 1 }))).toBeTruthy();
    await exportThenInclude(sitePages);
    expect(await screen.findByShadowText(t("site:saved", { path: "/home/eu/Downloads/site-quark-notes (2)" }))).toBeTruthy();
    expect(saveSite).toHaveBeenCalledTimes(2);
    expect(screen.queryByShadowText(t("site:left_out_guarded", { count: 1 }))).toBeNull();
  });

  it("still offers to include the sensitive notes after that try failed", async () => {
    const { sitePages } = mixed(() => Promise.reject({ code: "invalid_input", vars: { detail: "x" } }));
    await exportThenInclude(sitePages);
    // The failure is shown, and the way to try again stays.
    await waitFor(() => expect(screen.getAllByShadowRole("alert").length).toBeGreaterThan(2));
    expect(screen.getByShadowText(t("site:left_out_guarded", { count: 1 }))).toBeTruthy();
    expect(screen.getByShadowRole("button", { name: t("sensitive:include") })).toBeTruthy();
  });

  it("writes no site when only sensitive notes were chosen", async () => {
    const notes = vi.fn().mockResolvedValue([{ ...note("Caso"), guarded: true }]);
    const sitePages = vi.fn().mockResolvedValue({ pages: [], leftOut: ["Caso"] });
    const saveSite = vi.fn();
    show({ notes, sitePages, saveSite });
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: "Caso" }));
    fireEvent.click(screen.getByShadowRole("button", { name: t("site:export", { count: 1 }) }));
    expect(await screen.findByShadowText(t("site:left_out_guarded", { count: 1 }))).toBeTruthy();
    expect(saveSite).not.toHaveBeenCalled();
    expect(screen.queryByShadowText(/site-quark-notes/)).toBeNull();
  });

  it("closes mid-export, and the export then saves nothing", async () => {
    const notes = vi.fn().mockResolvedValue([note("a")]);
    let finish: (site: SitePages) => void = () => {};
    const sitePages = vi.fn().mockReturnValue(new Promise<SitePages>((done) => (finish = done)));
    const saveSite = vi.fn();
    const onClose = vi.fn();
    show({ notes, sitePages, saveSite }, onClose);
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: "a" }));
    fireEvent.click(screen.getByShadowRole("button", { name: t("site:export", { count: 1 }) }));
    await waitFor(() => expect(sitePages).toHaveBeenCalled());
    const close = screen.getByShadowRole("button", { name: t("site:close") }) as HTMLButtonElement;
    expect(close.disabled).toBe(false);
    fireEvent.click(close);
    expect(onClose).toHaveBeenCalled();
    finish({ pages: [{ file: "a.html", title: "A", html: "<p>a</p>", css: "" }], leftOut: [] });
    await new Promise((r) => setTimeout(r, 0));
    expect(saveSite).not.toHaveBeenCalled();
  });
});
