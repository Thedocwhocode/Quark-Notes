// The icon catalogs the build makes: only the short list of names chosen
// in scripts/folder-icons-list.mjs, never a whole set.
import { describe, expect, it } from "vitest";
import { catalog, chosen } from "../../scripts/folder-icons.mjs";
import { COMMON, HEALTH } from "../../scripts/folder-icons-list.mjs";
import { ICON_SETS } from "./folderStyle";

const repeated = (list: string[]) => list.filter((n, i) => list.indexOf(n) !== i);

describe("folder icon catalogs", () => {
  it("lists each name once", () => {
    expect(repeated(COMMON)).toEqual([]);
    expect(repeated(HEALTH)).toEqual([]);
  });

  it("keeps only the chosen icons, a few hundred per set at most", async () => {
    for (const set of ICON_SETS) {
      const { icons } = await catalog(set);
      const keep = chosen(set);
      expect(icons.length, set).toBeGreaterThan(100);
      expect(icons.length, set).toBeLessThanOrEqual(300);
      expect(icons.filter(([name]) => !keep.has(name)), set).toEqual([]);
    }
  }, 60_000);

  it("finds every chosen name in some set, so a typo never goes unnoticed", async () => {
    const names = new Map<string, Set<string>>();
    for (const set of ICON_SETS) names.set(set, new Set((await catalog(set)).icons.map(([n]) => n)));
    expect(COMMON.filter((n) => ![...names.values()].some((s) => s.has(n)))).toEqual([]);
    expect(HEALTH.filter((n) => !names.get("health")!.has(n))).toEqual([]);
  }, 60_000);

  it("keeps the icons a folder most often wants", async () => {
    const has = async (set: (typeof ICON_SETS)[number], name: string) => (await catalog(set)).icons.some(([n]) => n === name);
    expect(await has("tabler", "folder")).toBe(true);
    expect(await has("phosphor", "stethoscope")).toBe(true);
    expect(await has("lucide", "book-open")).toBe(true);
    expect(await has("health", "cardiology")).toBe(true);
  }, 60_000);
});
