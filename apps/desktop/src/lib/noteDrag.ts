// A note carried by drag and drop (phase 18, deliverable 4a): the list of
// notes hands the note's id to whatever accepts it: the board, which pins a
// card for it where it lands, and a folder, which takes the note in. Only
// this app's own type is used, so dropping a note on a text field or another
// app writes no stray id.
//
// Analogy: a luggage tag with only the claim number; only the counter
// that knows the number system takes the suitcase.

/** The type the note's id travels under. */
export const NOTE_DRAG_TYPE = "application/x-quark-note";

/** Starts carrying note `id`: a board copies it, a folder moves it. What
 * follows the pointer is a small tag with the note's `title`, since the whole
 * row would cover the folder it is taken to. */
export function startNoteDrag(e: { dataTransfer: DataTransfer | null }, id: string, title: string) {
  if (!e.dataTransfer) return;
  e.dataTransfer.setData(NOTE_DRAG_TYPE, id);
  e.dataTransfer.effectAllowed = "copyMove";
  const tag = document.createElement("div");
  tag.className = "qn-drag-tag";
  tag.textContent = title;
  document.body.append(tag);
  e.dataTransfer.setDragImage(tag, -12, -8);
  // The browser takes its picture of it as this event ends.
  setTimeout(() => tag.remove());
}

/** Whether a drag carries a note (while it passes over, only the type is readable). */
export function carriesNote(e: { dataTransfer: DataTransfer | null }): boolean {
  return !!e.dataTransfer && [...e.dataTransfer.types].includes(NOTE_DRAG_TYPE);
}

/** The note a drop brings, or null. */
export function droppedNote(e: { dataTransfer: DataTransfer | null }): string | null {
  return e.dataTransfer?.getData(NOTE_DRAG_TYPE) || null;
}
