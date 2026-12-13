// How a test finds the dialog it opened.
//
// The open dialogs are found by their tag, `md-dialog[open]`, and named by
// their headline slot, instead of by an ARIA role query: a role query walks
// every shadow root of the whole app on each poll, which took about a second
// per dialog in a full workspace and made heavy tests time out on a busy CI
// machine. The headline is what the dialog's accessible name comes from
// (md-dialog labels its inner <dialog> with it), so the match is the same.
//
// Analogy: finding a meeting room by the sign on its door, not by asking
// every person in the building which room they are in.
import { waitFor } from "@testing-library/react";

/** The headline text of dialog `d`, with runs of spaces made one. */
const headline = (d: Element) =>
  (d.querySelector(':scope > [slot="headline"]')?.textContent ?? "").replace(/\s+/g, " ").trim();

/**
 * The open md-dialog host element, waiting for it to show; with `name`, the
 * one whose headline is that text (or matches that pattern). Queries scoped
 * to the host reach both its slotted content and its shadow root.
 */
export async function findDialog(name?: string | RegExp): Promise<HTMLElement> {
  return waitFor(() => {
    const open = [...document.querySelectorAll<HTMLElement>("md-dialog[open]")];
    const hit = open.find((d) => name === undefined || (typeof name === "string" ? headline(d) === name : name.test(headline(d))));
    if (!hit) throw new Error(`No open dialog named ${String(name)}; open: ${open.map(headline).join(" | ") || "none"}`);
    return hit;
  });
}
