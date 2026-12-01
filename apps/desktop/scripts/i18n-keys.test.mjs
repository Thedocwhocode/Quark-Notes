import { describe, expect, it } from "vitest";
import { templateKeyPattern } from "./i18n-keys.mjs";

describe("templateKeyPattern", () => {
  it("counts only keys that fit every literal part of the template", () => {
    const note = templateKeyPattern(["ask:model_", "_note"]);
    expect(note.test("ask:model_qwen3_1_7b_q8_0_note")).toBe(true);
    // Shares the start but not the end: the old check counted it as used.
    expect(note.test("ask:model_old_tip")).toBe(false);
    expect(note.test("ask:model__note")).toBe(false);
  });

  it("keeps a template's key inside its namespace", () => {
    const tool = templateKeyPattern(["canvas:tool_", ""]);
    expect(tool.test("canvas:tool_hand")).toBe(true);
    expect(tool.test("canvas:color_red")).toBe(false);
    expect(tool.test("canvas:tool_a:b")).toBe(false);
  });
});
