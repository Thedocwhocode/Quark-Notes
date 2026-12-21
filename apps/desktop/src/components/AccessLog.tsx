// The access diary in "Segurança" (phase 20, deliverable 8c): the lines
// Rust wrote each time the sensitive notes were opened with the password,
// and each time one of them was opened, exported, shared, unmarked or
// deleted on this device, newest first, with what checking the chain
// found. Like the sign-in book at a records room, shown with a note on
// whether any page was torn out or rewritten.
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { dayAndTime } from "../lib/clock";
import { useAlive } from "../lib/alive";
import { useT } from "../i18n";
import type { AccessCheck, AccessLine } from "../lib/types";

/** Lines read at a time. */
export const ACCESS_PAGE = 50;

/** The details Rust writes that have words of their own. */
const DETAILS = new Set(["playground", "copy", "md", "version", "thesis", "csv", "xlsx", "site", "compare", "file", "move", "folder", "references", "prisma", "everything"]);

/** The diary, read again each time `open` turns true. */
export function AccessLog({ open }: { open: boolean }) {
  const api = useApi();
  const { t, locale } = useT();
  const alive = useAlive();
  const [lines, setLines] = useState<AccessLine[] | null>(null);
  const [check, setCheck] = useState<AccessCheck | null>(null);
  // Whether an older page may follow: the last one read was full.
  const [more, setMore] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Counts the openings: an older page asked for before the dialog closed
  // and opened again is not added to the new list.
  const reads = useRef(0);

  // Lines newer than the first page are not read again until the dialog
  // opens again: a page read later goes after the ones on screen.
  useEffect(() => {
    if (!open) return;
    reads.current += 1;
    let current = true;
    setLines(null);
    setCheck(null);
    setError(null);
    // An older page still on its way from the last opening no longer
    // holds the button.
    setLoading(false);
    Promise.all([api.accessLog(null, ACCESS_PAGE), api.accessLogCheck()]).then(
      ([page, found]) => {
        if (!current) return;
        setLines(page);
        setMore(page.length === ACCESS_PAGE);
        setCheck(found);
      },
      (e) => current && setError(errorText(e)),
    );
    return () => {
      current = false;
    };
  }, [api, open]);

  /** Reads the page before the oldest line shown. */
  const older = useCallback(() => {
    if (!lines?.length || loading) return;
    setLoading(true);
    setError(null);
    const read = reads.current;
    // Only an answer to this opening's request touches the screen: one
    // from before the dialog closed and opened again is dropped whole.
    const fresh = () => alive.current && read === reads.current;
    api
      .accessLog(lines[lines.length - 1].seq, ACCESS_PAGE)
      .then(
        (page) => {
          if (!fresh()) return;
          setLines((shown) => [...(shown ?? []), ...page]);
          setMore(page.length === ACCESS_PAGE);
        },
        (e) => fresh() && setError(errorText(e)),
      )
      .finally(() => fresh() && setLoading(false));
  }, [api, lines, loading, alive]);

  return (
    <section aria-labelledby="qn-access-title" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <h3 id="qn-access-title" className="qn-text" style={{ margin: 0, fontWeight: 700 }}>
        {t("security:access_title")}
      </h3>
      <p className="qn-caption qn-muted" style={{ margin: 0 }}>
        {t("security:access_intro")}
      </p>
      {check &&
        (check.broken_at === null ? (
          <Alert severity="success">{t("security:access_holds", { count: check.lines })}</Alert>
        ) : (
          <Alert severity="error">
            {check.broken_at > check.lines ? t("security:access_cut") : t("security:access_broken", { line: check.broken_at })}
          </Alert>
        ))}
      {lines && lines.length === 0 && <p className="qn-text" style={{ margin: 0 }}>{t("security:access_empty")}</p>}
      {lines && lines.length > 0 && (
        <ol aria-label={t("security:access_title")} style={{ margin: 0, paddingLeft: 0, listStyle: "none", maxHeight: 280, overflowY: "auto" }}>
          {lines.map((l) => (
            <li key={l.seq} className="qn-text" style={{ display: "flex", gap: 8, padding: "4px 0" }}>
              <span className="qn-muted" style={{ whiteSpace: "nowrap" }}>
                {dayAndTime(l.at, locale)}
              </span>
              <span>
                {t(`security:access_${l.action}`, { title: l.title || t("security:access_untitled") })}
                {DETAILS.has(l.detail) && <span className="qn-muted"> · {t(`security:access_detail_${l.detail}`)}</span>}
              </span>
            </li>
          ))}
        </ol>
      )}
      {more && (
        <Button disabled={loading} onClick={older} style={{ alignSelf: "flex-start" }}>
          {t("security:access_older")}
        </Button>
      )}
      {error && <Alert severity="error">{error}</Alert>}
    </section>
  );
}
