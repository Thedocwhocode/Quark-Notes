// The Enter that ends a list, checked in a real editor state: what it
// leaves in the text is what the engine reads, on the page and in the PDF.
import { describe, expect, it } from "vitest";
import { EditorState } from "@codemirror/state";
import { ensureSyntaxTree } from "@codemirror/language";
import { leaveList, quarkdown } from "./quarkdown";

/** The text after Enter in `text`, where `|` is the cursor before and after;
 * null when the command leaves the key to the others. */
function enter(text: string): string | null {
  const at = text.indexOf("|");
  let state = EditorState.create({ doc: text.replace("|", ""), selection: { anchor: at }, extensions: quarkdown() });
  ensureSyntaxTree(state, state.doc.length, 5000);
  if (!leaveList({ state, dispatch: (tr) => (state = tr.state) })) return null;
  const pos = state.selection.main.head;
  return `${state.sliceDoc(0, pos)}|${state.sliceDoc(pos)}`;
}

describe("Enter on an empty item", () => {
  it("leaves a blank line between the list and what is typed next", () => {
    expect(enter("- a\n- b\n- |")).toBe("- a\n- b\n\n|");
    expect(enter("1. a\n2. b\n3. |")).toBe("1. a\n2. b\n\n|");
    expect(enter("- [ ] a\n- [ ] b\n- [ ] |")).toBe("- [ ] a\n- [ ] b\n\n|");
    // Inside a quote, the blank line belongs to the quote too.
    expect(enter("> - a\n> - b\n> - |")).toBe("> - a\n> - b\n> \n> |");
  });

  it("adds no second blank line, and goes up one level in a list inside another", () => {
    expect(enter("- a\n\n- |")).toBe("- a\n\n|");
    expect(enter("- a\n  - b\n  - c\n  - |")).toBe("- a\n  - b\n  - c\n- |");
  });

  it("leaves every other Enter alone", () => {
    for (const text of ["- a|", "texto|", "|", "- a\n- b|", "---|"]) expect(enter(text), text).toBeNull();
  });
});
