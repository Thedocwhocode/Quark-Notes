// One suggested change in the comments panel (phase 17, deliverable 4b):
// the words as they read, struck through, and the words proposed in their
// place, with what may be done about it. Whoever may write the note
// accepts it (the text takes the proposed words) or turns it down; its
// author takes it back while it is open; a decided one can be cleared
// from the list.
//
// Analogy: a correction in red ink in the margin, with two boxes beside
// it, "copy into the text" and "leave as is".
import type { MouseEvent } from "react";
import { Button, Chip } from "../ui";
import { useT } from "../i18n";
import type { NoteSuggestion } from "../lib/types";
import { authorName, placeLabel, When, type CardProps } from "./people";

/** One suggestion: its words, the ones proposed, and its buttons. */
export function SuggestionCard({
  suggestion: s,
  active,
  writable,
  onPick,
  onChange,
  taken,
}: { suggestion: NoteSuggestion } & CardProps) {
  const { t } = useT();
  const open = s.state === "open";
  const place = placeLabel(t, s.place);
  /** Sends the one decision `op` on this suggestion. */
  const send = (op: "accept" | "reject" | "dismiss") => (e: MouseEvent) => {
    e.stopPropagation();
    void onChange(() => [{ op, id: s.id }]);
  };
  const decided =
    s.state === "accepted" ? t("comments:accepted") : s.state === "rejected" ? t("comments:rejected") : null;
  const decider = s.decided_by ? authorName(t, { by: s.decided_by, name: s.decided_name, mine: s.decided_mine }, taken) : "";
  return (
    <article
      data-testid="suggestion"
      style={{
        borderRadius: 12,
        padding: 12,
        background: "var(--md-sys-color-surface)",
        outline: active ? "2px solid var(--md-sys-color-tertiary)" : "1px solid var(--md-sys-color-outline-variant)",
        opacity: !open && !active ? 0.75 : 1,
        display: "flex",
        flexDirection: "column",
        gap: 8,
      }}
    >
      <div style={{ display: "flex", alignItems: "baseline", gap: 6 }}>
        <strong style={{ font: "var(--md-sys-typescale-label-large)" }}>{authorName(t, s, taken)}</strong>
        <span style={{ font: "var(--md-sys-typescale-label-medium)", color: "var(--md-sys-color-on-surface-variant)" }}>
          {t("comments:suggests")}
        </span>
        <span style={{ flex: 1 }} />
        <When at={s.at} />
      </div>
      <button
        type="button"
        onClick={onPick}
        aria-pressed={active}
        aria-label={t("comments:show_suggestion", { quote: s.quote, text: s.text || t("comments:delete_words") })}
        style={{
          all: "unset",
          cursor: "pointer",
          borderLeft: "3px solid var(--md-sys-color-tertiary)",
          paddingLeft: 8,
          display: "flex",
          flexDirection: "column",
          gap: 4,
          overflowWrap: "anywhere",
        }}
      >
        <span data-testid="suggestion-quote" style={{ textDecoration: "line-through", color: "var(--md-sys-color-on-surface-variant)" }}>
          {s.quote}
        </span>
        {s.text ? (
          <span data-testid="suggestion-text" style={{ whiteSpace: "pre-wrap", color: "var(--md-sys-color-tertiary)" }}>
            {s.text}
          </span>
        ) : (
          <em data-testid="suggestion-text">{t("comments:delete_words")}</em>
        )}
      </button>
      {(place || decided) && (
        <div style={{ display: "flex", gap: 4, flexWrap: "wrap" }}>
          {place && <Chip label={place} tone="warning" outlined />}
          {decided && (
            <Chip
              label={decider ? `${decided} · ${decider}` : decided}
              tone={s.state === "accepted" ? "success" : "error"}
              outlined
              icon={s.state === "accepted" ? "check_circle" : "close"}
            />
          )}
        </div>
      )}
      {writable && (
        <div style={{ display: "flex", gap: 4, justifyContent: "flex-end", flexWrap: "wrap" }}>
          {open && s.mine && <Button onClick={send("dismiss")}>{t("comments:take_back")}</Button>}
          {open && <Button onClick={send("reject")}>{t("comments:reject")}</Button>}
          {open && (
            <Button variant="tonal" icon="check" onClick={send("accept")} disabled={s.place !== "here"}>
              {t("comments:accept")}
            </Button>
          )}
          {!open && <Button onClick={send("dismiss")}>{t("comments:clear")}</Button>}
        </div>
      )}
    </article>
  );
}
