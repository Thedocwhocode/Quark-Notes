// Who wrote what in a note's comments and suggestions, as the panel names
// them, and when (phase 17, deliverable 4). Shared by the thread cards and
// the suggestion cards, so both name a person the same way.
//
// Analogy: the signature under each margin note; when two people sign
// alike, the initials of their pen tell them apart.
import { formatWhen } from "../components/NoteList";
import type { I18n } from "../i18n";
import type { CommentOp, CommentsView, NoteSuggestion } from "../lib/types";

/** What the panel hands each card, thread or suggestion: whether it is
 * the one picked, whether the note may be written, how to pick it, how to
 * send a change about it, and the names in use (see `authorName`). */
export interface CardProps {
  active: boolean;
  writable: boolean;
  onPick: () => void;
  onChange: (ops: () => CommentOp[]) => Promise<boolean>;
  taken: Map<string, Set<string>>;
}

/** Who wrote something: their pseudonymous id, the name they go by, and
 * whether it is this vault. */
export interface Author {
  by: string;
  name: string;
  mine: boolean;
}

/** Who wrote `c`, as the panel names them. Names are free text, so when
 * another author goes by the same name (or by the panel's own "Você"), or
 * by none, a short mark of who they are follows it, so nobody passes for
 * another. */
export function authorName(t: I18n["t"], c: Author, taken: Map<string, Set<string>>): string {
  if (c.mine) return t("comments:you");
  const name = c.name || t("comments:no_name");
  const clash =
    !c.name || (taken.get(name.toLowerCase())?.size ?? 0) > 1 || name.toLowerCase() === t("comments:you").toLowerCase();
  return clash ? `${name} · ${c.by.slice(0, 4)}` : name;
}

/** Each name (lower case) and the authors who go by it in `view`'s
 * comments and suggestions, this vault counted under its own name too. */
export function namesTaken(view: Pick<CommentsView, "threads" | "suggestions">, myName: string): Map<string, Set<string>> {
  const taken = new Map<string, Set<string>>();
  const add = (name: string, by: string) => {
    const key = name.toLowerCase();
    taken.set(key, (taken.get(key) ?? new Set()).add(by));
  };
  // Who decided on a suggestion is named on its card too.
  const deciders: Author[] = view.suggestions
    .filter((s) => s.decided_by)
    .map((s) => ({ by: s.decided_by, name: s.decided_name, mine: s.decided_mine }));
  const authors: Author[] = [...view.threads.flatMap((th) => th.comments), ...view.suggestions, ...deciders];
  for (const c of authors) if (!c.mine && c.name) add(c.name, c.by);
  if (myName) add(myName, "");
  return taken;
}

/** When something was written, as the note list shows times; nothing for
 * a time not known (0) or one no date can hold. */
export function When({ at }: { at: number }) {
  const when = at > 0 ? formatWhen(at) : "";
  if (!when) return null;
  return <span style={{ font: "var(--md-sys-typescale-label-small)", color: "var(--md-sys-color-on-surface-variant)" }}>{when}</span>;
}

/** A few words on where `place` leaves a thread's or a suggestion's
 * words, or null when they are there. */
export function placeLabel(t: I18n["t"], place: NoteSuggestion["place"]): string | null {
  if (place === "gone") return t("comments:gone");
  if (place === "lost") return t("comments:lost");
  if (place === "later") return t("comments:later");
  return null;
}
