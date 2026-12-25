// The library view: the articles of a folder, and of the folders inside
// it, as a table with the columns a reference manager has (title, authors,
// year, journal, kind of study, PDFs). The person sorts by any column,
// filters by words, kind of study and years, and opens an article's note
// by its title. Rust lists the articles; sorting and filtering happen
// here, on what was listed, like the cards of a drawer spread on a table.
// The words typed are also looked for inside the text of the PDFs, and an
// article found there shows the passage and its page under its title. The
// filter stays exact: what only means the same (found by the model) shows
// only when no article holds the words, as "nothing has these words, but
// these speak of it".
import { useEffect, useMemo, useRef, useState } from "react";
import { Alert, Button, Icon, IconButton, Progress, Select, TextField, Tooltip } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useSensitiveOpen } from "../lib/sensitive";
import { useT, type Locale, type Vars } from "../i18n";
import type { Folder, LibraryRow, NoteSummary, PdfHit, StudyType } from "../lib/types";
import { Snippet } from "./NoteList";

export type LibraryKey = "title" | "authors" | "year" | "journal" | "study" | "folder" | "pdfs";
export interface LibrarySort {
  key: LibraryKey;
  /** 1 for ascending, -1 for descending. */
  dir: 1 | -1;
}
export type StudyFilter = "all" | "none" | StudyType;
export interface LibraryFilter {
  text: string;
  study: StudyFilter;
  /** Years as typed; an empty or unreadable one sets no bound. */
  from: string;
  to: string;
}

const STUDIES: StudyType[] = ["intervention", "observational", "diagnostic", "qualitative", "scoping-review", "systematic-review", "other"];

/** Lower case, without accents, so "Ação" matches "acao". */
export function fold(s: string): string {
  return s.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();
}

/** A year typed in the filter, or null when it is empty or not a number of up to four digits. */
function year(s: string): number | null {
  const t = s.trim();
  if (!/^\d{1,4}$/.test(t)) return null;
  return Number(t);
}

/** The pause after the last key before the PDFs are searched, in ms. */
const PDF_SEARCH_DELAY = 250;

/** The table's least width, in px, without and with the folder column: the
 *  title keeps at least {@link LIBRARY_TITLE_MIN} of it. */
const LIBRARY_MIN_WIDTH = 680;
const LIBRARY_MIN_WIDTH_FOLDERS = 760;
export const LIBRARY_TITLE_MIN = 200;

/**
 * The rows that pass the filter, in the order they came. `inPdfs` holds
 * the notes whose PDFs hold the words typed: those pass the words too,
 * though their reference does not, but still meet the kind and the years.
 */
export function filterRows(rows: LibraryRow[], f: LibraryFilter, inPdfs: ReadonlySet<string> = new Set()): LibraryRow[] {
  const words = fold(f.text).split(/\s+/).filter(Boolean);
  const from = year(f.from);
  const to = year(f.to);
  return rows.filter(({ note, reference: r }) => {
    if (f.study === "none" ? r.study !== null : f.study !== "all" && r.study !== f.study) return false;
    if (from !== null || to !== null) {
      if (r.year === null) return false;
      if (from !== null && r.year < from) return false;
      if (to !== null && r.year > to) return false;
    }
    if (words.length > 0) {
      // An invalid DOI counts as no DOI, as it does on the reference card.
      const hay = fold([r.title, r.authors.join(" "), r.journal, r.doi_invalid ? "" : r.doi].join(" "));
      if (!words.every((w) => hay.includes(w)) && !inPdfs.has(note.id)) return false;
    }
    return true;
  });
}

/**
 * The rows sorted by `sort`. A row without the value goes last whichever
 * way the column is sorted, and rows that tie keep the title's order.
 * `folderLabel` names a row's folder (the notes outside any folder have a
 * name too, so they sort as a group); the PDF count sorts as a number, 0
 * included.
 */
export function sortRows(
  rows: LibraryRow[],
  sort: LibrarySort,
  locale: Locale,
  studyLabel: (s: StudyType) => string,
  folderLabel: (folderId: string | null) => string = () => "",
): LibraryRow[] {
  const text = (a: string, b: string) => a.localeCompare(b, locale, { sensitivity: "base", numeric: true });
  const value = (row: LibraryRow): string | number | null => {
    const r = row.reference;
    switch (sort.key) {
      case "title":
        return r.title || null;
      case "authors":
        return r.authors[0] ?? null;
      case "year":
        return r.year;
      case "journal":
        return r.journal || null;
      case "study":
        return r.study ? studyLabel(r.study) : null;
      case "folder":
        return folderLabel(row.note.folder_id) || null;
      case "pdfs":
        return row.pdfs;
    }
  };
  return rows
    .map((row) => ({ row, v: value(row) }))
    .sort((a, b) => {
      if (a.v === null || b.v === null) {
        if (a.v !== b.v) return a.v === null ? 1 : -1;
      } else {
        const c = typeof a.v === "number" && typeof b.v === "number" ? a.v - b.v : text(String(a.v), String(b.v));
        if (c !== 0) return c * sort.dir;
      }
      return text(a.row.reference.title, b.row.reference.title) || a.row.note.id.localeCompare(b.row.note.id);
    })
    .map((x) => x.row);
}

/** The rows as a closed drawer shows them (phase 20, 8b2b): a sensitive
 * article keeps its row and its PDFs' count, named by its note's title,
 * without its record. For the moment before the closed list is read. */
export function heldRows(rows: LibraryRow[]): LibraryRow[] {
  if (!rows.some((r) => r.note.guarded && !r.held)) return rows;
  return rows.map((r) =>
    r.note.guarded && !r.held
      ? {
          ...r,
          held: true,
          reference: {
            ...r.reference,
            title: r.note.title,
            title_from_file: false,
            authors: [],
            journal: "",
            year: null,
            doi: "",
            doi_invalid: false,
            study: null,
            volume: "",
            issue: "",
            pages: "",
            publisher: "",
          },
        }
      : r,
  );
}

/** "Ana Silva", "Ana Silva e Bruno Costa" or "Ana Silva et al.", with the names as the record writes them. */
export function authorsText(authors: string[], t: (k: string, o?: Vars) => string): string {
  if (authors.length === 0) return "";
  if (authors.length === 1) return authors[0];
  if (authors.length === 2) return t("library:two_authors", { first: authors[0], second: authors[1] });
  return t("library:et_al", { first: authors[0] });
}

/** Where in an article's PDF the words typed were found, under its title. */
function PdfHitLine({ hit, t }: { hit: PdfHit; t: (k: string, o?: Vars) => string }) {
  return (
    <div className="qn-text" data-testid="library-pdf-hit" style={{ marginTop: 4, fontSize: 12, color: "var(--md-sys-color-on-surface-variant)", overflowWrap: "anywhere" }}>
      <span style={{ fontWeight: 600, marginRight: 6 }}>
        {t("library:in_pdf_page", { page: hit.page })}
        {hit.meaning ? ` · ${t("library:by_meaning")}` : ""}
      </span>
      <Snippet text={hit.snippet} />
    </div>
  );
}

export interface LibraryViewProps {
  /** The place's name, for the heading. */
  title: string;
  /** The folder whose articles are shown, with the folders inside it; "" for the notes outside any folder, null for all. */
  folder: string | null;
  folders: Folder[];
  /** Changes whenever the list of notes was read again, so the table is too. */
  version: number;
  /** Opens an article's note; it may sit in a folder inside this one, outside the list beside the table. */
  onOpen: (note: NoteSummary) => void;
  /** Whether "Busca por sentido" is open over the table; it may turn the search inside the PDFs on. */
  semantic: boolean;
  onSemantic: () => void;
  onClose: () => void;
}

/** The library table of `folder` and its sub-folders: sort by any column, filter by
 * words, kind of study and years, find words inside the PDFs, and open an article's note. */
export function LibraryView({ title, folder, folders, version, onOpen, semantic, onSemantic, onClose }: LibraryViewProps) {
  const api = useApi();
  const { t, locale } = useT();
  const [stored, setRows] = useState<LibraryRow[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<LibraryFilter>({ text: "", study: "all", from: "", to: "" });
  const [sort, setSort] = useState<LibrarySort>({ key: "year", dir: -1 });
  // Each read is numbered, so one that ends late never replaces a newer one.
  const reads = useRef(0);
  // What the PDFs hold for the words typed, with the words it answers.
  // `open`: whether the drawer was open when the search was asked for.
  const [pdf, setPdf] = useState<{ query: string; open: boolean; hits: Map<string, PdfHit> } | null>(null);
  const pdfReads = useRef(0);

  // With the drawer of sensitive notes closed, the list is read as a closed
  // drawer shows it (phase 20, 8b2b): a sensitive article keeps its row,
  // by its note's title, but none of its record. Read again when the
  // drawer opens or closes; closed, the record on screen goes at once.
  const drawer = useSensitiveOpen();
  // Masked in the very render the drawer closes, before the closed read lands.
  const rows = useMemo(() => (stored && !drawer ? heldRows(stored) : stored), [stored, drawer]);
  useEffect(() => {
    const read = ++reads.current;
    api.libraryList(folder, !drawer).then(
      (list) => {
        if (read !== reads.current) return;
        setRows(list);
        setError(null);
      },
      (e) => {
        if (read === reads.current) setError(errorText(e));
      },
    );
    // Leaving the screen, or another place or version, voids this read.
    return () => {
      // oxlint-disable-next-line react-hooks/exhaustive-deps -- a counter of reads: bumping it on cleanup is what voids the read
      reads.current++;
    };
  }, [api, folder, version, drawer]);

  // The PDFs are searched once typing stops, not at every key. A failed
  // search (the vault locked meanwhile) leaves the table as the words on
  // the references alone filter it.
  const query = filter.text.trim();
  // With the drawer of sensitive notes closed, the search asks Rust for
  // what a closed drawer shows, and the hits on screen go at once (phase
  // 20, 8b2): in the very render the drawer changes, see `pdfHits`.
  useEffect(() => {
    const read = ++pdfReads.current;
    if (!query) {
      setPdf(null);
      return;
    }
    const timer = setTimeout(() => {
      api.pdfSearch(query, !drawer).then(
        (hits) => {
          if (read === pdfReads.current) setPdf({ query, open: drawer, hits: new Map(hits.map((h) => [h.note_id, h])) });
        },
        () => {
          if (read === pdfReads.current) setPdf(null);
        },
      );
    }, PDF_SEARCH_DELAY);
    return () => {
      clearTimeout(timer);
      // oxlint-disable-next-line react-hooks/exhaustive-deps -- a counter of searches: bumping it on cleanup is what voids the search
      pdfReads.current++;
    };
  }, [api, query, version, drawer]);
  // PDFs are read by the search by meaning: with it off, only those it read
  // before are searched, so the filter does not promise their text. Asked again as a search starts and
  // when that dialog closes (`semantic`); unknown, it promises as before.
  const [pdfsUnread, setPdfsUnread] = useState(false);
  const searching = query !== "";
  useEffect(() => {
    let alive = true;
    api.semanticStatus().then(
      (s) => {
        if (alive) setPdfsUnread(!s.enabled || !s.installed);
      },
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [api, searching, semantic]);
  // Hits for other words than those now typed, or asked for with the
  // drawer as it no longer is, are not shown.
  const pdfHits = pdf && pdf.query === query && pdf.open === drawer ? pdf.hits : null;
  // A row held now (its note marked since the search ran) lets none of its
  // PDF through: the hit from before is dropped as soon as the list holds
  // the row, not when the next search lands.
  const [byWords, byMeaning] = useMemo(() => {
    const held = new Set((rows ?? []).filter((r) => r.held).map((r) => r.note.id));
    const words = new Set<string>();
    const meaning = new Set<string>();
    for (const h of pdfHits?.values() ?? []) if (!held.has(h.note_id)) (h.meaning ? meaning : words).add(h.note_id);
    return [words, meaning];
  }, [pdfHits, rows]);

  // Another place starts with the whole table again, not a filter it
  // would hide behind.
  useEffect(() => {
    setRows(null);
    setError(null);
    setFilter({ text: "", study: "all", from: "", to: "" });
  }, [folder]);

  const studyLabel = (s: StudyType) => t(`reference:study_${s === "other" ? "unlisted" : s}`);
  const folderName = useMemo(() => new Map(folders.map((f) => [f.id, f.name])), [folders]);
  const folderLabel = (id: string | null) => (id ? (folderName.get(id) ?? "") : t("notes:no_folder"));
  const manyFolders = useMemo(() => new Set((rows ?? []).map((r) => r.note.folder_id ?? "")).size > 1, [rows]);
  // Sorted by the folder, then shown a place with one folder only: the
  // column is gone, so the table goes back to the newest first.
  const order: LibrarySort = sort.key === "folder" && !manyFolders ? { key: "year", dir: -1 } : sort;
  const [shown, meaningOnly] = useMemo((): [LibraryRow[], boolean] => {
    if (!rows) return [[], false];
    let passed = filterRows(rows, filter, byWords);
    // No reference and no PDF holds the words: the articles whose PDFs
    // mean the same come instead, still within the kind and the years.
    const meaningOnly = passed.length === 0 && byMeaning.size > 0;
    if (meaningOnly) passed = filterRows(rows, filter, byMeaning);
    // oxlint-disable-next-line react-hooks/exhaustive-deps -- the labels follow `locale` and `folderName`, listed instead
    return [sortRows(passed, order, locale, studyLabel, folderLabel), meaningOnly && passed.length > 0];
    // studyLabel and folderLabel follow the language, as `locale` does.
  // oxlint-disable-next-line react-hooks/exhaustive-deps -- `folderName` stands for `folderLabel`, which is remade at every render
  }, [rows, filter, byWords, byMeaning, order.key, order.dir, locale, folderName]);

  // The other words columns take shares of the table and the numbers a fixed
  // width; the title has what is left. Below its least width the table
  // scrolls sideways instead of squeezing the title into a letter a line.
  const columns: { key: LibraryKey; label: string; width?: number | string; center?: boolean }[] = [
    { key: "title", label: t("library:col_title") },
    { key: "authors", label: t("library:col_authors"), width: manyFolders ? "15%" : "18%" },
    { key: "year", label: t("library:col_year"), width: 64 },
    { key: "journal", label: t("library:col_journal"), width: manyFolders ? "15%" : "18%" },
    { key: "study", label: t("library:col_study"), width: manyFolders ? "14%" : "16%" },
    ...(manyFolders ? [{ key: "folder" as const, label: t("library:col_folder"), width: "13%" }] : []),
    { key: "pdfs", label: t("library:col_pdf"), width: 56, center: true },
  ];
  const tableMinWidth = manyFolders ? LIBRARY_MIN_WIDTH_FOLDERS : LIBRARY_MIN_WIDTH;
  // Numbers start with the largest (newest year, most PDFs); words with A.
  const by = (key: LibraryKey) =>
    setSort(order.key === key ? { key, dir: order.dir === 1 ? -1 : 1 } : { key, dir: key === "year" || key === "pdfs" ? -1 : 1 });
  const cell = { padding: "8px 10px", borderBottom: "1px solid var(--md-sys-color-outline-variant)", verticalAlign: "top" as const, fontSize: 13 };
  const filtered = rows !== null && (filter.text.trim() !== "" || filter.study !== "all" || filter.from.trim() !== "" || filter.to.trim() !== "");

  return (
    <section aria-label={t("library:title", { place: title })} style={{ height: "100%", display: "flex", flexDirection: "column", minWidth: 0 }}>
      <div style={{ display: "flex", alignItems: "center", gap: 8, padding: "16px 16px 8px" }}>
        <Icon name="table_chart" style={{ color: "var(--md-sys-color-primary)" }} />
        <h2 className="qn-text" style={{ margin: 0, fontSize: 16, fontWeight: 700, flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {t("library:title", { place: title })}
        </h2>
        <Tooltip title={t("library:close")}>
          <IconButton size="small" icon="close" label={t("library:close")} onClick={onClose} />
        </Tooltip>
      </div>
      <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 8, padding: "0 16px 8px" }}>
        <TextField
          type="search"
          label={pdfsUnread ? t("library:filter_no_pdfs") : t("library:filter")}
          value={filter.text}
          onValue={(text) => setFilter((f) => ({ ...f, text }))}
          style={{ flex: "1 1 220px", minWidth: 180 }}
        />
        <Select<StudyFilter>
          label={t("library:col_study")}
          value={filter.study}
          onChange={(study) => setFilter((f) => ({ ...f, study }))}
          options={[
            { value: "all", label: t("library:study_all") },
            ...STUDIES.map((s) => ({ value: s, label: studyLabel(s) })),
            { value: "none", label: t("library:study_none") },
          ]}
          style={{ minWidth: 190 }}
        />
        <TextField type="number" label={t("library:year_from")} value={filter.from} onValue={(from) => setFilter((f) => ({ ...f, from }))} style={{ width: 96 }} />
        <TextField type="number" label={t("library:year_to")} value={filter.to} onValue={(to) => setFilter((f) => ({ ...f, to }))} style={{ width: 96 }} />
      </div>
      {error && (
        <Alert severity="error" style={{ margin: "0 16px 8px" }}>
          {error}
        </Alert>
      )}
      {rows === null && !error ? (
        <div style={{ margin: "auto" }}>
          <Progress kind="circular" size={28} aria-label={t("library:loading")} />
        </div>
      ) : rows !== null && rows.length === 0 ? (
        <p className="qn-text" style={{ margin: "auto", padding: 24, textAlign: "center", fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
          {t("library:empty")}
        </p>
      ) : rows !== null ? (
        <>
          <p className="qn-text" role="status" style={{ margin: "0 16px 4px", fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
            {filtered ? t("library:count_filtered", { shown: shown.length, total: rows.length }) : t("library:count", { count: rows.length })}
            {meaningOnly ? ` · ${t("library:meaning_only")}` : ""}
          </p>
          {searching && pdfsUnread && byWords.size === 0 && rows.some((r) => r.pdfs > 0) && (
            <p className="qn-text" data-testid="library-pdfs-unread" style={{ margin: "0 16px 4px", fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
              {t("library:pdfs_not_searched")}{" "}
              <Button onClick={onSemantic}>
                {t("library:open_semantic")}
              </Button>
            </p>
          )}
          <div style={{ flex: 1, overflow: "auto", padding: "0 16px 16px" }}>
            <table style={{ width: "100%", minWidth: tableMinWidth, borderCollapse: "collapse", tableLayout: "fixed" }}>
              <thead>
                <tr>
                  {columns.map((c) => (
                    <th
                      key={c.key}
                      scope="col"
                      aria-sort={order.key === c.key ? (order.dir === 1 ? "ascending" : "descending") : "none"}
                      style={{ ...cell, width: c.width, textAlign: c.center ? "center" : "left", position: "sticky", top: 0, background: "var(--md-sys-color-surface-container-low)", fontWeight: 650, padding: 0 }}
                    >
                      <button
                        type="button"
                        className="qn-text"
                        onClick={() => by(c.key)}
                        style={{
                          all: "unset",
                          cursor: "pointer",
                          display: "flex",
                          alignItems: "center",
                          justifyContent: c.center ? "center" : "flex-start",
                          gap: 4,
                          padding: "8px 10px",
                          width: "100%",
                          boxSizing: "border-box",
                          fontWeight: 650,
                        }}
                      >
                        {c.label}
                        {order.key === c.key && <Icon name={order.dir === 1 ? "arrow_upward" : "arrow_downward"} size={14} />}
                      </button>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {shown.map(({ note, reference: r, pdfs, held }) => (
                  <tr key={note.id} data-testid="library-row">
                    <td style={cell}>
                      {held && (
                        <span role="img" aria-label={t("library:held")} title={t("library:held")}>
                          <Icon name="lock" size={14} style={{ marginRight: 4, verticalAlign: "middle" }} />
                        </span>
                      )}
                      <button
                        type="button"
                        className="qn-text"
                        onClick={() => onOpen(note)}
                        style={{ all: "unset", cursor: "pointer", fontWeight: 600, color: "var(--md-sys-color-primary)", overflowWrap: "anywhere" }}
                      >
                        {r.title || note.title || t("notes:untitled")}
                      </button>
                      {!held && pdfHits?.has(note.id) && (meaningOnly || byWords.has(note.id)) && <PdfHitLine hit={pdfHits.get(note.id) as PdfHit} t={t} />}
                    </td>
                    <td className="qn-text" style={{ ...cell, overflowWrap: "anywhere" }} title={r.authors.join("; ")}>
                      {authorsText(r.authors, t)}
                    </td>
                    <td className="qn-text" style={cell}>
                      {r.year ?? ""}
                    </td>
                    <td className="qn-text" style={{ ...cell, overflowWrap: "anywhere" }}>
                      {r.journal}
                    </td>
                    <td className="qn-text" style={cell}>
                      {r.study ? studyLabel(r.study) : ""}
                    </td>
                    {manyFolders && (
                      <td className="qn-text" style={{ ...cell, overflowWrap: "anywhere" }}>
                        {folderLabel(note.folder_id)}
                      </td>
                    )}
                    <td className="qn-text" style={{ ...cell, textAlign: "center" }}>
                      {pdfs > 0 && (
                        <span role="img" aria-label={t("library:pdfs", { count: pdfs })} title={t("library:pdfs", { count: pdfs })}>
                          <Icon name="picture_as_pdf" size={16} style={{ color: "var(--md-sys-color-primary)" }} />
                          {pdfs > 1 ? <span style={{ fontSize: 11, marginLeft: 2 }}>{pdfs}</span> : null}
                        </span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {shown.length === 0 && (
              <p className="qn-text" style={{ padding: 24, textAlign: "center", fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
                {t("library:no_match")}
              </p>
            )}
          </div>
        </>
      ) : null}
    </section>
  );
}
