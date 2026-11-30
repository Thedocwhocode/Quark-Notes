import { describe, expect, it } from "vitest";
import { EditorSelection, EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { insertDictation } from "./commands";

function makeView(doc: string, anchor: number, head = anchor) {
  const parent = document.createElement("div");
  return new EditorView({ state: EditorState.create({ doc, selection: EditorSelection.single(anchor, head) }), parent });
}

describe("dictated text", () => {
  it("joins the previous word with a space and leaves the cursor after it", () => {
    const v = makeView("Comprar", 7);
    insertDictation(v, " pão e café ");
    expect(v.state.doc.toString()).toBe("Comprar pão e café");
    expect(v.state.selection.main.head).toBe(v.state.doc.length);
  });

  it("adds no space at the start of a line or after one", () => {
    const v = makeView("Lista: ", 7);
    insertDictation(v, "arroz");
    expect(v.state.doc.toString()).toBe("Lista: arroz");
    const empty = makeView("", 0);
    insertDictation(empty, "olá");
    expect(empty.state.doc.toString()).toBe("olá");
  });

  it("replaces a selection and ignores empty text", () => {
    const v = makeView("trocar isto aqui", 7, 11);
    insertDictation(v, "aquilo");
    expect(v.state.doc.toString()).toBe("trocar aquilo aqui");
    insertDictation(v, "   ");
    expect(v.state.doc.toString()).toBe("trocar aquilo aqui");
  });

  it("puts a transcript in a paragraph of its own", () => {
    const v = makeView("Reunião de terça", 3);
    insertDictation(v, "[00:00] bom dia\n[00:04] vamos começar", true);
    expect(v.state.doc.toString()).toBe("Reunião de terça\n\n[00:00] bom dia\n[00:04] vamos começar");
  });
});
