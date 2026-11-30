import { describe, expect, it, vi } from "vitest";
import { render } from "@testing-library/react";
import { Preview, safeEngineCss, sanitize, typesetMath } from "./Preview";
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
