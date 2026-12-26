// Checks how the reader's search reads print: words match whatever their
// case and accents, across lines and cut words, and a match points back to
// the very letters of the page it came from.
import { describe, expect, it } from "vitest";
import { boxesOf, foldRuns, matchesIn, patternOf, piecesOf } from "./find";
import type { TextRun } from "./engine";

/** Lines of a page, each one a run. */
const lines = (...texts: string[]): TextRun[] => texts.map((text) => ({ text, ends: true }));

/** What a search for `query` picks out of `runs`: the letters of each match. */
function picked(runs: TextRun[], query: string): string[] {
  const text = foldRuns(runs);
  return matchesIn(text, patternOf(query)!).map((m) =>
    piecesOf(text, m)
      .map((p) => runs[p.run].text.slice(p.from, p.to))
      .join("|"),
  );
}

describe("words in a PDF's pages", () => {
  it("match whatever their case and accents, on either side", () => {
    const page = lines("A Hipertensão arterial e a HIPERTENSAO pulmonar");
    expect(picked(page, "hipertensão")).toEqual(["Hipertensão", "HIPERTENSAO"]);
    expect(picked(page, "hipertensao")).toEqual(["Hipertensão", "HIPERTENSAO"]);
    // The accent as a letter of its own, as some files keep it.
    expect(picked(lines("inflamac\u0327a\u0303o"), "inflamação")).toEqual(["inflamac\u0327a\u0303o"]);
    expect(picked(lines("inflamac\u00b8a\u02dco"), "inflamação")).toEqual(["inflamac\u00b8a\u02dco"]);
  });

  it("match across the end of a line, and when a hyphen cuts them there", () => {
    const page = lines("A insulina", "reduziu a glice-", "mia no grupo guarda-", "chuva e a COVID-", "19");
    expect(picked(page, "insulina reduziu")).toEqual(["insulina|reduziu"]);
    expect(picked(page, "glicemia")).toEqual(["glice-|mia"]);
    // A hyphen that belongs to the word is found typed with it.
    expect(picked(page, "guarda-chuva")).toEqual(["guarda-|chuva"]);
    expect(picked(page, "covid-19")).toEqual(["COVID-|19"]);
    expect(picked(lines("glice\u00ad", "mia"), "glicemia")).toEqual(["glice\u00ad|mia"]);
    // In the middle of a line the hyphen counts.
    expect(picked(lines("IL-6 e IL6"), "il6")).toEqual(["IL6"]);
    // Chinese is written without spaces, so a line's end is not one.
    expect(picked(lines("胰岛素降低", "血糖"), "降低血糖")).toEqual(["降低|血糖"]);
    // Nor a hyphen: there is none to find.
    expect(picked(lines("胰岛素降低", "血糖"), "-")).toEqual([]);
  });

  it("match print letters typed the plain way: ligatures, dashes, quotes, spaces", () => {
    expect(picked(lines("coe\ufb01ciente"), "coeficiente")).toEqual(["coe\ufb01ciente"]);
    expect(picked(lines("coe\ufb01ciente"), "ficie")).toEqual(["\ufb01cie"]);
    expect(picked(lines("de 5\u201310 mg"), "5-10 mg")).toEqual(["5\u201310 mg"]);
    expect(picked(lines("a \u201cdose\u201d  d\u2019água"), "\"dose\" d'agua")).toEqual(["\u201cdose\u201d  d\u2019água"]);
  });

  it("are taken as typed, not as a pattern, and nothing typed finds nothing", () => {
    expect(picked(lines("p (0.05) e p 0x05"), "(0.05)")).toEqual(["(0.05)"]);
    expect(picked(lines("a+b [1] \\ c/d"), "a+b [1] \\ c/d")).toEqual(["a+b [1] \\ c/d"]);
    for (const none of ["", "   ", "\u0301", "\u00ad"]) expect(patternOf(none)).toBeNull();
  });

  it("are looked for quickly on a page full of soft hyphens", () => {
    const page = foldRuns(lines("\u00ad".repeat(44)));
    const started = performance.now();
    expect(matchesIn(page, patternOf("-".repeat(22) + "x")!)).toEqual([]);
    expect(performance.now() - started).toBeLessThan(300);
  });

  it("stay whole when one word comes in several runs", () => {
    const runs: TextRun[] = [
      { text: "gli", ends: false },
      { text: "", ends: false },
      { text: "cemia", ends: false },
    ];
    expect(picked(runs, "glicemia")).toEqual(["gli|cemia"]);
  });

  it("are boxed on the page letter by letter, and a run that is not there is passed over", () => {
    const span = Object.assign(document.createElement("span"), { textContent: "a glicemia" });
    const asked: string[] = [];
    Range.prototype.getClientRects = function (this: Range) {
      asked.push(this.toString());
      return [new DOMRect(1, 2, 3, 4)] as unknown as DOMRectList;
    };
    const pieces = [
      { run: 0, from: 2, to: 10 },
      { run: 1, from: 0, to: 1 },
    ];
    expect(boxesOf([span], pieces)).toHaveLength(1);
    expect(asked).toEqual(["glicemia"]);
  });
});
