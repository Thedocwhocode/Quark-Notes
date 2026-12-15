import { fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Api } from "../lib/api";
import { ApiContext } from "../lib/context";
import { noteSaves } from "../lib/noteSaves";
import type { NoteSummary, SiteFile, SitePage } from "../lib/types";
import { t } from "../i18n";
import { articles as folder, madeNote as note } from "../test/references";
import { SiteDialog } from "./SiteDialog";

/** The dialog open on the "Artigos" folder, with `extra` as the app's
 * calls and `onClose` as what closing it does. */
function show(extra: Partial<Api>, onClose: () => void = () => {}) {
  const api = extra as unknown as Api;
  render(
    <ApiContext.Provider value={api}>
      <SiteDialog folder={folder} onClose={onClose} />
    </ApiContext.Provider>,
  );
}

const canvas: NoteSummary = { ...note("quadro"), kind: "canvas" };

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
    const sitePages = vi.fn().mockResolvedValue([
      { file: "a.html", title: "A", html: `<p>a <a href="c.html">c</a></p><script>x()</script>`, css: "" },
      { file: "c.html", title: "C", html: "<p>c</p>", css: "" },
    ]);
    const saveSite = vi.fn().mockResolvedValue("/home/eu/Downloads/site-quark-notes");
    show({ notes, sitePages, saveSite });
    fireEvent.click(await screen.findByShadowRole("checkbox", { name: "c" }));
    fireEvent.click(screen.getByShadowRole("checkbox", { name: "a" }));
    fireEvent.click(screen.getByShadowRole("button", { name: t("site:export", { count: 2 }) }));
    await waitFor(() => expect(saveSite).toHaveBeenCalled());
    // In the list's order, with the fixed words for left-out links.
    expect(sitePages).toHaveBeenCalledWith(["a", "c"], t("site:unpublished"), t("site:untitled"));
    const files = saveSite.mock.calls[0][0] as SiteFile[];
    expect(files.map((f) => f.name)).toEqual(["index.html", "estilo.css", "a.html", "c.html"]);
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
    await waitFor(() => expect(sitePages).toHaveBeenCalledWith(["a", "b"], t("site:unpublished"), t("site:untitled")));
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

  it("closes mid-export, and the export then saves nothing", async () => {
    const notes = vi.fn().mockResolvedValue([note("a")]);
    let finish: (pages: SitePage[]) => void = () => {};
    const sitePages = vi.fn().mockReturnValue(new Promise<SitePage[]>((done) => (finish = done)));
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
    finish([{ file: "a.html", title: "A", html: "<p>a</p>", css: "" }]);
    await new Promise((r) => setTimeout(r, 0));
    expect(saveSite).not.toHaveBeenCalled();
  });
});
