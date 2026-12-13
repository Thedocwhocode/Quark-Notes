// The way back from a note to the PDF passage it came from (phase 16,
// deliverable 1). A note made from a mark carries its file, page and mark
// in the vault; this row above the note's text reads them and opens the
// reader there. On a device the file has not reached yet, it says so
// instead of offering a button that would fail.
//
// Analogy: the call slip clipped to a photocopy. It names the book and the
// page, so anyone holding the copy can go back to the shelf, and says when
// the book is still out.
import { useEffect, useState } from "react";
import { Button, Icon } from "../ui";
import { useApi } from "../lib/context";
import { useT } from "../i18n";
import type { PdfSource } from "../lib/types";

/** The PDF source of note `noteId`, if it has one. `version` goes up when the
 * note or its files may have changed (sync, a new attachment), so the row
 * is read again. */
export function PdfSourceChip({
  noteId,
  version,
  onOpen,
}: {
  noteId: string;
  version: number;
  onOpen: (source: PdfSource & { name: string }) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const [source, setSource] = useState<PdfSource | null>(null);

  useEffect(() => {
    let alive = true;
    setSource(null);
    api.notePdfSource(noteId).then(
      (s) => alive && setSource(s),
      // A note without a source is the usual case; a failed read just shows nothing.
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api, noteId, version]);

  if (!source) return null;
  const { name } = source;
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 8, padding: "4px 12px", borderBottom: "1px solid var(--md-sys-color-outline-variant)" }}>
      <Icon name="picture_as_pdf" size={18} />
      {name ? (
        <Button
          icon="visibility"
          aria-label={t("pdf:source_open_label", { name, page: source.page })}
          onClick={() => onOpen({ ...source, name })}
        >
          {t("pdf:source_open", { page: source.page })}
        </Button>
      ) : (
        <span className="qn-text" style={{ fontSize: 13, color: "var(--md-sys-color-on-surface-variant)" }}>
          {t("pdf:source_missing", { page: source.page })}
        </span>
      )}
    </div>
  );
}
