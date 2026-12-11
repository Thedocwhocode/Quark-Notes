// Material Web draws the dialog and menu surfaces inside their shadow roots,
// where the page's CSS cannot reach, so the frosted backdrop of ui.css is
// added there once per element. The sheet only reads custom properties
// (they do cross the shadow boundary), so when ui.css turns the glass off
// (reduced transparency, more contrast, no backdrop blur) the values it
// reads fall back to none and the surfaces stay solid.

/** The dialog's `.container` and the menu's `.items` are the elements that paint the surface. */
const GLASS_CSS =
  ".container,.items{-webkit-backdrop-filter:var(--qn-float-filter,none);backdrop-filter:var(--qn-float-filter,none);box-shadow:var(--qn-float-edge,none)}";

let sheet: CSSStyleSheet | null | undefined;

/** One shared sheet for every element; null where constructable sheets are missing (old WebViews, jsdom). */
function glassSheet(): CSSStyleSheet | null {
  if (sheet !== undefined) return sheet;
  try {
    const s = new CSSStyleSheet();
    s.replaceSync(GLASS_CSS);
    sheet = s;
  } catch {
    sheet = null;
  }
  return sheet;
}

/**
 * Lets a Material Web dialog or menu show the frosted backdrop. Use it as the
 * element's ref: it runs once the element is in the page and has its shadow
 * root. Calling it again on the same element adds nothing.
 */
export function addGlass(el: HTMLElement | null): void {
  const root = el?.shadowRoot;
  if (!root || !("adoptedStyleSheets" in root)) return;
  const s = glassSheet();
  if (!s || root.adoptedStyleSheets.includes(s)) return;
  root.adoptedStyleSheets = [...root.adoptedStyleSheets, s];
}

