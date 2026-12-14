import { vi } from "vitest";

/** A stand-in 2D canvas context for the test window, which has none: every
 * drawing call does nothing, and the titles written are kept in `texts`,
 * so a test can see what a drawing showed. Returns the restore function. */
export function fakeCanvas() {
  const texts: string[] = [];
  const ctx = new Proxy({} as Record<string, unknown>, {
    get: (target, key: string) => {
      if (key === "fillText") return (text: string) => texts.push(text);
      if (key in target) return target[key];
      return () => {};
    },
    set: (target, key: string, value) => {
      target[key] = value;
      return true;
    },
  });
  const spy = vi
    .spyOn(HTMLCanvasElement.prototype, "getContext")
    .mockImplementation(() => ctx as unknown as CanvasRenderingContext2D);
  return { texts, restore: () => spy.mockRestore() };
}
