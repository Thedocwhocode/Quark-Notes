import { act } from "@testing-library/react";

/** Picks `value` in a Material select, as a person would: the element
 * reports the new value, then fires `change` (the test window has no menu
 * to pick from). `selector` finds the select inside `container`; without
 * it, the first select there. */
export async function pickSelect(container: Element, value: string, selector = "md-outlined-select") {
  const el = container.querySelector(selector) as HTMLElement & { value: string; updateComplete: Promise<boolean> };
  if (!el) throw new Error(`no select matches ${selector}`);
  await el.updateComplete;
  let current = value;
  Object.defineProperty(el, "value", { configurable: true, get: () => current, set: (v: string) => (current = v) });
  act(() => {
    el.dispatchEvent(new Event("change", { bubbles: true }));
  });
  delete (el as { value?: string }).value;
}
