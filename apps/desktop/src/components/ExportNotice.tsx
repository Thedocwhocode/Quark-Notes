// Exporting a literature review's note or a manuscript to a file
// (extraction matrix, screening, manuscript): every change on screen is stored first, then the file is
// written, and a notice under the toolbar says where it went or why not.
//
// Analogy: the photocopier at the end of the hall. Before copying, the
// clerk files the pages still on the desk, so the copy has everything;
// then a slip says which tray the copy went to, or that the machine jammed.
import { useCallback, useRef, useState } from "react";
import { Alert } from "../ui";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import type { SavedExport } from "../lib/types";
import { GuardedLeftOut } from "./GuardedLeftOut";

/** Where an export went, or why it did not happen. `leftOut` counts what
 * came from sensitive notes and stayed out of the file (phase 20, 8b2b). */
export type ExportResult = { kind: "saved"; path: string; leftOut: number } | { kind: "error"; text: string };

/** Stores every change (`flush`), then runs `save`, which gives back the
 * file's path, alone or with what it left out. A refused change not yet
 * discarded stops it with the words `refused`, since the file would miss
 * what the person believes kept. */
export async function exportStored(
  flush: () => Promise<boolean>,
  refused: string,
  save: () => Promise<string | SavedExport>,
): Promise<ExportResult> {
  if (!(await flush())) return { kind: "error", text: refused };
  try {
    const out = await save();
    return typeof out === "string" ? { kind: "saved", path: out, leftOut: 0 } : { kind: "saved", path: out.path, leftOut: out.leftOut };
  } catch (e) {
    return { kind: "error", text: errorText(e) };
  }
}

/** The notice of `result` (none while `null`), closed by `onClose`. When
 * the file left sensitive things out, `leftOutText` says what, and
 * `onInclude` writes it again with them, once the person says so. */
export function ExportNotice({
  result,
  onClose,
  leftOutText,
  onInclude,
  busy,
}: {
  result: ExportResult | null;
  onClose: () => void;
  leftOutText?: (count: number) => string;
  onInclude?: () => void;
  busy?: boolean;
}) {
  const { t } = useT();
  if (!result) return null;
  if (result.kind === "error") {
    return (
      <Alert severity="error" onClose={onClose}>
        {result.text}
      </Alert>
    );
  }
  return (
    <>
      <Alert severity="success" onClose={onClose}>
        {t("matrix:saved", { path: result.path })}
      </Alert>
      {result.leftOut > 0 && leftOutText && onInclude && (
        <GuardedLeftOut text={leftOutText(result.leftOut)} onInclude={onInclude} busy={busy} />
      )}
    </>
  );
}

/** Runs one export at a time: a second press while a file is written does
 * nothing, so a double click never writes two files. The flag is a ref, so
 * two presses in the same moment both see it; `busy` lets the "include"
 * button wait meanwhile. */
export function useOneExport(): [(work: () => Promise<void>) => Promise<void>, boolean] {
  const running = useRef(false);
  const [busy, setBusy] = useState(false);
  const once = useCallback(async (work: () => Promise<void>) => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    try {
      await work();
    } finally {
      running.current = false;
      setBusy(false);
    }
  }, []);
  return [once, busy];
}
