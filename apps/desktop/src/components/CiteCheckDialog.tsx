// "Conferir referências" (phase 15, deliverable 2): checks the `.cite`
// calls of the note open in the editor against the library, the way an
// advisor reads a draft before it goes out. It lists keys no reference
// has (with the key meant, when only case or accents differ), keys two
// references share, cited references missing what the ABNT asks for or
// with a broken DOI, and, when a folder is chosen, the references there
// the text never cites. Each reference opens its note. Nothing is
// changed: the check only reads the text and the library.
//
// Under the check it shows the reference list of the works cited, written
// in ABNT on the device (phase 15, deliverable 1), with a button that copies
// it both as plain text and as formatted text, so a word processor keeps the
// bold titles.
//
// Once the person has downloaded the Retraction Watch database (phase 15,
// deliverable 5; see RetractionSection), the check also flags the cited
// works it lists as retracted or under an expression of concern.
import { useEffect, useMemo, useRef, useState } from "react";
import { Alert, Button, Dialog, List, ListItem, ListRow, Progress, Select } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useT, type I18n } from "../i18n";
import { useSensitiveOpen } from "../lib/sensitive";
import { RetractionSection } from "./RetractionSection";
import type { CitationCheck, CiteField, CiteRef, Folder, FormattedRef, FormattedRun } from "../lib/types";

/** The Select's value for "compare with no folder". */
const NO_FOLDER = "-";
/** The Select's value for the notes outside any folder. */
const NO_PARENT = "";
/** A section's heading, as the task list draws its own. */
const HEADING = { fontSize: 14, fontWeight: 650, margin: "16px 0 4px" } as const;

/** Each field the checker can name, in words. Literal calls, so the
 * translation check sees every key. */
function fieldLabels(t: I18n["t"]): Record<CiteField, string> {
  return {
    title: t("citecheck:field_title"),
    container: t("citecheck:field_container"),
    issued: t("citecheck:field_issued"),
    volume_or_issue: t("citecheck:field_volume_or_issue"),
    pages: t("citecheck:field_pages"),
    place: t("citecheck:field_place"),
    publisher: t("citecheck:field_publisher"),
    genre: t("citecheck:field_genre"),
    address: t("citecheck:field_address"),
    accessed: t("citecheck:field_accessed"),
  };
}

/** Each folder by its path ("Tese / Capítulo 2"), sorted by it. A parent
 * seen twice on the way up (a cycle a bad sync could leave) ends the path. */
export function folderPaths(folders: Folder[]): { id: string; path: string }[] {
  const byId = new Map(folders.map((f) => [f.id, f]));
  const path = (f: Folder) => {
    const names = [f.name];
    const seen = new Set([f.id]);
    let up = f.parent_id ? byId.get(f.parent_id) : undefined;
    while (up && !seen.has(up.id)) {
      seen.add(up.id);
      names.unshift(up.name);
      up = up.parent_id ? byId.get(up.parent_id) : undefined;
    }
    return names.join(" / ");
  };
  return folders
    .map((f) => ({ id: f.id, path: path(f) }))
    .sort((a, b) => a.path.localeCompare(b.path));
}

/** "linha 3" or "linhas 3, 7 e mais 2": where a key is cited. */
function linesText(t: I18n["t"], lines: number[], uses: number): string {
  const list = lines.join(", ");
  const more = uses - lines.length;
  const base = t("citecheck:lines", { count: lines.length, lines: list });
  return more > 0 ? `${base} ${t("citecheck:more", { count: more })}` : base;
}

/** One stretch of a reference in the look it asks for. Links are drawn as
 * text: opening one would leave the app's window. */
function RunText({ run }: { run: FormattedRun }) {
  const style = {
    fontWeight: run.bold ? 700 : undefined,
    fontStyle: run.italic ? "italic" : undefined,
    fontVariant: run.small_caps ? "small-caps" : undefined,
    textDecoration: run.underline ? "underline" : undefined,
    verticalAlign: run.sup ? "super" : run.sub ? "sub" : undefined,
  } as const;
  return <span style={style}>{run.text}</span>;
}

/** Puts the list on the clipboard as formatted text (each entry a paragraph)
 * and as plain lines; where the system takes only plain text, plain text.
 * The entries' HTML comes escaped from the core. */
export async function copyList(list: FormattedRef[]): Promise<void> {
  const text = list.map((f) => f.text).join("\n");
  if (typeof ClipboardItem !== "undefined" && navigator.clipboard.write) {
    const html = list.map((f) => `<p>${f.html}</p>`).join("");
    try {
      await navigator.clipboard.write([
        new ClipboardItem({
          "text/html": new Blob([html], { type: "text/html" }),
          "text/plain": new Blob([text], { type: "text/plain" }),
        }),
      ]);
      return;
    } catch {
      // Some web views refuse HTML on the clipboard; plain text still helps.
    }
  }
  await navigator.clipboard.writeText(text);
}

/** The cited works' reference list with its copy button. */
function AbntList({ check }: { check: CitationCheck }) {
  const { t } = useT();
  const [copied, setCopied] = useState<"ok" | "failed" | null>(null);
  const list = check.formatted;
  if (list.length === 0 && !check.format_error) return null;
  const copy = () => {
    setCopied(null);
    copyList(list).then(
      () => setCopied("ok"),
      () => setCopied("failed"),
    );
  };
  return (
    <section aria-label={t("citecheck:list")}>
      <h3 className="qn-text" style={HEADING}>{t("citecheck:list")}</h3>
      {check.format_error ? (
        <Alert severity="error">{t("citecheck:list_error", { error: check.format_error })}</Alert>
      ) : (
        <>
          <p className="qn-text qn-muted">{t("citecheck:list_intro")}</p>
          <div data-testid="citecheck-list" style={{ userSelect: "text" }}>
            {list.map((f) => (
              <p key={f.key} className="qn-text" style={{ margin: "8px 0" }}>
                {f.runs.map((r, i) => (
                  <RunText key={i} run={r} />
                ))}
              </p>
            ))}
          </div>
          <Button variant="tonal" onClick={copy}>
            {t("citecheck:list_copy")}
          </Button>
          {copied && (
            <p className="qn-text qn-muted" role="status" style={{ marginTop: 8 }}>
              {copied === "ok" ? t("citecheck:list_copied") : t("citecheck:list_copy_failed")}
            </p>
          )}
        </>
      )}
    </section>
  );
}

/** The "Conferir referências" dialog for the text `readText` gives. `onOpenNote`
 * opens a reference's note (the dialog closes first). */
export function CiteCheckDialog({
  open,
  onClose,
  readText,
  onOpenNote,
}: {
  open: boolean;
  onClose: () => void;
  /** The note's text as the editor shows it. */
  readText: () => string;
  onOpenNote: (id: string) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const [folders, setFolders] = useState<Folder[]>([]);
  const [folder, setFolder] = useState(NO_FOLDER);
  // The last check and whether the drawer was open when it was asked for.
  const [checked, setCheck] = useState<{ check: CitationCheck; open: boolean } | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Whether the folders could not be read, and a counter to read them again.
  const [foldersFailed, setFoldersFailed] = useState(false);
  const [foldersTry, setFoldersTry] = useState(0);
  // Only the newest check is shown: a slower one for another folder is dropped.
  const runs = useRef(0);
  // A counter to run the check again (after the retraction database changes).
  const [again, setAgain] = useState(0);

  // The folders, read again at each opening (another device may have added one).
  useEffect(() => {
    if (!open) return;
    let live = true;
    setFoldersFailed(false);
    api.folders().then(
      (f) => live && setFolders(f),
      () => {
        if (!live) return;
        // The check of the text still stands; only the folder list is
        // missing, so say so and offer to read it again.
        setFolders([]);
        setFoldersFailed(true);
      },
    );
    return () => {
      live = false;
    };
  }, [api, open, foldersTry]);

  // The check, at each opening, for each folder chosen and each time the
  // drawer of sensitive notes opens or closes: closed, a sensitive
  // reference still counts as known but shows nothing of its record (phase
  // 20, 8b2b), and the result on screen goes at once. The text is read
  // when the check starts: what was typed up to the click.
  const drawer = useSensitiveOpen();
  // A check made with the drawer as it is now: one made open is gone in
  // the very render the drawer closes, before the new check is asked for.
  const check = checked && checked.open === drawer ? checked.check : null;
  useEffect(() => {
    if (!open) return;
    const run = ++runs.current;
    setCheck(null);
    setError(null);
    api.checkCitations(readText(), folder === NO_FOLDER ? null : folder, !drawer).then(
      (c) => run === runs.current && setCheck({ check: c, open: drawer }),
      (e: unknown) => run === runs.current && setError(errorText(e)),
    );
    // `readText` reads the editor at call time; a new function each render
    // would only start the same check again.
    // oxlint-disable-next-line react-hooks/exhaustive-deps -- see above
  }, [api, open, folder, again, drawer]);

  // A closed dialog starts afresh the next time: no folder chosen, no old
  // result shown while the new check runs, and a late answer dropped.
  useEffect(() => {
    if (open) return;
    runs.current++;
    setFolder(NO_FOLDER);
    setCheck(null);
    setError(null);
  }, [open]);

  const options = useMemo(
    () => [
      { value: NO_FOLDER, label: t("citecheck:folder_none") },
      { value: NO_PARENT, label: t("citecheck:folder_outside") },
      ...folderPaths(folders).map((f) => ({ value: f.id, label: f.path })),
    ],
    [folders, t],
  );
  const labels = fieldLabels(t);
  const go = (id: string) => {
    onClose();
    onOpenNote(id);
  };
  /** One reference as a row that opens its note. */
  const refRow = (r: CiteRef, supporting?: string) => (
    <ListItem
      key={r.note}
      dense
      headline={r.title || t("citecheck:untitled")}
      supporting={supporting ? `${r.key} · ${supporting}` : r.key}
      aria-label={t("citecheck:open", { title: r.title || r.key })}
      onClick={() => go(r.note)}
    />
  );
  const clean =
    check &&
    check.uses > 0 &&
    check.unknown.length +
      check.shared.length +
      check.incomplete.length +
      check.uncited.length +
      check.retracted.length +
      check.held ===
      0;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="md"
      title={t("citecheck:title")}
      actions={<Button onClick={onClose}>{t("citecheck:close")}</Button>}
    >
      <p className="qn-text qn-muted" style={{ marginBottom: 16 }}>
        {t("citecheck:intro")}
      </p>
      <Select<string>
        label={t("citecheck:folder")}
        value={folder}
        onChange={setFolder}
        options={options}
        style={{ width: "100%", marginBottom: 16 }}
      />
      {foldersFailed && (
        <Alert severity="warning" style={{ marginBottom: 16 }}>
          {t("citecheck:folders_error")}{" "}
          <Button variant="text" onClick={() => setFoldersTry((n) => n + 1)}>
            {t("citecheck:retry")}
          </Button>
        </Alert>
      )}
      {error && <Alert severity="error">{error}</Alert>}
      {!check && !error && <Progress kind="circular" size={24} aria-label={t("citecheck:checking")} />}
      {check && (
        <>
          <p className="qn-text" data-testid="citecheck-summary">
            {check.uses === 0
              ? t("citecheck:none")
              : t("citecheck:summary", {
                  uses: t("citecheck:uses", { count: check.uses }),
                  keys: t("citecheck:keys", { count: check.keys }),
                })}
          </p>
          {clean && (
            <Alert severity="success" style={{ marginTop: 8 }}>
              {t("citecheck:clean")}
            </Alert>
          )}
          {check.held > 0 && (
            <Alert severity="info" style={{ marginTop: 8 }}>
              {t("citecheck:held", { count: check.held })}
            </Alert>
          )}
          {check.unknown.length > 0 && (
            <section aria-label={t("citecheck:unknown")}>
              <h3 className="qn-text" style={HEADING}>{t("citecheck:unknown")}</h3>
              <List>
                {check.unknown.map((u) => (
                  <ListRow
                    key={u.key}
                    dense
                    headline={u.key}
                    supporting={
                      u.suggestion
                        ? `${linesText(t, u.lines, u.uses)} · ${t("citecheck:suggest", { key: u.suggestion })}`
                        : linesText(t, u.lines, u.uses)
                    }
                  />
                ))}
              </List>
            </section>
          )}
          {check.shared.length > 0 && (
            <section aria-label={t("citecheck:shared")}>
              <h3 className="qn-text" style={HEADING}>{t("citecheck:shared")}</h3>
              {check.shared.map((s) => (
                <div key={s.key}>
                  <p className="qn-text qn-muted">
                    {s.key} · {linesText(t, s.lines, s.uses)}
                  </p>
                  <List>{s.notes.map((r) => refRow(r))}</List>
                </div>
              ))}
            </section>
          )}
          {check.incomplete.length > 0 && (
            <section aria-label={t("citecheck:incomplete")}>
              <h3 className="qn-text" style={HEADING}>{t("citecheck:incomplete")}</h3>
              <List>
                {check.incomplete.map((r) =>
                  refRow(
                    r,
                    [
                      ...(r.missing.length > 0
                        ? [t("citecheck:missing", { fields: r.missing.map((f) => labels[f]).join(", ") })]
                        : []),
                      ...(r.bad_doi ? [t("citecheck:bad_doi")] : []),
                    ].join(" · "),
                  ),
                )}
              </List>
            </section>
          )}
          {check.uncited.length > 0 && (
            <section aria-label={t("citecheck:uncited")}>
              <h3 className="qn-text" style={HEADING}>{t("citecheck:uncited")}</h3>
              <List>{check.uncited.map((r) => refRow(r))}</List>
            </section>
          )}
          <RetractionSection open={open} check={check} onBaseChanged={() => setAgain((n) => n + 1)} onOpen={go} />
          <AbntList check={check} />
        </>
      )}
    </Dialog>
  );
}
