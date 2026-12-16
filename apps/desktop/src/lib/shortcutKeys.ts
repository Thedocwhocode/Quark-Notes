// The keys of the dictation shortcut (phase 20, deliverable 4), read from a
// key press in "Voz" and shown back in this computer's own words. What is
// saved is the plugin's accelerator text ("CommandOrControl+Shift+Space"),
// which Rust checks again with the plugin's own parser before the system is
// asked for it. The keys are named by where they sit on the keyboard
// (`KeyboardEvent.code`), so a layout that moves letters keeps the same key.

/** Whether this computer is an Apple one, where the main modifier is Command. */
export function isApple(platform: string = navigator.platform): boolean {
  return /Mac|iPhone|iPad|iPod/.test(platform);
}

/** The keys a combination may end in: those the plugin reads, typed or not. */
const KEY = /^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-9]|2[0-4])|Space|Enter|Tab|Backquote|Minus|Equal|BracketLeft|BracketRight|Backslash|Semicolon|Quote|Comma|Period|Slash|Arrow(Up|Down|Left|Right)|Home|End|PageUp|PageDown|Insert|Delete|Backspace)$/;

/** A function key, which needs no modifier since no one types text with it. */
const FUNCTION_KEY = /^F([1-9]|1[0-9]|2[0-4])$/;

/** What a key press holds, as `KeyboardEvent` gives it. */
export interface KeyPress {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

/** What one press in the key field came to. */
export type Captured =
  /** Only modifiers so far: keep listening. */
  | { kind: "waiting" }
  /** A whole combination, as the plugin reads it. */
  | { kind: "keys"; keys: string }
  /** A key the shortcut cannot use, or a letter with no Ctrl/Alt/Command. */
  | { kind: "refused"; reason: "key" | "modifier" };

/**
 * Reads a key press as a shortcut. The main modifier is saved as
 * "CommandOrControl" (Command on a Mac, Ctrl elsewhere), so the choice means
 * the same on both; the other one is named as itself.
 */
export function captureKeys(e: KeyPress, apple: boolean = isApple()): Captured {
  if (["Control", "Alt", "Shift", "Meta", "OS", "AltGraph"].includes(e.key)) return { kind: "waiting" };
  if (!KEY.test(e.code)) return { kind: "refused", reason: "key" };
  const main = apple ? e.metaKey : e.ctrlKey;
  const other = apple ? e.ctrlKey : e.metaKey;
  const parts: string[] = [];
  if (main) parts.push("CommandOrControl");
  if (other) parts.push(apple ? "Control" : "Super");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (!main && !other && !e.altKey && !FUNCTION_KEY.test(e.code)) return { kind: "refused", reason: "modifier" };
  parts.push(e.code);
  return { kind: "keys", keys: parts.join("+") };
}

/** How each modifier is printed on this computer's keys. */
function modifierLabel(token: string, apple: boolean): string | null {
  switch (token.toLowerCase()) {
    case "commandorcontrol":
    case "commandorctrl":
    case "cmdorctrl":
    case "cmdorcontrol":
      return apple ? "⌘" : "Ctrl";
    case "control":
    case "ctrl":
      return apple ? "⌃" : "Ctrl";
    case "alt":
    case "option":
      return apple ? "⌥" : "Alt";
    case "shift":
      return apple ? "⇧" : "Shift";
    case "super":
    case "command":
    case "cmd":
      return apple ? "⌘" : "Win";
    default:
      return null;
  }
}

/** The combination as this computer's keys are labelled, such as "Ctrl+Shift+Space" or "⌘⇧Space". */
export function keysLabel(keys: string, apple: boolean = isApple()): string {
  const shown = keys.split("+").map((token) => {
    const t = token.trim();
    return modifierLabel(t, apple) ?? t.replace(/^Key([A-Z])$/, "$1").replace(/^Digit([0-9])$/, "$1");
  });
  return shown.join(apple ? "" : "+");
}
