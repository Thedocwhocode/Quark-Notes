// "Seus dados" in "Segurança" (phase 20, deliverable 8d): "Exportar tudo"
// writes every note, its files and the references to a new folder in
// Downloads, in open formats the person can take to another program, as
// the data protection laws call portability. The sensitive notes stay out
// until the person says to put them in, which asks the vault password when
// the drawer is closed (the same notice as the other exports).
import { useEffect, useRef, useState } from "react";
import { Alert, Button } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useAlive } from "../lib/alive";
import type { ExportedAll } from "../lib/types";
import { useT } from "../i18n";
import { GuardedLeftOut } from "./GuardedLeftOut";

/** The "Seus dados" section, cleared each time `open` turns true. */
export function ExportEverything({ open }: { open: boolean }) {
  const api = useApi();
  const { t } = useT();
  const alive = useAlive();
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<ExportedAll | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Counts the exports and the openings: an answer to an export started
  // before the dialog closed and opened again touches nothing.
  const runs = useRef(0);

  useEffect(() => {
    if (!open) return;
    runs.current += 1;
    setDone(null);
    setError(null);
    setBusy(false);
  }, [open]);

  /** Exports everything, the sensitive notes too when `guarded`. */
  const run = (guarded: boolean) => {
    if (busy) return;
    runs.current += 1;
    const mine = runs.current;
    const fresh = () => alive.current && mine === runs.current;
    setBusy(true);
    setError(null);
    api
      .exportEverything(guarded)
      .then(
        (d) => fresh() && setDone(d),
        (e) => fresh() && setError(errorText(e)),
      )
      .finally(() => fresh() && setBusy(false));
  };

  return (
    <section aria-labelledby="qn-data-title" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <h3 id="qn-data-title" className="qn-text" style={{ margin: 0, fontWeight: 700 }}>
        {t("security:data_title")}
      </h3>
      <p className="qn-caption qn-muted" style={{ margin: 0 }}>
        {t("security:data_intro")}
      </p>
      <Button disabled={busy} onClick={() => run(false)} style={{ alignSelf: "flex-start" }}>
        {busy ? t("security:data_exporting") : t("security:data_export")}
      </Button>
      {done && <Alert severity="success">{t("security:data_done", { count: done.notes, files: done.files, path: done.path })}</Alert>}
      {done && done.unread > 0 && <Alert severity="warning">{t("security:data_unread", { count: done.unread })}</Alert>}
      {done && done.incomplete > 0 && <Alert severity="warning">{t("security:data_incomplete", { count: done.incomplete })}</Alert>}
      {done && done.leftOut > 0 && <GuardedLeftOut text={t("security:data_left_out", { count: done.leftOut })} busy={busy} onInclude={() => run(true)} />}
      {error && <Alert severity="error">{error}</Alert>}
    </section>
  );
}
