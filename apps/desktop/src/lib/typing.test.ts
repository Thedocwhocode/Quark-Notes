import { afterEach, describe, expect, it } from "vitest";
import { isTyping } from "./typing";

afterEach(() => (document.body.innerHTML = ""));

/** Puts `html` on the page and the cursor in its first `[data-here]`. */
function at(html: string): boolean {
  document.body.innerHTML = html;
  document.querySelector<HTMLElement>("[data-here]")!.focus();
  return isTyping();
}

describe("whether the person is typing", () => {
  it("is yes in anything that takes text, and no elsewhere", () => {
    expect(at('<input data-here type="search">')).toBe(true);
    expect(at("<textarea data-here></textarea>")).toBe(true);
    expect(at('<div data-here contenteditable="true" tabindex="0"></div>')).toBe(true);
    expect(at('<input data-here type="checkbox">')).toBe(false);
    expect(at("<button data-here></button>")).toBe(false);
    document.body.innerHTML = "";
    expect(isTyping()).toBe(false);
  });

  it("sees the input a Material field keeps in its shadow root", () => {
    const host = document.body.appendChild(document.createElement("div"));
    const input = host.attachShadow({ mode: "open" }).appendChild(document.createElement("input"));
    input.focus();
    expect(isTyping()).toBe(true);
  });
});
