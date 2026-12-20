// The manuscript's versions (phase 17, deliverable 1b): a dated copy of
// the whole text, kept on purpose ("enviado ao orientador", "depois da
// banca") and listed newest first, each with its words. A version can be
// renamed, saved as Markdown, compared with another version or with the
// text now, and deleted for good. The copies are taken and kept by the
// vault (crates/qn-core/src/manuscript.rs); this panel only asks for them.
//
// Analogy: the dated photocopies a student keeps in the binder's back
// pocket. Each is the whole thesis as it stood that day, with a note on
// its cover; laying two side by side on the desk shows what changed.
import { useState } from "react";
import { Alert, Button, IconButton, Tooltip } from "../ui";
import { useT } from "../i18n";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { isSensitiveLocked } from "../lib/sensitive";
import { newId } from "../lib/newId";
import type { ManuscriptOp, ManuscriptVersion, NoteSummary } from "../lib/types";
import { ConfirmDialog } from "../components/NameDialog";
import { ExportNotice, exportStored, type ExportResult } from "../components/ExportNotice";
import { NamingDialog } from "./Dialogs";
import { CompareDialog, NOW, versionErrorText, type Sides } from "./Compare";
import { MAX_VERSIONS, MAX_VERSION_NAME } from "./model";

/** The versions panel of manuscript `noteId`. `stored` stores every change
 * on screen and waits for the chapters' typing first (a version copies the
 * text as the vault keeps it), giving why it cannot when a change was
 * refused,
 * `write` sends a rename or a removal, `reload` reads the manuscript again
 * once a version is kept and `onSummary` passes on the note's new summary.
 * `readOnly` still compares and exports. */
export function Versions({
  noteId,
  versions,
  readOnly,
  stored,
  write,
  reload,
  onSummary,
}: {
  noteId: string;
  versions: ManuscriptVersion[];
  readOnly: boolean;
  stored: () => Promise<string | null>;
  write: (ops: ManuscriptOp[]) => void;
  reload: () => Promise<unknown>;
  onSummary: (n: NoteSummary) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  // The open dialog (a new version, a rename, a removal, a comparison),
  // the last export's outcome and how many sections the last version kept
  // left out.
  const [naming, setNaming] = useState(false);
  const [renaming, setRenaming] = useState<ManuscriptVersion | null>(null);
  const [removing, setRemoving] = useState<ManuscriptVersion | null>(null);
  const [sides, setSides] = useState<Sides | null>(null);
  const [saved, setSaved] = useState<ExportResult | null>(null);
  const [skipped, setSkipped] = useState(0);

  const full = versions.length >= MAX_VERSIONS;
  const when = (at: number) => new Date(at).toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });

  /** Keeps the text now as a version named `name`, once every change on
   * screen is stored; resolves to the error text for the dialog, or null
   * once the version is kept. */
  const keep = async (name: string): Promise<string | null> => {
    const blocked = await stored();
    if (blocked) return blocked;
    try {
      const r = await api.manuscriptSaveVersion(noteId, newId(), name);
      onSummary(r.summary);
      setSkipped(r.skipped);
    } catch (e) {
      // A sensitive chapter's text would go into the version (phase 20,
      // 8b2b): said plainly, since the drawer is what is missing.
      return isSensitiveLocked(e) ? t("manuscript:version_sensitive") : errorText(e);
    }
    await reload();
    return null;
  };

  /** Writes version `v`'s text to the Downloads folder. A version's text
   * is already stored, so nothing on screen has to be stored first. */
  const exportVersion = async (v: ManuscriptVersion) => {
    setSaved(null);
    setSaved(
      await exportStored(
        async () => true,
        "",
        async () => {
          try {
            return (await api.manuscriptSave(noteId, v.id)).path;
          } catch (e) {
            // Said plainly when the drawer is what is missing.
            throw new Error(versionErrorText(e, t));
          }
        },
      ),
    );
  };

  return (
    <section className="qn-ms-versions" aria-labelledby="qn-ms-versions-title">
      <div className="qn-ms-versions-head">
        <h3 id="qn-ms-versions-title">{t("manuscript:versions")}</h3>
        <span className="qn-ms-words">{t("manuscript:versions_count", { count: versions.length, max: MAX_VERSIONS })}</span>
        {!readOnly && (
          <Tooltip title={full ? t("manuscript:version_full") : t("manuscript:version_keep_hint")}>
            <Button variant="tonal" icon="photo_camera" disabled={full} onClick={() => setNaming(true)}>
              {t("manuscript:version_keep")}
            </Button>
          </Tooltip>
        )}
        {versions.length > 0 && (
          <Button variant="text" icon="difference" onClick={() => setSides({ before: versions[0].id, after: NOW })}>
            {t("manuscript:compare")}
          </Button>
        )}
      </div>
      <ExportNotice result={saved} onClose={() => setSaved(null)} />
      {skipped > 0 && (
        <Alert severity="warning" onClose={() => setSkipped(0)}>
          {t("manuscript:version_skipped", { count: skipped })}
        </Alert>
      )}
      {versions.length === 0 ? (
        <p className="qn-mx-empty">{readOnly ? t("manuscript:versions_none_read_only") : t("manuscript:versions_none")}</p>
      ) : (
        <ul className="qn-ms-version-list">
          {versions.map((v) => (
            <li key={v.id} className="qn-ms-version">
              <span className="qn-ms-title">{v.name}</span>
              <span className="qn-ms-words">
                {when(v.at)} · {t("manuscript:words", { count: v.words, n: v.words.toLocaleString(locale) })}
              </span>
              <span className="qn-mx-row-tools">
                <IconButton size="small" icon="difference" label={t("manuscript:version_compare", { name: v.name })} onClick={() => setSides({ before: v.id, after: NOW })} />
                <IconButton size="small" icon="download" label={t("manuscript:version_export", { name: v.name })} onClick={() => void exportVersion(v)} />
                {!readOnly && (
                  <>
                    <IconButton size="small" icon="edit" label={t("manuscript:version_rename", { name: v.name })} onClick={() => setRenaming(v)} />
                    <IconButton size="small" icon="delete" label={t("manuscript:version_remove", { name: v.name })} onClick={() => setRemoving(v)} />
                  </>
                )}
              </span>
            </li>
          ))}
        </ul>
      )}
      <NamingDialog
        open={naming && !readOnly}
        onClose={() => setNaming(false)}
        onMake={keep}
        title={t("manuscript:version_keep")}
        confirm={t("manuscript:version_keep_confirm")}
        label={t("manuscript:version_name")}
        hint={t("manuscript:version_name_hint")}
        initial={t("manuscript:version_default", { date: when(Date.now()) })}
        maxLength={MAX_VERSION_NAME}
      />
      <NamingDialog
        open={renaming !== null && !readOnly}
        onClose={() => setRenaming(null)}
        onMake={async (name) => {
          if (renaming) write([{ op: "renameVersion", id: renaming.id, name }]);
          return null;
        }}
        title={t("manuscript:version_rename_title")}
        confirm={t("manuscript:save")}
        label={t("manuscript:version_name")}
        initial={renaming?.name ?? ""}
        maxLength={MAX_VERSION_NAME}
      />
      <ConfirmDialog
        open={removing !== null && !readOnly}
        title={t("manuscript:version_remove_title")}
        body={t("manuscript:version_remove_body", { name: removing?.name ?? "" })}
        confirm={t("manuscript:version_remove_confirm")}
        onClose={() => setRemoving(null)}
        onConfirm={() => {
          if (removing) write([{ op: "removeVersion", id: removing.id }]);
          setRemoving(null);
        }}
      />
      <CompareDialog noteId={noteId} versions={versions} sides={sides} onSides={setSides} stored={stored} when={when} />
    </section>
  );
}
