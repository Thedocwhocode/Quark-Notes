// The notice an editor of a note's text shows while it stays locked after
// a refused save whose re-read failed: nothing can be typed until the note
// is read again, and the button tries that read once more.
//
// Analogy: the "lane closed, recounting" sign at a till, with a button to
// start the recount again.
import { Alert, Button } from "../ui";
import { useT } from "../i18n";

/** The locked editor's notice; `onRetry` reads the note again. */
export function ReloadNotice({ onRetry }: { onRetry: () => void }) {
  const { t } = useT();
  return (
    <Alert severity="warning">
      {t("editor:reload_stuck")}{" "}
      <Button variant="text" onClick={onRetry}>
        {t("editor:reload_retry")}
      </Button>
    </Alert>
  );
}
