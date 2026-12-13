// The notice an editor shows when it could not read its note again: the
// text editor while it stays locked after a refused save whose re-read
// failed (nothing can be typed until the note is read again), and a keyed
// note's editor whose newest read failed (the screen may be behind the
// vault). The button tries that read once more.
//
// Analogy: the "lane closed, recounting" sign at a till, with a button to
// start the recount again.
import { Alert, Button } from "../ui";
import { useT } from "../i18n";

/** The notice; `onRetry` reads the note again. `stale` says the screen may
 * be behind the vault, in place of the locked editor's text. */
export function ReloadNotice({ onRetry, stale = false }: { onRetry: () => void; stale?: boolean }) {
  const { t } = useT();
  return (
    <Alert severity="warning">
      {stale ? t("editor:reload_stale") : t("editor:reload_stuck")}{" "}
      <Button variant="text" onClick={onRetry}>
        {t("editor:reload_retry")}
      </Button>
    </Alert>
  );
}
