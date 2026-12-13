// How a test finds an element by its accessible name when the page is
// large: by its `aria-label` and a CSS selector, in the page's own DOM.
// Testing Library's role queries work out every element's role and name,
// through every shadow root, at each try; on the whole workspace that is
// about a second per query, which CI's slower machines turn into timeouts.
// Use this for elements that carry their name as `aria-label` (the mind
// map's ideas, a field labelled that way, an icon button's host).
//
// Analogy: finding a colleague by the name on their office door, rather
// than asking everyone in the building who they are.
import { waitFor } from "@testing-library/react";

/** The element matching `selector` whose `aria-label` is `label`, waiting
 * until one is there. */
export function findLabelled(selector: string, label: string): Promise<HTMLElement> {
  return waitFor(() => {
    const hit = [...document.querySelectorAll<HTMLElement>(selector)].find((e) => e.getAttribute("aria-label") === label);
    if (!hit) throw new Error(`No ${selector} labelled "${label}"`);
    return hit;
  });
}
