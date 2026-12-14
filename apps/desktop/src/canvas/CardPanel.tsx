// The note of a card, open beside the board (phase 18, deliverable 4a):
// a double click (or Enter) on a card of a text note opens the note's own
// editor here, so what is typed changes the note itself, everywhere it
// shows, and the board stays in view. "Abrir a nota" leaves the board for
// the note; closing goes back to the board.
//
// Analogy: pulling an index card's book off the shelf onto the desk beside
// the corkboard. You write in the book itself, then slide it back.
import { useEffect, useRef, type ReactNode } from "react";
import { IconButton, Tooltip } from "../ui";
import { useT } from "../i18n";
import type { NoteSummary } from "../lib/types";

/** The open card's note in `editor`, with buttons to open it fully and to close. */
export function CardPanel({ note, editor, onOpen, onClose }: { note: NoteSummary; editor: ReactNode; onOpen?: () => void; onClose: () => void }) {
  const { t } = useT();
  const ref = useRef<HTMLElement>(null);
  // Focus comes here when it opens, so the keyboard follows the eye.
  useEffect(() => ref.current?.focus(), [note.id]);
  return (
    <section
      ref={ref}
      tabIndex={-1}
      role="dialog"
      aria-label={t("canvas:card_panel", { title: note.title || t("canvas:card_untitled") })}
      className="qn-paper"
      style={{ position: "absolute", top: 68, right: 12, bottom: 12, width: "min(560px, 60%)", zIndex: 4, display: "flex", flexDirection: "column", border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: 16, boxShadow: "0 6px 24px rgba(0,0,0,0.12)", overflow: "hidden", outline: "none" }}
      onKeyDown={(e) => {
        // Escape closes, unless the editor inside already used it.
        if (e.key === "Escape" && !e.defaultPrevented) {
          e.preventDefault();
          onClose();
        }
      }}
    >
      <header style={{ display: "flex", alignItems: "center", gap: 4, padding: "8px 8px 8px 16px", borderBottom: "1px solid var(--md-sys-color-outline-variant)" }}>
        <p className="qn-text" style={{ flex: 1, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {note.title || t("canvas:card_untitled")}
        </p>
        {onOpen && (
          <Tooltip title={t("canvas:card_open_note")}>
            <IconButton size="small" label={t("canvas:card_open_note")} icon="article" onClick={onOpen} />
          </Tooltip>
        )}
        <Tooltip title={t("canvas:card_close")}>
          <IconButton size="small" label={t("canvas:card_close")} icon="close" onClick={onClose} />
        </Tooltip>
      </header>
      <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column", overflow: "auto" }}>{editor}</div>
    </section>
  );
}
