// Whether the person is typing somewhere, asked by whatever is about to take
// the cursor by itself. A note that opens puts the cursor in its text, which
// is what a click on it asks for; but a note also opens while a search is
// being typed, and taking the cursor then sent the rest of the word into it.
//
// Analogy: a waiter who sees someone speaking waits; the same waiter comes
// at once to a silent table.

/** The kinds of `<input>` that take no text, where nothing typed is lost. */
const NO_TEXT = new Set(["button", "checkbox", "color", "file", "image", "radio", "range", "reset", "submit"]);

/** True while the cursor is in a field that takes text, also one kept inside
 * a Material element (its input sits in a shadow root). */
export function isTyping(): boolean {
  let el = document.activeElement;
  while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
  if (el instanceof HTMLInputElement) return !NO_TEXT.has(el.type);
  return el instanceof HTMLTextAreaElement || !!el?.closest('[contenteditable="true"], [contenteditable=""]');
}
