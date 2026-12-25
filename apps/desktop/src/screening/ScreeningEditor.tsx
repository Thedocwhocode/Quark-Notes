// The screening's editor (phase 16, deliverable 3): the searches of a
// systematic review brought in from the files the databases export, the
// repeats counted and left out, each record decided by title and abstract
// and then by full text (excluded with a reason), and the PRISMA 2020 flow
// diagram drawn from those decisions, with counts that always close
// (identified, less duplicates, less excluded, is included). Saved field
// by field in the vault (crates/qn-core/src/screening.rs), so two devices
// deciding different records keep both, and exported as the diagram (SVG)
// and a CSV of every decision.
//
// Deliverable 3b adds the reviewers' tab: two reviewers can screen blind,
// each seeing only their own decisions until both finished a stage, and
// then the disagreements side by side for the team to settle.
//
// Analogy: the screening room of a review. The searches arrive as stacks
// of printouts, the clerk pulls the copies, each reviewer stamps every
// card, and the wall chart shows how many came in, how many left at each
// door and how many made it through.
import { useCallback, useMemo, useState } from "react";
import { Alert, Button, Menu, MenuItem, Tabs, Tooltip } from "../ui";
import { NoteLoading } from "../components/NoteLoading";
import { KeyedNotices } from "../components/KeyedNotices";
import { useT } from "../i18n";
import { KeyedBar } from "../components/KeyedBar";
import { ExportNotice, exportStored, useOneExport, type ExportResult } from "../components/ExportNotice";
import { useApi } from "../lib/context";
import type { KeyedEditorProps } from "../lib/useOrderedView";
import { useGuardedView } from "../lib/useGuardedView";
import type { ScreeningImport, ScreeningOp, ScreeningView } from "../lib/types";
import { MAX_SOURCES, MAX_TITLE, applyOp, heldScreening, needsReload } from "./model";
import { csvLabels, prismaLabels } from "./labels";
import { PrismaFlow } from "./PrismaFlow";
import { RecordList } from "./RecordList";
import { ReviewersPanel, StageBar } from "./Reviewers";
import { ReasonsPanel, SourcesPanel } from "./Panels";
import { SourceDialog, type SourceTarget } from "./SourceDialog";
import type { LeftNote } from "../components/LeftNotes";


/** The tabs, in order. */
const TABS = ["ta", "ft", "reviewers", "sources", "reasons", "prisma"] as const;
type Tab = (typeof TABS)[number];

/** The screening of note `noteId`. Another device's change comes in when
 * `remoteVersion` goes up; `readOnly` shows it without letting anything
 * change, though it still exports. `onOpenNote` opens an article's note,
 * `onImported` tells the list that an import changed the folder (also
 * when it failed), and `onLeft` names the notes a failed import left. */
export function ScreeningEditor({
  noteId,
  onSummary,
  remoteVersion = 0,
  readOnly = false,
  onShare,
  onPlayground,
  onOpenNote,
  onImported,
  onLeft,
}: KeyedEditorProps & {
  onOpenNote?: (id: string) => void;
  onImported?: () => void;
  onLeft?: (notes: LeftNote[]) => void;
}) {
  const api = useApi();
  const { t } = useT();
  // With the drawer of sensitive notes closed, a sensitive article is named
  // by its note's title alone (phase 20, 8b2b).
  const read = useCallback((id: string, shut: boolean) => api.screeningRead(id, shut), [api]);
  const apply = useCallback((id: string, ops: ScreeningOp[]) => api.screeningApply(id, ops), [api]);
  const { view, error, setError, write, flush, refused, discard, reload, stale } = useGuardedView<ScreeningView, ScreeningOp>({
    noteId,
    read,
    held: heldScreening,
    apply,
    applyOp,
    onSummary,
    remoteVersion,
    reloadAfter: needsReload,
  });
  const [tab, setTab] = useState<Tab>("ta");
  const [source, setSource] = useState<SourceTarget | null>(null);
  const [exporting, setExporting] = useState<HTMLElement | null>(null);
  const [oneExport, exportingNow] = useOneExport();
  // What the last export and the last import came to, under the toolbar.
  const [exported, setExported] = useState<ExportResult | null>(null);
  const [imported, setImported] = useState<ScreeningImport | null>(null);
  const labels = useMemo(() => prismaLabels(t), [t]);
  const one = useCallback((op: ScreeningOp) => write([op]), [write]);

  if (!view) return <NoteLoading error={error} label={t("screening:loading")} />;

  const ft = view.records.filter((r) => r.ft && !r.duplicate).length;
  // A blind stage still hidden counts its records as still to decide.
  const hiding = view.blind && (!view.ta.revealed || (view.ft.records > 0 && !view.ft.revealed));
  const tabText: Record<Tab, string> = {
    ta: t("screening:tab_ta", { count: view.prisma.screened }),
    ft: t("screening:tab_ft", { count: ft }),
    reviewers: t("screening:tab_reviewers", { count: view.reviewers.length }),
    sources: t("screening:tab_sources", { count: view.sources.length }),
    reasons: t("screening:tab_reasons", { count: view.reasons.length }),
    prisma: t("screening:tab_prisma"),
  };
  // A search open in its dialog is read from the latest view, so the
  // dialog sees another device's rename; one that device removed closes it.
  const latestSource = source?.kind === "edit" ? view.sources.find((s) => s.id === source.source.id) : undefined;
  const sourceTarget: SourceTarget | null =
    source?.kind === "edit" ? (latestSource ? { kind: "edit", source: latestSource } : null) : source;

  /** Writes the diagram or the CSV to the Downloads folder once every
   * change is stored; a refused change not yet discarded stops it, since
   * the file would miss what the person believes kept. */
  const exportAs = async (what: "prisma" | "csv", guarded = false) => {
    setExporting(null);
    setExported(null);
    const save = () =>
      what === "prisma" ? api.screeningSavePrisma(noteId, labels) : api.screeningSaveCsv(noteId, csvLabels(t), guarded);
    setExported(await exportStored(flush, t("screening:export_refused"), save));
  };

  return (
    <div className="qn-mx-editor qn-sc-editor">
      <KeyedBar
        title={view.title}
        readOnly={readOnly}
        maxLength={MAX_TITLE}
        placeholder={t("screening:title_placeholder")}
        label={t("screening:title_label")}
        onTitle={(title) => write([{ op: "setTitle", title }])}
        onShare={onShare}
        onPlayground={onPlayground}
      >
        {!readOnly && (
          <Tooltip title={t("screening:import_hint")}>
            <Button
              variant="tonal"
              icon="upload_file"
              disabled={view.sources.length >= MAX_SOURCES}
              onClick={() => setSource({ kind: "new" })}
            >
              {t("screening:import")}
            </Button>
          </Tooltip>
        )}
        <Button variant="text" icon="download" onClick={(e) => setExporting(e.currentTarget)}>
          {t("screening:export")}
        </Button>
      </KeyedBar>
      <Menu anchor={exporting} open={!!exporting} onClose={() => setExporting(null)} aria-label={t("screening:export")}>
        <MenuItem icon="account_tree" supporting={t("screening:export_prisma_hint")} onClick={() => void oneExport(() => exportAs("prisma"))}>
          {t("screening:export_prisma")}
        </MenuItem>
        <MenuItem icon="description" supporting={t("screening:export_csv_hint")} onClick={() => void oneExport(() => exportAs("csv"))}>
          {t("screening:export_csv")}
        </MenuItem>
      </Menu>
      <KeyedNotices
        error={error}
        onClose={() => setError(null)}
        refused={refused}
        refusedText={t("screening:refused")}
        onDiscard={() => void discard()}
       stale={stale} onReload={() => void reload()} />
      <ExportNotice
        result={exported}
        onClose={() => setExported(null)}
        leftOutText={(count) => t("screening:left_out_guarded", { count })}
        onInclude={() => void oneExport(() => exportAs("csv", true))}
        busy={exportingNow}
      />
      {imported && (
        <Alert severity={imported.added > 0 ? "success" : "info"} onClose={() => setImported(null)}>
          {t("screening:imported", { count: imported.added, found: imported.found })}
          {imported.duplicates > 0 && " " + t("screening:imported_duplicates", { count: imported.duplicates })}
          {imported.new_articles > 0 && " " + t("screening:imported_new", { count: imported.new_articles })}
        </Alert>
      )}
      <Tabs
        aria-label={t("screening:tabs")}
        value={TABS.indexOf(tab)}
        onChange={(i) => setTab(TABS[i])}
        tabs={TABS.map((k) => tabText[k])}
      />
      <div className="qn-mx-scroll" role="tabpanel" aria-label={tabText[tab]}>
        {(tab === "ta" || tab === "ft") &&
          (view.sources.length === 0 ? (
            <p className="qn-mx-empty">{readOnly ? t("screening:sources_empty_read_only") : t("screening:sources_empty")}</p>
          ) : (
            <>
            <StageBar view={view} stage={tab} readOnly={readOnly} write={one} />
            <RecordList
              // A fresh list per stage, so its filter and page start over.
              key={tab}
              noteId={noteId}
              version={remoteVersion}
              stage={tab}
              records={view.records}
              reasons={view.reasons}
              sources={view.sources}
              reviewers={view}
              readOnly={readOnly}
              write={one}
              onOpenNote={onOpenNote}
              onReasons={() => {
                setError(t("screening:reasons_needed"));
                setTab("reasons");
              }}
            />
            </>
          ))}
        {tab === "reviewers" && <ReviewersPanel view={view} readOnly={readOnly} write={one} />}
        {tab === "sources" && (
          <SourcesPanel
            sources={view.sources}
            readOnly={readOnly}
            onNew={() => setSource({ kind: "new" })}
            onEdit={(s) => setSource({ kind: "edit", source: s })}
          />
        )}
        {tab === "reasons" && <ReasonsPanel view={view} readOnly={readOnly} write={one} />}
        {tab === "prisma" && (
          <>
            <p className="qn-mx-dialog-note">{t("screening:prisma_body")}</p>
            {hiding && <Alert severity="info">{t("screening:prisma_blind")}</Alert>}
            <PrismaFlow p={view.prisma} l={labels} label={t("screening:tab_prisma")} />
          </>
        )}
      </div>
      <SourceDialog
        noteId={noteId}
        target={readOnly ? null : sourceTarget}
        onClose={() => setSource(null)}
        flush={flush}
        onImported={(report) => {
          setImported(report);
          void reload();
          // The screening's summary names its searches, and new articles
          // joined the library: the list is read again.
          onImported?.();
        }}
        // A failed import's new articles it could not trash are in the
        // library: the list is read again so they show there too.
        onLeft={(notes) => {
          onLeft?.(notes);
          onImported?.();
        }}
        onOpenNote={onOpenNote}
        onSave={(id, name, date) => write([{ op: "setSource", id, name, date }])}
        onRemove={(id) => {
          write([{ op: "removeSource", id }]);
          setSource(null);
        }}
      />
    </div>
  );
}
