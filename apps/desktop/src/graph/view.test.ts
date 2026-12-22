import { describe, expect, it } from "vitest";
import { Grid, MAX_SCALE, MIN_SCALE, findNodes, fit, fitLabel, folderColors, labelled, panBy, radius, toScreen, toWorld, zoomAt } from "./view";
import type { Folder, GraphNode } from "../lib/types";

/** A dot at (`x`, `y`) with `links` lines. */
const dot = (id: string, x: number, y: number, links = 0, title = id, folder_id: string | null = null): GraphNode => ({
  id,
  title,
  folder_id,
  kind: "doc",
  links,
  x,
  y,
});

describe("graph camera", () => {
  it("shows every dot with room around and never zooms in past twice", () => {
    const nodes = [dot("a", -100, 0), dot("b", 100, 0)];
    const v = fit(nodes, 448, 448);
    expect(v.x).toBe(0);
    expect(v.y).toBe(0);
    // 400 px of room for 200 units plus a radius on each side.
    expect(v.scale).toBeCloseTo(400 / (200 + 2 * radius(0)));
    expect(fit([dot("a", 5, 5)], 1000, 1000).scale).toBe(2);
    expect(fit([], 100, 100)).toEqual({ x: 0, y: 0, scale: 1 });
    expect(fit(nodes, 0, 0)).toEqual({ x: 0, y: 0, scale: 1 });
  });

  it("turns drawing points into screen points and back", () => {
    const v = { x: 10, y: -20, scale: 3 };
    const [sx, sy] = toScreen(v, 200, 100, 15, -10);
    expect([sx, sy]).toEqual([115, 80]);
    expect(toWorld(v, 200, 100, sx, sy)).toEqual([15, -10]);
  });

  it("zooms toward the pointer and stays within its limits", () => {
    const v = { x: 0, y: 0, scale: 1 };
    const before = toWorld(v, 200, 200, 150, 40);
    const z = zoomAt(v, 2, 200, 200, 150, 40);
    expect(z.scale).toBe(2);
    const after = toWorld(z, 200, 200, 150, 40);
    expect(after[0]).toBeCloseTo(before[0]);
    expect(after[1]).toBeCloseTo(before[1]);
    expect(zoomAt(v, 1000, 200, 200, 0, 0).scale).toBe(MAX_SCALE);
    expect(zoomAt(v, 0.0001, 200, 200, 0, 0).scale).toBe(MIN_SCALE);
  });

  it("pans like a dragged map", () => {
    expect(panBy({ x: 0, y: 0, scale: 2 }, 20, -10)).toEqual({ x: -10, y: 5, scale: 2 });
  });
});

describe("graph dots", () => {
  it("finds the dot under a point, the nearest when two touch it", () => {
    const nodes = [dot("a", 0, 0), dot("b", 9, 0), dot("hub", 300, 300, 100)];
    const grid = new Grid(nodes);
    expect(grid.at(1, 0, 0)).toBe(0);
    expect(grid.at(7, 0, 0)).toBe(1);
    expect(grid.at(100, 100, 0)).toBeNull();
    // Far from its centre but inside a hub's wide disc (a radius of 24).
    expect(grid.at(320, 300, 0)).toBe(2);
    // The slack makes a small dot easier to hit.
    expect(grid.at(0, 6, 0)).toBeNull();
    expect(grid.at(0, 6, 3)).toBe(0);
  });

  it("labels the dots large enough on screen, most linked first", () => {
    const nodes = [dot("small", 0, 0, 0), dot("hub", 10, 0, 25), dot("mid", 20, 0, 4), dot("away", 5000, 0, 50)];
    const v = { x: 0, y: 0, scale: 1 };
    // At scale 1 a dot with no links is 4 px wide: too small for a title.
    expect(labelled(nodes, v, 400, 400)).toEqual([1, 2]);
    expect(labelled(nodes, v, 400, 400, 1)).toEqual([1]);
    expect(labelled(nodes, { ...v, scale: 2 }, 400, 400)).toEqual([1, 2, 0]);
  });

  it("cuts a long title to fit with an ellipsis, between whole characters", () => {
    // Ten pixels a character, as a canvas would measure.
    const measure = (s: string) => Array.from(s).length * 10;
    expect(fitLabel("Curto", 100, measure)).toBe("Curto");
    expect(fitLabel("Título longo demais", 100, measure)).toBe("Título lo…");
    expect(measure(fitLabel("Título longo demais", 100, measure))).toBeLessThanOrEqual(100);
    // A space before the cut goes, and an emoji is never halved.
    expect(fitLabel("ab cdefghij", 40, measure)).toBe("ab…");
    expect(fitLabel("🧠🧠🧠🧠🧠", 30, measure)).toBe("🧠🧠…");
    // Nor is a joined emoji, nor a letter whose accent is written apart,
    // even when only a part of them would fit.
    expect(fitLabel("👩‍🔬 sufixo", 30, measure)).toBe("…");
    expect(fitLabel("👩‍🔬 sufixo", 40, measure)).toBe("👩‍🔬…");
    expect(fitLabel("Cafe\u0301 com leite", 50, measure)).toBe("Caf…");
    // Nothing fits but the ellipsis itself.
    expect(fitLabel("Longo", 5, measure)).toBe("…");
  });

  it("finds notes by title, case and accents aside, most linked first", () => {
    const nodes = [dot("a", 0, 0, 1, "Glicólise"), dot("b", 0, 0, 5, "glicolise anaeróbia"), dot("c", 0, 0, 9, "Krebs")];
    expect(findNodes(nodes, " GLICOLISE ")).toEqual([1, 0]);
    expect(findNodes(nodes, "glicó", 1)).toEqual([1]);
    expect(findNodes(nodes, "  ")).toEqual([]);
    expect(findNodes(nodes, "nada")).toEqual([]);
  });

  it("colors a dot by its folder, steadily for a folder with no color", () => {
    const folders: Folder[] = [{ id: "f1", parent_id: null, name: "Bio", sort: 0, icon: null, color: "red", sensitive: false }];
    const color = folderColors(folders, false);
    expect(color(null, "#root")).toBe("#root");
    const own = color("f1", "#root");
    expect(own).not.toBe("#root");
    const other = color("f2", "#root");
    expect(other).toMatch(/^#|^rgb|^hsl/);
    expect(color("f2", "#root")).toBe(other);
  });
});
