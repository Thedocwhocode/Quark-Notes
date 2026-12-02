import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { ApiContext } from "../lib/context";
import type { Api } from "../lib/api";
import type { CoverChoice, CoverRendered, CoverTemplate, NoteCover, NoteSummary } from "../lib/types";
import { t } from "../i18n";
import { CoverDialog, PREVIEW_DELAY_MS, lineCol } from "./CoverDialog";
import { CLAMP_MAX_LINES, CoverThumb, FIT_MIN } from "./CoverThumb";
import { COVER_CSS } from "../lib/cover";
import { NoteList } from "./NoteList";

const cover = (over: Partial<CoverRendered> = {}): CoverRendered => ({
  note_id: "n1",
  template: "cientifica",
  kind: "scientific",
  html: "<h1>Metformina</h1>",
  css: "",
  diagnostics: [],
  ...over,
});

const templates: CoverTemplate[] = [
  { id: "cientifica", name: "", kind: "scientific", source: "# .read {titulo}", builtin: true },
  { id: "nota", name: "", kind: "note", source: "# .read {titulo}", builtin: true },
  { id: "u-1", name: "Pôster", kind: "note", source: "## .read {titulo}", builtin: false },
];

function api(over: Partial<Api> = {}) {
  let choice: CoverChoice = { choice: "default" };
  const base: Partial<Api> = {
    coverTemplates: vi.fn(async () => templates),
    noteCover: vi.fn(async (): Promise<NoteCover> => ({ choice, template: "cientifica" })),
    noteCoverSet: vi.fn(async (_id: string, c: CoverChoice): Promise<NoteCover> => {
      choice = c;
      return { choice: c, template: c.choice === "template" ? c.template : null };
    }),
    coverPreview: vi.fn(async (_id: string, _ctx, o?: { template?: string }) => cover({ template: o?.template ?? "", html: `<p>${o?.template ?? "draft"}</p>` })),
    coverSave: vi.fn(async (id: string | null, name: string, kind, source: string) => ({ id: id ?? "u-2", name, kind, source, builtin: false })),
    coverDelete: vi.fn(async () => undefined),
  };
  return { ...base, ...over } as Partial<Api>;
}

function show(a: Partial<Api>, props: { readOnly?: boolean; noteId?: string | null } = {}) {
  const onChanged = vi.fn();
  const onClose = vi.fn();
  const view = (noteId: string | null) => (
    <ApiContext.Provider value={a as unknown as Api}>
      <CoverDialog noteId={noteId} readOnly={props.readOnly} onClose={onClose} onChanged={onChanged} />
    </ApiContext.Provider>
  );
  const r = render(view(props.noteId === undefined ? "n1" : props.noteId));
  return { onChanged, onClose, reopen: (id: string | null) => r.rerender(view(id)) };
}

const option = (key: string) => screen.findByShadowTestId(`cover-option-${key}`, {}, { timeout: 5000 });

describe("cover thumbnail", () => {
  it("keeps scripts, handlers and outside images out of the page and the engine's CSS", () => {
    render(
      <CoverThumb
        cover={cover({
          html: '<h1 onclick="alert(1)">Título</h1><script>alert(2)</script><img src="https://x.test/a.png">',
          css: ".qd-doc { background: url(https://x.test/track.png); color: red }",
        })}
        width={84}
        label="Capa"
      />,
    );
    const host = screen.getByShadowTestId("cover-thumb");
    const page = host.shadowRoot!.querySelector(".qn-cover-page")!;
    expect(page.textContent).toContain("Título");
    expect(page.innerHTML).not.toContain("<script");
    expect(page.innerHTML).not.toContain("onclick");
    expect(page.innerHTML).not.toContain("x.test");
    const styles = [...host.shadowRoot!.querySelectorAll("style")].map((s) => s.textContent).join("\n");
    expect(styles).not.toContain("x.test");
    // 84 of 420 is a fifth: the page keeps its proportions.
    expect(host.style.height).toBe(`${Math.round(594 / 5)}px`);
    expect(host.getAttribute("role")).toBe("img");
  });
});

describe("a long title on a cover", () => {
  // jsdom lays nothing out: the page's height is made to follow the size
  // of its heading, 32px at first, and the lines it and the first
  // paragraph are cut to, as a browser's would.
  function layout(textAt: (px: number, lines: number, paraLines: number) => number) {
    const size = (page: Element) => {
      const h = page.querySelector<HTMLElement>("h1");
      return h?.style.fontSize ? parseFloat(h.style.fontSize) : 32;
    };
    const lines = (page: Element, sel = "h1") => {
      const n = page.querySelector<HTMLElement>(sel)?.dataset.qnLines;
      return n ? Number(n) : Infinity;
    };
    const spies = [
      vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockImplementation(function (this: HTMLElement) {
        return this.classList.contains("qn-cover-page") ? textAt(size(this), lines(this), lines(this, "p")) : 0;
      }),
      vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(function (this: HTMLElement) {
        return this.classList.contains("qn-cover-page") ? 594 : 0;
      }),
      vi.spyOn(window, "getComputedStyle").mockImplementation(() => ({ fontSize: "32px" }) as CSSStyleDeclaration),
    ];
    return () => spies.forEach((s) => s.mockRestore());
  }
  const heading = () => screen.getByShadowTestId("cover-page").querySelector("h1")!;

  it("shrinks the title until the authors and the rest stay on the page", () => {
    // 400px of the rest, and ten lines of title: 720px at 32px, too tall.
    const restore = layout((px) => 400 + px * 10);
    try {
      render(<CoverThumb cover={cover({ html: "<h1>Título comprido</h1><p>Ana Silva</p>" })} width={120} />);
      // 400 + 19.2 × 10 = 592 fits; 22.4px (624) did not.
      expect(heading().style.fontSize).toBe("19.2px");
    } finally {
      restore();
    }
  });

  it("leaves a cover that fits as it is, and shrinks no further than its least", () => {
    const restore = layout(() => 500);
    try {
      render(<CoverThumb cover={cover({ html: "<h1>Curto</h1>" })} width={120} />);
      expect(heading().style.fontSize).toBe("");
    } finally {
      restore();
    }
    // Still too tall at half the size: it stops there.
    const restore2 = layout((px) => 600 + px * 20);
    try {
      render(<CoverThumb cover={cover({ note_id: "n2", html: "<h1>Sem fim</h1>" })} width={120} />);
      const all = screen.getAllByShadowTestId("cover-page");
      const h = all[all.length - 1].querySelector("h1")!;
      expect(h.style.fontSize).toBe(`${32 * FIT_MIN}px`);
      // Cutting its lines does not help either, so it stays whole.
      expect(h.dataset.qnLines).toBeUndefined();
    } finally {
      restore2();
    }
  });

  it("cuts a title too long even at its least size to the lines that fit", () => {
    // 500px of the rest and twenty lines of title: at 16px, 820px. Six
    // lines take 596px, still over; five take 580px and fit.
    const restore = layout((px, lines) => 500 + px * Math.min(lines, 20));
    try {
      render(<CoverThumb cover={cover({ html: "<h1>Título sem fim</h1><p>Ana Silva</p>" })} width={120} />);
      expect(heading().style.fontSize).toBe(`${32 * FIT_MIN}px`);
      expect(heading().dataset.qnLines).toBe("5");
    } finally {
      restore();
    }
    expect(COVER_CSS).toMatch(/\[data-qn-lines="5"\] \{ -webkit-line-clamp: 5; \}/);
    expect(CLAMP_MAX_LINES).toBe(6);
    for (let n = 1; n <= CLAMP_MAX_LINES; n++) expect(COVER_CSS).toContain(`[data-qn-lines="${n}"]`);
  });

  it("cuts what follows the title too when one line of title is not enough", () => {
    // 400px of the rest, twenty lines of title and fifteen of subtitle at
    // 40px each. At 16px and one line of title: 1016px. Cutting the
    // subtitle to four lines makes 576px, which fits; five make 616px.
    // Then the title gets back a line (592px); a third would be 608px.
    const restore = layout((px, lines, para) => 400 + px * Math.min(lines, 20) + 40 * Math.min(para, 15));
    try {
      render(<CoverThumb cover={cover({ html: "<h1>Título sem fim</h1><p>Subtítulo sem fim</p>" })} width={120} />);
      const page = screen.getByShadowTestId("cover-page");
      expect(heading().dataset.qnLines).toBe("2");
      expect(page.querySelector<HTMLElement>("p")!.dataset.qnLines).toBe("4");
    } finally {
      restore();
    }
  });

  it("gives the title back all its lines when, the rest cut, it fits whole", () => {
    // Eight lines of title and fifteen of subtitle. The subtitle cut to six
    // lines makes room for the whole title at 16px: 200 + 128 + 240 = 568px.
    const restore = layout((px, lines, para) => 200 + px * Math.min(lines, 8) + 40 * Math.min(para, 15));
    try {
      render(<CoverThumb cover={cover({ html: "<h1>Título comprido</h1><p>Subtítulo sem fim</p>" })} width={120} />);
      const page = screen.getByShadowTestId("cover-page");
      expect(heading().dataset.qnLines).toBeUndefined();
      expect(page.querySelector<HTMLElement>("p")!.dataset.qnLines).toBe(String(CLAMP_MAX_LINES));
    } finally {
      restore();
    }
  });

  it("keeps the title's size and lines when what spills over is something else", () => {
    const restore = layout(() => 700);
    try {
      render(<CoverThumb cover={cover({ html: "<h1>Título</h1><p>muitas linhas</p>" })} width={120} />);
      expect(heading().style.fontSize).toBe("");
      expect(heading().dataset.qnLines).toBeUndefined();
      // Cutting the paragraph does not help either, so it stays whole.
      const p = screen.getByShadowTestId("cover-page").querySelector<HTMLElement>("p")!;
      expect(p.dataset.qnLines).toBeUndefined();
    } finally {
      restore();
    }
  });

  it("keeps the first block's margin inside the page", () => {
    // Without it the document is pushed 15px down, its bottom passes the
    // page's, and every cover reads as spilling over.
    expect(COVER_CSS).toMatch(/\.qn-cover-page \.qd-doc[^}]*display: flow-root/);
  });
});

describe("cover in the note list", () => {
  it("shows a cover only beside the notes that have one", () => {
    const note = (id: string, title: string): NoteSummary => ({ id, folder_id: null, kind: "doc", title, excerpt: "", pinned: false, created_at: 0, updated_at: 0, trashed: false });
    render(
      <NoteList
        title="Notas"
        notes={[note("n1", "Artigo"), note("n2", "Ideias")]}
        covers={{ n1: cover() }}
        selectedId={null}
        folders={[]}
        inTrash={false}
        canCreate
        onSelect={() => undefined}
        onCreate={() => undefined}
        onPin={() => undefined}
        onMove={() => undefined}
        onTrash={() => undefined}
        onRestore={() => undefined}
        onPurge={() => undefined}
      />,
    );
    expect(screen.getAllByShadowTestId("cover-thumb")).toHaveLength(1);
  });
});

describe("cover dialog", () => {
  it("draws every template with the note's data and keeps the one picked", async () => {
    const a = api();
    const { onChanged } = show(a);
    await waitFor(() => expect(a.coverPreview).toHaveBeenCalledTimes(templates.length));
    expect((await option("default")).getAttribute("aria-checked")).toBe("true");
    // The chosen one wears the app's selected look, the others none.
    expect((await option("default")).style.background).toBe("var(--qn-selected)");
    expect((await option("nota")).style.background).not.toBe("var(--qn-selected)");
    expect(screen.getByShadowRole("img", { name: t("cover:builtin_nota") })).toBeTruthy();
    fireEvent.click(await option("nota"));
    await waitFor(() => expect(a.noteCoverSet).toHaveBeenCalledWith("n1", { choice: "template", template: "nota" }));
    await waitFor(async () => expect((await option("nota")).getAttribute("aria-checked")).toBe("true"));
    expect(onChanged).toHaveBeenCalledTimes(1);
    // Picking what is already chosen asks nothing.
    fireEvent.click(await option("nota"));
    expect(a.noteCoverSet).toHaveBeenCalledTimes(1);
    fireEvent.click(await option("none"));
    await waitFor(() => expect(a.noteCoverSet).toHaveBeenLastCalledWith("n1", { choice: "none" }));
  });

  it("does not change the choice of a read-only note", async () => {
    const a = api();
    show(a, { readOnly: true });
    expect(await screen.findByShadowText(t("cover:read_only"))).toBeTruthy();
    fireEvent.click(await option("nota"));
    await new Promise((r) => setTimeout(r, 20));
    expect(a.noteCoverSet).not.toHaveBeenCalled();
  });

  it("writes a template with a live preview, shows its mistakes by line and column, and saves it", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const coverPreview = vi.fn(async (_id: string, _ctx, o?: { template?: string; source?: string }) =>
        o?.source !== undefined
          ? cover({ template: "", html: "<p>rascunho</p>", diagnostics: o.source.includes("nada") ? [{ severity: "error", message: "unknown field", start: o.source.indexOf(".read {nada}"), end: o.source.length }] : [] })
          : cover({ template: o?.template ?? "" }),
      );
      const a = api({ coverPreview });
      const { onChanged } = show(a);
      await option("u-1");
      fireEvent.click(screen.getByShadowText(t("cover:new")));
      const source = await screen.findByShadowLabelText(t("cover:source"), { selector: "textarea" });
      fireEvent.input(source, { target: { value: "# Título\n.read {nada}" } });
      fireEvent.input(source, { target: { value: "# Título\n\n.read {nada}" } });
      await act(async () => {
        await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS + 10);
      });
      // Only the last text was drawn: the keys before it were let go.
      const drafts = coverPreview.mock.calls.filter((c) => c[2]?.source !== undefined);
      expect(drafts.map((c) => c[2]?.source)).toEqual(["# Título\n\n.read {nada}"]);
      expect(await screen.findByShadowText(t("cover:problem_at", { line: 3, col: 1, message: "unknown field" }))).toBeTruthy();
      // Typing on before the next drawing: the problem keeps its place in
      // the text that was drawn, not a place in the text typed since.
      fireEvent.input(source, { target: { value: "\n\n# Título\n\n.read {nada}" } });
      expect(screen.getByShadowText(t("cover:problem_at", { line: 3, col: 1, message: "unknown field" }))).toBeTruthy();
      const name = screen.getByShadowLabelText(t("cover:name"), { selector: "input" });
      fireEvent.input(name, { target: { value: "Diário" } });
      fireEvent.click(screen.getByShadowText(t("cover:save")));
      await waitFor(() => expect(a.coverSave).toHaveBeenCalledWith(null, "Diário", "note", "\n\n# Título\n\n.read {nada}"));
      await waitFor(() => expect(onChanged).toHaveBeenCalled());
      expect(await screen.findByShadowText(t("cover:title"))).toBeTruthy();
    } finally {
      vi.useRealTimers();
    }
  });

  it("asks before deleting a template of yours, and the app's own have no delete", async () => {
    const a = api();
    const { onChanged } = show(a);
    await option("u-1");
    expect(screen.queryByShadowRole("button", { name: t("cover:delete_label", { name: t("cover:builtin_nota") }) })).toBeNull();
    fireEvent.click(screen.getByShadowRole("button", { name: t("cover:delete_label", { name: "Pôster" }) }));
    expect(a.coverDelete).not.toHaveBeenCalled();
    expect(screen.getByShadowText(t("cover:delete_ask", { name: "Pôster" }))).toBeTruthy();
    fireEvent.click(screen.getByShadowText(t("cover:delete")));
    await waitFor(() => expect(a.coverDelete).toHaveBeenCalledWith("u-1"));
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
  });

  it("drops what a note left behind answers after another one opened", async () => {
    let late: (c: NoteCover) => void = () => undefined;
    const noteCover = vi.fn((id: string) =>
      id === "old" ? new Promise<NoteCover>((r) => (late = r)) : Promise.resolve<NoteCover>({ choice: { choice: "none" }, template: null }),
    );
    const a = api({ noteCover });
    const { reopen } = show(a, { noteId: "old" });
    reopen("new");
    await waitFor(async () => expect((await option("none")).getAttribute("aria-checked")).toBe("true"));
    late({ choice: { choice: "template", template: "nota" }, template: "nota" });
    await new Promise((r) => setTimeout(r, 20));
    expect((await option("none")).getAttribute("aria-checked")).toBe("true");
    expect((await option("nota")).getAttribute("aria-checked")).toBe("false");
  });
});

describe("line and column", () => {
  it("counts lines and columns from 1, in the editor's units", () => {
    expect(lineCol("abc", 0)).toEqual({ line: 1, col: 1 });
    expect(lineCol("çã\n.read", 3)).toEqual({ line: 2, col: 1 });
    expect(lineCol("a\nbc", 99)).toEqual({ line: 2, col: 3 });
  });
});
