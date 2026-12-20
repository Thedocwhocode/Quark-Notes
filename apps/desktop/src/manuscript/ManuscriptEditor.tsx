// The manuscript's editor (phase 17, deliverable 1): a thesis or article
// as an ordered outline of text notes, one per chapter, section or
// subsection, each with its words counted from the note and an optional
// word goal, plus a goal for the whole. A new chapter is written as a text
// note of its own in the manuscript's folder; notes already written come
// in from a picker. The export puts every readable chapter together, in
// order, as one Markdown file with each heading moved to its level.
//
// For an academic work, the manuscript also goes out as a PDF laid out by
// the ABNT rules (deliverable 2): the thesis details fill the cover and the
// pages before the text (Thesis.tsx), and each section says which part it
// plays (text, abstract, appendix and so on).
//
// Below the outline, the versions: dated copies of the whole text that
// can be compared with each other or with the text now (Versions.tsx).
//
// The outline is kept field by field in the vault
// (crates/qn-core/src/manuscript.rs), so two devices that move different
// sections keep both moves; the chapters' text stays in their own notes,
// where the text editor and its history already work.
//
// Analogy: the ring binder of a thesis. Each chapter is its own sheaf of
// pages; the binder holds the tabbed dividers in order, with the target
// page count pencilled on each, and the photocopier copies the sheaves in
// binder order into one bound volume.
import { useCallback, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { Alert, Button, Icon, IconButton, Progress, Select, Tooltip } from "../ui";
import { isAppMessage, useT } from "../i18n";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { noteSaves } from "../lib/noteSaves";
import { newId } from "../lib/newId";
import { type KeyedEditorProps } from "../lib/useOrderedView";
import { useGuardedView } from "../lib/useGuardedView";
import { THESIS_PARTS, type ManuscriptOp, type ManuscriptSection, type ManuscriptView, type ThesisPart, type ThesisSaved } from "../lib/types";
import { KeyedBar } from "../components/KeyedBar";
import { KeyedNotices } from "../components/KeyedNotices";
import { ExportNotice, exportStored, type ExportResult } from "../components/ExportNotice";
import { NoteLoading } from "../components/NoteLoading";
import { ChapterDialog, GoalDialog, type GoalTarget } from "./Dialogs";
import { NotePicker } from "./NotePicker";
import { ThesisDialog } from "./Thesis";
import { Versions } from "./Versions";
import { MAX_DEPTH, MAX_SECTIONS, MAX_TITLE, addSections, applyOp, heldManuscript, needsReload, reached, shiftDepth, shiftSection } from "./model";

/** The errors of a chapter whose note was made but not linked. */
const LEFT = new Set(["chapter_left", "chapter_left_trash_here"]);

/** The manuscript of note `noteId`. Another device's change comes in when
 * `remoteVersion` goes up; `readOnly` shows it without letting anything
 * change, though it still exports. `onOpenNote` opens a section's note;
 * `onChapterMade` runs once a new chapter's note exists, so the note list
 * can show it. */
export function ManuscriptEditor({
  noteId,
  onSummary,
  remoteVersion = 0,
  readOnly = false,
  onShare,
  onPlayground,
  onOpenNote,
  onChapterMade,
}: KeyedEditorProps & { onOpenNote?: (id: string) => void; onChapterMade?: () => void }) {
  const api = useApi();
  const { t } = useT();
  const read = useCallback((id: string, shut: boolean) => api.manuscriptRead(id, shut), [api]);
  const apply = useCallback((id: string, ops: ManuscriptOp[]) => api.manuscriptApply(id, ops), [api]);
  // Read as the drawer of sensitive notes stands, and held back on screen
  // the moment it closes (phase 20, 8b2b).
  const { view, error, setError, write, flush, refused, discard, reload, stale } = useGuardedView<ManuscriptView, ManuscriptOp>({
    noteId,
    read,
    held: heldManuscript,
    apply,
    applyOp,
    onSummary,
    remoteVersion,
    reloadAfter: needsReload,
  });
  // The goal dialog's target, the chapter dialog, the picker, the last
  // export's outcome and how many sections it left out.
  const [goal, setGoal] = useState<GoalTarget | null>(null);
  const [naming, setNaming] = useState(false);
  const [picking, setPicking] = useState(false);
  const [saved, setSaved] = useState<ExportResult | null>(null);
  const [skipped, setSkipped] = useState(0);
  // The last export again with the sensitive chapters, for "Incluir mesmo
  // assim" (phase 20, 8b2b).
  const [again, setAgain] = useState<(() => void) | null>(null);
  // The thesis details dialog, the last thesis file's report (PDF or Word)
  // and which file is being made (a PDF takes a few seconds; the button
  // waits).
  const [thesisOpen, setThesisOpen] = useState(false);
  const [pdf, setPdf] = useState<{ format: ThesisFormat; saved: ThesisSaved } | null>(null);
  const [making, setMaking] = useState<ThesisFormat | null>(null);
  // One export at a time: a second one started while the first is still
  // writing would show its notices beside the other file's path.
  const [exportingNow, setExportingNow] = useState(false);
  const exportBusy = useRef(false);

  const have = useMemo(() => new Set(view?.sections.map((s) => s.note)), [view]);
  // The chapters whose typing the vault refused, the editor since closed
  // perhaps (see `textQueue`): their notes' ids, one a line, so the value
  // stays the same while nothing changes. Until the person acknowledges
  // them, no version is kept and no export goes out without the text they
  // believe kept.
  const refusedChapters = useSyncExternalStore(noteSaves.subscribe, () =>
    [...have].filter((n) => noteSaves.refused(n)).join("\n"),
  );

  if (!view) return <NoteLoading error={error} label={t("manuscript:loading")} />;

  const name = (s: ManuscriptSection) => s.title || t("manuscript:untitled");
  const full = view.sections.length >= MAX_SECTIONS;
  const run = (op: ManuscriptOp | null) => op && write([op]);
  const refusedNotes = refusedChapters ? refusedChapters.split("\n") : [];

  /** Writes a chapter titled `title` as a new text note once every change
   * on screen is stored; the vault puts it after the last section it
   * keeps, names the note and links it, so the manuscript is then read
   * again (a failed read leaves the notice to read it once more). Resolves
   * to the error text for the dialog, or null once the chapter exists. */
  const makeChapter = async (title: string): Promise<string | null> => {
    if (!(await flush())) return t("manuscript:export_refused");
    try {
      await api.manuscriptAddChapter(noteId, newId(), title, 1);
    } catch (e) {
      // The chapter was not linked, but its note stayed in the folder (the
      // trash failed too), or in this device's trash only, from where it
      // may come back: the note list must show where it is.
      if (isAppMessage(e) && LEFT.has(e.code)) onChapterMade?.();
      return errorText(e);
    }
    onChapterMade?.();
    await reload();
    return null;
  };

  /** Resolves once every change on screen is stored and every chapter's
   * typing has landed (an editor closed mid-save included): null, or why
   * the text cannot be put together now (a change refused here, or in a
   * chapter, not yet acknowledged). The chapters checked are the ones on
   * screen and the ones the vault holds now, which the export reads: a
   * chapter another device added since this view was drawn counts too. */
  const stored = async (): Promise<string | null> => {
    if (!(await flush())) return t("manuscript:export_refused");
    let now: ManuscriptView;
    try {
      now = await api.manuscriptRead(noteId);
    } catch (e) {
      return errorText(e);
    }
    const chapters = [...new Set([...have, ...now.sections.map((s) => s.note)])];
    await Promise.all(chapters.map((n) => noteSaves.settle(n)));
    const left = chapters.filter((n) => noteSaves.refused(n)).length;
    return left > 0 ? t("manuscript:chapter_refused_block", { count: left }) : null;
  };

  /** Writes the manuscript, put together, to the Downloads folder once
   * every change is stored, by `save` (the Markdown file or the ABNT PDF),
   * which gives back the file's path and how many sections it left out; a
   * refused change not yet discarded, here or in a chapter, stops it. */
  const exportWith = async (
    save: () => Promise<{ path: string; skipped: number; leftOut: number; pdf?: { format: ThesisFormat; saved: ThesisSaved } }>,
    withGuarded: () => void,
  ) => {
    if (exportBusy.current) return;
    exportBusy.current = true;
    setExportingNow(true);
    setSaved(null);
    setSkipped(0);
    setPdf(null);
    setAgain(() => withGuarded);
    try {
      const blocked = await stored();
      if (blocked) {
        setSaved({ kind: "error", text: blocked });
        return;
      }
      // The PDF's report is kept with the path it belongs to, and shown
      // only once that path is.
      const report: { pdf: { format: ThesisFormat; saved: ThesisSaved } | null } = { pdf: null };
      const result = await exportStored(async () => true, "", async () => {
        const r = await save();
        setSkipped(r.skipped);
        report.pdf = r.pdf ?? null;
        return { path: r.path, leftOut: r.leftOut };
      });
      setSaved(result);
      setPdf(result.kind === "saved" ? report.pdf : null);
    } finally {
      exportBusy.current = false;
      setExportingNow(false);
    }
  };
  /** The Markdown file; `guarded`: with the sensitive chapters, the
   * person's yes (phase 20, 8b2b). */
  const exportMd = (guarded = false): Promise<void> =>
    exportWith(
      () => api.manuscriptSave(noteId, undefined, guarded),
      () => void exportMd(true),
    );
  /** The thesis laid out by the ABNT rules, as a PDF or a Word document;
   * `guarded` as for the Markdown file, which here covers the works of
   * sensitive notes in the reference list too. */
  const exportThesis = async (format: ThesisFormat, guarded = false) => {
    if (exportBusy.current) return;
    setMaking(format);
    try {
      await exportWith(
        async () => {
          const r = await (format === "pdf" ? api.manuscriptPdf(noteId, guarded) : api.manuscriptDocx(noteId, guarded));
          return { ...r, leftOut: r.leftOut + r.leftOutKeys.length, pdf: { format, saved: r } };
        },
        () => void exportThesis(format, true),
      );
    } finally {
      setMaking(null);
    }
  };

  // The goal dialog reads its section as it now stands: a section removed
  // meanwhile (by another device) closes it.
  const goalSection = goal?.kind === "section" ? view.sections.find((s) => s.id === goal.id) : undefined;
  const goalTarget: GoalTarget | null =
    goal?.kind === "whole"
      ? { kind: "whole", goal: view.goal }
      : goalSection
        ? { kind: "section", id: goalSection.id, title: name(goalSection), goal: goalSection.goal }
        : null;

  return (
    <div className="qn-mx-editor">
      <KeyedBar
        title={view.title}
        readOnly={readOnly}
        maxLength={MAX_TITLE}
        placeholder={t("manuscript:title_placeholder")}
        label={t("manuscript:title_label")}
        onTitle={(title) => write([{ op: "setTitle", title }])}
        onShare={onShare}
        onPlayground={onPlayground}
      >
        {!readOnly && (
          <>
            <Tooltip title={t("manuscript:chapter_new_hint")}>
              <Button variant="tonal" icon="add" disabled={full} onClick={() => setNaming(true)}>
                {t("manuscript:chapter_new")}
              </Button>
            </Tooltip>
            <Tooltip title={t("manuscript:include_hint")}>
              <Button variant="tonal" icon="library_add" disabled={full} onClick={() => setPicking(true)}>
                {t("manuscript:include")}
              </Button>
            </Tooltip>
            <Tooltip title={t("manuscript:goal_button_hint")}>
              <Button variant="text" icon="flag" onClick={() => setGoal({ kind: "whole", goal: view.goal })}>
                {t("manuscript:goal_button")}
              </Button>
            </Tooltip>
            <Tooltip title={t("manuscript:thesis_button_hint")}>
              <Button variant="text" icon="description" onClick={() => setThesisOpen(true)}>
                {t("manuscript:thesis_button")}
              </Button>
            </Tooltip>
          </>
        )}
        <Tooltip title={t("manuscript:export_hint")}>
          <Button variant="text" icon="download" disabled={exportingNow} onClick={() => void exportMd()}>
            {t("manuscript:export")}
          </Button>
        </Tooltip>
        <Tooltip title={t("manuscript:pdf_button_hint")}>
          <Button variant="text" icon="picture_as_pdf" disabled={exportingNow} onClick={() => void exportThesis("pdf")}>
            {making === "pdf" ? t("manuscript:pdf_making") : t("manuscript:pdf_button")}
          </Button>
        </Tooltip>
        <Tooltip title={t("manuscript:docx_button_hint")}>
          <Button variant="text" icon="article" disabled={exportingNow} onClick={() => void exportThesis("docx")}>
            {making === "docx" ? t("manuscript:docx_making") : t("manuscript:docx_button")}
          </Button>
        </Tooltip>
      </KeyedBar>
      <KeyedNotices
        error={error}
        onClose={() => setError(null)}
        refused={refused}
        refusedText={t("manuscript:refused")}
        onDiscard={() => void discard()}
       stale={stale} onReload={() => void reload()} />
      {refusedNotes.length > 0 && (
        <Alert severity="warning" onClose={() => refusedNotes.forEach((n) => noteSaves.discard(n))}>
          {t("manuscript:chapter_refused", {
            names: view.sections
              .filter((s) => refusedNotes.includes(s.note))
              .map(name)
              .join(", "),
          })}
        </Alert>
      )}
      <ExportNotice
        result={saved}
        onClose={() => setSaved(null)}
        leftOutText={(count) => t("manuscript:left_out_guarded", { count })}
        onInclude={again ?? undefined}
        busy={exportingNow}
      />
      {saved?.kind === "saved" && skipped > 0 && (
        <Alert severity="warning" onClose={() => setSkipped(0)}>
          {t("manuscript:skipped", { count: skipped })}
        </Alert>
      )}
      {saved?.kind === "saved" && pdf && <ThesisNotices format={pdf.format} saved={pdf.saved} />}
      <Total view={view} />
      <div className="qn-mx-scroll">
        {view.sections.length === 0 ? (
          <p className="qn-mx-empty">{readOnly ? t("manuscript:empty_read_only") : t("manuscript:empty")}</p>
        ) : (
          <ol className="qn-ms-outline" aria-label={view.title || t("manuscript:title_placeholder")}>
            {view.sections.map((s, i) => (
              <SectionRow
                key={s.id}
                section={s}
                name={name(s)}
                readOnly={readOnly}
                first={i === 0}
                last={i === view.sections.length - 1}
                onOpen={onOpenNote && (s.state === "ready" || s.state === "notText" || s.state === "held") ? () => onOpenNote(s.note) : undefined}
                onShift={(by) => run(shiftSection(view, s.id, by))}
                onDepth={(by) => run(shiftDepth(s, by))}
                onGoal={() => setGoal({ kind: "section", id: s.id, title: name(s), goal: s.goal })}
                onPart={(part) => write([{ op: "setPart", id: s.id, part }])}
                onRemove={() => write([{ op: "removeSection", id: s.id }])}
              />
            ))}
          </ol>
        )}
        <Versions noteId={noteId} versions={view.versions} readOnly={readOnly} stored={stored} write={write} reload={reload} onSummary={onSummary} />
      </div>
      <p className="qn-mx-count">{t("manuscript:count_sections", { count: view.sections.length })}</p>
      <GoalDialog
        target={readOnly ? null : goalTarget}
        onClose={() => setGoal(null)}
        onSave={(words) => {
          if (goalTarget?.kind === "section") write([{ op: "setSectionGoal", id: goalTarget.id, words }]);
          else write([{ op: "setGoal", words }]);
        }}
      />
      <ThesisDialog
        details={thesisOpen && !readOnly ? view.thesis : null}
        onClose={() => setThesisOpen(false)}
        onSave={(details, before) => write([{ op: "setThesis", details, before }])}
      />
      <ChapterDialog open={naming && !readOnly} onClose={() => setNaming(false)} onMake={makeChapter} />
      <NotePicker
        open={picking && !readOnly}
        have={have}
        room={MAX_SECTIONS - view.sections.length}
        onClose={() => setPicking(false)}
        onAdd={(notes) => write(addSections(view, notes, newId))}
      />
    </div>
  );
}

/** "1.234 palavras" and, with a goal, "meta de 2.000 (61%)", in the
 * app's language, for the whole and for each section alike. */
function useWordsText(words: number, goal: number): { words: string; of: string | null; share: number } {
  const { t, locale } = useT();
  const share = reached(words, goal);
  return {
    words: t("manuscript:words", { count: words, n: words.toLocaleString(locale) }),
    of: goal > 0 ? t("manuscript:goal_of", { goal: goal.toLocaleString(locale), pct: Math.floor(share * 100) }) : null,
    share,
  };
}

/** The thesis files the manuscript exports: a PDF the app lays out, or a
 * Word document the program that opens it lays out. */
type ThesisFormat = "pdf" | "docx";

/** What the last thesis file could not take in as written, each a notice
 * of its own: the file exists, but the person should know before handing
 * it in. A Word document also says how to fill in its page numbers. */
function ThesisNotices({ format, saved }: { format: ThesisFormat; saved: ThesisSaved }) {
  const { t } = useT();
  const notes = [
    saved.imagesLeftOut > 0 && t(`manuscript:${format}_images`, { count: saved.imagesLeftOut }),
    saved.equationsAsText > 0 && t("manuscript:docx_equations", { count: saved.equationsAsText }),
    saved.unknownKeys.length > 0 && t("manuscript:pdf_unknown", { keys: saved.unknownKeys.join(", ") }),
    saved.sharedKeys.length > 0 && t("manuscript:pdf_shared", { keys: saved.sharedKeys.join(", ") }),
    saved.formatError !== null && t(`manuscript:${format}_format`, { detail: saved.formatError }),
    saved.sectionErrors.length > 0 && t(`manuscript:${format}_sections`, { names: saved.sectionErrors.join(", ") }),
    !saved.fontFound && t("manuscript:pdf_font"),
  ].filter((n): n is string => typeof n === "string");
  return (
    <>
      {format === "docx" && <Alert severity="info">{t("manuscript:docx_fields")}</Alert>}
      {notes.map((n) => (
        <Alert key={n} severity="warning">
          {n}
        </Alert>
      ))}
    </>
  );
}

/** The words of the whole and, with a goal, a bar of how far they go. */
function Total({ view }: { view: ManuscriptView }) {
  const { words, of, share } = useWordsText(view.words, view.goal);
  if (of === null) return <p className="qn-ms-total">{words}</p>;
  return (
    <div className="qn-ms-total">
      <span>
        {words} · {of}
      </span>
      <Progress value={share} tone={share >= 1 ? "success" : undefined} aria-label={of} className="qn-ms-bar" />
    </div>
  );
}

/** One section of the outline: its title (a link to its note when it can
 * open), indented by level, a mark when the note cannot go into the
 * export, its words against its goal, the part it plays in the thesis PDF,
 * and its tools (move, level, goal, take out of the manuscript; the note
 * itself stays). */
function SectionRow({
  section: s,
  name,
  readOnly,
  first,
  last,
  onOpen,
  onShift,
  onDepth,
  onGoal,
  onPart,
  onRemove,
}: {
  section: ManuscriptSection;
  name: string;
  readOnly: boolean;
  first: boolean;
  last: boolean;
  onOpen?: () => void;
  onShift: (by: -1 | 1) => void;
  onDepth: (by: -1 | 1) => void;
  onGoal: () => void;
  onPart: (part: ThesisPart) => void;
  onRemove: () => void;
}) {
  const { t } = useT();
  const parts = THESIS_PARTS.map((p) => ({ value: p, label: t(`manuscript:part_${p}`) }));
  const { words, of } = useWordsText(s.words, s.goal);
  const count = of === null ? words : `${words} · ${of}`;
  return (
    <li className={`qn-ms-section qn-ms-depth-${s.depth}`}>
      <span className="qn-ms-level">{t(`manuscript:level_${s.depth}`)}</span>
      {onOpen ? (
        <button type="button" className="qn-ms-title" aria-label={t("manuscript:open_section", { title: name })} onClick={onOpen}>
          {name}
        </button>
      ) : (
        <span className="qn-ms-title">{name}</span>
      )}
      {s.state !== "ready" && (
        <span className="qn-mx-missing">
          {/* A sensitive chapter while the drawer is closed (phase 20, 8b2b). */}
          <Icon name={s.state === "held" ? "lock" : "warning"} size={14} />
          {t(`manuscript:state_${s.state}`)}
        </span>
      )}
      {s.state === "ready" && <span className="qn-ms-words">{count}</span>}
      {readOnly ? (
        s.part !== "texto" && <span className="qn-ms-part">{t(`manuscript:part_${s.part}`)}</span>
      ) : (
        <Select<ThesisPart> dense aria-label={t("manuscript:part_label", { title: name })} value={s.part} options={parts} onChange={onPart} />
      )}
      {!readOnly && (
        <span className="qn-mx-row-tools">
          <IconButton size="small" icon="keyboard_arrow_up" label={t("manuscript:move_up", { title: name })} disabled={first} onClick={() => onShift(-1)} />
          <IconButton size="small" icon="keyboard_arrow_down" label={t("manuscript:move_down", { title: name })} disabled={last} onClick={() => onShift(1)} />
          <IconButton size="small" icon="format_indent_decrease" label={t("manuscript:outdent", { title: name })} disabled={s.depth <= 1} onClick={() => onDepth(-1)} />
          <IconButton size="small" icon="format_indent_increase" label={t("manuscript:indent", { title: name })} disabled={s.depth >= MAX_DEPTH} onClick={() => onDepth(1)} />
          <IconButton size="small" icon="flag" label={t("manuscript:goal_set", { title: name })} onClick={onGoal} />
          <IconButton size="small" icon="link_off" label={t("manuscript:remove", { title: name })} onClick={onRemove} />
        </span>
      )}
    </li>
  );
}
