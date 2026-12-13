// What the editors of keyed notes (table, mind map, dashboard, code) show
// under their toolbar: the last error, which the person can close, and the
// notice that a change was refused, which stays until the person closes
// it, since closing it is how they discard the refused change, and, when
// the newest read of the note failed, a notice with a button to read it
// again, since the screen may be behind the vault.
//
// Analogy: two slips clipped to a binder's cover. One says what just went
// wrong and can be thrown away; the other says a page was put back as the
// binder keeps it, and stays clipped until you have read it.
import { Alert } from "../ui";
import { ReloadNotice } from "./ReloadNotice";

/** The error (when there is one), the refusal notice (while `refused`) and
 * the stale-screen notice (while `stale`, when `onReload` is given). */
export function KeyedNotices({
  error,
  onClose,
  refused = false,
  refusedText = "",
  onDiscard,
  stale = false,
  onReload,
}: {
  error: string | null;
  onClose: () => void;
  refused?: boolean;
  refusedText?: string;
  onDiscard?: () => void;
  stale?: boolean;
  onReload?: () => void;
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
      {stale && onReload && <ReloadNotice stale onRetry={onReload} />}
    </>
  );
}
