import { describe, expect, it } from "vitest";
import { captureKeys, isApple, keysLabel, type KeyPress } from "./shortcutKeys";

/** A press of `code` with the modifiers named in `held`. */
function press(code: string, held: Partial<KeyPress> = {}, key = code): KeyPress {
  return { key, code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...held };
}

describe("dictation shortcut keys", () => {
  it("tells an Apple computer by its platform", () => {
    expect(isApple("MacIntel")).toBe(true);
    expect(isApple("Win32")).toBe(false);
    expect(isApple("Linux x86_64")).toBe(false);
  });

  it("keeps listening while only modifiers are down", () => {
    for (const key of ["Control", "Alt", "Shift", "Meta"]) expect(captureKeys(press("x", {}, key), false)).toEqual({ kind: "waiting" });
  });

  it("saves the main modifier as CommandOrControl on every computer", () => {
    expect(captureKeys(press("Space", { ctrlKey: true, shiftKey: true }), false)).toEqual({ kind: "keys", keys: "CommandOrControl+Shift+Space" });
    expect(captureKeys(press("Space", { metaKey: true, shiftKey: true }), true)).toEqual({ kind: "keys", keys: "CommandOrControl+Shift+Space" });
    expect(captureKeys(press("KeyD", { metaKey: true }), false)).toEqual({ kind: "keys", keys: "Super+KeyD" });
    expect(captureKeys(press("KeyD", { ctrlKey: true }), true)).toEqual({ kind: "keys", keys: "Control+KeyD" });
  });

  it("refuses typing keys alone and keys the system cannot take", () => {
    expect(captureKeys(press("KeyA"), false)).toEqual({ kind: "refused", reason: "modifier" });
    expect(captureKeys(press("KeyA", { shiftKey: true }), false)).toEqual({ kind: "refused", reason: "modifier" });
    expect(captureKeys(press("NumpadAdd", { ctrlKey: true }), false)).toEqual({ kind: "refused", reason: "key" });
    expect(captureKeys(press("F25", { ctrlKey: true }), false)).toEqual({ kind: "refused", reason: "key" });
    expect(captureKeys(press("F9"), false)).toEqual({ kind: "keys", keys: "F9" });
    expect(captureKeys(press("F24", { shiftKey: true }), false)).toEqual({ kind: "keys", keys: "Shift+F24" });
  });

  it("shows the keys as each computer labels them", () => {
    expect(keysLabel("CommandOrControl+Shift+Space", false)).toBe("Ctrl+Shift+Space");
    expect(keysLabel("CommandOrControl+Shift+Space", true)).toBe("⌘⇧Space");
    expect(keysLabel("Control+Alt+KeyD", true)).toBe("⌃⌥D");
    expect(keysLabel("Super+Digit5", false)).toBe("Win+5");
    expect(keysLabel("F9", false)).toBe("F9");
  });
});
