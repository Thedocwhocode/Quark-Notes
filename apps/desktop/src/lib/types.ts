import type { AppMessage } from "../i18n";

// Shapes returned by the Rust commands (src-tauri/src/commands.rs).

export interface Folder {
  id: string;
  parent_id: string | null;
  name: string;
  sort: number;
  /** `set:name`, as in `tabler:stethoscope`; null for the plain folder icon. */
  icon: string | null;
  /** A palette name (`red`, `teal`…) or `#rrggbb`; null for the theme's color. */
  color: string | null;
  /** Marked sensitive (phase 20, 8b): every note below it asks for the
   *  password before it opens. */
  sensitive: boolean;
}

export type NoteKind = "doc" | "canvas" | "table" | "mindmap" | "dashboard" | "code" | "matrix" | "screening" | "manuscript";

/** What a column of a table note holds (phase 11). */
export type ColumnType = "text" | "number" | "date" | "select" | "check";

/** One column of a table note; `options` are a select column's choices. */
export interface TableColumn {
  id: string;
  name: string;
  type: ColumnType;
  options: string[];
}

/** A cell's value: text (also a select's choice and a `YYYY-MM-DD` date), a number, or a ticked box. */
export type CellValue = string | number | boolean;

/** One row of a table note: its cells that hold a value, by column id. */
export interface TableRow {
  id: string;
  cells: Record<string, CellValue>;
}

/** A whole table note, columns and rows in their order. */
export interface TableView {
  title: string;
  columns: TableColumn[];
  rows: TableRow[];
}

/** One change to a table note. `after` places a column or row after the one it names
 * (first when absent); a `null` value clears a cell. */
export type TableOp =
  | { op: "setTitle"; title: string }
  | { op: "addColumn"; id: string; name: string; type: ColumnType; after?: string }
  | { op: "setColumn"; id: string; name?: string; type?: ColumnType; options?: string[] }
  | { op: "moveColumn"; id: string; after?: string }
  | { op: "removeColumn"; id: string }
  | { op: "addRow"; id: string; after?: string }
  | { op: "moveRow"; id: string; after?: string }
  | { op: "removeRow"; id: string }
  | { op: "setCell"; row: string; col: string; value: CellValue | null };

/** One variable of an extraction matrix (phase 16): its name and what it
 * asks of each article (may be empty). */
export interface MatrixColumn {
  id: string;
  name: string;
  ask: string;
}

/** One cell of a matrix as shown: the person's entry over what a reading
 * found. An empty `text` written by the person means "not in the article". */
export interface MatrixCell {
  text: string;
  /** The article's page that prints it (the first is 1). */
  page: number | null;
  /** The words of that page it comes from. */
  quote: string;
  by_person: boolean;
  /** A reading also filled it, under the person's entry. */
  has_reading: boolean;
}

/** The article a matrix row is for, as the library names it. */
interface MatrixArticle {
  title: string;
  /** The key a citation uses (`@key`); empty when the record has none. */
  key: string;
  year: number | null;
  doi: string;
  /** The article note is in the trash or not on this device. */
  missing: boolean;
  /** The article's note is sensitive (marked itself or in a marked folder). */
  guarded: boolean;
  /** Held back while the drawer is closed: only the note's title, no record, no cells. */
  held: boolean;
}

/** One row of a matrix: the article note it is for and its filled cells, by variable id. */
export interface MatrixRow {
  id: string;
  note: string;
  article: MatrixArticle;
  cells: Record<string, MatrixCell>;
}

/** A whole extraction matrix, variables and rows in their order. */
export interface MatrixView {
  title: string;
  columns: MatrixColumn[];
  rows: MatrixRow[];
}

/** One change to a matrix. `after` places a variable or row after the one
 * it names (first when absent). A `setCell` with empty text says "not in
 * the article"; a quote needs its page. */
export type MatrixOp =
  | { op: "setTitle"; title: string }
  | { op: "addColumn"; id: string; name: string; ask?: string; after?: string }
  | { op: "setColumn"; id: string; name?: string; ask?: string }
  | { op: "moveColumn"; id: string; after?: string }
  | { op: "removeColumn"; id: string }
  | { op: "addRow"; id: string; note: string; after?: string }
  | { op: "moveRow"; id: string; after?: string }
  | { op: "removeRow"; id: string }
  | { op: "setCell"; row: string; col: string; text: string; page?: number; quote?: string }
  | { op: "resetCell"; row: string; col: string };

/** What filling one article's row with the model came to (phase 16,
 * deliverable 2b): the matrix note as listed, how many empty cells were
 * asked, and the variables (by id) whose answer was kept, whose answer
 * the page did not back up, and that the model could not answer in a
 * form that can be checked. */
export interface MatrixFilled {
  summary: NoteSummary;
  asked: number;
  found: string[];
  dropped: string[];
  absent: string[];
  failed: string[];
}

/** The files a matrix exports to. */
export type MatrixFormat = "csv" | "xlsx";

/** The headings an export writes, in the window's language. */
export interface MatrixLabels {
  article: string;
  key: string;
  year: string;
  doi: string;
  page: string;
  quote: string;
  /** What a cell found not to be in the article says. */
  none: string;
}

/** The two stages of a screening (phase 16, deliverable 3): title and
 * abstract, then full text. */
export type ScreeningStage = "ta" | "ft";

/** What a reviewer decides on a record at one stage. "missing" is for a
 * full text that could not be had (full-text stage only). */
export type ScreeningVerdict = "include" | "exclude" | "maybe" | "missing";

/** One reviewer's decision; `reason` is the id of the reason for an
 * exclusion, empty otherwise. */
interface ScreeningVote {
  verdict: ScreeningVerdict;
  reason: string;
}

/** One reviewer's decision shown next to the others' when they disagree. */
interface ScreeningReviewerVote extends ScreeningVote {
  reviewer: string;
}

/** Where a record stands at one stage, all reviewers taken together. */
export type ScreeningOutcome = "pending" | "include" | "exclude" | "maybe" | "missing" | "conflict";

/** One stage of one record: this reviewer's decision, what all the
 * decisions come to (or the settlement of a disagreement, `resolved`), the
 * agreed reason of an exclusion and how many decided. In a blind stage not
 * yet finished by every reviewer, `hidden` withholds the outcome (shown
 * as pending). `votes` puts every decision side by side when they
 * disagree and the stage shows. */
export interface ScreeningStageState {
  mine: ScreeningVote | null;
  outcome: ScreeningOutcome;
  reason: string;
  voters: number;
  resolved: boolean;
  hidden: boolean;
  votes: ScreeningReviewerVote[];
}

/** One record to screen: the library article it is for, the searches that
 * found it (by id), whether the person marked it a duplicate, and its two
 * stages (the full text only once the title and abstract let it through). */
export interface ScreeningRecord {
  id: string;
  note: string;
  article: MatrixArticle;
  sources: string[];
  /** Out of the screening: marked by the person, or a second record of a
   * work (`same_as`). */
  duplicate: boolean;
  /** The record this one repeats, when two devices brought the same work
   * in at once: it counts as a duplicate and is not screened. */
  same_as: string | null;
  ta: ScreeningStageState;
  ft: ScreeningStageState | null;
}

/** One search brought in from a file: its name, the day it was run
 * (`YYYY-MM-DD`, or empty), the file's format and how many records it held. */
export interface ScreeningSource {
  id: string;
  name: string;
  date: string;
  format: string;
  found: number;
}

/** One reason for excluding. */
export interface ScreeningReason {
  id: string;
  label: string;
}

/** One full-text exclusion reason and how many it excluded; an empty id
 * holds the exclusions whose reason was removed or not given. */
interface PrismaReason {
  id: string;
  label: string;
  count: number;
}

/** The counts of the PRISMA 2020 flow diagram, worked out by the vault so
 * that they always close. */
export interface Prisma {
  sources: { name: string; found: number }[];
  identified: number;
  duplicates: number;
  screened: number;
  ta_excluded: number;
  ta_pending: number;
  sought: number;
  not_retrieved: number;
  assessed: number;
  ft_excluded: PrismaReason[];
  ft_excluded_total: number;
  ft_pending: number;
  included: number;
}

/** One reviewer's progress at one stage. */
interface ScreeningReviewerStage {
  decided: number;
  finished: boolean;
}

/** One reviewer of a screening and the name they go by (empty: none). */
export interface ScreeningReviewer {
  id: string;
  name: string;
  ta: ScreeningReviewerStage;
  ft: ScreeningReviewerStage;
}

/** One stage as a whole: how many records it screens, and whether its
 * outcomes show (always, unless blind and not finished by every reviewer). */
interface ScreeningRound {
  records: number;
  revealed: boolean;
}

/** How far two reviewers agree at one stage: Cohen's kappa over the
 * records both decided (null when it cannot be worked out). */
interface ScreeningAgreement {
  stage: ScreeningStage;
  a: string;
  b: string;
  records: number;
  agreed: number;
  kappa: number | null;
}

/** A whole screening; `me` is this vault's reviewer id. */
export interface ScreeningView {
  title: string;
  me: string;
  blind: boolean;
  sources: ScreeningSource[];
  reasons: ScreeningReason[];
  records: ScreeningRecord[];
  reviewers: ScreeningReviewer[];
  ta: ScreeningRound;
  ft: ScreeningRound;
  agreement: ScreeningAgreement[];
  prisma: Prisma;
}

/** One change to a screening a window may make. Searches and records come
 * only from an import, so no window can change what the diagram counts. A
 * `decide` without `verdict` takes the decision back, as a `resolve`
 * without one takes a settlement back. Decisions, names, finished stages
 * and settlements are always this vault's reviewer's. */
export type ScreeningOp =
  | { op: "setTitle"; title: string }
  | { op: "addReason"; id: string; label: string; after?: string }
  | { op: "setReason"; id: string; label: string }
  | { op: "moveReason"; id: string; after?: string }
  | { op: "removeReason"; id: string }
  | { op: "decide"; stage: ScreeningStage; record: string; verdict?: ScreeningVerdict; reason?: string }
  | { op: "markDuplicate"; record: string; duplicate: boolean }
  | { op: "setSource"; id: string; name: string; date?: string }
  | { op: "removeSource"; id: string }
  | { op: "setBlind"; blind: boolean }
  | { op: "setName"; name: string }
  | { op: "finish"; stage: ScreeningStage; done: boolean }
  | { op: "resolve"; stage: ScreeningStage; record: string; verdict?: ScreeningVerdict; reason?: string };

/** What importing a search's file did. */
export interface ScreeningImport {
  format: string;
  found: number;
  added: number;
  duplicates: number;
  new_articles: number;
}

/** The words of the PRISMA diagram, in the window's language. */
export interface PrismaLabels {
  identification: string;
  screening: string;
  includedPhase: string;
  identified: string;
  databases: string;
  removed: string;
  duplicates: string;
  screened: string;
  excluded: string;
  sought: string;
  notRetrieved: string;
  assessed: string;
  reportsExcluded: string;
  noReason: string;
  included: string;
  pending: string;
}

/** The headings and words of the screening's CSV, in the window's language. */
export interface ScreeningLabels {
  article: string;
  key: string;
  year: string;
  doi: string;
  sources: string;
  duplicate: string;
  titleAbstract: string;
  fullText: string;
  reason: string;
  include: string;
  exclude: string;
  maybe: string;
  missing: string;
  conflict: string;
  pending: string;
  yes: string;
}

/** How a manuscript section's note stands (phase 17): readable, in the
 * trash, gone from this device, or not a text note. Only a ready section
 * goes into the export. */
/** "held": a sensitive note read while the drawer is closed (phase 20,
 * 8b2b), named by its title alone. */
type SectionState = "ready" | "trashed" | "missing" | "notText" | "held";

/** One section of a manuscript: the text note it is, its level (1 is a
 * chapter, up to 3), its word goal (0: none) and, read from the note, its
 * title and words. */
export interface ManuscriptSection {
  id: string;
  note: string;
  depth: number;
  goal: number;
  title: string;
  words: number;
  state: SectionState;
  /** The part it plays in the thesis PDF (phase 17, deliverable 2). */
  part: ThesisPart;
  /** Its note is sensitive (phase 20, 8b2b): held the moment the drawer
   * closes, before the vault answers for the closed drawer. */
  guarded: boolean;
}

/** The part a section plays in the thesis PDF, in the order the parts are
 * laid out: before the summary, the text, then after the references. */
export const THESIS_PARTS = [
  "errata",
  "dedicatoria",
  "agradecimentos",
  "epigrafe",
  "resumo",
  "abstract",
  "siglas",
  "simbolos",
  "texto",
  "glossario",
  "apendice",
  "anexo",
] as const;
export type ThesisPart = (typeof THESIS_PARTS)[number];

/** The kinds of academic work, which set the default nature line. */
export const THESIS_KINDS = ["tese", "dissertacao", "tcc"] as const;
export type ThesisKind = (typeof THESIS_KINDS)[number];

/** The thesis details the cover, title page and approval page are made
 * from. Empty text or an empty list means "not given"; the title is the
 * manuscript's own. */
export interface ThesisDetails {
  /** Empty reads as "tese". */
  kind: ThesisKind | "";
  subtitle: string;
  author: string;
  institution: string;
  unit: string;
  city: string;
  year: string;
  nature: string;
  advisor: string;
  coadvisor: string;
  examiners: string[];
  approvalDate: string;
  keywords: string[];
  keywordsEn: string[];
  /** The Arial family instead of Times. */
  sans: boolean;
  /** The catalogue card the library made, line by line. */
  ficha: string;
}

/** Where a thesis PDF or Word document went, and what it left out. */
export interface ThesisSaved {
  path: string;
  skipped: number;
  /** Sensitive sections left out, and keys only a sensitive note's work
   * has (phase 20, 8b2b): the person has not said yes to them. */
  leftOut: number;
  leftOutKeys: string[];
  imagesLeftOut: number;
  unknownKeys: string[];
  sharedKeys: string[];
  formatError: string | null;
  fontFound: boolean;
  /** Titles of the sections the engine read with an error. */
  sectionErrors: string[];
  /** Equations written as LaTeX text (the Word document only). */
  equationsAsText: number;
}

/** One version of a manuscript (phase 17, deliverable 1b): a dated copy
 * of the whole text as it was put together then, its name, and its words.
 * Its text stays in the vault until it is compared or exported. */
export interface ManuscriptVersion {
  id: string;
  name: string;
  /** When it was taken, in milliseconds since 1970 (UTC). */
  at: number;
  words: number;
}

/** A whole manuscript: name, word goal (0: none), the words of every
 * readable section, the sections in order and the versions, newest first. */
export interface ManuscriptView {
  title: string;
  goal: number;
  words: number;
  sections: ManuscriptSection[];
  versions: ManuscriptVersion[];
  thesis: ThesisDetails;
}

/** One change to a manuscript. `after` places a section after another;
 * without it, the section goes first. */
export type ManuscriptOp =
  | { op: "setTitle"; title: string }
  | { op: "setGoal"; words: number }
  | { op: "addSection"; id: string; note: string; after?: string; depth?: number }
  | { op: "moveSection"; id: string; after?: string }
  | { op: "setDepth"; id: string; depth: number }
  | { op: "setSectionGoal"; id: string; words: number }
  | { op: "removeSection"; id: string }
  | { op: "renameVersion"; id: string; name: string }
  | { op: "removeVersion"; id: string }
  /** `before` is what the dialog opened with: only the fields that differ
   * from it are written, so another device's change to the others stays. */
  | { op: "setThesis"; details: ThesisDetails; before?: ThesisDetails }
  | { op: "setPart"; id: string; part: ThesisPart };

/** A version kept: the manuscript's new summary, and how many sections the
 * version left out because their note could not be read. */
export interface VersionSaved {
  summary: NoteSummary;
  skipped: number;
}

/** What became of a piece of text between two versions. */
type TextChange = "same" | "added" | "removed";

/** A stretch of words inside a paragraph rewritten. */
interface ComparePiece {
  change: TextChange;
  text: string;
}

/** One paragraph of a comparison: kept, added, removed, or rewritten (its
 * words lined up as pieces). */
export type CompareParagraph =
  | { kind: "same"; text: string }
  | { kind: "added"; text: string }
  | { kind: "removed"; text: string }
  | { kind: "changed"; pieces: ComparePiece[] };

/** Two texts of a manuscript compared, with the words that came in and
 * went out. */
export interface Comparison {
  paragraphs: CompareParagraph[];
  addedWords: number;
  removedWords: number;
}

/** Where an exported manuscript went, and how many sections were left
 * out because their note could not be read. */
export interface ManuscriptSaved {
  path: string;
  skipped: number;
  /** Sensitive sections left out (phase 20, 8b2b). */
  leftOut: number;
}

/** One node of a mind map; `parent` is null only for the central idea. */
export interface MindNode {
  id: string;
  parent: string | null;
  text: string;
  /** Whether its branches are folded away. */
  fold: boolean;
}

/** A mind map: the central idea first, then every node after its parent
 * and its older siblings (depth first). */
export interface MindmapView {
  nodes: MindNode[];
}

/** One change to a mind map; `after` places a node after that sibling
 * (first among its siblings when absent). */
export type MindmapOp =
  | { op: "setText"; id: string; text: string }
  | { op: "addNode"; id: string; parent: string; after?: string; text?: string }
  | { op: "moveNode"; id: string; parent: string; after?: string }
  | { op: "removeNode"; id: string }
  // Only while it has no name and no branches: the vault checks it again.
  | { op: "removeBlank"; id: string }
  | { op: "setFold"; id: string; fold: boolean };

/** What a dashboard block shows (crates/qn-core/src/dashboard.rs). */
export type BlockKind = "note" | "list" | "tasks" | "counter";

/** The numbers a counter block can show. */
export type CountKind = "notes" | "openTasks" | "dueWeek" | "doneWeek";

/** What a block reads, by kind: which note, which folder and how many
 * notes, nothing, which number. `null` means none chosen (a note) or the
 * whole vault (a folder). */
export type BlockSource =
  | { note: string | null }
  | { folder: string | null; limit: number }
  | Record<string, never>
  | { count: CountKind };

/** One block of a dashboard: its size on the 12-column grid, its label
 * (empty for the kind's own) and what it reads. */
export interface DashBlock {
  id: string;
  kind: BlockKind;
  w: number;
  h: number;
  title: string;
  source: BlockSource;
}

/** A dashboard: its name and its blocks in reading order. */
export interface DashboardView {
  title: string;
  blocks: DashBlock[];
}

/** One change to a dashboard; `after` places a block after that one
 * (first when absent). */
export type DashboardOp =
  | { op: "setTitle"; title: string }
  | { op: "addBlock"; id: string; kind: BlockKind; after?: string; w?: number; h?: number; source?: BlockSource }
  | { op: "moveBlock"; id: string; after?: string }
  | { op: "resize"; id: string; w: number; h: number }
  | { op: "setBlockTitle"; id: string; title: string }
  | { op: "setSource"; id: string; source: BlockSource }
  | { op: "removeBlock"; id: string };

/** A code note: its name, its language ("" for plain text) and the code
 * itself, with the version the code was read at (phase 11). */
export interface CodeView {
  title: string;
  lang: string;
  body: string;
  version: string;
}

/** One change to a code note's name or language; the code itself is saved
 * as a text note's is. */
export type CodeOp = { op: "setTitle"; title: string } | { op: "setLang"; lang: string };

/** Where a comment thread's words stand in the text the editor shows:
 * there, deleted (`from` is where they stood), not shown yet (they came
 * from another device), or unknown (the history was forgotten). */
type CommentPlace = "here" | "gone" | "later" | "lost";

/** One comment on a text note (phase 17). `by` is its author's pseudonymous id;
 * `name` the name they go by in this note, "" when they gave none. */
export interface NoteComment {
  id: string;
  by: string;
  name: string;
  text: string;
  at: number;
  /** Written by this vault: it may edit and remove it. */
  mine: boolean;
}

/** A thread pinned to `from..to` (UTF-16 offsets into the text at the
 * view's `version`), its own comment first, then the replies. */
export interface CommentThread {
  id: string;
  from: number;
  to: number;
  place: CommentPlace;
  /** The words as they read when the thread was opened. */
  quote: string;
  done: boolean;
  comments: NoteComment[];
}

/** Where a suggested change stands. */
type SuggestionState = "open" | "accepted" | "rejected";

/** A suggested change (phase 17): `text` proposed in place of the words at
 * `from..to` (UTF-16 offsets into the text at the view's `version`); ""
 * proposes deleting them. */
export interface NoteSuggestion {
  id: string;
  from: number;
  to: number;
  place: CommentPlace;
  /** The words as they read when it was suggested. */
  quote: string;
  text: string;
  by: string;
  name: string;
  at: number;
  /** Suggested by this vault: it may take it back while it is open. */
  mine: boolean;
  state: SuggestionState;
  /** Who decided on it ("" while open) and the name they go by. */
  decided_by: string;
  decided_name: string;
  /** This vault decided on it. */
  decided_mine: boolean;
}

/** A text note's comments, threads in reading order, and its suggested
 * changes in the same order. */
export interface CommentsView {
  my_name: string;
  threads: CommentThread[];
  suggestions: NoteSuggestion[];
  /** The text version the places are for; after a change made on the
   * newest text, the version that change made (the same text). */
  version: string;
  /** A change was stored but the comments were not read back after it:
   * the lists are empty and are to be read again, not shown. */
  unread: boolean;
  /** The change accepted a suggestion, so the text changed: the editor
   * reads the note again (the places are still in the text it shows). */
  text_changed: boolean;
}

/** One change to a note's comments; who writes is always this vault. */
export type CommentOp =
  /** `seen`: the words the editor shows at `from..to`, so the note can
   * tell a real character from one its history forgot. */
  | { op: "comment"; id: string; from: number; to: number; text: string; seen?: string }
  | { op: "reply"; id: string; parent: string; text: string }
  | { op: "edit"; id: string; text: string }
  | { op: "resolve"; id: string; done: boolean }
  | { op: "remove"; id: string }
  | { op: "setName"; name: string }
  /** Proposes `text` in place of the words at `from..to` (as `comment`). */
  | { op: "suggest"; id: string; from: number; to: number; text: string; seen?: string }
  /** Accepts a suggestion: the text takes its words. One per change. */
  | { op: "accept"; id: string }
  | { op: "reject"; id: string }
  /** Takes a suggestion out of the list (its author while it is open). */
  | { op: "dismiss"; id: string };

/** One page of an exported site, as the engine rendered it (phase 19,
 * deliverable 2): `file` is `<name>.html`, of `a`-`z`, `0`-`9` and `-`. */
export interface SitePage {
  file: string;
  title: string;
  html: string;
  css: string;
}

/** An exported site's pages, and the chosen sensitive notes left out of
 * it (phase 20, 8b2b): their ids, in the order asked. */
export interface SitePages {
  pages: SitePage[];
  leftOut: string[];
}

/** One finished file of an exported site, for Rust to write. */
export interface SiteFile {
  name: string;
  text: string;
}

export interface NoteSummary {
  id: string;
  folder_id: string | null;
  kind: NoteKind;
  title: string;
  excerpt: string;
  pinned: boolean;
  created_at: number;
  updated_at: number;
  trashed: boolean;
  /** Marked sensitive by itself (phase 20, 8b). */
  sensitive: boolean;
  /** Sensitive by its own mark or a marked folder above it: it opens only
   *  with the password, and its excerpt comes blank. */
  guarded: boolean;
}

/** A passage of a note around one link or mention: `mark` is the link's
 * title (or the words as written), with the plain text on each side. */
interface Snippet {
  before: string;
  mark: string;
  after: string;
  /** Where it starts in the note's text (bytes): sent back to turn a
   * mention into a link, so a note changed since is refused. */
  at: number;
}

/** A note that links to (or names) another, with up to three passages. */
export interface Referrer {
  note: NoteSummary;
  snippets: Snippet[];
  /** The boards where an arrow from this note's card to the open note's
   * card links the two (phase 18, deliverable 4b); none for a mention. */
  boards: BoardLink[];
  /** Its links or mentions in its text, in all (the arrows are listed
   * apart, in `boards`). */
  count: number;
}

/** A board on which an arrow links two notes: its id and its title. */
interface BoardLink {
  id: string;
  title: string;
}

/** The notes that refer to a note (200 at most listed) and how many in all. */
export interface Referrers {
  notes: Referrer[];
  total: number;
}

/** A note suggested as a link (phase 18, deliverable 5): the note and the
 * start of its passage that reads most like the open note. */
interface RelatedNote {
  note: NoteSummary;
  excerpt: string;
}

/** The notes that read like a note and are not linked with it yet, best
 * first (five at most). `indexed` is false while semantic search has not
 * reached the note, so the list cannot be worked out yet. */
export interface Related {
  notes: RelatedNote[];
  indexed: boolean;
}

/** One dot of the note graph (phase 18): a note, how many notes of this
 * graph it is linked to (the size of its dot) and where it is drawn. */
export interface GraphNode {
  id: string;
  title: string;
  folder_id: string | null;
  kind: NoteKind;
  links: number;
  x: number;
  y: number;
}

/** A note graph laid out by the vault: its notes, its lines as pairs of
 * indexes into `nodes`, how many notes matched before the cap and, for the
 * graph of a note, that note's index. */
export interface Graph {
  nodes: GraphNode[];
  edges: [number, number][];
  total: number;
  center: number | null;
}

export type ReferenceFormat = "bibtex" | "ris" | "csl-json";

/** A PDF kept in the vault, attached to a note. */
export interface AttachmentInfo {
  id: string;
  note_id: string;
  /** The file's name as it was added. */
  name: string;
  /** Its size in bytes. */
  size: number;
  /** What it is: "application/pdf" or, for an image, "image/png". */
  mime: string;
  doi: string | null;
  created_at: number;
}

/** One box of a mark in a PDF, as fractions of the page's width and height
 *  from its top left corner (phase 16, deliverable 1). */
export interface HighlightRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A passage marked in a PDF; the mark is kept in the vault, not in the file. */
export interface Highlight {
  id: string;
  attachment: string;
  /** The page, counted from 1. */
  page: number;
  rects: HighlightRect[];
  text: string;
  /** The note the mark made. */
  note: string | null;
  created_at: number;
}

/** One spaced review card: a PDF mark, with when it is due and the wait
 *  each answer would set now (phase 16, deliverable 4a). */
export interface ReviewCard {
  /** The mark's id, which is the card's id too. */
  id: string;
  attachment: string;
  /** The note the file is attached to, which holds the mark. */
  owner: string;
  /** The file's name. */
  file: string;
  page: number;
  text: string;
  /** How many answers it has. */
  reviews: number;
  /** When it is due, in milliseconds since 1970. */
  due: number;
  /** The wait in days each answer would set now: again, hard, good, easy.
   *  Empty when the schedule could not be worked out. */
  waits: number[];
}

/** The review tab's queue: the cards due now and what comes next. */
export interface ReviewQueue {
  /** The cards due now, the longest due first (at most 500). */
  due: ReviewCard[];
  /** How many cards are due now. */
  due_count: number;
  /** How many cards there are, due or not. */
  cards: number;
  /** When the next card that is not due yet will be. */
  next: number | null;
}

/** Where the review schedule's weights stand (phase 16, deliverable 4b):
 *  FSRS's defaults, or fitted to the person's own answers. */
export interface ReviewWeights {
  /** When the weights in use were fitted; null with FSRS's defaults. */
  fitted_at: number | null;
  /** How many answers the weights in use learned from (0 with defaults). */
  fitted_answers: number;
  /** How many answers could teach a fit now. */
  usable: number;
  /** How many it takes. */
  needed: number;
}

/** The answer to a review card: 1 again, 2 hard, 3 good, 4 easy. */
export type ReviewGrade = 1 | 2 | 3 | 4;

/** What marking a passage made: the mark and the note with the passage. */
export interface HighlightMade {
  highlight: Highlight;
  note: NoteSummary;
}

/** The file and page a note made from a mark came from. */
export interface PdfSource {
  attachment: string;
  page: number;
  highlight: string | null;
  /** The file's name, or null while it is not on this device. */
  name: string | null;
  /** The note the file is attached to, where its marks live (null with `name`). */
  owner: string | null;
}

/** The antivirus found on this computer (phase 14 deliverable 6). */
export interface AntivirusInfo {
  /** "ClamAV" or "Microsoft Defender". */
  name: string;
  /** Whether checking a file may send it off the computer (Defender's sample submission). */
  may_send: boolean;
}

/**
 * What became of a request to save a copy: saved, or held back because the
 * antivirus check did not come out clean (the window then offers to save anyway).
 */
export type SaveOutcome =
  | { kind: "saved"; path: string }
  | { kind: "flagged"; scanner: string; signature: string | null }
  | { kind: "doubtful"; scanner: string }
  | { kind: "unchecked"; reason: "none" | "would_send" | "too_big" | "failed" };

/** A PDF another device attached to a note, still on its way here. */
export interface IncomingAttachment {
  id: string;
  note_id: string;
  name: string;
  /** Its size in bytes. */
  size: number;
  /** Pieces kept here so far, of `pieces`. */
  received: number;
  pieces: number;
  /** The sending device stopped before it finished: it comes only if that
   * device sends it again. */
  interrupted: boolean;
  created_at: number;
}

/** What adding a PDF did. */
export type PdfAdded =
  | {
      outcome: "kept";
      /** The note the PDF is attached to. */
      note: NoteSummary;
      attachment: AttachmentInfo;
      /** Whether that note was made for this PDF. */
      new_note: boolean;
      /** Where the DOI was read, when one was. */
      doi_from: "metadata" | null;
      /** The one DOI the first pages print, when the metadata gave none:
       * shown for the person to check, never kept, since it may be an
       * article those pages cite. */
      printed_doi: string | null;
    }
  | {
      outcome: "already_kept";
      /** The note that already has this article. */
      note: NoteSummary;
      attachment: AttachmentInfo;
      /** True for the very same file; false for the same DOI in another file. */
      same_file: boolean;
    };

/** What an import of references did. */
export interface ImportReport {
  /** The format the file was read as. */
  format: ReferenceFormat;
  /** One new note per reference, in the file's order. */
  added: NoteSummary[];
  /** References the vault or the file already had. */
  duplicates: number;
  /** BibTeX entries left out because they could not be read: the line each starts on and its key, if any. */
  broken: { line: number; key: string }[];
}

/** One collection of the Zotero on this computer, as the picker lists it. */
export interface ZoteroCollection {
  key: string;
  name: string;
  /** The collection it sits in, if any. */
  parent: string | null;
  /** How many items Zotero says it holds (not counting inner collections). */
  items: number;
}

/** The Zotero picker's content for a folder. */
export interface ZoteroLibrary {
  collections: ZoteroCollection[];
  /** Keys of the collections imported into the folder last time, on this device. */
  picked: string[];
}

/** What an import from Zotero did. */
export interface ZoteroReport {
  /** One new note per item the vault did not have. */
  added: NoteSummary[];
  /** Ids of the notes brought from Zotero before that Zotero has changed since, brought up to date. */
  updated: string[];
  /** Notes brought from Zotero before that Zotero has not changed. */
  unchanged: number;
  /** Items the vault had from another source, or whose note is in the trash. */
  duplicates: number;
  /** Notes Zotero changed that this device may only read. */
  read_only: number;
}

/** One reference of the library, as "Conferir referências" names it. */
export interface CiteRef {
  /** The note that holds the record. */
  note: string;
  /** The key a `.cite` uses for it. */
  key: string;
  title: string;
  /** A sensitive note read with the drawer closed: the note's title, no key, nothing of the record. */
  held: boolean;
}

/** A field the ABNT asks for, as the checker names it. */
export type CiteField =
  | "title"
  | "container"
  | "issued"
  | "volume_or_issue"
  | "pages"
  | "place"
  | "publisher"
  | "genre"
  | "address"
  | "accessed";

/** What "Conferir referências" found in a note's text (phase 15, deliverable 2). */
export interface CitationCheck {
  /** `.cite` keys in the text, repeats included. */
  uses: number;
  /** Different keys. */
  keys: number;
  /** Keys no reference of the vault has; `suggestion` is the one key that
   * differs only in case or accents. Lines are capped, `uses` is not. */
  unknown: { key: string; lines: number[]; uses: number; suggestion: string | null }[];
  /** Keys two or more references share. */
  shared: { key: string; lines: number[]; uses: number; notes: CiteRef[] }[];
  /** Cited references missing ABNT fields, or with no DOI in their DOI field. */
  incomplete: (CiteRef & { missing: CiteField[]; bad_doi: boolean })[];
  /** References of the chosen folder the text never cites. */
  uncited: CiteRef[];
  /** The ABNT reference list of the cited keys that name one reference. */
  formatted: FormattedRef[];
  /** Why that list could not be written; the rest of the check stands. */
  format_error: string | null;
  /** Cited references the retraction database has notices about. */
  /** `shared`: one of several notes with the cited key, so only possibly
   * the work the text cites. */
  retracted: (CiteRef & { notices: RetractionNotice[]; shared: boolean })[];
  /** The day the retraction database was downloaded; null without one. */
  retraction_base: string | null;
  /** The database revision the check used (see RetractionStatus.revision). */
  retraction_revision: number | null;
  /** Cited references held back because their note is sensitive and the drawer is closed. */
  held: number;
}

/** What a Retraction Watch notice says about an article. */
export type RetractionNature = "retraction" | "expression_of_concern" | "reinstatement";

/** One notice of the Retraction Watch database, as published (phase 15,
 * deliverable 5). Reasons are in the database's own words (English). */
export interface RetractionNotice {
  doi?: string;
  pmid?: string;
  nature: RetractionNature;
  /** "2023-03-04", when the database's date could be read. */
  date?: string;
  reasons: string[];
  /** The notice's own DOI. */
  notice_doi?: string;
  record: number;
}

/** The retraction database on this computer and its download. */
export interface RetractionStatus {
  /** The saved database: the day it was downloaded and how many notices. */
  base: { fetched: string; notices: number } | null;
  /** Changes whenever the database in use changes, even on the same day. */
  revision: number;
  downloading: { done: number; total: number | null } | null;
  /** Why the last download, or reading the saved copy, failed. */
  error: AppMessage | null;
}

/** A stretch of a formatted reference with one look. Absent flags are off. */
export interface FormattedRun {
  text: string;
  bold?: boolean;
  italic?: boolean;
  small_caps?: boolean;
  underline?: boolean;
  sup?: boolean;
  sub?: boolean;
  /** An http(s) address; shown as text, never opened from the dialog. */
  link?: string;
}

/** One entry of the reference list: plain text and escaped HTML for the
 * clipboard, runs for the screen. */
export interface FormattedRef {
  note: string;
  key: string;
  text: string;
  html: string;
  runs: FormattedRun[];
}

export interface NoteContent {
  note: NoteSummary;
  body: string;
  /** The version of `body`; edits made on it are sent with it. */
  version: string;
}

/** Why the playground built no envelope: nothing of the note would go now. */
type PlaygroundHeld = "read_only" | "awaiting_pass";

/** The sealed blob the sync server would store, cut into the parts a reader can name. */
export interface PlaygroundSealed {
  /** The note key's version, sent in clear. */
  key_version: number;
  /** A random id for the piece (hex), sent in clear. */
  update_id: string;
  /** The random nonce (hex). */
  nonce: string;
  /** The first bytes of the ciphertext (hex). */
  cipher_head: string;
  /** The whole ciphertext's length in bytes, padding included. */
  cipher_len: number;
  /** The authentication tag (hex). */
  tag: string;
  /** The note's bytes before sealing. */
  plain_len: number;
  /** The same with the signature added: what is sealed. */
  signed_len: number;
  /** The whole blob the server stores. */
  blob_len: number;
  /** The whole message on the wire. */
  frame_len: number;
}

/** The checks run on the real blob. */
export interface PlaygroundChecks {
  opens_with_key: boolean;
  other_key_refused: boolean;
  words_looked_for: number;
  /** The note's words found in clear in the blob: expected none. */
  words_found: string[];
}

/** A note beside what the sync server would receive for it. Nothing is sent. */
export interface Playground {
  note_id: string;
  title: string;
  body: string;
  /** The server's name for the note's document (hex). */
  doc: string;
  /** The account it lives under (hex), a pseudonym. */
  account: string;
  held: PlaygroundHeld | null;
  sealed: PlaygroundSealed | null;
  checks: PlaygroundChecks | null;
  sync_on: boolean;
  cloud_on: boolean;
}

/** An edit's answer: the summary and the version of what the editor shows. */
export interface Edited {
  note: NoteSummary;
  version: string;
}

export interface SearchHit {
  note: NoteSummary;
  snippet: string;
  /** Found by meaning only: none of the typed words is in the note (nor in its PDFs). */
  meaning: boolean;
  /** The page of the note's PDF the snippet comes from; null when it comes from the note itself. */
  page?: number | null;
  /** The note's image (attachment id) that matched by meaning; the snippet is then its name. */
  image?: string | null;
  /** The match is a figure on `page` of the note's PDF, read as a picture; the snippet is the PDF's name. */
  figure?: boolean;
}

/** The best passage of a note's PDFs for the library's search. */
export interface PdfHit {
  note_id: string;
  attachment_id: string;
  /** The page the passage is printed on; the first page is 1. */
  page: number;
  /** The typed words between [ and ], or the passage's start when it matched by meaning. */
  snippet: string;
  /** Found by meaning only: none of the typed words is in the passage. */
  meaning: boolean;
}

/** The models search by meaning can use (phase 20, deliverable 2b). */
export type SemanticModel = "gemma" | "e5";

/** One model as the "Busca por sentido" dialog lists it. */
interface SemanticModelChoice {
  model: SemanticModel;
  installed: boolean;
  /** EmbeddingGemma 2 needs the bundled llama-server; e5 runs anywhere. */
  runs_here: boolean;
  download_bytes: number;
}

/** The "Busca por sentido" settings, as Rust reports them. */
export interface SemanticStatus {
  /** The model chosen; `installed` and `download_bytes` are its. */
  model: SemanticModel;
  models: SemanticModelChoice[];
  installed: boolean;
  enabled: boolean;
  ready: boolean;
  loading: boolean;
  /** [bytes done, bytes total] while downloading. */
  downloading: [number, number] | null;
  indexed: number;
  total: number;
  /** PDFs whose text is indexed, and PDFs to index. */
  pdf_indexed?: number;
  pdf_total?: number;
  download_bytes: number;
  /** The notes' images in the search by meaning (EmbeddingGemma 2 only). */
  images?: SemanticImages;
  error: AppMessage | null;
}

/** The image reader of EmbeddingGemma 2, as "Busca por sentido" shows it. */
export interface SemanticImages {
  /** EmbeddingGemma 2 runs on this computer, so its image reader can too. */
  available: boolean;
  installed: boolean;
  enabled: boolean;
  /** The model loaded reads images now. */
  ready: boolean;
  download_bytes: number;
  /** [bytes done, bytes total] while the image reader downloads. */
  downloading: [number, number] | null;
  indexed: number;
  total: number;
  /** Images the model failed on, set aside until the next start: counted in total, not read now. */
  set_aside: number;
  /** PDFs whose pages with figures were read as pictures, out of the notes' PDFs. */
  pdf_indexed: number;
  pdf_total: number;
  /** PDFs the model failed on, set aside until the next start. */
  pdf_set_aside: number;
}

export interface VoiceModel {
  id: string;
  label: string;
  note: string;
  bytes: number;
  installed: boolean;
}

export type VoiceLanguage = "pt" | "en" | "es" | "zh" | "auto";

export interface VoiceStatus {
  models: VoiceModel[];
  /** The model in use, when one is chosen. */
  chosen: string | null;
  language: VoiceLanguage;
  /** A model is loaded and answering. */
  ready: boolean;
  loading: boolean;
  /** [model, bytes done, bytes total] while downloading. */
  downloading: [string, number, number] | null;
  recording: boolean;
  /** This build can use a microphone. */
  microphone: boolean;
  error: AppMessage | null;
  /** The dictation shortcut (phase 20, deliverable 4). */
  shortcut: VoiceShortcut;
  /** The voice separator of meetings (phase 20, deliverable 6b). */
  voices: VoicesModel;
}

/** The model that tells apart the voices of a meeting's computer sound. */
interface VoicesModel {
  bytes: number;
  installed: boolean;
}

/** The id `downloading` carries while the voice separator downloads. */
export const VOICES_ID = "vozes";

/** The system-wide dictation shortcut, as "Voz" shows it. */
export interface VoiceShortcut {
  /** On only when the person turned it on. */
  on: boolean;
  /** The keys as saved, such as "CommandOrControl+Shift+Space". */
  keys: string;
  /** A dictation the shortcut started is listening now. */
  listening: boolean;
  /** Why the system refused the keys, when it did. */
  error: AppMessage | null;
}

/** A recorded meeting as the list shows it (phase 20, deliverable 5). */
export interface Meeting {
  id: string;
  /** Milliseconds since 1970. */
  startedAt: number;
  /** Null while it is being recorded. */
  endedAt: number | null;
  microphone: boolean;
  systemSound: boolean;
  /** What was agreed, as the app wrote it down (JSON). */
  consent: string;
  /** The sound is kept, encrypted, in the vault. */
  kept: boolean;
  /** When the kept sound erases itself, or erased itself. */
  deleteAfter: number | null;
  /** Seconds of sound kept, of the longer channel. */
  seconds: number;
  /** Lines of transcript written down (phase 20, deliverable 6). */
  lines: number;
  /** Some lines could not be written down: the model fell behind, failed or was stopped. */
  transcriptIncomplete: boolean;
  /** When the transcript and the speakers' names erase themselves, or erased themselves; null keeps them until the meeting is deleted. */
  transcriptDeleteAfter: number | null;
  /** The transcript is still kept: false once its time ran out. */
  transcriptKept: boolean;
}

/** When a meeting began on this device's calendar, for its minutes (phase 20, deliverable 7). */
export interface MeetingBegan {
  /** The day, "YYYY-MM-DD". */
  day: string;
  /** Milliseconds since that day's midnight. */
  msOfDay: number;
}

/** Which channel a line came from: the microphone (the person) or the computer's sound (the others). */
export type MeetingSource = 0 | 1;

/** One line of a meeting's transcript, as the vault keeps it. */
export interface MeetingLine {
  source: MeetingSource;
  /** Who spoke: 0 is the channel as a whole (always so for the microphone);
   *  from 1, the voices told apart on the computer's sound, in the order they
   *  were first heard. */
  speaker: number;
  /** Milliseconds from the start of the meeting. */
  startMs: number;
  endMs: number;
  text: string;
}

/** A name the person gave one voice of a meeting. */
interface MeetingSpeaker {
  source: MeetingSource;
  speaker: number;
  name: string;
}

/** A meeting's transcript and the names the person gave its voices. */
export interface MeetingTranscript {
  lines: MeetingLine[];
  speakers: MeetingSpeaker[];
}

/** The meeting being recorded, as the notice on screen shows it. */
export interface MeetingNow {
  id: string;
  startedAt: number;
  systemSound: boolean;
  /** Days the sound is kept; null when it is discarded at the end. */
  keepDays: number | null;
  /** What went wrong while recording: the sound may not all be kept. */
  trouble: AppMessage | null;
  /** What is said is being written down. */
  transcribing: boolean;
  /** What went wrong with the transcript: some lines may be missing. */
  transcriptTrouble: AppMessage | null;
  /** Why the voices of the computer's sound are not told apart, when the
   *  separator failed; nothing is lost then. */
  voicesTrouble: AppMessage | null;
}

/** Where meeting recording stands. */
export interface MeetingStatus {
  recording: MeetingNow | null;
  /** The first-use explanation about others' consent was shown. */
  explained: boolean;
  /** This build can use a microphone. */
  microphone: boolean;
  /** This build can record the computer's sound. */
  systemSound: boolean;
  /** A dictation is using the microphone. */
  dictating: boolean;
  /** A Whisper model is ready, so a meeting can be written down. */
  transcriber: boolean;
  /** The voice separator is downloaded, so the computer's voices are told apart. */
  voices: boolean;
  maxSeconds: number;
  maxKeepDays: number;
  /** The longest deadline a transcript may be given, in days. */
  maxTranscriptDays: number;
}

/** How a meeting is to be recorded, as the start dialog chose. */
export interface MeetingStart {
  systemSound: boolean;
  /** Confirmed for this meeting that the computer's sound may be recorded. */
  systemConfirmed: boolean;
  /** Days to keep the sound; null discards it at the end. */
  keepDays: number | null;
  /** Write down what is said while it is said. */
  transcribe: boolean;
  /** Days after the end when the transcript erases itself; null keeps it until the meeting is deleted. */
  transcriptDays: number | null;
}

export interface AskModel {
  id: string;
  label: string;
  note: string;
  bytes: number;
  /** Memory the model needs to answer at a usable speed. */
  min_ram: number;
  /** This computer's memory is enough for it. Rust decides, allowing for
   * the part of the memory a computer keeps for itself. */
  fits: boolean;
  installed: boolean;
}

/** The "Pergunte às notas" settings, as Rust reports them. */
export interface AskStatus {
  models: AskModel[];
  /** The model this computer's memory suits best. */
  recommended: string;
  ram: number;
  cpus: number;
  chosen: string | null;
  /** This build found the llama-server that runs the model. */
  server_found: boolean;
  /** The processor runs the bundled llama-server (AVX2 on x86-64). */
  cpu_ok: boolean;
  /** The model is loaded and answering. */
  ready: boolean;
  starting: boolean;
  /** [model, bytes done, bytes total] while downloading. */
  downloading: [string, number, number] | null;
  asking: boolean;
  error: AppMessage | null;
  /** The user chose the cloud: every job answers there, with their key. */
  cloud: boolean;
}

/** The cloud as the window may know it: never the key itself. */
export interface CloudStatus {
  /** A key is kept, encrypted, in this device's vault. */
  has_key: boolean;
  /** The user chose the cloud over the model on this computer. */
  on: boolean;
  /** The model the cloud answers with. */
  model: string;
}

/** A passage the answer may cite: "[1]" is the first. */
export interface AskSource {
  n: number;
  note_id: string;
  title: string;
  seq: number;
  text: string;
}

/**
 * What askQuestion returns when the answer ends. The text and the sources
 * arrive only as events (see AskEvent), which a vault lock cuts off; the
 * reply carries nothing from the notes.
 */
export interface AskAnswer {
  /** The source numbers the text cites, in order of appearance. */
  cited: number[];
  /** The notes did not hold the answer. */
  not_found: boolean;
  /** The conversation the question and its answer were kept in. */
  conversation: string;
  /** The question asked to remember something, now kept. */
  remembered: boolean;
}

/** A conversation with the assistant, as the list shows it. */
export interface ChatSummary {
  id: string;
  /** The first question, on one line. */
  title: string;
  /** The last message, on one line. */
  excerpt: string;
  created_at: number;
  updated_at: number;
  /** Its messages could not be read to make the last line again while the
   * sensitive notes are closed: listed with no last line, and the list
   * says so (phase 20, 8b2). */
  unreadable?: boolean;
}

/** A note an earlier answer cited: its title, not the passage. */
interface ChatSource {
  n: number;
  note_id: string;
  title: string;
  seq: number;
}

export interface ChatMessage {
  id: string;
  role: "user" | "assistant";
  text: string;
  sources?: ChatSource[];
  cited?: number[];
  not_found?: boolean;
  /** This answer kept a memory (its text). */
  remembered?: string;
  /** An answer drawn from a note deleted for good since: its text and that note's title are gone. */
  forgotten?: boolean;
  /** An answer drawn from a sensitive note, read while those are closed: its text and sources were held back. */
  held?: boolean;
  at: number;
}

/** Something the user asked the assistant to remember. */
export interface Fact {
  id: string;
  text: string;
  created_at: number;
  updated_at: number;
}

/** Pushed from Rust while a question is answered. */
export type AskEvent =
  | { tipo: "carregando" }
  | { tipo: "pronto" }
  | { tipo: "fontes"; fontes: AskSource[] }
  | { tipo: "texto"; texto: string }
  /** A request to remember, already kept: `fato` is the fact alone. */
  | { tipo: "lembrado"; fato: string }
  /** A note is being translated: `feito` of `total` pieces are done. */
  | { tipo: "traduzindo"; feito: number; total: number };

/**
 * What noteTranslate returns: the new note and how many lines stayed in
 * their own language. The text itself is read like any other note.
 */
export interface TranslateOutcome {
  note_id: string;
  kept: number;
}

/** A shape on the board as "Organizar" lists it: what it is and the words in it. */
export interface BoardShape {
  kind: string;
  label: string;
}

export interface BoardOutcome {
  /** Loose actions the canvas reader accepted for the list sent. */
  actions: string;
}

/** A flowchart the model sketched from a note, already checked by the canvas reader. */
export interface DiagramOutcome {
  mermaid: string;
  /** The model read only the start of a long note. */
  cut: boolean;
  /** The board after taking a sensitive note's mark, when one was named. */
  board?: NoteSummary | null;
}

/** One of the text tools of "Assistente". */
export type TextTool = "summary" | "tasks" | "passage";

/** The kinds of study the model sorts an article into. */
export type StudyType =
  | "intervention"
  | "observational"
  | "diagnostic"
  | "qualitative"
  | "scoping-review"
  | "systematic-review"
  | "other";

/** A field of the article record, by code. */
export type ReferenceField =
  | "title"
  | "authors"
  | "journal"
  | "year"
  | "doi"
  | "study"
  | "volume"
  | "issue"
  | "pages"
  | "publisher";

/** Where a DOI can be looked up, with the person's yes each time. */
export type LookupService = "crossref" | "openalex";

/** The identifiers a note can cite by typing `@doi:` or `@pmid:`. */
export type CiteIdKind = "doi" | "pmid";

/** Where an identifier can be looked up: a DOI's services, or PubMed for a PMID. */
export type IdService = LookupService | "pubmed";

/** The reference cited for an identifier. */
export interface CitedReference {
  note_id: string;
  /** What `.cite {key}` names. */
  key: string;
  title: string;
  /** Made just now from what a service answered; false when the library had it. */
  added: boolean;
}

/** The GROBID server set on this device, as the window shows it. */
export interface GrobidView {
  /** The address as kept: "http://localhost:8070". */
  url: string;
  /** What the person is shown before the pages leave for another machine. */
  host: string;
  /** On this computer: nothing crosses the network, nothing is asked. */
  local: boolean;
}

/** A reference note's article record, as the panel shows it. */
export interface ReferenceView {
  title: string;
  /** The title is only the PDF's file name, waiting for the real one. */
  title_from_file: boolean;
  /** Each author as the note's text writes them ("Ana Silva"). */
  authors: string[];
  journal: string;
  year: number | null;
  doi: string;
  /** The DOI field holds something that does not read as a DOI: it counts as empty. */
  doi_invalid: boolean;
  study: StudyType | null;
  /** What a registry fills (Crossref, OpenAlex); the model never reads these. */
  volume: string;
  issue: string;
  pages: string;
  publisher: string;
}

/** One article of the library view: its note, its record and how many PDFs it has. */
export interface LibraryRow {
  note: NoteSummary;
  reference: ReferenceView;
  pdfs: number;
  /** A sensitive note with the drawer closed: the record is held back, only the note's title shows. */
  held: boolean;
}

/** Where an exported file went, and how many sensitive articles or references it left out
 * (or, for a screening, named by title only) because the person did not say to put them in. */
export interface SavedExport {
  path: string;
  leftOut: number;
}

/** The library's references as text, and how many sensitive notes' records it left out. */
export interface ReferencesText {
  text: string;
  leftOut: number;
}

/** What filling the record did. */
export interface ReferenceFilled {
  /** The fields set, in order. */
  set: ReferenceField[];
  /** What the model gave that the pages do not print, left out. */
  dropped: ReferenceField[];
  /** The record as it now is. */
  reference: ReferenceView;
  /**
   * A DOI the pages print that the model took for the article's, while the
   * record has none. Never written: the person confirms it first.
   */
  doi_to_check: string | null;
}

/** The outlines a structured summary can follow, by code. */
export type Outline = "picot" | "peco" | "pird" | "spider" | "pcc" | "omrc";

/** One field of a structured summary. */
export interface SummaryField {
  key: string;
  /** What the field says; empty when the pages did not show it. */
  text: string;
  /** The PDF page the excerpt is printed on (the first is 1). */
  page: number | null;
  /** The words of that page the field was taken from. */
  quote: string;
  /** The person wrote or corrected this field; a new reading leaves it. */
  by_person: boolean;
}

/** A note's structured summary, one field per key of its outline, in order. */
export interface SummaryView {
  outline: Outline;
  fields: SummaryField[];
}

/** What a reading of the PDF into a summary came to. */
export interface SummaryMade {
  summary: SummaryView;
  /** Keys whose text the pages did not back up, left empty. */
  dropped: string[];
  /** Keys the person had corrected, kept as they were. */
  kept_yours: string[];
  /** The kind of study, when the model was asked it. */
  study: StudyType | null;
}

/** A draft a text tool wrote from a note, already checked by the core. Nothing is written yet. */
export interface ToolOutcome {
  text: string;
  /** The model read only the start of a long note. */
  cut: boolean;
}

/** Pushed from Rust while dictating. */
export type VoiceEvent =
  | { kind: "text"; text: string }
  | { kind: "error"; message: AppMessage }
  /** The shortcut kept what was said in this new note, with the app in focus. */
  | { kind: "saved"; note: string }
  /** New lines of the meeting being recorded, already in the vault. */
  | { kind: "meeting_lines"; meeting: string; lines: MeetingLine[] };

/** Offsets are UTF-16 (converted from the engine's bytes on the Rust side). */
export interface Diagnostic {
  severity: "error" | "warning";
  message: string;
  start: number;
  end: number;
}

interface OutlineEntry {
  level: number;
  number: string | null;
  text: string;
  id: string;
  start: number;
  end: number;
}

export interface Rendered {
  html: string;
  css: string;
  meta: { doctype?: string; title?: string | null; [k: string]: unknown };
  outline: OutlineEntry[];
  diagnostics: Diagnostic[];
}

export interface FunctionInfo {
  name: string;
  category: string;
  signature: string;
  summary: string;
  snippet: string;
  block: boolean;
}

export interface TextEdit {
  from: number;
  to: number;
  insert: string;
}

/** `words_unchecked`: open, but its 24 words were never typed back. */
export type VaultStatus = "none" | "locked" | "words_unchecked" | "unlocked";

export interface CanvasElement {
  id: string;
  json: string;
}

type SyncState = "off" | "connecting" | "online" | "offline";

export interface SyncInfo {
  enabled: boolean;
  server: string | null;
  state: SyncState;
  error: AppMessage | null;
  retry_in_secs: number | null;
  share_code: string;
  fingerprint: string;
  /** Another device changed the vault's keys and closed this device's
   * account: it joins the new one with the new 24 words. */
  account_closed: boolean;
  /** The account was deleted ("Apagar a conta", phase 20, 8d2b), from
   * another device or by an answer this one never heard: this device's
   * vault is still here until it is deleted too. */
  account_deleted: boolean;
  /** This device moved to new keys but the old account stayed open on the
   * server: "left_open" (keys changed before v0.9.54) or "key_foreign" (the
   * server holds another ML-DSA key for it). Shown until dismissed. */
  old_account_notice: "left_open" | "key_foreign" | null;
}

/** What a device that joined the new keys still has to bring over. */
export interface CarryLeft {
  notes: number;
  /** Notes shared with you: they wait for their owner to share them again. */
  waiting_for_owners: number;
  files: number;
}

/** A person on your shared notes who says they changed keys. */
export interface IncomingHandover {
  id: number;
  from_code: string;
  from_fingerprint: string;
  moved_from_code: string;
  /** The name you gave the old identity; empty if none. */
  moved_from_name: string;
  /** Titles of your notes the old identity is on. */
  notes: string[];
  /** Another message says the same person moved elsewhere. */
  disputed: boolean;
}

/** What a sync round changed, so the window refreshes only that. */
interface SyncChanges {
  notes: string[];
  tree: boolean;
  shares: boolean;
  errors: string[];
  /** Which of `errors` are the server turning a request down, with why. */
  refusals?: { code: string; text: string }[];
  /** This account's devices, when the server just listed them. */
  devices?: DeviceView[] | null;
  /** The account's room on the server, when the server just said. */
  usage?: SyncUsage | null;
  /** Notes whose attached files changed (one came, or was removed). */
  attachments: string[];
  /** Notes with a PDF on its way here that moved on, or whose upload was
   * left unfinished or taken up again: only their row of attachments reads
   * again. */
  incoming: string[];
}

export type Role = "editor" | "reader";

/** Someone we shared with or got a share from (trust on first use). */
export interface Contact {
  code: string;
  fingerprint: string;
  first_seen: number;
  verified: boolean;
  /** Given by the user, kept only in this vault; empty if none. */
  name: string;
}

/** What the account keeps on the sync server and sent today, against its
 * ceilings (protocol 12). Sizes in bytes, `day_ends_in` in seconds. */
export interface SyncUsage {
  stored: number;
  stored_max: number;
  items: number;
  items_max: number;
  sent_today: number;
  sent_max: number;
  day_ends_in: number;
}

export interface DeviceView {
  id: string;
  created_at: number;
  last_seen: number;
  revoked: boolean;
  this_device: boolean;
  /** False for a device the server listed before and no longer lists (it
   * came back from an older backup); it can still be revoked. */
  on_server: boolean;
}

export type SyncEvent =
  | ({ kind: "status" } & SyncInfo)
  | ({ kind: "changes" } & SyncChanges);

export interface IncomingShare {
  id: number;
  title: string;
  kind: string;
  from_code: string;
  from_fingerprint: string;
  role: Role;
  /** We have dealt with this person before. */
  known_sender: boolean;
  /** Fingerprint compared and marked verified. */
  verified_sender: boolean;
  /** The name the user gave the sender; empty if none. */
  from_name: string;
}

export interface Member {
  code: string;
  fingerprint: string;
  role: Role;
  /** The name the user gave this person; empty if none. */
  name: string;
  /** The invite waits for this person to open the updated app once (their key card). */
  waiting: boolean;
}

/** How a candidate vault password fares against the rule Rust enforces. */
export interface PasswordCheck {
  /** 0 (trivial) to 4 (very strong). */
  score: number;
  /** True when the password may be used for a vault. */
  ok: boolean;
  /** Why it is refused, or null when it is fine. */
  problem: AppMessage | null;
  /** What makes it guessable, when zxcvbn can tell; shown before `problem`. */
  hint: AppMessage | null;
  /** Set by the UI when Rust could not be asked; such a check is never ok. */
  unavailable?: boolean;
}

/** What a cover is made for: an article (with its record) or any note. */
export type CoverKind = "scientific" | "note";

/** A cover template: the app's own (named by id in the window's language) or one the person wrote. */
export interface CoverTemplate {
  id: string;
  /** Empty for the app's own. */
  name: string;
  kind: CoverKind;
  source: string;
  builtin: boolean;
}

/** What the person chose for a note's cover. */
export type CoverChoice =
  | { choice: "default" }
  | { choice: "none" }
  | { choice: "template"; template: string };

export interface NoteCover {
  choice: CoverChoice;
  /** The template the cover is made from now; null when the note has none. */
  template: string | null;
}

/** What only the window knows, sent with each drawing. */
export interface CoverContext {
  /** Kind of study code to its name in the window's language. */
  study: Record<string, string>;
  /** Palette name to #rrggbb. */
  colors: Record<string, string>;
  /** Minutes to add to UTC for the local time. */
  tz_offset_min: number;
}

/** One note's cover, drawn by the engine. */
export interface CoverRendered {
  note_id: string;
  /** Empty for a template being written. */
  template: string;
  kind: CoverKind;
  html: string;
  css: string;
  diagnostics: Diagnostic[];
}

// ------------------------------------------------------------- tasks (phase 13)

/** P1 (most urgent) to P4 (no priority, the default). */
export type Priority = "p1" | "p2" | "p3" | "p4";

/** A repeat rule as the planner keeps it; the tab only shows that there is one. */
type Repeat = Record<string, unknown>;

/** When a task reminds (`qn_planner::Reminder`): minutes before its time, or a time
 * some days before its day (no `days` is the day itself). */
export type Reminder = { before: number } | { at: string; days?: number };

/** This device's choices for the system notices (not synced). */
export interface ReminderPrefs {
  /** Whether reminders and Pomodoro ends show as system notices. */
  on: boolean;
  /** Whether a notice hides the task's title and project. */
  private: boolean;
}

/** A task kept in the vault (`qn_planner::Task`). Days are "YYYY-MM-DD", times "HH:MM". */
export interface Task {
  id: string;
  title: string;
  /** Project path, sub-projects after a slash ("Tese/Cap2"). */
  project?: string | null;
  labels?: string[];
  priority: Priority;
  due?: string | null;
  at?: string | null;
  estimate_min?: number | null;
  spent_min: number;
  repeat?: Repeat | null;
  /** The task it is a subtask of. */
  parent?: string | null;
  done_on?: string | null;
  trashed_on?: string | null;
  note?: string | null;
  /** Place in the list when dragged; compared letter by letter. */
  rank?: string | null;
  /** Board column within its project; none means the first column. */
  column?: string | null;
  /** The note it is linked to, by id. */
  link?: string | null;
  /** When this device shows a system notice for it. */
  remind?: Reminder | null;
}

/** A warning about the quick-entry line, shown under the field. */
type QuickIssue = { kind: "no_title" } | { kind: "two_dates" } | { kind: "bad_date"; text: string };

/** What the quick-entry reader understood of a line, before it is saved. */
export interface QuickTask {
  title: string;
  project: string | null;
  labels: string[];
  priority: Priority;
  due: string | null;
  at: string | null;
  estimate_min: number | null;
  repeat: Repeat | null;
  issues: QuickIssue[];
}

/** What completing a task did: done, or moved to its next date. */
export type Completion = { kind: "done" } | { kind: "rescheduled"; due: string };

/** How one project is shown. */
export interface ProjectView {
  path: string;
  board: boolean;
  columns: string[];
}

/** Every task (in list order) and every project. */
export interface TaskList {
  tasks: Task[];
  projects: ProjectView[];
  /** The planned hours of the day the Today tab plans against. */
  day: DayHours;
  /** Minutes focused in the Pomodoro, by task id; a task's time spent is
   * its own `spent_min` plus these. Tasks without a focus are left out. */
  focus_min: Record<string, number>;
}

/** The Pomodoro's three phases. */
export type PomodoroPhase = "focus" | "short" | "long";

/** How much of a QR code can be lost and still read (phase 13, deliverable
 * 6): about 7%, 15%, 25% and 30%. More correction makes a denser drawing. */
export type QrLevel = "low" | "medium" | "quartile" | "high";

/** The file a QR code is saved as. */
export type QrFormat = "svg" | "png";

/** The Pomodoro's times, in minutes, kept in the task list (so the same on
 * every device): focus 1–180, short break 1–60, long break 1–120, and full
 * focuses until the long break 2–12. */
export interface PomodoroSettings {
  focus_min: number;
  short_min: number;
  long_min: number;
  long_every: number;
}

/** The phase on this device's clock. */
interface PomodoroTimer {
  phase: PomodoroPhase;
  /** The task linked to the focus, if any. */
  task: string | null;
  /** What was left when the vault answered, in milliseconds. */
  left_ms: number;
  length_min: number;
  paused: boolean;
}

/** What the Pomodoro tab shows (`qn_core::PomodoroView`). */
export interface PomodoroView {
  settings: PomodoroSettings;
  timer: PomodoroTimer | null;
  /** Full focuses since the last long break. */
  streak: number;
  /** The phase suggested next. */
  next: PomodoroPhase;
  /** What was focused today: full focuses, and minutes (stopped ones too). */
  today: { count: number; minutes: number };
  /** The phase that ended in this very call, to tell the person once. */
  finished: PomodoroPhase | null;
}

/** The planned hours of the day, as "HH:MM"; the end comes after the start. */
export interface DayHours {
  start: string;
  end: string;
}

/** Where a new task goes when its line does not say. */
export interface NewTaskPlace {
  project?: string | null;
  parent?: string | null;
  column?: string | null;
  /** The note it was typed under: the task is linked to it. */
  note?: string | null;
}

/** What turning a text's open boxes into tasks did (`qn_core::NoteTasksAdded`). */
export interface NoteTasksAdded {
  /** The tasks made, in the order of the page. */
  added: Task[];
  /** Boxes the note already had as tasks, or with no title of their own. */
  skipped: number;
  /** Open boxes past the cap of 100, not read. */
  over: number;
}

/** Where a dragged task lands. */
export interface TaskMove {
  after?: string | null;
  before?: string | null;
  set_column?: boolean;
  column?: string | null;
}

/** One line of the access diary (phase 20, 8c). */
export interface AccessLine {
  /** Its place in the diary, from 1. */
  seq: number;
  /** When, in milliseconds since 1970. */
  at: number;
  /** What was done. */
  action: "drawer" | "open" | "export" | "share" | "unmark" | "trash" | "erase";
  /** The note or folder; empty for the drawer. */
  target: string;
  /** Its title then. */
  title: string;
  /** More about it ("pdf", "site"…), often empty. */
  detail: string;
}

/** What checking the diary found: how many lines, and the first one that
 *  does not hold (one past the last when lines were cut from the end). */
export interface AccessCheck {
  lines: number;
  broken_at: number | null;
}

/** What the sync server said of "Apagar a conta" (phase 20, 8d2b). */
type AccountOnServer =
  /** The vault never synced: the server keeps nothing of it. */
  | { state: "no_sync" }
  /** Deleted now, with what the server counted. */
  | { state: "deleted"; notes: number; devices: number; invites: number }
  /** Already deleted before (from another device). */
  | { state: "deleted_before" };

/** What "Apagar a conta" did. */
export interface AccountDeleteReport {
  onServer: AccountOnServer;
  /** What was erased from this computer (snake_case, as in the receipt). */
  erased: {
    removed: string[];
    /** The vault's own files that could not be removed, with why. */
    kept: string[];
    /** Files the vault does not know, left as they are. */
    left: string[];
    folder_removed: boolean;
  };
  /** Where the receipt was saved, or null when it could not be. */
  receipt: string | null;
  /** Why the receipt could not be saved. */
  receiptError: AppMessage | null;
  /** The receipt itself, to show and copy. */
  receiptText: string;
}

/** What "Exportar tudo" did (phase 20, 8d). */
export interface ExportedAll {
  /** The new folder in Downloads. */
  path: string;
  /** The notes written out. */
  notes: number;
  /** Their files written out. */
  files: number;
  /** Sensitive notes left out, as the person did not say to put them in. */
  leftOut: number;
  /** Notes or files not read here yet (named in the folder's list). */
  unread: number;
  /** Notes written with what is here, part of whose content may still be on its way. */
  incomplete: number;
}

/** This version of the app and where a newer one stands (`updates.rs`). */
export interface UpdateView {
  current: string;
  /** This copy can update itself: installed, not run from the source code. */
  ready: boolean;
  /** The app looks for new versions by itself. */
  auto: boolean;
  /** The newer version found, if any. */
  found: string | null;
  /** That version is on its way. */
  downloading: boolean;
  /** That version is here and its signature was checked. */
  downloaded: boolean;
}
