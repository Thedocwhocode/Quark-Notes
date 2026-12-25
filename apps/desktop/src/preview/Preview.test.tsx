import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render } from "@testing-library/react";
import { screen } from "shadow-dom-testing-library";
import { Preview, safeEngineCss, sanitize, showNoteLinks, typesetMath } from "./Preview";
import { linkTitleCache } from "../editor/noteLinks";
import type { Rendered } from "../lib/types";

describe("sanitize", () => {
  it("removes scripts and event handlers but keeps engine attributes", () => {
    const out = sanitize('<p data-src="0-3" onclick="x()">a</p><script>alert(1)</script><img src=x onerror="y()"><span class="qd-math" data-tex="x^2">x</span>');
    expect(out).not.toMatch(/script|onclick|onerror/);
    expect(out).toContain('data-src="0-3"');
    expect(out).toContain('data-tex="x^2"');
  });
  it("drops style tags and iframes", () => {
    expect(sanitize("<style>*{}</style><iframe src=x></iframe><b>ok</b>")).toBe("<b>ok</b>");
  });
});

describe("engine css", () => {
  it("keeps @page rules and drops anything that loads resources", () => {
    const css = "@page { size: A4; }\n@import url(http://x);\n.a { background: url(http://x) }";
    expect(safeEngineCss(css)).toBe("@page { size: A4; }");
  });
});

describe("math", () => {
  it("typesets data-tex with KaTeX", () => {
    const el = document.createElement("div");
    el.innerHTML = '<span class="qd-math qd-display" data-tex="E = mc^2">E = mc^2</span>';
    typesetMath(el);
    expect(el.querySelector(".katex")).not.toBeNull();
  });
});

describe("Preview", () => {
  it("renders into a shadow root and jumps on click", () => {
    const rendered: Rendered = {
      html: '<article class="qd-doc"><p data-src="7-12">mundo</p></article>',
      css: "",
      meta: {},
      outline: [],
      diagnostics: [],
    };
    const onJump = vi.fn();
    const { getByTestId } = render(<Preview rendered={rendered} source={"olá 😀 mundo"} onJump={onJump} />);
    const root = getByTestId("preview").shadowRoot!;
    const p = root.querySelector("p")!;
    expect(p.textContent).toBe("mundo");
    p.dispatchEvent(new MouseEvent("click", { bubbles: true, composed: true }));
    // byte 7 = after "olá " (5 bytes) + part of the emoji → rounds to its start (UTF-16 index 4)
    expect(onJump).toHaveBeenCalledWith(4);
  });
});

describe("note links", () => {
  const A = "0b8f2c1e-5d4a-4f3b-9c2d-7e6a5b4c3d2e";
  const B = "1c9e3d2f-6e5b-4a4c-8d3e-8f7b6c5d4e3f";
  const note = (id: string, title: string) => ({
    id, folder_id: null, kind: "doc" as const, title, excerpt: "", pinned: false, created_at: 0, updated_at: 0, trashed: false, sensitive: false, guarded: false,
  });

  it("shows each link as its note's title, leaves code alone and marks a note you don't have", async () => {
    const root = document.createElement("div");
    root.innerHTML = `<p>Veja [[qn:${A}]] e [[qn:${B}]].</p><pre><code>[[qn:${A}]]</code></pre>`;
    const titles = linkTitleCache(async (ids) => ids.filter((id) => id === A).map((id) => note(id, "Método")));
    showNoteLinks(root, { titles, missing: "nota que você não tem", untitled: "Sem título" }, () => true);
    // Until the titles come, each link keeps its own text.
    expect(root.querySelector("a.qn-note-link")?.textContent).toBe(`[[qn:${A}]]`);
    await vi.waitFor(() => expect(root.querySelector("a.qn-note-link")?.textContent).toBe("Método"));
    const links = [...root.querySelectorAll("a.qn-note-link")];
    expect(links.map((a) => a.textContent)).toEqual(["Método", "nota que você não tem"]);
    expect(links[1].classList.contains("qn-note-link-missing")).toBe(true);
    expect(root.querySelector("p")!.textContent).toBe("Veja Método e nota que você não tem.");
    expect(root.querySelector("code")!.textContent).toBe(`[[qn:${A}]]`);
    // Without a way to open notes, no link is focusable.
    expect(links.every((a) => !a.hasAttribute("href"))).toBe(true);
  });

  it("leaves text already inside a link alone, and makes only notes the vault has focusable", async () => {
    const root = document.createElement("div");
    root.innerHTML = `<p><a href="https://exemplo.org">[[qn:${A}]]</a> [[qn:${A}]] [[qn:${B}]]</p>`;
    const titles = linkTitleCache(async (ids) => ids.filter((id) => id === A).map((id) => note(id, "Método")));
    showNoteLinks(root, { titles, missing: "?", untitled: "Sem título", open: vi.fn() }, () => true);
    await vi.waitFor(() => expect(root.querySelector("a.qn-note-link")?.textContent).toBe("Método"));
    expect(root.querySelector("a:not(.qn-note-link)")!.textContent).toBe(`[[qn:${A}]]`);
    const links = [...root.querySelectorAll<HTMLAnchorElement>("a.qn-note-link")];
    expect(links.map((a) => a.getAttribute("href"))).toEqual(["#", null]);
  });

  it("opens a linked note on click instead of jumping", async () => {
    const rendered: Rendered = {
      html: `<article class="qd-doc"><p data-src="0-48">Veja [[qn:${A}]]</p></article>`,
      css: "",
      meta: {},
      outline: [],
      diagnostics: [],
    };
    const open = vi.fn();
    const onJump = vi.fn();
    const titles = linkTitleCache(async (ids) => ids.map((id) => note(id, "Método")));
    const { getByTestId } = render(
      <Preview rendered={rendered} source={`Veja [[qn:${A}]]`} onJump={onJump} links={{ titles, missing: "?", untitled: "Sem título", open }} />,
    );
    const root = getByTestId("preview").shadowRoot!;
    await vi.waitFor(() => expect(root.querySelector("a.qn-note-link")?.textContent).toBe("Método"));
    root.querySelector("a.qn-note-link")!.dispatchEvent(new MouseEvent("click", { bubbles: true, composed: true }));
    expect(open).toHaveBeenCalledWith(A);
    expect(onJump).not.toHaveBeenCalled();
  });

  it("shows the address of an outside link on click, to copy", async () => {
    const rendered: Rendered = {
      html: '<article class="qd-doc"><p data-src="0-9"><a href="https://exemplo.org/artigo">artigo</a></p></article>',
      css: "",
      meta: {},
      outline: [],
      diagnostics: [],
    };
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText } }));
    const onJump = vi.fn();
    const { rerender } = render(<Preview rendered={rendered} source="[artigo]" onJump={onJump} />);
    const root = screen.getByTestId("preview").shadowRoot!;
    const click = new MouseEvent("click", { bubbles: true, composed: true, cancelable: true });
    root.querySelector("a")!.dispatchEvent(click);
    // The webview must not leave the app for the page.
    expect(click.defaultPrevented).toBe(true);
    expect(onJump).not.toHaveBeenCalled();
    expect((await screen.findByRole("alert")).textContent).toContain("https://exemplo.org/artigo");
    fireEvent.click(screen.getByShadowText("Copiar endereço"));
    expect(writeText).toHaveBeenCalledWith("https://exemplo.org/artigo");
    expect(await screen.findByShadowText("Copiado")).toBeTruthy();
    // Another note, or an edit: the notice is about a text no longer shown.
    rerender(<Preview rendered={{ ...rendered, html: "<p>outra</p>" }} source="outra" onJump={onJump} />);
    expect(screen.queryByRole("alert")).toBeNull();
    vi.unstubAllGlobals();
  });

  it("does not call a link copied when the copy of the one before it ends late", async () => {
    const link = (x: string) => `<a href="https://exemplo.org/${x}">${x}</a>`;
    const rendered: Rendered = { html: `<p>${link("a")} ${link("b")}</p>`, css: "", meta: {}, outline: [], diagnostics: [] };
    let finish: () => void = () => undefined;
    const writeText = vi.fn(() => new Promise<void>((done) => (finish = done)));
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText } }));
    render(<Preview rendered={rendered} source="" />);
    const [a, b] = screen.getByTestId("preview").shadowRoot!.querySelectorAll("a");
    fireEvent.click(a);
    fireEvent.click(await screen.findByShadowText("Copiar endereço"));
    fireEvent.click(b);
    await act(async () => finish());
    expect(screen.getByRole("alert").textContent).toContain("https://exemplo.org/b");
    expect(screen.queryByShadowText("Copiado")).toBeNull();
    vi.unstubAllGlobals();
  });

  it("shows the words for a missing note again when the language changes", async () => {
    const rendered: Rendered = {
      html: `<article class="qd-doc"><p data-src="0-48">Veja [[qn:${B}]]</p></article>`,
      css: "",
      meta: {},
      outline: [],
      diagnostics: [],
    };
    const titles = linkTitleCache(async () => []);
    const shown = (missing: string) => (
      <Preview rendered={rendered} source={`Veja [[qn:${B}]]`} links={{ titles, missing, untitled: "-" }} />
    );
    const { getByTestId, rerender } = render(shown("nota que você não tem"));
    const root = getByTestId("preview").shadowRoot!;
    await vi.waitFor(() => expect(root.querySelector("a.qn-note-link")?.textContent).toBe("nota que você não tem"));
    rerender(shown("a note you don't have"));
    await vi.waitFor(() => expect(root.querySelector("a.qn-note-link")?.textContent).toBe("a note you don't have"));
  });
});
