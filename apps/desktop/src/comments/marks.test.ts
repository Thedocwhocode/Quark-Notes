import { describe, expect, it, vi } from "vitest";
import { EditorState, type TransactionSpec } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import {
  commentMarks,
  decorations,
  draftRange,
  drawnMarks,
  markRange,
  marksFor,
  setActiveMark,
  setCommentMarks,
  setDraftMark,
  trackChanges,
  watchDraft,
} from "./marks";
import type { CommentThread, NoteSuggestion } from "../lib/types";
import { remoteChanges } from "../editor/edits";

/** An editor state holding `text`, with the comment highlights. */
function start(text: string) {
  let state = EditorState.create({ doc: text, extensions: [commentMarks] });
  const run = (spec: TransactionSpec) => {
    state = state.update(spec).state;
  };
  return { run, get: () => state };
}

const thread = (id: string, from: number, to: number, extra: Partial<CommentThread> = {}): CommentThread => ({
  id,
  from,
  to,
  place: "here",
  quote: "",
  done: false,
  comments: [],
  ...extra,
});

describe("comment highlights", () => {
  it("keep the draft on its words when another device changes both sides of them", () => {
    const e = start("aa target zz");
    e.run({ effects: setDraftMark.of({ from: 3, to: 9 }) });
    e.run({ changes: remoteChanges("aa target zz", "bb target yy") });
    expect(e.get().doc.toString()).toBe("bb target yy");
    expect(draftRange(e.get())).toEqual({ from: 3, to: 9 });
  });

  it("keep the draft when far too much changed on both sides to compare word by word", () => {
    const many = (p: string) => Array.from({ length: 300 }, (_, i) => `${p}${i}`).join(" ");
    const before = `${many("a")} target ${many("c")}`;
    const e = start(before);
    const at = before.indexOf("target");
    e.run({ effects: setDraftMark.of({ from: at, to: at + 6 }) });
    const after = `${many("b")} target ${many("d")}`;
    e.run({ changes: remoteChanges(before, after) });
    expect(e.get().doc.toString()).toBe(after);
    const now = after.indexOf("target");
    expect(draftRange(e.get())).toEqual({ from: now, to: now + 6 });
    // The same change with the words themselves gone takes the draft away.
    e.run({ changes: remoteChanges(after, `${many("e")} ${many("f")}`) });
    expect(draftRange(e.get())).toBeNull();
  });

  it("keep the draft on a repeated word when far too much changed around it", () => {
    const many = (p: string) => Array.from({ length: 300 }, (_, i) => `${p}${i}`).join(" ");
    // No word stands once in each text: "target" is there twice in both.
    const before = `${many("a")} target target ${many("c")}`;
    const after = `${many("b")} target target ${many("d")}`;
    for (const which of [0, 1]) {
      const e = start(before);
      const at = before.indexOf("target") + which * 7;
      e.run({ effects: setDraftMark.of({ from: at, to: at + 6 }) });
      e.run({ changes: remoteChanges(before, after) });
      expect(e.get().doc.toString()).toBe(after);
      const now = after.indexOf("target") + which * 7;
      expect(draftRange(e.get())).toEqual({ from: now, to: now + 6 });
    }
    // Both taken away (the words the draft was on with them): it goes too.
    const e = start(before);
    const at = before.indexOf("target");
    e.run({ effects: setDraftMark.of({ from: at, to: at + 6 }) });
    e.run({ changes: remoteChanges(before, `${many("b")} ${many("d")}`) });
    expect(draftRange(e.get())).toBeNull();
  });

  it("follow their words while text is typed before and inside them", () => {
    const e = start("O gato dorme.");
    e.run({ effects: setCommentMarks.of({ marks: marksFor([thread("a", 2, 6)]), tracked: false }) });
    e.run({ changes: { from: 0, insert: "Hoje, " } });
    e.run({ changes: { from: 9, insert: "r" } });
    expect(e.get().doc.toString()).toBe("Hoje, O grato dorme.");
    expect(drawnMarks(e.get())).toEqual([[8, 13]]);
    expect(markRange(e.get(), "a")).toEqual({ from: 8, to: 13 });
  });

  it("land where the words are now when typing went on during the read", () => {
    const e = start("um dois três");
    // The read goes out on this text, then a word is typed before "dois".
    e.run({ effects: trackChanges.of(true) });
    e.run({ changes: { from: 0, insert: "zero " } });
    e.run({ effects: setCommentMarks.of({ marks: marksFor([thread("a", 3, 7)]), tracked: true }) });
    expect(drawnMarks(e.get())).toEqual([[8, 12]]);
    // An untracked answer is taken as it is.
    e.run({ effects: setCommentMarks.of({ marks: marksFor([thread("a", 3, 7)]), tracked: false }) });
    expect(drawnMarks(e.get())).toEqual([[3, 7]]);
    // A read that failed stops the keeping: what is typed after it is not
    // kept for an answer that will not come.
    e.run({ effects: trackChanges.of(true) });
    e.run({ effects: trackChanges.of(false) });
    e.run({ changes: { from: 0, insert: "x" } });
    e.run({ effects: setCommentMarks.of({ marks: marksFor([thread("a", 3, 7)]), tracked: true }) });
    expect(drawnMarks(e.get())).toEqual([[3, 7]]);
  });

  it("draw settled threads only while picked, and none without a place", () => {
    const e = start("abc def ghi");
    const threads = [
      thread("open", 0, 3),
      thread("done", 4, 7, { done: true }),
      thread("gone", 8, 8, { place: "gone" }),
      thread("later", 0, 0, { place: "later" }),
    ];
    e.run({ effects: setCommentMarks.of({ marks: marksFor(threads), tracked: false }) });
    expect(drawnMarks(e.get())).toEqual([[0, 3]]);
    e.run({ effects: setActiveMark.of("done") });
    expect(drawnMarks(e.get())).toEqual([
      [0, 3],
      [4, 7],
    ]);
    expect(markRange(e.get(), "gone")).toBeNull();
    e.run({ effects: setActiveMark.of(null) });
    expect(drawnMarks(e.get())).toEqual([[0, 3]]);
  });

  it("keep the words a comment is being written about while the text changes", () => {
    const e = start("primeiro segundo");
    e.run({ effects: setDraftMark.of({ from: 9, to: 16 }) });
    e.run({ changes: { from: 0, insert: ">> " } });
    expect(draftRange(e.get())).toEqual({ from: 12, to: 19 });
    // All of them deleted: nothing left to comment on.
    e.run({ changes: { from: 12, to: 19 } });
    expect(draftRange(e.get())).toBeNull();
    e.run({ effects: setDraftMark.of({ from: 0, to: 2 }) });
    e.run({ effects: setDraftMark.of(null) });
    expect(draftRange(e.get())).toBeNull();
  });

  it("clamp places to the text and leave empty ones out", () => {
    const set = decorations(
      [
        { id: "a", from: 2, to: 99, done: false },
        { id: "b", from: 5, to: 5, done: false },
        { id: "c", from: -4, to: 1, done: false },
      ],
      null,
      6,
    );
    const out: [number, number][] = [];
    set.between(0, 6, (from, to) => {
      out.push([from, to]);
    });
    expect(out).toEqual([
      [0, 1],
      [2, 6],
    ]);
  });

  it("strike an open suggestion's words, keep its proposed words out of the marks, and draw a decided one only while picked", () => {
    const e = start("abc def ghi");
    const suggestion = (id: string, from: number, to: number, state: NoteSuggestion["state"]): NoteSuggestion => ({
      id,
      from,
      to,
      place: "here",
      quote: "",
      text: "X",
      by: "b",
      name: "",
      at: 0,
      mine: false,
      state,
      decided_by: "",
      decided_name: "",
      decided_mine: false,
    });
    const marks = marksFor([thread("t", 0, 3)], [suggestion("s", 4, 7, "open"), suggestion("r", 8, 11, "rejected")]);
    expect(marks.map((m) => [m.id, m.done, m.text])).toEqual([
      ["t", false, undefined],
      ["s", false, "X"],
      ["r", true, "X"],
    ]);
    e.run({ effects: setCommentMarks.of({ marks, tracked: false }) });
    expect(drawnMarks(e.get())).toEqual([
      [0, 3],
      [4, 7],
    ]);
    // Restyled through its own spec: the proposed words go along, and the
    // drawing after the words is never taken for a mark.
    e.run({ effects: setActiveMark.of("r") });
    expect(drawnMarks(e.get())).toEqual([
      [0, 3],
      [4, 7],
      [8, 11],
    ]);
    expect(markRange(e.get(), "s")).toEqual({ from: 4, to: 7 });
    const classes: string[] = [];
    decorations(marks, "r", 11).between(0, 11, (_f, _t, d) => {
      classes.push(d.spec.widget ? "widget" : (d.spec.class as string));
    });
    expect(classes).toEqual([
      "qn-comment-mark",
      "qn-comment-mark qn-suggest-del",
      "widget",
      "qn-comment-mark qn-comment-mark-active qn-suggest-del",
    ]);
  });
});

describe("draft watch", () => {
  it("tells when the draft's words read differently, until stopped", () => {
    const view = new EditorView({ state: EditorState.create({ doc: "um dois três", extensions: [commentMarks] }) });
    const watch = vi.fn();
    const stop = watchDraft(view, watch);
    view.dispatch({ effects: setDraftMark.of({ from: 3, to: 7 }) });
    expect(watch).toHaveBeenCalledTimes(1);
    // Typed elsewhere: the words read the same, nothing said.
    view.dispatch({ changes: { from: 12, insert: "!" } });
    expect(watch).toHaveBeenCalledTimes(1);
    view.dispatch({ changes: { from: 4, insert: "r" } });
    expect(watch).toHaveBeenCalledTimes(2);
    stop();
    view.dispatch({ changes: { from: 4, to: 5 } });
    expect(watch).toHaveBeenCalledTimes(2);
    view.destroy();
  });
});
