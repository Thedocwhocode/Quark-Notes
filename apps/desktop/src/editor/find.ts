// The find and replace panel of the note's and the code note's editors
// (Ctrl+F): CodeMirror's own, in the app's language and with its look. The
// panel comes with English words and the browser's grey buttons.
import { closeSearchPanel, searchPanelOpen } from "@codemirror/search";
import { EditorState, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import type { I18n } from "../i18n";

/** The panel's words, and what it says to a screen reader, with `t`. */
export const findWords = (t: I18n["t"]): Extension =>
  EditorState.phrases.of({
    Find: t("editor:find"),
    Replace: t("editor:find_replace_with"),
    next: t("editor:find_next"),
    previous: t("editor:find_previous"),
    all: t("editor:find_all"),
    "match case": t("editor:find_case"),
    regexp: t("editor:find_regexp"),
    "by word": t("editor:find_word"),
    replace: t("editor:find_replace"),
    "replace all": t("editor:find_replace_all"),
    close: t("editor:find_close"),
    "current match": t("editor:find_current"),
    "on line": t("editor:find_on_line"),
    "replaced match on line $": t("editor:find_replaced_line"),
    "replaced $ matches": t("editor:find_replaced_all"),
    "Go to line": t("editor:goto_line"),
    go: t("editor:goto_go"),
  });

/** Closes an open panel when the language changes: it writes its words only
 * when it opens, so the next Ctrl+F shows them in the new one. */
export function closeStaleFind(view: EditorView | null): void {
  if (view && searchPanelOpen(view.state)) closeSearchPanel(view);
}

/** The panel's look, from the same colors as the app's own fields. */
export const findLook = EditorView.theme({
  ".cm-panels": { backgroundColor: "var(--md-sys-color-surface-container)", color: "var(--md-sys-color-on-surface)", fontFamily: "var(--qn-sans)" },
  ".cm-panels.cm-panels-bottom": { borderTop: "1px solid var(--md-sys-color-outline-variant)" },
  ".cm-panel.cm-search": { padding: "8px 40px 8px 12px", fontSize: "13px" },
  ".cm-panel.cm-search input, .cm-panel.cm-search button, .cm-panel.cm-search label": { margin: "3px 6px 3px 0" },
  ".cm-panel.cm-search label": { display: "inline-flex", alignItems: "center", gap: "6px", marginRight: "12px", fontSize: "13px" },
  ".cm-panel.cm-search input[type=checkbox]": { width: "16px", height: "16px", margin: "0", accentColor: "var(--md-sys-color-primary)" },
  ".cm-panel .cm-textfield": {
    height: "32px",
    boxSizing: "border-box",
    padding: "0 10px",
    border: "1px solid var(--md-sys-color-outline)",
    borderRadius: "8px",
    backgroundColor: "var(--md-sys-color-surface)",
    color: "var(--md-sys-color-on-surface)",
    font: "inherit",
  },
  ".cm-panel .cm-button": {
    height: "32px",
    padding: "0 12px",
    border: "1px solid var(--md-sys-color-outline)",
    borderRadius: "999px",
    background: "transparent",
    color: "var(--md-sys-color-primary)",
    font: "inherit",
    fontWeight: "600",
    cursor: "pointer",
  },
  ".cm-panel .cm-button:hover": { backgroundColor: "var(--md-sys-color-surface-container-highest)" },
  ".cm-panel input:focus-visible, .cm-panel button:focus-visible": { outline: "2px solid var(--md-sys-color-primary)", outlineOffset: "1px" },
  ".cm-panel.cm-search [name=close]": { top: "8px", right: "10px", width: "28px", height: "28px", margin: "0", borderRadius: "999px", color: "var(--md-sys-color-on-surface-variant)", fontSize: "18px", cursor: "pointer" },
});
