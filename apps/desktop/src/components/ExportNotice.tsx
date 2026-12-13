// Exporting a literature review's note or a manuscript to a file
// (extraction matrix, screening, manuscript): every change on screen is stored first, then the file is
// written, and a notice under the toolbar says where it went or why not.
//
// Analogy: the photocopier at the end of the hall. Before copying, the
// clerk files the pages still on the desk, so the copy has everything;
// then a slip says which tray the copy went to, or that the machine jammed.
import { Alert } from "../ui";
import { errorText } from "../lib/api";
import { useT } from "../i18n";

/** Where an export went, or why it did not happen. */
export type ExportResult = { kind: "saved"; path: string } | { kind: "error"; text: string };

/** Stores every change (`flush`), then runs `save`, which gives back the
 * file's path. A refused change not yet discarded stops it with the words
 * `refused`, since the file would miss what the person believes kept. */
export async function exportStored(flush: () => Promise<boolean>, refused: string, save: () => Promise<string>): Promise<ExportResult> {
  if (!(await flush())) return { kind: "error", text: refused };
  try {
    return { kind: "saved", path: await save() };
  } catch (e) {
    return { kind: "error", text: errorText(e) };
  }
}

/** The notice of `result` (none while `null`), closed by `onClose`. */
export function ExportNotice({ result, onClose }: { result: ExportResult | null; onClose: () => void }) {
  const { t } = useT();
  if (!result) return null;
  return result.kind === "saved" ? (
    <Alert severity="success" onClose={onClose}>
      {t("matrix:saved", { path: result.path })}
    </Alert>
  ) : (
    <Alert severity="error" onClose={onClose}>
      {result.text}
    </Alert>
  );
}
