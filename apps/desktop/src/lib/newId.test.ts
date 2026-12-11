import { describe, expect, it } from "vitest";
import { newId } from "./newId";

describe("newId", () => {
  it("draws 12 lowercase letters and digits, different each time", () => {
    const seen = new Set<string>();
    for (let i = 0; i < 50; i++) {
      const id = newId();
      expect(id).toMatch(/^[a-z0-9]{12}$/);
      seen.add(id);
    }
    expect(seen.size).toBe(50);
  });
});
