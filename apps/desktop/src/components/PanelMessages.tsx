// The two messages under a note panel's header (tasks, references): what
// the last action did, read aloud by screen readers when it changes, and
// the reason something failed, which the person can close.
import { Alert } from "../ui";

/** `notice` (or nothing) in a polite live region, then `error` if any. */
export function PanelMessages({
  notice,
  error,
  onCloseError,
}: {
  notice: string | null;
  error: string | null;
  onCloseError: () => void;
}) {
  return (
    <>
      <p aria-live="polite" className="qn-caption qn-muted" style={{ margin: notice ? "2px 0 0" : 0 }}>
        {notice}
      </p>
      {error && (
        <Alert severity="error" onClose={onCloseError} style={{ marginTop: 6 }}>
          {error}
        </Alert>
      )}
    </>
  );
}
