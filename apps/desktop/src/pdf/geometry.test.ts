import { describe, expect, it } from "vitest";
import { MAX_HIGHLIGHT_CHARS, MAX_HIGHLIGHT_RECTS, passageOf, rangeText, toFractions, tooLong } from "./geometry";

// A page 200 px wide and 400 px tall, drawn 100 px from the left and 50 from the top.
const page = { left: 100, top: 50, width: 200, height: 400 };

describe("toFractions", () => {
  it("joins the runs of one line into one box, as fractions of the page", () => {
    const rects = toFractions(
      [
        { left: 120, top: 90, width: 30, height: 10 },
        { left: 152, top: 91, width: 40, height: 10 },
      ],
      page,
    );
    expect(rects).toEqual([{ x: 0.1, y: 0.1, w: 0.36, h: 0.0275 }]);
  });

  it("keeps lines apart and leaves a column gutter open", () => {
    const rects = toFractions(
      [
        { left: 110, top: 70, width: 40, height: 10 },
        { left: 110, top: 90, width: 40, height: 10 },
        // Same line as the first, across a wide gap: another column.
        { left: 220, top: 70, width: 40, height: 10 },
      ],
      page,
    );
    expect(rects).toHaveLength(3);
    expect(rects.map((r) => r.y)).toEqual([0.05, 0.05, 0.1]);
  });

  it("cuts boxes to the page and drops what falls off it or is too thin", () => {
    const rects = toFractions(
      [
        { left: 80, top: 60, width: 40, height: 10 }, // half off the left edge
        { left: 400, top: 60, width: 40, height: 10 }, // off the page
        { left: 150, top: 200, width: 0.5, height: 10 }, // a line break's box
      ],
      page,
    );
    expect(rects).toEqual([{ x: 0, y: 0.025, w: 0.1, h: 0.025 }]);
  });

  it("gives nothing for a page not drawn yet", () => {
    expect(toFractions([{ left: 0, top: 0, width: 10, height: 10 }], { ...page, width: 0 })).toEqual([]);
  });

  it("gives every box, even past the vault's limit, so the reader can refuse the passage whole", () => {
    const many = Array.from({ length: MAX_HIGHLIGHT_RECTS + 20 }, (_, i) => ({ left: 110, top: 50 + i, width: 20, height: 1 }));
    // One-pixel lines one pixel apart: each is a line of its own.
    expect(toFractions(many, { ...page, height: 1000 })).toHaveLength(MAX_HIGHLIGHT_RECTS + 20);
  });

  it("keeps every fraction within the page", () => {
    for (const r of toFractions([{ left: 100, top: 50, width: 200, height: 400 }], page)) {
      for (const v of [r.x, r.y, r.w, r.h]) expect(v).toBeGreaterThanOrEqual(0);
      expect(r.x + r.w).toBeLessThanOrEqual(1);
      expect(r.y + r.h).toBeLessThanOrEqual(1);
    }
  });
});

describe("passageOf", () => {
  it("reads a selection over several lines of the text layer with its line breaks", () => {
    // The text layer as pdf.js lays it out: a span per run, a <br> per line end.
    const layer = document.createElement("div");
    layer.innerHTML = "<span>A insulina reduziu a</span><br><span>glicemia em adul-</span><br><span>tos jovens.</span>";
    document.body.append(layer);
    try {
      const [first, , last] = Array.from(layer.querySelectorAll("span"), (s) => s.firstChild!);
      const range = document.createRange();
      range.setStart(first, 2);
      range.setEnd(last, 10);
      expect(range.toString()).toBe("insulina reduziu aglicemia em adul-tos jovens");
      expect(rangeText(range)).toBe("insulina reduziu a\nglicemia em adul-\ntos jovens");
      expect(passageOf(rangeText(range))).toBe("insulina reduziu a glicemia em adultos jovens");
      // Inside one run it is the plain text.
      range.setEnd(first, 10);
      expect(rangeText(range)).toBe("insulina");
    } finally {
      layer.remove();
    }
  });

  it("makes one line and joins a word cut at the end of a line", () => {
    expect(passageOf("  A insulina  foi\nadministra-\nda em  jejum.\n")).toBe("A insulina foi administrada em jejum.");
  });

  it("keeps a hyphen that belongs to the words", () => {
    expect(passageOf("pré-\nNatal e anti-inflamatório")).toBe("pré- Natal e anti-inflamatório");
  });
});

describe("tooLong", () => {
  it("counts characters as the core does", () => {
    expect(tooLong("a".repeat(MAX_HIGHLIGHT_CHARS))).toBe(false);
    expect(tooLong("a".repeat(MAX_HIGHLIGHT_CHARS + 1))).toBe(true);
    // An emoji is two UTF-16 units but one character.
    expect(tooLong("😀".repeat(MAX_HIGHLIGHT_CHARS))).toBe(false);
    expect(tooLong("😀".repeat(MAX_HIGHLIGHT_CHARS + 1))).toBe(true);
  });
});
