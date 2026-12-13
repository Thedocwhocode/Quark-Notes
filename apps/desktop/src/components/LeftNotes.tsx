// The notes a failed import made and could not trash, listed so the person
// can open each one and delete it by hand. Shared by the import of
// references into a folder and the import of a screening's search, whose
// error messages both say the notes are "listed below".
//
// Analogy: the slip the movers leave when a box would not fit back in the
// van: which boxes stayed in the hall, so nobody has to hunt for them.
import { Button } from "../ui";
import { useT } from "../i18n";

/** A note a failed import left behind: its id and title. */
export type LeftNote = { id: string; title: string };

/** The list of `notes` (nothing when empty); `onOpenNote`, when given, adds
 * a button that opens each one. `disabled` holds those buttons while an
 * import runs again, so leaving the dialog cannot hide how it ends. */
export function LeftNotes({
  notes,
  onOpenNote,
  disabled = false,
}: {
  notes: LeftNote[];
  onOpenNote?: (id: string) => void;
  disabled?: boolean;
}) {
  const { t } = useT();
  if (notes.length === 0) return null;
  return (
    <details className="qn-left-notes">
      <summary>{t("references:left_notes", { count: notes.length })}</summary>
      <ul>
        {notes.map((n) => {
          const title = n.title.trim() || t("notes:untitled");
          return (
            <li key={n.id}>
              <span>{title}</span>
              {onOpenNote && (
                <Button
                  variant="text"
                  disabled={disabled}
                  aria-label={t("references:open_note_label", { title })}
                  onClick={() => onOpenNote(n.id)}
                >
                  {t("references:open_note")}
                </Button>
              )}
            </li>
          );
        })}
      </ul>
    </details>
  );
}
