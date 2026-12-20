// Two texts of a manuscript side by side (phase 17, deliverable 1b): a
// version against another version, or against the text now. The vault
// lines them up paragraph by paragraph and, inside a paragraph that was
// rewritten, word by word (crates/qn-core/src/compare.rs); this dialog
// shows what went out struck through and what came in underlined, folds
// the runs of paragraphs that did not change, and counts the words.
//
// Analogy: two photocopies laid on the desk, a red pen crossing out what
// left and a green one underlining what arrived, with the untouched pages
// clipped together so the eye goes straight to the edits.
import { Fragment, useEffect, useRef, useState } from "react";
import { Alert, Button, Dialog, Select } from "../ui";
import { useT } from "../i18n";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { isSensitiveLocked, useSensitiveOpen } from "../lib/sensitive";
import type { CompareParagraph, Comparison, ManuscriptVersion } from "../lib/types";
import { compareRows } from "./model";

/** What a side of the comparison holds when it is not a version: the text
 * the manuscript puts together now. Version ids are 12 lowercase letters
 * and digits, so this one can never be taken for one. */
export const NOW = "@now";

/** Why a saved version could not be read, in words: a version keeps the
 * text its chapters had, so it waits for the drawer while one of them is
 * sensitive now (phase 20, 8b2b), and the person is told so plainly. */
export function versionErrorText(e: unknown, t: (key: string) => string): string {
  return isSensitiveLocked(e) ? t("manuscript:version_locked") : errorText(e);
}

/** The two sides compared: version ids, or `NOW`. */
export interface Sides {
  before: string;
  after: string;
}

/** The comparison of `sides` (closed while `null`), with a pick for each
 * side among `versions` and the text now. `stored` stores the changes on
 * screen and waits for the chapters' typing before the text now is read,
 * giving why it cannot when a change was refused; `when` writes a
 * version's date. */
export function CompareDialog({
  noteId,
  versions,
  sides,
  onSides,
  stored,
  when,
}: {
  noteId: string;
  versions: ManuscriptVersion[];
  sides: Sides | null;
  onSides: (s: Sides | null) => void;
  stored: () => Promise<string | null>;
  when: (at: number) => string;
}) {
  const api = useApi();
  const { t, locale } = useT();
  // The comparison and whether the drawer was open when it was asked for:
  // the text now leaves the sensitive chapters out while the drawer is
  // closed (phase 20, 8b2b), so one asked open goes from the screen the
  // moment it closes, and the comparison is asked again.
  const drawer = useSensitiveOpen();
  const [compared, setResult] = useState<{ result: Comparison; open: boolean } | null>(null);
  const result = compared && compared.open === drawer ? compared.result : null;
  const [failed, setFailed] = useState<string | null>(null);
  // The comparison asked for last: an earlier answer that lands after a
  // later pick is dropped, so the screen always shows the sides picked.
  const asked = useRef(0);
  const before = sides?.before;
  const after = sides?.after;
  useEffect(() => {
    const mine = ++asked.current;
    setResult(null);
    setFailed(null);
    if (before === undefined || after === undefined) return;
    void (async () => {
      try {
        const blocked = before === NOW || after === NOW ? await stored() : null;
        if (blocked) {
          if (asked.current === mine) setFailed(blocked);
          return;
        }
        const r = await api.manuscriptCompare(noteId, before === NOW ? null : before, after === NOW ? null : after, !drawer);
        if (asked.current === mine) setResult({ result: r, open: drawer });
      } catch (e) {
        if (asked.current === mine) setFailed(versionErrorText(e, t));
      }
    })();
    // `stored` changes identity between renders; the comparison
    // depends only on the note, the two sides and the drawer.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, noteId, before, after, drawer]);

  if (!sides) return <Dialog open={false} />;
  const options = [
    ...versions.map((v) => ({ value: v.id, label: `${v.name} · ${when(v.at)}` })),
    { value: NOW, label: t("manuscript:compare_now") },
  ];
  return (
    <Dialog
      open
      onClose={() => onSides(null)}
      size="md"
      title={t("manuscript:compare_title")}
      actions={<Button onClick={() => onSides(null)}>{t("ui:close")}</Button>}
    >
      <div className="qn-ms-compare-sides">
        <Select label={t("manuscript:compare_before")} value={sides.before} options={options} onChange={(v) => onSides({ ...sides, before: v })} />
        <Select label={t("manuscript:compare_after")} value={sides.after} options={options} onChange={(v) => onSides({ ...sides, after: v })} />
      </div>
      {failed && <Alert severity="error">{failed}</Alert>}
      {!result && !failed && <p className="qn-mx-empty">{t("manuscript:compare_loading")}</p>}
      {result && (
        <>
          <p className="qn-ms-compare-count">
            {t("manuscript:compare_words", {
              added: result.addedWords.toLocaleString(locale),
              removed: result.removedWords.toLocaleString(locale),
            })}
          </p>
          <ComparedText paragraphs={result.paragraphs} />
        </>
      )}
    </Dialog>
  );
}

/** The compared text: changed paragraphs in full, runs of unchanged ones
 * folded into a line that opens them. A new comparison mounts it afresh
 * (its parent shows nothing while one is read), so nothing stays open. */
function ComparedText({ paragraphs }: { paragraphs: CompareParagraph[] }) {
  const { t } = useT();
  const [open, setOpen] = useState<ReadonlySet<number>>(new Set());
  const rows = compareRows(paragraphs);
  if (rows.length === 0) return <p className="qn-mx-empty">{t("manuscript:compare_empty")}</p>;
  return (
    <div className="qn-ms-compare">
      {rows.map((row, i) =>
        row.kind === "paragraph" ? (
          <ComparedParagraph key={i} p={row.paragraph} />
        ) : open.has(i) ? (
          <Fragment key={i}>
            {row.texts.map((text, j) => (
              <ComparedParagraph key={j} p={{ kind: "same", text }} />
            ))}
          </Fragment>
        ) : (
          <button key={i} type="button" className="qn-ms-compare-fold" onClick={() => setOpen(new Set(open).add(i))}>
            {t("manuscript:compare_folded", { count: row.texts.length })}
          </button>
        ),
      )}
    </div>
  );
}

/** One paragraph: kept as it was, added (underlined), removed (struck
 * through), or rewritten, with its words marked one stretch at a time.
 * Besides the line under or through the words (`<ins>`, `<del>`), a
 * whole paragraph added or removed starts with a word that only screen
 * readers say, so the change is not told by color alone. */
function ComparedParagraph({ p }: { p: CompareParagraph }) {
  const { t } = useT();
  switch (p.kind) {
    case "same":
      return <p className="qn-ms-same">{p.text}</p>;
    case "added":
      return (
        <p className="qn-ms-added">
          <span className="qn-sr-only">{t("manuscript:compare_added")} </span>
          <ins>{p.text}</ins>
        </p>
      );
    case "removed":
      return (
        <p className="qn-ms-removed">
          <span className="qn-sr-only">{t("manuscript:compare_removed")} </span>
          <del>{p.text}</del>
        </p>
      );
    case "changed":
      return (
        <p className="qn-ms-changed">
          {p.pieces.map((piece, i) =>
            piece.change === "added" ? (
              <ins key={i}>{piece.text}</ins>
            ) : piece.change === "removed" ? (
              <del key={i}>{piece.text}</del>
            ) : (
              <span key={i}>{piece.text}</span>
            ),
          )}
        </p>
      );
  }
}
