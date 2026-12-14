// The words of the note cards on the board (phase 18, deliverable 4a).
// The board (Rust) draws each card and writes its note's text inside the
// box, in drawing order, so a shape placed on top covers the text and the
// toolbars stay above it. This file builds that text from the vault, in
// the user's language, and lists the cards for a screen reader, which
// cannot read what is painted on a canvas.
//
// Analogy: the label holder on a drawer. The drawer (the box) is part of
// the cabinet; this file prints the label from the index each time the
// note changes, and the cabinet slides it into the holder.
import type { NoteSummary } from "../lib/types";
import type { CardText, CardView } from "./wasm";

/** The words the cards may show, already translated. */
export type CardWords = { untitled: string; missing: string; trashed: string; list: string };

/** What each card writes, by note id: title and first lines, the words for
 * a note this vault lacks, and a tag for one in the trash. A note still
 * being read (absent from `notes`) gets nothing, so its box stays empty
 * instead of flashing "missing". */
export function cardTexts(notes: ReadonlyMap<string, NoteSummary | null>, words: CardWords): Record<string, CardText> {
  const texts: Record<string, CardText> = {};
  for (const [id, note] of notes) {
    texts[id] =
      note === null
        ? { title: words.missing, tag: "", body: "", missing: true }
        : { title: note.title || words.untitled, tag: note.trashed ? words.trashed : "", body: note.excerpt, missing: false };
  }
  return texts;
}

/** The cards on screen as buttons, in the board's drawing order: a screen
 * reader hears each one's title (and "Na lixeira" when it applies), and
 * the keyboard reaches them with Tab, since nothing painted on a canvas
 * takes focus. They stay out of sight until one has focus; pressing one
 * opens its note, as a double click on the card does. */
export function NoteCards({
  cards,
  texts,
  label,
  openLabel,
  onOpen,
}: {
  cards: CardView[];
  texts: Record<string, CardText>;
  label: string;
  openLabel: (name: string) => string;
  onOpen: (note: string) => void;
}) {
  return (
    <ul aria-label={label} className="qn-card-keys">
      {cards.map((c) => {
        const text = texts[c.note];
        if (!text) return null;
        const name = text.tag ? `${text.title}, ${text.tag}` : text.title;
        return (
          <li key={c.id}>
            <button type="button" onClick={() => onOpen(c.note)}>
              {openLabel(name)}
            </button>
          </li>
        );
      })}
    </ul>
  );
}
