import { describe, expect, it } from "vitest";
import { splitCitations } from "./askCitations";

describe("citation marks", () => {
  it("finds single, listed and ranged marks", () => {
    expect(splitCitations("Em março [1], ou abril [2, 3]. Ver [1-3].", 3)).toEqual([
      { text: "Em março " },
      { raw: "[1]", numbers: [1] },
      { text: ", ou abril " },
      { raw: "[2, 3]", numbers: [2, 3] },
      { text: ". Ver " },
      { raw: "[1-3]", numbers: [1, 2, 3] },
      { text: "." },
    ]);
  });

  it("leaves marks that name no passage as text", () => {
    expect(splitCitations("Nada [0] nem [9] nem [a].", 2)).toEqual([{ text: "Nada [0] nem [9] nem [a]." }]);
    expect(splitCitations("Longe [1-40]", 50)).toEqual([{ text: "Longe [1-40]" }]);
  });

  it("does not take a numbered Markdown link for a citation", () => {
    expect(splitCitations("Veja [1](https://example.org).", 1)).toEqual([{ text: "Veja [1](https://example.org)." }]);
    expect(splitCitations("[1][2]", 2)).toEqual([
      { raw: "[1]", numbers: [1] },
      { raw: "[2]", numbers: [2] },
    ]);
  });

  it("drops the numbers past the last passage but keeps the rest", () => {
    expect(splitCitations("[2;7]", 3)).toEqual([{ raw: "[2;7]", numbers: [2] }]);
  });

  it("leaves a whole mark as text when any part of it is invalid, as the backend does", () => {
    expect(splitCitations("Ver [1,3-2].", 3)).toEqual([{ text: "Ver [1,3-2]." }]);
    expect(splitCitations("Ver [0-3].", 3)).toEqual([{ text: "Ver [0-3]." }]);
    expect(splitCitations("Ver [1, 0].", 3)).toEqual([{ text: "Ver [1, 0]." }]);
    expect(splitCitations("Ver [2, 1-20].", 30)).toEqual([{ text: "Ver [2, 1-20]." }]);
  });

  it("does not hang on numbers too big to count one by one", () => {
    const huge = "[9007199254740992-9007199254740992]";
    expect(splitCitations(huge, 3)).toEqual([{ text: huge }]);
    expect(splitCitations("[9007199254740990-9007199254740991]", 3)).toEqual([
      { text: "[9007199254740990-9007199254740991]" },
    ]);
  });
});
