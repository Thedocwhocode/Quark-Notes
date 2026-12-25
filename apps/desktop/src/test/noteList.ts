// The props of a note list that does nothing on its own: tests set only
// the notes and what they look at, and the rest is a list of no-ops.
import type { NoteListProps } from "../components/NoteList";
import type { NoteSummary } from "../lib/types";

/** A text note titled `title`, with nothing else set. */
export function listedNote(id: string, title: string): NoteSummary {
  return { id, folder_id: null, kind: "doc", title, excerpt: "", pinned: false, created_at: 0, updated_at: 0, trashed: false, sensitive: false, guarded: false };
}

/** A list called "Notas" of `notes`, outside the trash, with every action a no-op; `over` changes any of it. */
export function listProps(notes: NoteSummary[], over: Partial<NoteListProps> = {}): NoteListProps {
  const none = () => undefined;
  return {
    title: "Notas",
    place: "all",
    notes,
    selectedId: null,
    folders: [],
    inTrash: false,
    canCreate: true,
    onSelect: none,
    onCreate: none,
    onPin: none,
    onMove: none,
    onTrash: none,
    onRestore: none,
    onPurge: none,
    ...over,
  };
}
