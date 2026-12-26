// Thin typed wrapper over the Tauri commands. Every call crosses into Rust,
// where the vault, the database and the engine live; the web view never
// holds keys.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isAppMessage, messageText } from "../i18n";
import { vaultLocks } from "./session";
import type {
  AccessCheck,
  UpdateView,
  AccountDeleteReport,
  ExportedAll,
  AccessLine,
  SiteFile,
  SitePages,
  Highlight,
  HighlightMade,
  HighlightRect,
  ReviewGrade,
  ReviewQueue,
  ReviewWeights,
  PdfSource,
  QrFormat,
  QrLevel,
  MindmapOp,
  MindmapView,
  DashboardOp,
  DashboardView,
  ManuscriptOp,
  ManuscriptSaved,
  ManuscriptView,
  ThesisSaved,
  VersionSaved,
  Comparison,
  MatrixFormat,
  MatrixLabels,
  MatrixFilled,
  MatrixOp,
  MatrixView,
  PrismaLabels,
  ScreeningImport,
  ScreeningLabels,
  ScreeningOp,
  ScreeningView,
  CodeOp,
  CodeView,
  AskAnswer,
  TableOp,
  TableView,
  AskEvent,
  AskStatus,
  CloudStatus,
  TranslateOutcome,
  Playground,
  DiagramOutcome,
  BoardShape,
  BoardOutcome,
  TextTool,
  ToolOutcome,
  ReferenceFilled,
  GrobidView,
  ReferenceView,
  LibraryRow,
  ReferencesText,
  SavedExport,
  Outline,
  SummaryMade,
  SummaryView,
  LookupService,
  CiteIdKind,
  CitedReference,
  IdService,
  ChatMessage,
  CoverChoice,
  CoverContext,
  CoverKind,
  CoverRendered,
  CoverTemplate,
  NoteCover,
  ChatSummary,
  Fact,
  Completion,
  NewTaskPlace,
  NoteTasksAdded,
  QuickTask,
  Task,
  TaskList,
  DayHours,
  PomodoroPhase,
  PomodoroSettings,
  PomodoroView,
  ReminderPrefs,
  TaskMove,
  CanvasElement,
  Contact,
  Folder,
  Edited,
  FunctionInfo,
  AntivirusInfo,
  AttachmentInfo,
  IncomingAttachment,
  ImportReport,
  CitationCheck,
  RetractionNotice,
  RetractionStatus,
  PdfAdded,
  IncomingShare,
  IncomingHandover,
  CarryLeft,
  Member,
  NoteContent,
  NoteKind,
  ReferenceFormat,
  NoteSummary,
  Referrers,
  Related,
  Graph,
  Rendered,
  CommentOp,
  CommentsView,
  Role,
  PdfHit,
  SaveOutcome,
  SearchHit,
  SemanticModel,
  SemanticStatus,
  VoiceEvent,
  VoiceLanguage,
  VoiceShortcut,
  Meeting,
  MeetingBegan,
  MeetingNow,
  MeetingStart,
  MeetingStatus,
  MeetingSource,
  MeetingTranscript,
  VoiceStatus,
  SyncEvent,
  SyncInfo,
  PasswordCheck,
  TextEdit,
  VaultStatus,
  ZoteroLibrary,
  ZoteroReport,
} from "./types";

/** The window's time zone, in minutes east of UTC (Brasília is -180). */
const offsetMin = () => -new Date().getTimezoneOffset();

/** Headers for a PDF upload: names are URI-encoded, since headers carry
 *  only ASCII and a file or folder name may not. */
function pdfHeaders(name: string, extra: Record<string, string>): Record<string, string> {
  const out: Record<string, string> = { "x-nome": encodeURIComponent(name) };
  for (const [k, v] of Object.entries(extra)) out[k] = encodeURIComponent(v);
  return out;
}

export const api = {
  vaultStatus: () => invoke<VaultStatus>("vault_status"),
  vaultCreate: (password: string) =>
    invoke<string[]>("vault_create", { password }),
  /** The 24 words typed back: once they open the vault, it stops asking. */
  vaultCheckWords: (phrase: string) => invoke<void>("vault_check_words", { phrase }),
  /** New 24 words in place of ones never checked, which cannot be shown again. */
  vaultReplaceUncheckedWords: (password: string) =>
    invoke<string[]>("vault_replace_unchecked_words", { password }),
  vaultUnlock: (password: string) => invoke<void>("vault_unlock", { password }),
  vaultRecover: (phrase: string, newPassword: string) =>
    invoke<void>("vault_recover", { phrase, newPassword }),
  vaultLock: () => {
    vaultLocks.mark();
    return invoke<void>("vault_lock");
  },
  /** The person did something in the window: Rust starts its count of
   * the time unused again (see `idle.ts`). */
  vaultTouch: () => invoke<void>("vault_touch"),
  /** This version of the app and where a newer one stands. */
  updateView: () => invoke<UpdateView>("update_view"),
  /** Looks for a newer version: now when the person `asked`, else only if allowed and due. */
  updateLook: (asked: boolean) => invoke<UpdateView>("update_look", { asked }),
  updateSetAuto: (auto: boolean) => invoke<void>("update_set_auto", { auto }),
  /** Downloads the version found and checks its signature; `onProgress` gets the percentage. */
  updateDownload: (onProgress: (percent: number) => void) => {
    const progress = new Channel<number>();
    progress.onmessage = onProgress;
    return invoke<void>("update_download", { progress });
  },
  /** Installs the downloaded version, closes the vault and opens the app again. */
  updateInstall: () => invoke<void>("update_install"),
  /** This device's wait in minutes before the vault closes by itself; 0 is never. */
  vaultIdleMinutes: () => invoke<number>("vault_idle_minutes"),
  vaultSetIdleMinutes: (minutes: number) =>
    invoke<void>("vault_set_idle_minutes", { minutes }),
  /** The vault was closed by Rust for being unused, pushed from Rust.
   * Returns an unsubscribe function. */
  onVaultClosed: async (cb: () => void): Promise<() => void> =>
    listen<string>("cofre", () => cb()),
  changePassword: (currentPassword: string, newPassword: string) =>
    invoke<void>("change_password", { currentPassword, newPassword }),
  /** Starts a change of the master key; returns the new 24 words, which
   * open nothing until typed back with `masterRotationConfirm`. */
  masterRotationBegin: (password: string) =>
    invoke<string[]>("master_rotation_begin", { password }),
  masterRotationPending: () => invoke<boolean>("master_rotation_pending"),
  masterRotationCancel: () => invoke<void>("master_rotation_cancel"),
  masterRotationConfirm: (phrase: string) =>
    invoke<void>("master_rotation_confirm", { phrase }),
  /** Joins the account another device moved the vault to, with its new
   * 24 words and this device's password. */
  vaultRelink: (phrase: string, password: string) =>
    invoke<void>("vault_relink", { phrase, password }),
  carryLeft: () => invoke<CarryLeft>("carry_left"),
  /** Grades a candidate password with the same rule Rust applies on save. */
  passwordCheck: (password: string) =>
    invoke<PasswordCheck>("password_check", { password }),
  fingerprint: () => invoke<string>("identity_fingerprint"),

  folders: () => invoke<Folder[]>("folders_list"),
  createFolder: (name: string, parentId: string | null) =>
    invoke<Folder>("folder_create", { name, parentId }),
  renameFolder: (id: string, name: string) =>
    invoke<Folder>("folder_rename", { id, name }),
  /** Sets a folder's icon (`set:name`) and color (palette name or #rrggbb); null takes either off. */
  setFolderStyle: (id: string, icon: string | null, color: string | null) =>
    invoke<Folder>("folder_set_style", { id, icon, color }),
  deleteFolder: (id: string) => invoke<void>("folder_delete", { id }),
  /** Marks a folder sensitive or takes the mark off (phase 20, 8b). Taking
   *  it off a guarded folder is refused while the sensitive notes are closed. */
  setFolderSensitive: (id: string, on: boolean) =>
    invoke<Folder>("folder_sensitive_set", { id, on }),
  /** Marks a note sensitive or takes the mark off; same rule as folders. */
  setNoteSensitive: (id: string, on: boolean) =>
    invoke<NoteSummary>("note_sensitive_set", { id, on }),
  /** Opens the sensitive notes for a few minutes with the vault password. */
  sensitiveUnlock: (password: string) => invoke<void>("sensitive_unlock", { password }),
  /** Whether the sensitive notes are open now. */
  sensitiveStatus: () => invoke<boolean>("sensitive_status"),
  /** Closes the sensitive notes at once. */
  sensitiveLock: () => invoke<void>("sensitive_lock"),
  /** Up to `limit` lines of the access diary, newest first, from before
   *  line `before` (phase 20, 8c). */
  accessLog: (before: number | null, limit: number) => invoke<AccessLine[]>("access_log", { before, limit }),
  /** Checks the access diary's chain. */
  accessLogCheck: () => invoke<AccessCheck>("access_log_check"),
  /** "Exportar tudo" (phase 20, 8d): every note, in open formats, to a new
   * folder in Downloads; the sensitive notes only with `guarded`. */
  exportEverything: (guarded: boolean) => invoke<ExportedAll>("export_everything", { guarded }),
  /** "Apagar a conta" (phase 20, 8d2b): with the vault password, the account
   * deleted on the sync server, this computer's vault erased and a receipt
   * saved in Downloads. Nothing is deleted when it fails. */
  accountDelete: (password: string) => invoke<AccountDeleteReport>("account_delete", { password }),
  /** The sensitive notes closed by themselves, pushed from Rust. Returns an
   *  unsubscribe function. */
  onSensitiveClosed: async (cb: () => void): Promise<() => void> =>
    listen<string>("sensivel", () => cb()),

  notes: (folder: string | null) =>
    invoke<NoteSummary[]>("notes_list", { folder }),
  trashed: () => invoke<NoteSummary[]>("notes_trashed"),
  createNote: (folderId: string | null, kind: NoteKind) =>
    invoke<NoteSummary>("note_create", { folderId, kind }),
  /** A new text note titled `title`, in the folder of the note `from` where a `[[` link to it was typed. */
  createLinkedNote: (from: string, title: string) =>
    invoke<NoteSummary>("note_create_linked", { from, title }),
  /** The linked notes this vault has, by id (500 at most); an id it lacks is left out. */
  noteLinkTitles: (ids: string[]) => invoke<NoteSummary[]>("note_link_titles", { ids }),
  /** The note titled `title` (case and spaces aside) other than `except`, or null. */
  noteTitled: (title: string, except: string) => invoke<NoteSummary | null>("note_titled", { title, except }),
  /** The notes that link to note `id`, each with the passages around its links. */
  noteReferences: (id: string) => invoke<Referrers>("note_references", { id }),
  /** The text notes that name note `id` by its title without a link. */
  noteMentions: (id: string) => invoke<Referrers>("note_mentions", { id }),
  /** Turns the unlinked mention of `target` starting at `at` (a snippet's `at`) in note `src` into a link. */
  noteLinkMention: (src: string, target: string, at: number) =>
    invoke<NoteSummary>("note_link_mention", { src, target, at }),
  /** The notes that read like text note `id` and are not linked with it yet; null while semantic search is off. */
  noteRelated: (id: string) => invoke<Related | null>("note_related", { id }),
  /** Stops suggesting note `other` as a link for note `id` on this device. */
  noteRelatedDismiss: (id: string, other: string) => invoke<void>("note_related_dismiss", { id, other }),
  /** The whole-vault graph, laid out: notes in `folder` ("" for none; sub-folders too) of `kinds` (all when empty), edited since `since` (ms). */
  graphVault: (folder: string | null, kinds: NoteKind[], since: number | null) =>
    invoke<Graph>("graph_vault", { folder, kinds, since }),
  /** The graph of note `id`, laid out: the notes up to `steps` (1 or 2) links away. */
  graphNote: (id: string, steps: 1 | 2) => invoke<Graph>("graph_note", { id, steps }),
  readNote: (id: string) => invoke<NoteContent>("note_read", { id }),
  /** The note beside what the sync server would receive for it, sealed and checked by the real path; nothing is sent. */
  notePlayground: (id: string) => invoke<Playground>("note_playground", { id }),
  /** `base` is the version of the text the edits were made on. */
  editNote: (id: string, base: string, edits: TextEdit[]) =>
    invoke<Edited>("note_edit", { id, base, edits }),
  /** Reads a BibTeX, RIS or CSL-JSON file into one note per reference. */
  importReferences: (folderId: string | null, text: string) =>
    invoke<ImportReport>("references_import", { folderId, text }),
  /**
   * The collections of the Zotero on this computer (its local API, which the
   * person turns on), with those last imported into the folder.
   */
  zoteroCollections: (folderId: string | null) => invoke<ZoteroLibrary>("zotero_collections", { folderId }),
  /** Imports the picked Zotero collections into the folder, or updates the notes made from them. */
  zoteroImport: (folderId: string | null, keys: string[]) =>
    invoke<ZoteroReport>("zotero_import", { folderId, keys }),
  /** The folder's references in a format, as text. */
  exportReferences: (folder: string | null, format: ReferenceFormat, guarded = false) =>
    invoke<ReferencesText>("references_export", { folder, format, guarded }),
  /** The `.cite` calls of `text` checked against the library; with `folder`
   * ("" for the notes outside any folder), also its references never cited. */
  checkCitations: (text: string, folder: string | null, shut = false) =>
    invoke<CitationCheck>("references_check", { text, folder, shut }),
  /** The retraction database saved on this computer and its download. */
  retractionStatus: () => invoke<RetractionStatus>("retraction_status"),
  /** Downloads the Retraction Watch database (one public file), only
   *  after the person's yes; `today` is kept as the day it was fetched. */
  retractionDownload: (today: string) => invoke<void>("retraction_download", { today }),
  /** Stops the download; the saved database stays. */
  retractionCancel: () => invoke<void>("retraction_cancel"),
  /** Deletes the saved database. */
  retractionForget: () => invoke<void>("retraction_forget"),
  /** The notices the saved database has about a reference note. */
  retractionNotices: (id: string) => invoke<RetractionNotice[]>("retraction_notices", { id }),
  /** Saves the export in the Downloads folder; resolves to the file's path. */
  saveReferences: (folder: string | null, format: ReferenceFormat, name: string, guarded = false) =>
    invoke<SavedExport>("references_save", { folder, format, name, guarded }),
  /** "Exportar como site" (phase 19, deliverable 2): the text notes `ids`
   *  rendered as pages, links between them rewritten and links to any other
   *  note read as `unpublished`; the window cleans and builds them. */
  /** `guarded`: put the sensitive notes in too, the person's yes, which
   * needs the drawer open (phase 20, 8b2b). */
  sitePages: (ids: string[], unpublished: string, untitled: string, guarded?: boolean) =>
    invoke<SitePages>("site_pages", { ids, unpublished, untitled, guarded }),
  /** Saves the finished site in a new folder in Downloads; resolves to the folder's path. */
  saveSite: (files: SiteFile[]) => invoke<string>("site_save", { files }),
  /** The QR code of a text as SVG, made on the device (phase 13,
   *  deliverable 6). Nothing is stored or sent anywhere. */
  qrSvg: (text: string, level: QrLevel) => invoke<string>("qr_svg", { text, level }),
  /** The QR code as PNG bytes, for copying as a picture. */
  qrPng: (text: string, level: QrLevel) => invoke<ArrayBuffer>("qr_png", { text, level }),
  /** Saves the QR code in the Downloads folder as "qrcode.svg" or
   *  "qrcode.png"; resolves to the file's path. */
  saveQr: (text: string, level: QrLevel, format: QrFormat) =>
    invoke<string>("qr_save", { text, level, format }),
  /** Adds a PDF to a folder as a reference note, or to the vault's note
   *  that already has the article. The file goes as raw bytes. */
  addPdf: (folderId: string | null, name: string, bytes: Uint8Array) =>
    invoke<PdfAdded>("pdf_add", bytes, {
      headers: pdfHeaders(name, folderId ? { "x-pasta": folderId } : {}),
    }),
  /** Attaches a PDF to a note. */
  attachPdf: (noteId: string, name: string, bytes: Uint8Array) =>
    invoke<PdfAdded>("pdf_add", bytes, { headers: pdfHeaders(name, { "x-nota": noteId }) }),
  /** Attaches an image, already drawn again as a PNG by the window
   *  (phase 20, deliverable 3b); the vault reads and writes it once more. */
  attachImage: (noteId: string, name: string, png: Uint8Array) =>
    invoke<PdfAdded>("image_attach", png, { headers: pdfHeaders(name, { "x-nota": noteId }) }),
  attachments: (noteId: string) => invoke<AttachmentInfo[]>("attachments_list", { noteId }),
  /** The note's PDFs still on their way from another device. */
  incomingAttachments: (noteId: string) =>
    invoke<IncomingAttachment[]>("attachments_incoming", { noteId }),
  /** The computer's antivirus, if one the app can ask is running. */
  antivirusInfo: () => invoke<AntivirusInfo | null>("antivirus_info"),
  /**
   * Saves an opened copy in the Downloads folder, first checked by the
   * antivirus when `scan` is set (one that may send the file away only with
   * `allowSend`); resolves to where it went, or to why it was held back.
   */
  saveAttachment: (id: string, original: boolean, scan: boolean, allowSend: boolean) =>
    invoke<SaveOutcome>("attachment_save", { id, original, scan, allowSend }),
  removeAttachment: (id: string) => invoke<void>("attachment_remove", { id }),
  /** The clean copy of a PDF for the reader, or of an image for its
   *  thumbnail, as bytes kept in memory only (phase 16, deliverable 1). */
  attachmentView: (id: string) => invoke<ArrayBuffer>("attachment_view", { id }),
  /** The marks on a PDF, by page and from the top of each page down. */
  pdfHighlights: (attachment: string) => invoke<Highlight[]>("pdf_highlights", { attachment }),
  /** Marks a passage and makes a text note with it, its citation and page. */
  pdfHighlightAdd: (attachment: string, page: number, rects: HighlightRect[], text: string) =>
    invoke<HighlightMade>("pdf_highlight_add", { attachment, page, rects, text }),
  /** Takes a mark off; the note it made stays. */
  pdfHighlightRemove: (attachment: string, id: string) =>
    invoke<void>("pdf_highlight_remove", { attachment, id }),
  /** The spaced review (phase 16, deliverable 4a): the queue now, an
   *  answer to a card (which gives back the queue that follows, or null when
   *  the answer was kept but the queue could not be read), which marks
   *  of a PDF are cards, and turning a mark into a card or taking it out. */
  reviewQueue: () => invoke<ReviewQueue>("review_queue"),
  reviewAnswer: (card: string, grade: ReviewGrade) => invoke<ReviewQueue | null>("review_answer", { card, grade }),
  reviewMarks: (attachment: string) => invoke<string[]>("review_marks", { attachment }),
  reviewSet: (attachment: string, mark: string, on: boolean) => invoke<void>("review_set", { attachment, mark, on }),
  /** The schedule's weights (deliverable 4b): where they stand, fitting
   *  them to the answers so far (each gives back where they stand after),
   *  and setting them back to FSRS's defaults. */
  reviewWeights: () => invoke<ReviewWeights>("review_weights"),
  reviewFit: () => invoke<ReviewWeights>("review_fit"),
  reviewResetWeights: () => invoke<ReviewWeights>("review_reset_weights"),
  /** The file and page a note made from a mark came from, or null. */
  notePdfSource: (noteId: string) => invoke<PdfSource | null>("note_pdf_source", { noteId }),
  moveNote: (id: string, folderId: string | null) =>
    invoke<NoteSummary>("note_move", { id, folderId }),
  pinNote: (id: string, pinned: boolean) =>
    invoke<NoteSummary>("note_pin", { id, pinned }),
  trashNote: (id: string) => invoke<NoteSummary>("note_trash", { id }),
  restoreNote: (id: string) => invoke<NoteSummary>("note_restore", { id }),
  purgeNote: (id: string) => invoke<void>("note_purge", { id }),
  /** Takes away a new note left with nothing in it; false when it holds anything, and it stays. */
  discardNote: (id: string, madeIn: string | null) => invoke<boolean>("note_discard", { id, madeIn }),
  /** The search bar's hits for `query`; `shut` asks for what a closed
   * drawer of sensitive notes shows, as the window shows it closed. */
  search: (query: string, shut = false) => invoke<SearchHit[]>("search", { query, shut }),
  /** The best passage of each note's PDFs for `query`, best first (the
   * library's search); `shut` as for `search`. */
  pdfSearch: (query: string, shut = false) => invoke<PdfHit[]>("pdf_search", { query, shut }),
  /** The cover templates: the app's own and the ones written here or on another device. */
  coverTemplates: () => invoke<CoverTemplate[]>("cover_templates"),
  /** Keeps a template the person wrote; a new one without `id`. */
  coverSave: (id: string | null, name: string, kind: CoverKind, source: string) =>
    invoke<CoverTemplate>("cover_save", { id, name, kind, source }),
  coverDelete: (id: string) => invoke<void>("cover_delete", { id }),
  noteCover: (id: string) => invoke<NoteCover>("note_cover", { id }),
  noteCoverSet: (id: string, choice: CoverChoice) => invoke<NoteCover>("note_cover_set", { id, choice }),
  /** The covers of up to 200 notes; a note without one is left out. */
  covers: (ids: string[], ctx: CoverContext) => invoke<CoverRendered[]>("covers", { ids, ctx }),
  /** A note's cover from a template, from one being written (`source`), or from its own. */
  coverPreview: (
    id: string,
    ctx: CoverContext,
    opts: { template?: string; source?: string; kind?: CoverKind } = {},
  ) =>
    invoke<CoverRendered | null>("cover_preview", {
      id,
      template: opts.template ?? null,
      source: opts.source ?? null,
      kind: opts.kind ?? null,
      ctx,
    }),
  semanticStatus: () => invoke<SemanticStatus>("semantic_status"),
  semanticDownload: (model?: SemanticModel) => invoke<void>("semantic_download", { model: model ?? null }),
  semanticChoose: (model: SemanticModel) => invoke<void>("semantic_choose", { model }),
  semanticEnable: (on: boolean) => invoke<void>("semantic_enable", { on }),
  semanticRemove: () => invoke<void>("semantic_remove"),
  /** Downloads EmbeddingGemma 2's image reader, then turns images on. */
  semanticImagesDownload: () => invoke<void>("semantic_images_download"),
  /** Turns the reading of the notes' images on or off. */
  semanticImages: (on: boolean) => invoke<void>("semantic_images", { on }),
  /** Turns images off and deletes the image reader. */
  semanticImagesRemove: () => invoke<void>("semantic_images_remove"),

  askStatus: () => invoke<AskStatus>("ask_status"),
  cloudStatus: () => invoke<CloudStatus>("cloud_status"),
  /** Keeps the key in the vault; it never comes back to the window. */
  cloudSetKey: (key: string) => invoke<void>("cloud_set_key", { key }),
  cloudForgetKey: () => invoke<void>("cloud_forget_key"),
  cloudUse: (on: boolean) => invoke<void>("cloud_use", { on }),
  askDownload: (id: string) => invoke<void>("ask_download", { id }),
  askCancelDownload: () => invoke<void>("ask_cancel_download"),
  askChoose: (id: string) => invoke<void>("ask_choose", { id }),
  askRemove: (id: string) => invoke<void>("ask_remove", { id }),
  /** Loads the chosen model in the background so the first question is quick. */
  askPrepare: () => invoke<void>("ask_prepare"),
  /** Answers from the notes; the text also arrives as `texto` events. */
  askQuestion: (question: string, conversation: string | null) =>
    invoke<AskAnswer>("ask_question", { question, conversation }),
  // Read as closed when `shut`: the window shows the sensitive notes closed.
  askConversations: (shut = false) => invoke<ChatSummary[]>("ask_conversations", { shut }),
  askConversation: (id: string, shut = false) => invoke<ChatMessage[]>("ask_conversation", { id, shut }),
  askDeleteConversation: (id: string) => invoke<void>("ask_delete_conversation", { id }),
  /** What a quick-entry line means, read as it is typed; nothing is kept. */
  tasksParse: (line: string, today: string, lang: string) =>
    invoke<QuickTask>("tasks_parse", { line, today, lang }),
  /** Every task and project; the trash older than 30 days is emptied first. */
  tasksList: (today: string) => invoke<TaskList>("tasks_list", { today }),
  tasksAdd: (line: string, today: string, lang: string, place: NewTaskPlace) =>
    invoke<Task>("tasks_add", { line, today, lang, place }),
  /** Turns the open boxes ("- [ ] ...") of `text` into tasks linked to `note`; boxes the note already has as tasks are skipped. */
  tasksFromNote: (note: string, text: string, today: string, lang: string) =>
    invoke<NoteTasksAdded>("tasks_from_note", { note, text, today, lang }),
  /** Saves an edit: `shown` is the task as the editor opened it, so only the changed fields are written. */
  tasksUpdate: (shown: Task, edited: Task) => invoke<Task>("tasks_update", { shown, edited }),
  /** A repeating task comes back with its next date instead of done. */
  tasksComplete: (id: string, today: string) => invoke<Completion>("tasks_complete", { id, today }),
  tasksReopen: (id: string) => invoke<void>("tasks_reopen", { id }),
  /** Takes the task's subtasks along. */
  tasksTrash: (id: string, today: string) => invoke<void>("tasks_trash", { id, today }),
  tasksRestore: (id: string) => invoke<void>("tasks_restore", { id }),
  /** Only for a task in the trash; for good, with its subtasks. */
  tasksPurge: (id: string) => invoke<void>("tasks_purge", { id }),
  tasksMove: (id: string, to: TaskMove) => invoke<Task>("tasks_move", { id, to }),
  tasksSetView: (path: string, board: boolean) => invoke<void>("tasks_set_view", { path, board }),
  tasksSetColumns: (path: string, columns: string[]) =>
    invoke<void>("tasks_set_columns", { path, columns }),
  /** The planned hours of the day (the Today tab). */
  tasksSetDay: (day: DayHours) => invoke<void>("tasks_set_day", { day }),
  // The Pomodoro (phase 13, deliverable 4). The vault reads the system
  // clock itself; the window only sends its time zone, for the day a focus
  // lands on. Every call first closes a phase that has ended.
  pomodoro: () => invoke<PomodoroView>("pomodoro", { offsetMin: offsetMin() }),
  /** A focus can be linked to an open task; a break takes none. */
  pomodoroStart: (phase: PomodoroPhase, task: string | null) =>
    invoke<PomodoroView>("pomodoro_start", { phase, task, offsetMin: offsetMin() }),
  pomodoroPause: () => invoke<PomodoroView>("pomodoro_pause", { offsetMin: offsetMin() }),
  pomodoroResume: () => invoke<PomodoroView>("pomodoro_resume", { offsetMin: offsetMin() }),
  /** A focus stopped early keeps the whole minutes already focused. */
  pomodoroStop: () => invoke<PomodoroView>("pomodoro_stop", { offsetMin: offsetMin() }),
  pomodoroSet: (settings: PomodoroSettings) => invoke<void>("pomodoro_set", { settings }),
  /** The window's time zone and language, which the system notices use. */
  noticesZone: (lang: string) => invoke<void>("notices_zone", { offsetMin: offsetMin(), lang }),
  noticesPrefs: () => invoke<ReminderPrefs>("notices_prefs"),
  noticesSetPrefs: (prefs: ReminderPrefs) => invoke<void>("notices_set_prefs", { prefs }),
  /** Shows a sample notice; rejects when the system refused it. */
  noticesTest: () => invoke<void>("notices_test"),
  memoryList: () => invoke<Fact[]>("memory_list"),
  memoryAdd: (text: string) => invoke<Fact>("memory_add", { text }),
  memoryEdit: (id: string, text: string) => invoke<Fact>("memory_edit", { id, text }),
  memoryDelete: (id: string) => invoke<void>("memory_delete", { id }),
  /**
   * Stops what holds the model; with a translation's or a diagram's `job`,
   * only that one, so a stop that arrives late never ends a newer question.
   */
  askCancel: (job?: number) => invoke<void>("ask_cancel", { job: job ?? null }),
  /**
   * Translates a note into a new one (see TranslateOutcome); `job` tags it,
   * and askCancel(job) stops it.
   */
  noteTranslate: (id: string, target: string, job?: number) =>
    invoke<TranslateOutcome>("note_translate", { id, target, job: job ?? null }),
  /** Sketches a note as Mermaid for the board (see DiagramOutcome); `job` tags it, as above. */
  /** Sketches note `id` as Mermaid for drawing `board`, which takes a sensitive note's mark first. */
  noteDiagram: (id: string, board: string, job?: number) =>
    invoke<DiagramOutcome>("note_diagram", { id, board, job: job ?? null }),
  boardArrange: (id: string, shapes: BoardShape[], request: string, job?: number) =>
    invoke<BoardOutcome>("board_arrange", { id, shapes, request, job: job ?? null }),
  /** A text tool's draft of a note (see ToolOutcome); `job` tags it, as above. Writes nothing. */
  noteTool: (id: string, tool: TextTool, request: string | null, job?: number) =>
    invoke<ToolOutcome>("note_tool", { id, tool, request, job: job ?? null }),
  /** A new note beside `id` made from a draft, its first and last lines in `locale`. */
  noteToolSave: (id: string, tool: TextTool, text: string, locale: string) =>
    invoke<NoteSummary>("note_tool_save", { id, tool, text, locale }),
  /**
   * The articles of the library view: the notes with a record in `folder`
   * and in the folders inside it ("" for the notes outside any folder,
   * null for the whole vault).
   */
  libraryList: (folder: string | null, shut = false) => invoke<LibraryRow[]>("library_list", { folder, shut }),
  /** The note's article record, or null when it has none. */
  referenceGet: (id: string) => invoke<ReferenceView | null>("reference_get", { id }),
  /**
   * The model reads the first pages of the note's PDF and fills the empty
   * fields of its record with what those pages print; askCancel(job)
   * stops it, with nothing written.
   */
  referenceRead: (id: string, job?: number) => invoke<ReferenceFilled>("reference_read", { id, job: job ?? null }),
  /** Puts the DOI the PDF prints on the record, when it has none yet. */
  referenceUseDoi: (id: string, doi: string) => invoke<ReferenceFilled>("reference_use_doi", { id, doi }),
  /** Sends the record's DOI to `service`, after the person said yes to that, and fills the empty fields. */
  referenceLookup: (id: string, service: LookupService, doi: string) =>
    invoke<ReferenceFilled>("reference_lookup", { id, service, doi }),
  /** The library's reference with this DOI or PMID, or null. Nothing leaves the computer. */
  referenceFindId: (kind: CiteIdKind, id: string) =>
    invoke<CitedReference | null>("reference_find_id", { kind, id }),
  /**
   * The reference to cite for `id`: the library's when it has the work,
   * otherwise what `service` records, made into a new reference note.
   * Called only after the person said yes to sending `id` to `service`.
   */
  referenceCiteId: (kind: CiteIdKind, id: string, service: IdService) =>
    invoke<CitedReference>("reference_cite_id", { kind, id, service }),
  /** The note's structured summary, or null when it has none. */
  summaryGet: (id: string) => invoke<SummaryView | null>("summary_get", { id }),
  /**
   * The model reads the first pages of the note's PDF into a structured
   * summary, in `outline` or the one the record's kind of study calls for
   * (null); every field is checked against the pages. askCancel(job) stops
   * it, with nothing written.
   */
  summaryMake: (id: string, outline: Outline | null, job?: number) =>
    invoke<SummaryMade>("summary_make", { id, outline, job: job ?? null }),
  /** The person's own text for one field; empty marks it "not found". */
  summaryCorrect: (id: string, key: string, text: string) =>
    invoke<SummaryView>("summary_correct", { id, key, text }),
  /** The GROBID server set on this device, or null. */
  grobidGet: () => invoke<GrobidView | null>("grobid_get"),
  /** Keeps the GROBID server's address (checked first), or forgets it with null. */
  grobidSet: (url: string | null) => invoke<GrobidView | null>("grobid_set", { url }),
  /**
   * The person's GROBID server reads a copy of the PDF's first two pages and
   * the record's empty fields are filled with what those pages print. For a
   * server on another machine, `host` is the one the question named; Rust
   * sends nothing if the server set now is another.
   */
  referenceGrobid: (id: string, host: string | null) =>
    invoke<ReferenceFilled>("reference_grobid", { id, host }),
  onAsk: async (cb: (e: AskEvent) => void): Promise<() => void> =>
    listen<AskEvent>("pergunta", (e) => cb(e.payload)),

  voiceStatus: () => invoke<VoiceStatus>("voice_status"),
  voiceDownload: (id: string) => invoke<void>("voice_download", { id }),
  voiceChoose: (id: string) => invoke<void>("voice_choose", { id }),
  voiceLanguage: (language: VoiceLanguage) =>
    invoke<void>("voice_language", { language }),
  voiceRemove: (id: string) => invoke<void>("voice_remove", { id }),
  /** Downloads the voice separator of meetings in the background (deliverable 6b). */
  voicesDownload: () => invoke<void>("voices_download"),
  /** Deletes the voice separator; refused while a meeting records. */
  voicesRemove: () => invoke<void>("voices_remove"),
  /** The file goes as raw bytes, decoded in memory on the Rust side and
   *  never written to disk. Returns text with a time on every line. */
  voiceTranscribe: (bytes: Uint8Array, extension: string) =>
    invoke<string>("voice_transcribe_audio", bytes, {
      headers: { "x-extensao": extension },
    }),
  dictationStart: () => invoke<void>("dictation_start"),
  /** Stops listening and returns the text of the last thing said. */
  dictationStop: () => invoke<string>("dictation_stop"),
  /** Turns the dictation shortcut on or off with these keys; the system is asked first. */
  voiceShortcut: (on: boolean, keys: string) => invoke<VoiceShortcut>("voice_shortcut", { on, keys }),
  /** Text from the microphone as each phrase ends. Returns an unsubscribe function. */
  onVoice: async (cb: (e: VoiceEvent) => void): Promise<() => void> =>
    listen<VoiceEvent>("voz", (e) => cb(e.payload)),

  /** Where meeting recording stands (phase 20, deliverable 5). */
  meetingStatus: () => invoke<MeetingStatus>("meeting_status"),
  /** The first-use explanation about others' consent was read. */
  meetingExplained: () => invoke<void>("meeting_explained"),
  /** Starts recording a meeting; the microphone and, if chosen, the computer's sound. */
  meetingStart: (how: MeetingStart) => invoke<MeetingNow>("meeting_start", { how }),
  /** Stops the meeting being recorded; null when none was. */
  meetingStop: () => invoke<Meeting | null>("meeting_stop"),
  /** Every meeting on this device, newest first. */
  meetingList: () => invoke<Meeting[]>("meeting_list"),
  /** Erases a meeting and its sound (stopping it first if it is being recorded). */
  meetingDelete: (id: string) => invoke<void>("meeting_delete", { id }),
  /** Saves a meeting's kept sound as a WAV file named `name` in Downloads; returns the path. */
  meetingSaveWav: (id: string, name: string) => invoke<string>("meeting_save_wav", { id, name }),
  /** A meeting's transcript so far and the names given to its speakers (deliverable 6). */
  meetingTranscript: (id: string) => invoke<MeetingTranscript>("meeting_transcript", { id }),
  /** Has the local model write the minutes of ended meeting `id` into a new note titled `title`; `job` tags it, and askCancel(job) stops it. */
  meetingSummarize: (id: string, title: string, locale: string, began: MeetingBegan, job?: number) =>
    invoke<NoteSummary>("meeting_summarize", { id, title, locale, day: began.day, msOfDay: began.msOfDay, job: job ?? null }),
  /** Names one voice: a channel as a whole (speaker 0) or a voice told apart
   *  on the computer's sound; a blank name takes it away. */
  meetingSpeakerName: (id: string, source: MeetingSource, speaker: number, name: string) =>
    invoke<void>("meeting_speaker_name", { id, source, speaker, name }),

  canvasElements: (id: string) =>
    invoke<CanvasElement[]>("canvas_elements", { id }),
  canvasApply: (id: string, puts: CanvasElement[], removes: string[]) =>
    invoke<NoteSummary>("canvas_apply", { id, puts, removes }),

  /** Table note `id` as the editor shows it (phase 11). */
  tableRead: (id: string) => invoke<TableView>("table_read", { id }),
  /** Saves `ops` on table note `id` in order, as one change; a refused op saves none. */
  tableApply: (id: string, ops: TableOp[]) => invoke<NoteSummary>("table_apply", { id, ops }),
  /** Mind map note `id` as the editor shows it (phase 11). */
  mindmapRead: (id: string) => invoke<MindmapView>("mindmap_read", { id }),
  /** Saves `ops` on mind map note `id` in order, as one change; a refused op saves none. */
  mindmapApply: (id: string, ops: MindmapOp[]) => invoke<NoteSummary>("mindmap_apply", { id, ops }),
  /** Mind map `id` as a Markdown outline, to copy. */
  mindmapOutline: (id: string) => invoke<string>("mindmap_outline", { id }),
  /** A new text note in the map's folder holding mind map `id` as an outline. */
  mindmapToNote: (id: string) => invoke<NoteSummary>("mindmap_to_note", { id }),
  /** Dashboard note `id` as the editor shows it (phase 11). */
  dashboardRead: (id: string) => invoke<DashboardView>("dashboard_read", { id }),
  /** Saves `ops` on dashboard note `id` in order, as one change; a refused op saves none. */
  dashboardApply: (id: string, ops: DashboardOp[]) => invoke<NoteSummary>("dashboard_apply", { id, ops }),
  /** Extraction matrix `id` as the editor shows it (phase 16). */
  matrixRead: (id: string, shut = false) => invoke<MatrixView>("matrix_read", { id, shut }),
  /** Saves `ops` on matrix note `id` in order, as one change; a refused op saves none. */
  matrixApply: (id: string, ops: MatrixOp[]) => invoke<NoteSummary>("matrix_apply", { id, ops }),
  /**
   * The model fills the empty cells of row `row` of matrix `id` from the
   * first pages of the row's article's PDF; only answers whose excerpt is
   * printed on the page they cite are kept, under what the person wrote.
   * askCancel(job) stops it, with nothing written.
   */
  matrixFill: (id: string, row: string, job?: number) =>
    invoke<MatrixFilled>("matrix_fill", { id, row, job: job ?? null }),
  /** Saves matrix `id` as CSV or spreadsheet in the Downloads folder; returns where,
   * and how many rows of sensitive articles it left out (`guarded`: the person said to put them in). */
  matrixSave: (id: string, format: MatrixFormat, labels: MatrixLabels, guarded = false) =>
    invoke<SavedExport>("matrix_save", { id, format, labels, guarded }),
  /** Screening `id` as the editor shows it (phase 16), the PRISMA counts included. */
  screeningRead: (id: string, shut = false) => invoke<ScreeningView>("screening_read", { id, shut }),
  /** The abstracts of `records` (at most 100) of screening `id`, by record id; one without an
   * abstract is left out, and a sensitive article's while `shut`. */
  screeningAbstracts: (id: string, records: string[], shut = false) =>
    invoke<Record<string, string>>("screening_abstracts", { id, records, shut }),
  /** Saves `ops` on screening note `id` in order, as one change; a refused op saves none. */
  screeningApply: (id: string, ops: ScreeningOp[]) => invoke<NoteSummary>("screening_apply", { id, ops }),
  /** Brings a search's file (RIS, BibTeX or CSL-JSON) into screening `id`
   * as search `name` run on `date` (`YYYY-MM-DD` or empty); its articles
   * join the library, repeats are counted and left out. */
  screeningImport: (id: string, name: string, date: string, text: string) =>
    invoke<ScreeningImport>("screening_import", { id, name, date, text }),
  /** Saves screening `id`'s PRISMA 2020 diagram (SVG) in the Downloads folder; returns where. */
  screeningSavePrisma: (id: string, labels: PrismaLabels) => invoke<string>("screening_save_prisma", { id, labels }),
  /** Saves screening `id`'s decisions as CSV in the Downloads folder; returns where, and how many
   * sensitive articles it named by title only (`guarded`: the person said to put them in whole). */
  screeningSaveCsv: (id: string, labels: ScreeningLabels, guarded = false) =>
    invoke<SavedExport>("screening_save_csv", { id, labels, guarded }),
  /** Manuscript `id` as the editor shows it (phase 17): sections in order with their words. */
  manuscriptRead: (id: string, shut?: boolean) => invoke<ManuscriptView>("manuscript_read", { id, shut: shut ?? false }),
  /** Saves `ops` on manuscript `id` in order, as one change; a refused op saves none. */
  manuscriptApply: (id: string, ops: ManuscriptOp[]) => invoke<NoteSummary>("manuscript_apply", { id, ops }),
  /** Writes a new chapter titled `title` (a text note in the manuscript's
   * folder) and links it as section `section` at level `depth` after the
   * last section the vault holds when it is written. */
  manuscriptAddChapter: (id: string, section: string, title: string, depth: number) =>
    invoke<NoteSummary>("manuscript_add_chapter", { id, section, title, depth }),
  /** Saves manuscript `id` as Markdown in the Downloads folder: put
   * together now or, with `version`, the text that version keeps. */
  manuscriptSave: (id: string, version?: string, guarded?: boolean) =>
    invoke<ManuscriptSaved>("manuscript_save", { id, version: version ?? null, guarded: guarded ?? false }),
  /** Saves manuscript `id` as a thesis PDF laid out by the ABNT rules in the
   * Downloads folder (phase 17, deliverable 2); says where and what it left out. */
  manuscriptPdf: (id: string, guarded?: boolean) => invoke<ThesisSaved>("manuscript_pdf", { id, guarded: guarded ?? false }),
  /** Saves manuscript `id` as a Word document laid out by the ABNT rules in
   * the Downloads folder (phase 17, deliverable 3); says where and what it
   * left out. */
  manuscriptDocx: (id: string, guarded?: boolean) => invoke<ThesisSaved>("manuscript_docx", { id, guarded: guarded ?? false }),
  /** Keeps the text manuscript `id` puts together now as version `version`
   * named `name` (phase 17, deliverable 1b). */
  manuscriptSaveVersion: (id: string, version: string, name: string) =>
    invoke<VersionSaved>("manuscript_save_version", { id, version, name }),
  /** Manuscript `id`'s version `before` compared with version `after`, by
   * paragraph and by word; `null` stands for the text now. */
  manuscriptCompare: (id: string, before: string | null, after: string | null, shut?: boolean) =>
    invoke<Comparison>("manuscript_compare", { id, before, after, shut: shut ?? false }),
  /** Code note `id`: its name, language and code (phase 11). */
  codeRead: (id: string) => invoke<CodeView>("code_read", { id }),
  /** Saves `ops` on code note `id`'s name and language in order, as one
   * change; a refused op saves none. The code goes through `editNote`. */
  codeApply: (id: string, ops: CodeOp[]) => invoke<NoteSummary>("code_apply", { id, ops }),
  /** Text note `id`'s comments (phase 17): threads pinned to its words,
   * placed in the text at version `at`, the one the editor shows. */
  commentsRead: (id: string, at: string) => invoke<CommentsView>("comments_read", { id, at }),
  /** Saves `ops` on text note `id`'s comments in order, as one change, and
   * gives the comments back placed at `at`; a refused op saves none. A new
   * thread's offsets count in the text at `at` too. */
  commentsApply: (id: string, ops: CommentOp[], at: string) =>
    invoke<CommentsView>("comments_apply", { id, ops, at }),

  functions: () => invoke<FunctionInfo[]>("engine_functions"),
  render: (source: string, doctype?: string) =>
    invoke<Rendered>("engine_render", { source, doctype }),

  vaultLink: (server: string, phrase: string, password: string) =>
    invoke<void>("vault_link", { server, phrase, password }),
  syncInfo: () => invoke<SyncInfo>("sync_info"),
  syncEnable: (server: string) => invoke<SyncInfo>("sync_enable", { server }),
  syncDisable: () => invoke<SyncInfo>("sync_disable"),
  syncDismissOldAccountNotice: () => invoke<SyncInfo>("sync_dismiss_old_account_notice"),
  noteShare: (id: string, code: string, role: Role = "editor") =>
    invoke<Member[]>("note_share", { id, code, role }),
  noteSetRole: (id: string, code: string, role: Role) =>
    invoke<Member[]>("note_set_role", { id, code, role }),
  noteWritable: (id: string) => invoke<boolean>("note_writable", { id }),
  /** Folds the server's history of one of your notes into one snapshot. */
  noteForgetVersions: (id: string) => invoke<void>("note_forget_versions", { id }),
  contacts: () => invoke<Contact[]>("contacts_list"),
  contactVerify: (code: string, verified: boolean) =>
    invoke<Contact[]>("contact_verify", { code, verified }),
  /** A name for a person, kept only in this vault. Empty clears it. */
  contactName: (code: string, name: string) =>
    invoke<Contact[]>("contact_name", { code, name }),
  /** The list arrives as a `changes` sync event with `devices`. */
  devicesList: () => invoke<void>("devices_list"),
  deviceRevoke: (device: string) => invoke<void>("device_revoke", { device }),
  /** How much of the account's room on the server is used: the answer
   * arrives as a `changes` sync event with `usage`. */
  syncUsage: () => invoke<void>("sync_usage"),
  noteUnshare: (id: string, code: string) =>
    invoke<Member[]>("note_unshare", { id, code }),
  noteMembers: (id: string) => invoke<Member[]>("note_members", { id }),
  sharesIncoming: () => invoke<IncomingShare[]>("shares_incoming"),
  shareAccept: (id: number) => invoke<string>("share_accept", { id }),
  shareDecline: (id: number) => invoke<void>("share_decline", { id }),
  handoversIncoming: () => invoke<IncomingHandover[]>("handovers_incoming"),
  handoverAccept: (id: number) => invoke<void>("handover_accept", { id }),
  handoverDecline: (id: number) => invoke<void>("handover_decline", { id }),
  /** A Pomodoro phase the vault closed while the window was out of focus,
   * pushed from Rust. Returns an unsubscribe function. */
  onPomodoro: async (cb: (view: PomodoroView) => void): Promise<() => void> =>
    listen<PomodoroView>("pomodoro", (e) => cb(e.payload)),
  /** Sync status and remote changes, pushed from Rust. Returns an unsubscribe function. */
  onSync: async (cb: (e: SyncEvent) => void): Promise<() => void> =>
    listen<SyncEvent>("sync", (e) => cb(e.payload)),
};

export type Api = typeof api;

/** The interface language, kept by Rust in the vault folder (see i18n). */
let localeEpoch: Promise<number> | null = null;
export const localeStore = {
  load: () => invoke<string | null>("locale_get"),
  /** The page's number comes from Rust once, before the first save: each
   * page gets a higher one than the pages before it, whatever the clock
   * says, and `seq` orders the choices inside the page. */
  save: (locale: string, seq: number) => {
    // A failed ask is asked again on the next save, not kept.
    localeEpoch ??= invoke<number>("locale_epoch").catch((e: unknown) => {
      localeEpoch = null;
      throw e;
    });
    return localeEpoch.then((epoch) => invoke<void>("locale_set", { locale, epoch, seq }));
  },
};

/** Rust errors arrive as a code and its values, translated here; a string or an Error is shown as-is. */
export function errorText(e: unknown): string {
  if (isAppMessage(e)) return messageText(e);
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
