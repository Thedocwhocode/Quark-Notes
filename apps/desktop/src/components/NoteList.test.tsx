import { afterEach, describe, expect, it, vi } from "vitest";
import { formatWhen } from "./NoteList";

describe("formatWhen", () => {
  afterEach(() => vi.restoreAllMocks());

  it("shows the hour for today and the day and month otherwise, in the language asked", () => {
    const now = new Date(2026, 11, 1, 15, 30).getTime();
    const earlier = new Date(2026, 10, 3, 9, 0).getTime();
    expect(formatWhen(now, now, "en")).toBe(new Intl.DateTimeFormat("en", { hour: "2-digit", minute: "2-digit" }).format(now));
    expect(formatWhen(earlier, now, "es")).toBe(new Intl.DateTimeFormat("es", { day: "2-digit", month: "short" }).format(earlier));
  });

  it("shows nothing for a time no date can hold, rather than throwing", () => {
    const now = new Date(2026, 11, 1, 15, 30).getTime();
    expect(formatWhen(9e18, now, "en")).toBe("");
    expect(formatWhen(Number.NaN, now, "pt-BR")).toBe("");
  });

  it("builds a language's formatters once, not once per note", () => {
    const built = vi.spyOn(Intl, "DateTimeFormat");
    const now = new Date(2026, 11, 1, 15, 30).getTime();
    for (let i = 0; i < 50; i++) {
      formatWhen(now - i * 86_400_000, now, "zh-CN");
    }
    expect(built.mock.calls.length).toBeLessThanOrEqual(2);
  });
});
