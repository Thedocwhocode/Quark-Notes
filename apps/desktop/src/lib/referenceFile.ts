// Reading the file of a reference library (BibTeX, RIS or CSL-JSON) before
// it goes to Rust: the references dialog and the screening's import both
// take one. Rust tells the format from the text and checks the size again;
// the window only refuses a file too big to read into memory, or one not in
// UTF-8, whose accents would come in as replacement marks.
//
// Analogy: the mail room's scale and language check. A parcel too heavy
// is turned away at the door, and a letter in a script the office cannot
// read goes back, before anyone opens either.
import type { I18n } from "../i18n";

/** What the file picker offers; Rust tells the format from the text. */
export const REFERENCE_ACCEPT = ".bib,.bibtex,.ris,.json,.txt";

/** The largest file an import takes, as Rust checks it again. */
export const MAX_IMPORT_BYTES = 20 * 1024 * 1024;

/** The text of file `f`, or the reason (in the window's language) it is
 * refused: too big, or not UTF-8. */
export async function readReferenceFile(f: File, t: I18n["t"]): Promise<{ text: string } | { error: string }> {
  // Too big a file is refused before it is read into memory at all.
  if (f.size > MAX_IMPORT_BYTES) {
    return { error: t("errors:import_too_large", { megabytes: MAX_IMPORT_BYTES / (1024 * 1024) }) };
  }
  try {
    // A file in another encoding (Latin-1, Windows-1252) would come in
    // with its accents turned into replacement marks; it is refused.
    return { text: new TextDecoder("utf-8", { fatal: true }).decode(await f.arrayBuffer()) };
  } catch {
    return { error: t("references:not_utf8") };
  }
}
