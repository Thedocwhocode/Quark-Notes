import { Alert, Progress } from "../ui";

/**
 * What a keyed-note editor (table, mind map, dashboard, matrix, screening, manuscript) shows before its
 * first read lands: the reason in red when the read failed, otherwise a small
 * spinner that names what is loading for screen readers.
 */
export function NoteLoading({ error, label }: { error: string | null; label: string }) {
  return error ? (
    <Alert severity="error" style={{ margin: 16 }}>
      {error}
    </Alert>
  ) : (
    <Progress kind="circular" size={24} aria-label={label} style={{ margin: "auto" }} />
  );
}
