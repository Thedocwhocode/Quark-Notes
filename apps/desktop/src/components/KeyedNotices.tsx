// What the editors of keyed notes (table, mind map, dashboard, code) show
// under their toolbar: the last error, which the person can close, and the
// notice that a change was refused, which stays until the person closes
// it, since closing it is how they discard the refused change.
//
// Analogy: two slips clipped to a binder's cover. One says what just went
// wrong and can be thrown away; the other says a page was put back as the
// binder keeps it, and stays clipped until you have read it.
import { Alert } from "../ui";

/** The error (when there is one) and the refusal notice (while `refused`). */
export function KeyedNotices({
  error,
  onClose,
  refused = false,
  refusedText = "",
  onDiscard,
}: {
  error: string | null;
  onClose: () => void;
  refused?: boolean;
  refusedText?: string;
  onDiscard?: () => void;
}) {
  return (
    <>
      {error && (
        <Alert severity="error" onClose={onClose}>
          {error}
        </Alert>
      )}
      {refused && (
        <Alert severity="warning" onClose={onDiscard}>
          {refusedText}
        </Alert>
      )}
    </>
  );
}
