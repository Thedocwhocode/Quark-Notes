// Flips a Material switch in the test window as a person's click does:
// the switch's own input changes and tells the element, which reports the
// change to the React side (see ui/ui.test.tsx for why a click alone does
// not reach it there).
//
// Analogy: reaching behind the panel to throw the switch by its wire,
// since the test window has no finger to press the cover.

/** Sets the Material switch whose shadow root holds `sw` to `to`. */
export function flip(sw: HTMLElement, to: boolean) {
  const root = sw.getRootNode() as ShadowRoot;
  const input = root.querySelector("input") as HTMLInputElement;
  input.checked = to;
  input.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
}
