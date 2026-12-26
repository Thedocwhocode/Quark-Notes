import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  lazy,
  Suspense,
  type ReactNode,
} from "react";
import { Alert, Button, Dialog, Progress, Snackbar } from "../ui";
import { useApi } from "../lib/context";
import * as i18n from "../i18n";
import { errorText } from "../lib/api";
import { isApple, keysLabel } from "../lib/shortcutKeys";
import { buildCatalog, type CatalogEntry } from "../lib/catalog";
import { useStamp } from "../lib/stamp";
import { noteSaves } from "../lib/noteSaves";
import { isTyping } from "../lib/typing";
import type {
  AccountDeleteReport,
  CoverRendered,
  DeviceView,
  Folder,
  IncomingHandover,
  IncomingShare,
  NoteKind,
  NoteSummary,
  PdfAdded,
  SyncInfo,
  SyncUsage,
} from "../lib/types";
import { Sidebar, type Place } from "../components/Sidebar";
import { NoteList } from "../components/NoteList";
import { LibraryView } from "../components/LibraryView";
import { TasksView } from "../components/TasksView";
import { TodayView } from "../components/TodayView";
import { PomodoroView } from "../components/PomodoroView";
import { QrView } from "../components/QrView";
import { GraphView } from "../graph/GraphView";
import { ReviewView } from "../components/ReviewView";
import { usePomodoro } from "../lib/pomodoro";
import { NameDialog, ConfirmDialog } from "../components/NameDialog";
import { SiteDialog } from "../components/SiteDialog";
import { ReferencesDialog } from "../components/ReferencesDialog";
import type { LeftNote } from "../components/LeftNotes";
import { PdfDialog } from "../components/PdfDialog";
import { AttachImageButton, AttachPdfButton, AttachmentsBar } from "../components/Attachments";
import { CoverButton } from "../components/CoverDialog";
import { COVERS_PER_CALL, coverContext } from "../lib/cover";
import { ReferencePanel } from "../components/ReferencePanel";
import { PdfSourceChip } from "../pdf/PdfSourceChip";
import type { ReadingTarget } from "../pdf/PdfReader";
import { FolderStyleDialog } from "../components/FolderStyleDialog";
import { DocEditor } from "../editor/DocEditor";
import { SyncDialog } from "../components/SyncDialog";
import { ShareDialog } from "../components/ShareDialog";
import { InboxDialog } from "../components/InboxDialog";
import { TrustDialog } from "../components/TrustDialog";
import { ChangePasswordDialog } from "../components/ChangePasswordDialog";
import { SecurityDialog } from "../components/SecurityDialog";
import { UpdateCard, useUpdates } from "../components/Updates";
import { useIdleLock } from "../lib/idle";
import {
  guardedFolderIds,
  isSensitiveLocked,
  SensitiveOpenContext,
  SensitiveUnlockContext,
  useSensitiveGate,
} from "../lib/sensitive";
import { SensitiveLock } from "../components/SensitiveLock";
import { RotateKeysDialog } from "../components/RotateKeysDialog";
import { RelinkDialog, carryNotice } from "../components/RelinkDialog";
import { SemanticDialog } from "../components/SemanticDialog";
import { VoiceDialog } from "../components/VoiceDialog";
import { MeetingDialog } from "../components/MeetingDialog";
import { clock } from "../lib/clock";
import { MeetingBanner, useMeetingNow } from "../components/MeetingBanner";
import { AskDialog } from "../components/AskDialog";
import { TranslateDialog, doneNotice } from "../components/TranslateDialog";
import { PlaygroundDialog } from "../components/PlaygroundDialog";

const CanvasEditor = lazy(() =>
  import("../canvas/CanvasEditor").then((m) => ({ default: m.CanvasEditor })),
);
const TableEditor = lazy(() => import("../table/TableEditor").then((m) => ({ default: m.TableEditor })));
const MindmapEditor = lazy(() => import("../mindmap/MindmapEditor").then((m) => ({ default: m.MindmapEditor })));
const DashboardEditor = lazy(() =>
  import("../dashboard/DashboardEditor").then((m) => ({ default: m.DashboardEditor })),
);
const MatrixEditor = lazy(() => import("../matrix/MatrixEditor").then((m) => ({ default: m.MatrixEditor })));
const ScreeningEditor = lazy(() =>
  import("../screening/ScreeningEditor").then((m) => ({ default: m.ScreeningEditor })),
);
const ManuscriptEditor = lazy(() =>
  import("../manuscript/ManuscriptEditor").then((m) => ({ default: m.ManuscriptEditor })),
);
const CodeEditor = lazy(() => import("../code/CodeEditor").then((m) => ({ default: m.CodeEditor })));
// The PDF reader carries pdf.js, so it loads the first time a PDF is read.
const PdfReader = lazy(() => import("../pdf/PdfReader").then((m) => ({ default: m.PdfReader })));

type Dialog =
  | { kind: "new-folder"; parentId: string | null }
  | { kind: "rename-folder"; folder: Folder }
  | { kind: "delete-folder"; folder: Folder }
  | { kind: "mark-folder"; folder: Folder }
  | { kind: "purge"; note: NoteSummary }
  | null;

/** The covers drawn so far, and what they were drawn under. */
interface CoverCache {
  folders: Folder[] | null;
  version: number;
  t: unknown;
  map: Map<string, { at: number; cover: CoverRendered | null }>;
}

/** Why the vault closed without the person asking: unused for a while, or an
 * update that did not go through. */
export type LockedWhy = "idle" | "update";

/** The open vault: the sidebar, the note list and the open note's editor, with the
 * dialogs and sync events that change them.
 * `onLocked` runs once the vault locks, `onDeleted` once "Apagar a conta"
 * erased it. */
export function WorkspaceScreen({ onLocked, onDeleted = () => undefined }: { onLocked: (why?: LockedWhy) => void; onDeleted?: (r: AccountDeleteReport) => void }) {
  const api = useApi();
  const { t } = i18n.useT();
  // Rust closes the vault when it sits unused; this follows it to the unlock screen.
  const closedIdle = useCallback(() => onLocked("idle"), [onLocked]);
  const closedUpdating = useCallback(() => onLocked("update"), [onLocked]);
  useIdleLock(api, closedIdle);
  // The drawer of sensitive notes, opened with the password (phase 20, 8b).
  const gate = useSensitiveGate(api);
  // The drawer as the search last knew it: a search asks Rust for the
  // closed answer while the window shows it closed (phase 20, 8b2).
  const drawerForSearch = useRef(gate.open);
  const gateRefused = gate.refused;
  const [catalog, setCatalog] = useState<CatalogEntry[]>([]);
  const [folders, setFolders] = useState<Folder[]>([]);
  const [place, setPlace] = useState<Place>({ kind: "all" });
  // The place last picked, known at once (the state only after a render),
  // so a list read for another place is never shown over it.
  const placeRef = useRef(place);
  const [notes, setNotes] = useState<NoteSummary[]>([]);
  const [snippets, setSnippets] = useState<Record<string, string>>({});
  const [byMeaning, setByMeaning] = useState<Record<string, boolean>>({});
  // The page of the note's PDF a search snippet comes from.
  const [pdfPages, setPdfPages] = useState<Record<string, number>>({});
  // The note's image a search matched by meaning (attachment id).
  const [imageHits, setImageHits] = useState<Record<string, string>>({});
  // The notes whose PDF page matched as a figure, read as a picture.
  const [figureHits, setFigureHits] = useState<Record<string, boolean>>({});
  const [selected, setPicked] = useState<string | null>(null);
  // The library view: a table of the place's articles in place of the
  // editor. It is for a folder, the notes outside folders or all notes,
  // not the trash or a search; opening a note puts the editor back.
  const [library, setLibrary] = useState(false);
  const libraryFolder: string | null | undefined =
    place.kind === "all" ? null : place.kind === "root" ? "" : place.kind === "folder" ? place.id : undefined;
  const showLibrary = library && libraryFolder !== undefined;
  // Bumped whenever the list of notes changes, so the table is read again.
  const [notesVersion, setNotesVersion] = useState(0);
  // Bumped when sync brought changes, so the Tasks tab reads its list again
  // (the task list travels as one more document of the vault).
  const [tasksVersion, setTasksVersion] = useState(0);
  // Bumped whenever a sync may have changed who has a note, so an open share
  // window reads its list of people again.
  const [membersVersion, setMembersVersion] = useState(0);
  const selectedRef = useRef(selected);
  selectedRef.current = selected;
  // Whether the person picked another note or place since work began.
  // Picking one says so to the stamp at once (`moved`), not only once it
  // is drawn, so work that ends in between does not open over the pick.
  const [stamp, moved] = useStamp(selected, place);
  const go = useCallback(
    (p: Place) => {
      moved();
      placeRef.current = p;
      setPlace(p);
    },
    [moved],
  );
  const setSelected = useCallback(
    (id: string | null) => {
      moved();
      setPicked(id);
    },
    [moved],
  );
  const [dialog, setDialog] = useState<Dialog>(null);
  const [references, setReferences] = useState<{ mode: "import" | "export"; folder: Folder } | null>(null);
  // The folder whose notes "Exportar como site" offers; the dialog is open while set.
  const [siteFolder, setSiteFolder] = useState<Folder | null>(null);
  // The notes failed imports could not trash, by folder. They outlive the
  // dialog, so after opening one the person can come back for the others;
  // a note leaves the list once it is moved to the trash.
  const [leftBehind, setLeftBehind] = useState<Record<string, LeftNote[]>>({});
  /** Adds `more` to the notes failed imports left in folder `folderId`. */
  const addLeft = useCallback(
    (folderId: string, more: LeftNote[]) =>
      setLeftBehind((m) => {
        const had = m[folderId] ?? [];
        const known = new Set(had.map((n) => n.id));
        return { ...m, [folderId]: [...had, ...more.filter((n) => !known.has(n.id))] };
      }),
    [],
  );
  const [styling, setStyling] = useState<Folder | null>(null);
  // The folder "Adicionar PDF" was opened from.
  const [addingPdf, setAddingPdf] = useState<Folder | null>(null);
  // Bumped per note when a PDF was attached to it, so its list is read again.
  const [attached, setAttached] = useState<Record<string, number>>({});
  // Per note, bumped when a PDF on its way to it moved on.
  const [arriving, setArriving] = useState<Record<string, number>>({});
  // Goes up whenever a file arrives, leaves or moves on, on any note (here
  // or by sync): a note made from a PDF mark checks again whether its PDF,
  // kept on another note, is here to open.
  const filesMoved = useMemo(() => {
    let total = 0;
    for (const v of Object.values(attached)) total += v;
    for (const v of Object.values(arriving)) total += v;
    return total;
  }, [attached, arriving]);
  const [error, setError] = useState<string | null>(null);
  const [sync, setSync] = useState<SyncInfo | null>(null);
  const [syncOpen, setSyncOpen] = useState(false);
  const [shares, setShares] = useState<IncomingShare[]>([]);
  const [handovers, setHandovers] = useState<IncomingHandover[]>([]);
  const [inboxOpen, setInboxOpen] = useState(false);
  const [sharing, setSharing] = useState<NoteSummary | null>(null);
  const [trustOpen, setTrustOpen] = useState(false);
  const [passwordOpen, setPasswordOpen] = useState(false);
  const [securityOpen, setSecurityOpen] = useState(false);
  const [rotateOpen, setRotateOpen] = useState(false);
  const [relinkOpen, setRelinkOpen] = useState(false);
  // Opened by itself once, the first time the server says this device's
  // account was closed; afterwards from the sync screen.
  const relinkOffered = useRef(false);
  const [semanticOpen, setSemanticOpen] = useState(false);
  const [voiceOpen, setVoiceOpen] = useState(false);
  const [meetingOpen, setMeetingOpen] = useState(false);
  // A stop asked from the notice and not answered yet: a second click waits.
  const [meetingStopping, setMeetingStopping] = useState(false);
  // The meeting being recorded, for the notice that stays on screen.
  const updates = useUpdates(api, closedUpdating);
  const meeting = useMeetingNow(api);
  const [askOpen, setAskOpen] = useState(false);
  // Bumped each time the assistant's window closes: a model may have been
  // chosen or removed there.
  const [askClosed, setAskClosed] = useState(0);
  const [notice, setNotice] = useState<string | null>(null);
  // A note just dropped in a folder: where it went, and the way back.
  // Any move clears it first, so each gets the whole time to undo.
  const [dropped, setDropped] = useState<{ text: string; back: () => void } | null>(null);
  // The Pomodoro lives here, not in its tab, so a phase that ends while
  // another tab is open still closes on time and is announced.
  const pomodoro = usePomodoro(tasksVersion, (phase) => setNotice(t(`pomodoro:ended_${phase}`)));
  // The task lists on screen read again after sync and after a focus was
  // written to a task here (the time spent on its row changes).
  const listVersion = tasksVersion + pomodoro.recorded;
  // Goes up when a note is trashed, restored or purged here: a matrix, a
  // screening and a manuscript show other notes (articles, chapters), so
  // they read themselves again, as when sync changes a note.
  const [sourcesVersion, setSourcesVersion] = useState(0);
  const sourcesMoved = () => setSourcesVersion((v) => v + 1);
  // Goes up each time the graph tab is asked to read its notes again after
  // a change made here (an import, a folder deleted): with sync off, nothing
  // else would tell the graph, which has no list of notes to refresh.
  const [graphVersion, setGraphVersion] = useState(0);
  const [devices, setDevices] = useState<DeviceView[] | null>(null);
  // The account's room on the sync server, as the server last said.
  const [usage, setUsage] = useState<SyncUsage | null>(null);
  // Notes this vault may only read (shared as reader, or access removed).
  const [readOnly, setReadOnly] = useState<Record<string, boolean>>({});
  // Bumped when a note changed outside its editor (on another device, or
  // its article record was filled), so its open editor reloads it.
  const [remote, setRemote] = useState<Record<string, number>>({});

  const fail = useCallback(
    (e: unknown) => {
      // A refusal for a closed drawer also means the window missed the close.
      if (isSensitiveLocked(e)) gateRefused();
      setError(errorText(e));
    },
    [gateRefused],
  );
  // A change to a mark or a move that Rust refused only because the drawer
  // is closed (taking a mark off, moving out of a marked folder): the
  // password box opens over the window, and the change is made once it
  // opens. Named by the note or folder it is about.
  const [asking, setAsking] = useState<PendingChange | null>(null);
  // The request the box asks for now, read after the password is checked:
  // a box closed meanwhile (Escape, a click outside, the window going) or
  // replaced by a newer one leaves its change undone.
  const askingNow = useRef<PendingChange | null>(null);
  const ask = (request: PendingChange | null) => {
    askingNow.current = request;
    setAsking(request);
  };
  useEffect(
    () => () => {
      askingNow.current = null;
    },
    [],
  );
  /** Runs `change`; a closed drawer's refusal asks for the password and runs
   * it again after, any other error is shown. */
  const guardedChange = (title: string, change: () => Promise<void>): Promise<void> =>
    change().catch((e: unknown) => {
      if (!isSensitiveLocked(e)) return fail(e);
      gateRefused();
      ask({ title, change });
    });

  useEffect(() => {
    if (sync?.account_closed && !relinkOffered.current) {
      relinkOffered.current = true;
      setRelinkOpen(true);
    }
  }, [sync?.account_closed]);
  useEffect(() => {
    api.functions().then((f) => setCatalog(buildCatalog(f)), fail);
    api.folders().then(setFolders, fail);
  }, [api, fail]);

  // Each read of a list is numbered, and the number of the last one shown
  // is kept with its place, so a read that ends late never replaces a
  // newer list or the list of a place picked since.
  const reads = useRef(0);
  const shown = useRef<{ read: number; place: Place | null }>({ read: 0, place: null });
  // Reads the list of `at` (the place on screen by default). Says whether
  // the list now shown is this one, or a newer one of the same place: a
  // list that failed or was overtaken by another place's says no (a
  // failure is already shown).
  // The list last shown for a place (not a search), read when a link
  // checks that its note is really there (`openFromAll`).
  const listedRef = useRef<NoteSummary[]>([]);
  // `opening` is the read that follows a change of place; any other read
  // follows a change to the notes.
  const loadNotes = useCallback(
    async (at: Place = place, opening = false): Promise<boolean> => {
      const read = ++reads.current;
      const show = (apply: () => void) => {
        if (placeRef.current !== at) return false;
        if (read < shown.current.read) return shown.current.place === at;
        shown.current = { read, place: at };
        apply();
        return true;
      };
      // The planning tabs read their own list; there are no notes to show.
      // The graph reads its own notes when it opens; after a change it
      // is told to read them again.
      if (at.kind === "graph" && !opening && placeRef.current === at) setGraphVersion((v) => v + 1);
      if (at.kind === "tasks" || at.kind === "today" || at.kind === "pomodoro" || at.kind === "review" || at.kind === "qr" || at.kind === "graph") return show(() => setNotes([]));
      try {
        if (at.kind === "search") {
          const hits = await api.search(at.query, !drawerForSearch.current);
          return show(() => {
            setNotes(hits.map((h) => h.note));
            setSnippets(
              Object.fromEntries(hits.map((h) => [h.note.id, h.snippet])),
            );
            setByMeaning(
              Object.fromEntries(hits.map((h) => [h.note.id, h.meaning])),
            );
            setPdfPages(
              Object.fromEntries(
                hits.flatMap((h) => (h.page ? [[h.note.id, h.page]] : [])),
              ),
            );
            setImageHits(
              Object.fromEntries(
                hits.flatMap((h) => (h.image ? [[h.note.id, h.image]] : [])),
              ),
            );
            setFigureHits(
              Object.fromEntries(
                hits.flatMap((h) => (h.figure ? [[h.note.id, true]] : [])),
              ),
            );
          });
        }
        const list =
          at.kind === "trash"
            ? await api.trashed()
            : at.kind === "folder"
              ? await api.notes(at.id)
              : at.kind === "root"
                ? await api.notes("")
                : await api.notes(null);
        return show(() => {
          setSnippets({});
          setByMeaning({});
          setPdfPages({});
          setImageHits({});
          setFigureHits({});
          setNotes(list);
          listedRef.current = list;
        });
      } catch (e) {
        // The failure of a place left behind is no longer news.
        if (placeRef.current === at) fail(e);
        return false;
      }
    },
    [api, place, fail],
  );
  useEffect(() => {
    void loadNotes(undefined, true);
  }, [loadNotes]);
  // The library reads its rows again when the list changes, and when a
  // note's files do (a PDF attached here or synced from elsewhere): the
  // PDF column counts them.
  useEffect(() => setNotesVersion((v) => v + 1), [notes, attached]);

  // Covers of the list's text notes, drawn by the engine. Each one is kept
  // with the version of the note it was drawn from, so only notes changed
  // since are drawn again; the whole cache goes when what every cover reads
  // changes (the folders' colors, the templates and choices, the language).
  const [covers, setCovers] = useState<Record<string, CoverRendered>>({});
  const [coversVersion, setCoversVersion] = useState(0);
  const coverCache = useRef<CoverCache>({ folders: null, version: -1, t: null, map: new Map() });
  const coverRun = useRef(0);
  useEffect(() => {
    const run = ++coverRun.current;
    if (place.kind === "trash") {
      setCovers({});
      return;
    }
    let cache = coverCache.current;
    if (cache.folders !== folders || cache.version !== coversVersion || cache.t !== t) {
      cache = { folders, version: coversVersion, t, map: new Map() };
      coverCache.current = cache;
    }
    const docs = notes.filter((n) => n.kind === "doc");
    const at = new Map(docs.map((n) => [n.id, n.updated_at]));
    const show = () => {
      if (run !== coverRun.current) return;
      setCovers(
        Object.fromEntries(
          docs.flatMap((n) => {
            const c = cache.map.get(n.id)?.cover;
            return c ? [[n.id, c]] : [];
          }),
        ),
      );
    };
    const missing = docs.filter((n) => cache.map.get(n.id)?.at !== n.updated_at).map((n) => n.id);
    show();
    if (missing.length === 0) return;
    const ctx = coverContext(t);
    void (async () => {
      for (let i = 0; i < missing.length; i += COVERS_PER_CALL) {
        const ids = missing.slice(i, i + COVERS_PER_CALL);
        let drawn: CoverRendered[];
        try {
          drawn = await api.covers(ids, ctx);
        } catch {
          return; // the list stays without the covers it could not draw
        }
        // A newer run, or a cache let go meanwhile, is never written over.
        if (run !== coverRun.current || cache !== coverCache.current) return;
        const byId = new Map(drawn.map((c) => [c.note_id, c]));
        for (const id of ids) cache.map.set(id, { at: at.get(id) ?? 0, cover: byId.get(id) ?? null });
        show();
      }
    })();
  }, [api, notes, folders, coversVersion, t, place.kind]);
  const coversChanged = useCallback(() => setCoversVersion((v) => v + 1), []);
  // What "Anexar PDF" and "Anexar imagem" share: the note, whether it can
  // change, and what the screen does once the vault has the file.
  const attachProps = (noteId: string) => ({
    noteId,
    disabled: !!readOnly[noteId],
    onDone: (r: PdfAdded, text: string) => {
      setAttached((m) => bumped(m, [r.note.id]));
      setNotice(text);
    },
    onError: setError,
  });
  // A note opened from anywhere (made, shared, picked) is shown, not
  // hidden behind the table.
  useEffect(() => {
    if (selected) setLibrary(false);
  }, [selected]);

  // Sync: status for the sidebar, and a refresh of whatever another device
  // or a collaborator changed.
  const loadNotesRef = useRef(loadNotes);
  loadNotesRef.current = loadNotes;
  // A trash or a restore stores the note's new state before it writes the
  // manifest's copy: when that last step fails, the note has moved all
  // the same. So the list and the notes that show others read again, and
  // only then is the error shown.
  const movedThenFailed = (e: unknown) => {
    sourcesMoved();
    void loadNotesRef.current();
    fail(e);
  };
  // A note's article record was filled: its open editor reads the new text,
  // as after a change from another device, and the list its new title.
  const recordChanged = useCallback((id: string) => {
    setRemote((r) => bumped(r, [id]));
    void loadNotesRef.current();
  }, []);
  // The inbox is read on opening, when the server says it changed and after
  // each answer, and those reads can end in any order. Each list's reads
  // are numbered and only the newest one is shown, like a queue ticket:
  // an answer to an older ticket is thrown away. Says null when overtaken.
  const inboxReads = useRef({ shares: 0, handovers: 0 });
  const readShares = useCallback(() => {
    const n = ++inboxReads.current.shares;
    return api.sharesIncoming().then((s) => {
      if (n !== inboxReads.current.shares) return null;
      setShares(s);
      return s;
    });
  }, [api]);
  const readHandovers = useCallback(() => {
    const n = ++inboxReads.current.handovers;
    return api.handoversIncoming().then((h) => {
      if (n !== inboxReads.current.handovers) return null;
      setHandovers(h);
      return h;
    });
  }, [api]);

  // Which server and account the space used was read for: like a name
  // tag on a meter reading, a reading for another server or account is
  // thrown away instead of being shown under the new one.
  const usageFor = useRef<string | null>(null);
  // Every new sync state goes through here, whichever way it arrives (the
  // status event, the sync window's answer, a key change or a relink):
  // sync turned off, or another server or account, drops the old reading.
  const takeSync = useCallback((info: SyncInfo) => {
    const who = usageIdentity(info);
    if (who !== usageFor.current) {
      usageFor.current = who;
      setUsage(null);
    }
    setSync(info);
  }, []);

  useEffect(() => {
    let off: (() => void) | null = null;
    let alive = true;
    api.syncInfo().then(
      (i) => alive && takeSync(i),
      () => undefined,
    );
    readShares().catch(() => undefined);
    readHandovers().catch(() => undefined);
    void api
      .onSync((e) => {
        if (e.kind === "status") {
          const { kind: _kind, ...info } = e;
          takeSync(info);
          return;
        }
        if (e.devices) setDevices(e.devices);
        if (e.usage) setUsage(e.usage);
        if (e.tree) {
          api.folders().then(setFolders, () => undefined);
          setReadOnly({});
          setMembersVersion((v) => v + 1);
          // A note trashed or restored on another device changes the tree
          // only, not the note: a manuscript or a matrix showing it reads
          // itself again all the same.
          sourcesMoved();
        }
        if (e.tree || e.notes.length > 0) {
          void loadNotesRef.current();
          setTasksVersion((v) => v + 1);
        }
        if (e.shares) {
          readShares().catch(() => undefined);
          readHandovers().catch(() => undefined);
        }
        if (e.notes.length > 0) setRemote((r) => bumped(r, e.notes));
        // A file that came from another device, or was removed there: the
        // note's list of attachments (and its record, which offers reading
        // the PDF) is read again.
        if (e.attachments.length > 0) setAttached((m) => bumped(m, e.attachments));
        // A PDF on its way moved on, or its upload was left unfinished: only
        // the row of attachments reads again. The record is left alone, so a
        // filling under way there is not cut short by a piece arriving.
        if (e.incoming.length > 0) setArriving((m) => bumped(m, e.incoming));
        // The server's refusals have phrases of their own; anything else
        // is a change that could not be read, and comes first.
        const refusals = e.refusals ?? [];
        const unread = e.errors.find((text) => !refusals.some((r) => r.text === text));
        if (unread !== undefined) setError(i18n.t("workspace:sync_unreadable", { detail: unread }));
        else if (refusals.length > 0) setError(i18n.t(`workspace:refused_${refusals[0].code}`));
      })
      .then(
        (u) => {
          if (alive) off = u;
          else u();
        },
        () => undefined,
      );
    const reads = inboxReads.current;
    return () => {
      alive = false;
      off?.();
      // Reads still on their way when the window goes show nothing.
      reads.shares++;
      reads.handovers++;
    };
  }, [api, readShares, readHandovers, takeSync]);

  // What the dictation shortcut heard while Quark Notes was in focus went
  // to a new note (phase 20, deliverable 4): it is listed and opened like a
  // note made here, and a notice says where it is when it could not open.
  const showMadeRef = useRef<typeof showMade | null>(null);
  useEffect(() => {
    let off: (() => void) | null = null;
    let alive = true;
    void api
      .onVoice((e) => {
        if (e.kind !== "saved") return;
        showMadeRef.current?.(e.note, null, (opened) =>
          opened ? i18n.t("voice:shortcut_saved") : i18n.t("voice:shortcut_saved_listed"),
        );
      })
      .then(
        (u) => {
          if (alive) off = u;
          else u();
        },
        () => undefined,
      );
    return () => {
      alive = false;
      off?.();
    };
  }, [api]);

  const selectedNote = useMemo(
    () => notes.find((n) => n.id === selected) ?? null,
    [notes, selected],
  );
  const [openNote, setOpenNote] = useState<NoteSummary | null>(null);
  const [translating, setTranslating] = useState<NoteSummary | null>(null);
  // The note shown beside what the sync server would receive for it.
  const [peeking, setPeeking] = useState<NoteSummary | null>(null);
  // The PDF open in the reader, with the note it is attached to (whose
  // being read-only decides whether marks can be made).
  const [reading, setReading] = useState<(ReadingTarget & { owner: string | null }) | null>(null);
  // Bumped each time the reader closes: cards may have been made or taken
  // out there (or a mark removed with its card), so the review tab reads its
  // queue again even with sync off.
  const [readerClosed, setReaderClosed] = useState(0);
  const closeReader = useCallback(() => {
    setReading(null);
    setReaderClosed((v) => v + 1);
  }, []);
  useEffect(() => {
    if (selectedNote) setOpenNote(selectedNote);
  }, [selectedNote]);
  const openId = openNote?.id;
  // The notes made here and not left yet. One left without anything in it goes
  // away: trying the buttons for a new note would otherwise fill the list with
  // untitled ones. Rust has the last word on whether it is empty.
  // Each with the folder it was made in.
  const fresh = useRef(new Map<string, string | null>());
  // Those just left, until Rust is asked; one opened again or moved is off it.
  const leaving = useRef(new Map<string, { madeIn: string | null }>());
  const wasOpen = useRef(openId);
  useEffect(() => {
    const left = wasOpen.current;
    wasOpen.current = openId;
    const back = openId && leaving.current.get(openId);
    if (back) {
      leaving.current.delete(openId);
      fresh.current.set(openId, back.madeIn);
    }
    if (!left || left === openId) return;
    const madeIn = fresh.current.get(left);
    if (madeIn === undefined) return;
    fresh.current.delete(left);
    const going = { madeIn };
    leaving.current.set(left, going);
    // What was typed last lands first.
    void noteSaves
      .settle(left)
      .then(() => {
        if (leaving.current.get(left) !== going) return false;
        leaving.current.delete(left);
        // One whose change was lost stays, to be written again.
        return noteSaves.state(left) !== "refused" && api.discardNote(left, madeIn);
      })
      .then(
        (gone) => {
          if (!gone) return;
          setSourcesVersion((v) => v + 1);
          void loadNotesRef.current();
        },
        // Not taken away: it stays in the list, as any other note.
        () => undefined,
      );
  }, [api, openId]);
  // Whether the open note, and the note holding the PDF being read, can be
  // written: asked once each, and asked again after the tree changes.
  const ownerId = reading?.owner ?? undefined;
  useEffect(() => {
    for (const id of [openId, ownerId]) {
      if (!id || id in readOnly) continue;
      api.noteWritable(id).then(
        (w) => setReadOnly((r) => ({ ...r, [id]: !w })),
        () => undefined,
      );
    }
  }, [api, openId, ownerId, readOnly]);

  // Keep the list in step with edits (title, excerpt, order) without reloading it.
  // The open note too, which the list may not show (one opened from the
  // library of a folder inside this one): its editor is chosen by it, so a
  // mark a sketch gave its board must reach it, or closing the drawer would
  // leave the board on screen.
  //
  // A summary that would lift a protection the window holds (a mark, a
  // marked folder) may be a save's answer that left Rust before a mark did
  // and arrived after it, like a letter overtaken by a later one: its
  // protection is not taken until a fresh read confirms it, and the newest
  // read wins.
  const held = useRef({ open: openNote, notes });
  held.current = { open: openNote, notes };
  const guardReads = useRef(new Map<string, number>());
  const onSummary = useCallback(
    (n: NoteSummary) => {
      const { open, notes: list } = held.current;
      const before = open?.id === n.id ? open : list.find((x) => x.id === n.id);
      const lifts =
        !!before &&
        ((before.sensitive && !n.sensitive) || (before.guarded && !n.guarded) || before.folder_id !== n.folder_id);
      const put = (x: NoteSummary) => {
        setNotes((l) => withSummary(l, x));
        setOpenNote((o) => (o?.id === x.id ? x : o));
      };
      if (!lifts || !before) {
        put(n);
        return;
      }
      put({ ...n, ...guardOf(before) });
      const read = (guardReads.current.get(n.id) ?? 0) + 1;
      guardReads.current.set(n.id, read);
      api.noteLinkTitles([n.id]).then(
        ([fresh]) => {
          if (guardReads.current.get(n.id) !== read || fresh?.id !== n.id) return;
          const guard = guardOf(fresh);
          setNotes((l) => l.map((x) => (x.id === n.id ? { ...x, ...guard } : x)));
          setOpenNote((o) => (o?.id === n.id ? { ...o, ...guard } : o));
        },
        // Unread, the protection the window held stays.
        () => undefined,
      );
    },
    [api],
  );

  const title =
    place.kind === "all"
      ? t("workspace:all_notes")
      : place.kind === "trash"
        ? t("workspace:trash")
        : place.kind === "search"
          ? t("workspace:search_title", { query: place.query })
          : place.kind === "root"
            ? t("workspace:no_folder")
            : place.kind === "tasks"
              ? t("sidebar:tasks")
              : place.kind === "today"
                ? t("sidebar:today")
                : place.kind === "pomodoro"
                  ? t("sidebar:pomodoro")
                  : place.kind === "review"
                    ? t("sidebar:review")
                    : place.kind === "qr"
                      ? t("sidebar:qr")
                      : place.kind === "graph"
                        ? t("sidebar:graph")
                      : (folders.find((f) => f.id === place.id)?.name ?? t("workspace:folder"));

  const create = async (kind: NoteKind) => {
    try {
      const folderId = place.kind === "folder" ? place.id : null;
      const n = await api.createNote(folderId, kind);
      fresh.current.set(n.id, n.folder_id);
      setNotes((list) => [n, ...list]);
      setSelected(n.id);
    } catch (e) {
      fail(e);
    }
  };

  /** A new text note from anywhere: in the place on screen when it lists
   * notes, else (a search, the tasks, the trash) opened from all of them.
   * Moving elsewhere while it is made wins: a notice says where the note is. */
  const newNote = async () => {
    if (place.kind === "all" || place.kind === "root" || place.kind === "folder") return create("doc");
    const still = stamp();
    try {
      const n = await api.createNote(null, "doc");
      fresh.current.set(n.id, n.folder_id);
      showMade(n.id, null, (opened) => (opened ? null : t("tools:made_listed")), still);
    } catch (e) {
      fail(e);
    }
  };
  const newNoteRef = useRef(newNote);
  newNoteRef.current = newNote;
  /** Ctrl+S: nothing to do, since notes save as they change. Said once what
   * was just typed is kept; a save the vault refused says so by itself. */
  const saveNow = async () => {
    // A field that keeps what is typed only when left, such as a table's
    // cell, is left and taken up again; the text editor saves as it goes.
    const field = document.activeElement;
    if (field instanceof HTMLElement && isTyping() && !field.isContentEditable) {
      field.blur();
      if (field.isConnected) field.focus();
    }
    if (await noteSaves.allKept()) setNotice(t("workspace:saved_already"));
  };
  const saveNowRef = useRef(saveNow);
  saveNowRef.current = saveNow;
  // Ctrl+N and Ctrl+S (Command on a Mac). Taken on the way down, before a
  // field or a board can stop them, and also from the webview, which would
  // open a window or save the page.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const main = isApple() ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      const key = e.key.toLowerCase();
      if (!main || e.altKey || e.shiftKey || (key !== "n" && key !== "s")) return;
      e.preventDefault();
      // An open dialog or the PDF reader keeps the screen, and the key too:
      // the dictation shortcut may be this very one.
      const covered = document.querySelector("[aria-modal=true]") ?? [...document.querySelectorAll<HTMLElement & { open: boolean }>("md-dialog")].find((d) => d.open);
      if (covered) return;
      e.stopPropagation();
      // A key held down makes one note.
      if (e.repeat) return;
      if (key === "s") return void saveNowRef.current();
      // What was being typed is kept as leaving its field does, and the new
      // note takes the cursor.
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
      void newNoteRef.current();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const lock = async () => {
    try {
      await api.vaultLock();
    } finally {
      onLocked();
    }
  };

  // A note asks for the password by its own mark or by a marked folder
  // above it, as the folder list stands now.
  const guardedFolders = useMemo(() => guardedFolderIds(folders), [folders]);
  // Worked out from the note's own mark and the folders as they stand now,
  // not from the note's `guarded`, which goes stale when a folder's mark
  // changes. Rust still decides what is read; this only chooses the screen.
  const isGuarded = useCallback(
    (n: NoteSummary) => n.sensitive || (n.folder_id !== null && guardedFolders.has(n.folder_id)),
    [guardedFolders],
  );
  // The list's rows hide a note's words by its `guarded`, from Rust; a mark
  // made here since (on the note or a folder above it) hides them at once,
  // before the list is read again.
  const listed = useMemo(
    () => notes.map((n) => (!n.guarded && isGuarded(n) ? { ...n, guarded: true } : n)),
    [notes, isGuarded],
  );
  // The search's results follow the drawer (phase 20, 8b2): with it closed,
  // Rust leaves out what a sensitive note's content would give away, so
  // they are asked for again each time it opens or closes. On a close,
  // what is on screen from a sensitive note goes at once, before the new
  // answer: its row, and every passage, page, figure and picture the
  // search showed (which may come from it). A search sent while the drawer
  // was open and answering only now is dropped, like a letter posted to
  // an old address: the new answer is the one that counts.
  useEffect(() => {
    if (drawerForSearch.current === gate.open) return;
    drawerForSearch.current = gate.open;
    if (placeRef.current.kind !== "search") return;
    if (!gate.open) {
      shown.current = { read: ++reads.current, place: placeRef.current };
      setNotes((ns) => ns.filter((n) => !(n.guarded || isGuarded(n))));
      setSnippets({});
      setByMeaning({});
      setPdfPages({});
      setImageHits({});
      setFigureHits({});
    }
    void loadNotesRef.current();
  }, [gate.open, isGuarded]);

  // When the drawer closes, what is open from a guarded note closes with it:
  // the PDF reader and the look at what sync would send already hold its
  // words. A PDF whose note is not on screen is closed too, since the window
  // cannot tell whether that note is guarded. Only the close itself does
  // this, so a PDF opened afterwards stays.
  const drawerWas = useRef(gate.open);
  useEffect(() => {
    const shut = drawerWas.current && !gate.open;
    drawerWas.current = gate.open;
    if (!shut) return;
    const known = (id: string) => notes.find((n) => n.id === id) ?? (openNote?.id === id ? openNote : null);
    // Guarded by Rust's last word on the note or by the marks seen here.
    const hides = (n: NoteSummary) => n.guarded || isGuarded(n);
    const owner = reading?.owner ? known(reading.owner) : undefined;
    if (owner === null || (owner && hides(owner))) closeReader();
    // The note as it stands now, not as it was when the look opened: a mark
    // made since, here or on another device, closes the look as well. A
    // manuscript's look closes too: its versions hold their chapters'
    // text, and the window cannot tell whether one was or is guarded
    // (phase 20, 8b2b3); Rust asks for the drawer to show it again.
    const peeked = peeking ? known(peeking.id) : undefined;
    if (peeked === null || (peeked && (hides(peeked) || peeked.kind === "manuscript"))) setPeeking(null);
  }, [gate.open, notes, openNote, reading, peeking, isGuarded, closeReader]);

  const editorFor = (n: NoteSummary) =>
    isGuarded(n) && !gate.open ? (
      // Keyed by the note, so the box starts empty for each one.
      <SensitiveLock key={`lock:${n.id}`} title={n.title} unlock={gate.unlock} />
    ) : (
    <>
      {isGuarded(n) && (
        <Alert style={{ borderRadius: 0 }} severity="info">
          <span style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span style={{ flex: 1 }}>{t("sensitive:open_notice")}</span>
            <Button onClick={() => void gate.lock().catch(fail)}>{t("sensitive:close_now")}</Button>
          </span>
        </Alert>
      )}
      {readOnly[n.id] && (
        <Alert style={{ borderRadius: 0 }} severity="info">
          {t("workspace:read_only")}
        </Alert>
      )}
      {n.kind === "doc" && (
        <AttachmentsBar
          noteId={n.id}
          version={(attached[n.id] ?? 0) + (arriving[n.id] ?? 0)}
          readOnly={!!readOnly[n.id]}
          onNotice={setNotice}
          onError={setError}
          onRead={(a) => setReading({ attachment: a.id, name: a.name, page: 1, owner: a.note_id })}
        />
      )}
      {n.kind === "doc" && (
        <PdfSourceChip
          key={`source:${n.id}`}
          noteId={n.id}
          // The PDF it came from lives on another note, so any file that
          // arrives anywhere is worth a fresh look, as is a change to this note.
          version={filesMoved + (remote[n.id] ?? 0)}
          onOpen={(s) => setReading({ attachment: s.attachment, name: s.name, page: s.page, highlight: s.highlight, owner: s.owner })}
        />
      )}
      {n.kind === "doc" && (
        <ReferencePanel
          // Not the bare id: the editor below is keyed by it, and two
          // siblings with one key make React keep old panels on screen.
          key={`record:${n.id}`}
          noteId={n.id}
          version={(attached[n.id] ?? 0) + (remote[n.id] ?? 0)}
          readOnly={!!readOnly[n.id]}
          models={askClosed}
          onChanged={recordChanged}
        />
      )}
      {editorBody(n)}
    </>
    );

  // Sharing needs sync; a note you may only read is not yours to share.
  const canShare = (n: NoteSummary) => !!sync?.enabled && !readOnly[n.id];

  // How many changes sync brought to any note: a dashboard, a matrix, a
  // screening and a manuscript read their notes again when it goes up.
  const remoteTotal = Object.values(remote).reduce((sum, v) => sum + v, 0);
  // What those three watch: a change sync brought, or a note trashed,
  // restored or purged on this device.
  const sourcesTotal = remoteTotal + sourcesVersion;

  // An editor that loads its code on first use, with a spinner meanwhile.
  const lazily = (editor: ReactNode) => (
    <Suspense fallback={<Progress kind="circular" size={24} aria-label={t("workspace:loading")} style={{ margin: "auto" }} />}>
      {editor}
    </Suspense>
  );

  // What the editors of keyed notes (table, mind map, dashboard, code, matrix, screening, manuscript) all take.
  const keyedProps = (n: NoteSummary) => ({
    noteId: n.id,
    onSummary,
    remoteVersion: remote[n.id] ?? 0,
    readOnly: !!readOnly[n.id],
    onShare: canShare(n) ? () => setSharing(n) : undefined,
    onPlayground: () => setPeeking(n),
  });

  const editorBody = (n: NoteSummary) =>
    n.kind === "table" ? (
      lazily(<TableEditor key={n.id} {...keyedProps(n)} />)
    ) : n.kind === "code" ? (
      lazily(<CodeEditor key={n.id} {...keyedProps(n)} />)
    ) : n.kind === "mindmap" ? (
      lazily(
        <MindmapEditor
          key={n.id}
          {...keyedProps(n)}
          makeNote={(make) => {
            // Taken before the editor's saves and the conversion, so picking
            // another note meanwhile keeps the new one listed instead of
            // opening it. `null` means a save was refused and nothing was made.
            const still = stamp();
            return make().then((made) => {
              if (made) showMade(made.id, made.folder_id, (opened) => (opened ? t("tools:made") : t("tools:made_listed")), still);
            });
          }}
        />,
      )
    ) : n.kind === "dashboard" ? (
      lazily(
        <DashboardEditor
          key={n.id}
          {...keyedProps(n)}
          dataVersion={listVersion + remoteTotal}
          onOpenNote={(id) => void openFromAll(id)}
        />,
      )
    ) : n.kind === "matrix" ? (
      lazily(
        <MatrixEditor
          key={n.id}
          {...keyedProps(n)}
          // A row shows its article's title, key and year, read from that
          // article's note: a change sync brings to any note (the matrix's
          // own included) reads the matrix again.
          remoteVersion={sourcesTotal}
          models={askClosed}
          onOpenNote={(id) => void openFromAll(id)}
        />,
      )
    ) : n.kind === "screening" ? (
      lazily(
        <ScreeningEditor
          key={n.id}
          {...keyedProps(n)}
          // Like the matrix, a record shows its article's title, key and
          // year from that article's note: a change sync brings to any
          // note reads the screening again.
          remoteVersion={sourcesTotal}
          onOpenNote={(id) => void openFromAll(id)}
          onImported={() => void loadNotesRef.current()}
          // The new articles land in the screening's folder, whose import
          // dialog then lists them too until they are trashed.
          onLeft={(notes) => n.folder_id && addLeft(n.folder_id, notes)}
        />,
      )
    ) : n.kind === "manuscript" ? (
      lazily(
        <ManuscriptEditor
          key={n.id}
          {...keyedProps(n)}
          // A section shows its note's title and words: a change sync
          // brings to any note reads the manuscript again.
          remoteVersion={sourcesTotal}
          onOpenNote={(id) => void openFromAll(id)}
          // A new chapter is a new text note in the manuscript's folder.
          onChapterMade={() => void loadNotesRef.current()}
        />,
      )
    ) : n.kind === "canvas" ? (
      lazily(
        <CanvasEditor
          key={n.id}
          noteId={n.id}
          onSummary={onSummary}
          remoteVersion={remote[n.id] ?? 0}
          vaultVersion={sourcesTotal}
          onShare={canShare(n) ? () => setSharing(n) : undefined}
          onPlayground={() => setPeeking(n)}
          onOpenNote={(id) => void openLinked(id)}
          // A card's text note opens beside the board, in its own editor.
          noteEditor={(id, ro, saved) => (
            <DocEditor
              key={id}
              noteId={id}
              catalog={catalog}
              onSummary={(n) => {
                onSummary(n);
                saved(n);
              }}
              initialMode="edit"
              remoteVersion={remote[id] ?? 0}
              vaultVersion={sourcesTotal}
              folders={folders}
              readOnly={ro}
              onOpenNote={(other) => void openLinked(other)}
              // A note made from [[ or a citation in the panel joins the list.
              onReferenceMade={() => void loadNotesRef.current()}
            />
          )}
        />,
      )
    ) : (
      <DocEditor
        key={n.id}
        noteId={n.id}
        catalog={catalog}
        onSummary={onSummary}
        // A new note has nothing to preview: all the room goes to writing.
        initialMode={fresh.current.has(n.id) ? "edit" : "split"}
        remoteVersion={remote[n.id] ?? 0}
        vaultVersion={sourcesTotal}
        folders={folders}
        readOnly={!!readOnly[n.id]}
        onShare={canShare(n) ? () => setSharing(n) : undefined}
        onVoiceSetup={() => setVoiceOpen(true)}
        onTranslate={() => setTranslating(n)}
        onPlayground={() => setPeeking(n)}
        onNoteMade={(made) =>
          showMade(made.id, made.folder_id, (opened) => (opened ? t("tools:made") : t("tools:made_listed")))
        }
        onReferenceMade={() => void loadNotesRef.current()}
        tasksVersion={listVersion}
        onOpenNote={(id) => void openLinked(id)}
        attach={
          <>
            <CoverButton noteId={n.id} readOnly={!!readOnly[n.id]} onChanged={coversChanged} />
            <AttachPdfButton {...attachProps(n.id)} />
            <AttachImageButton {...attachProps(n.id)} />
          </>
        }
      />
    );

  // A note made from another (a translation, an "Assistente" draft) sits in
  // the original's folder. It is opened where the list already shows that
  // folder, else from all notes. Picking another note or place meanwhile
  // wins, and the notice then says where the new note is, not that it is
  // open; a list that could not be read opens nothing either. `still` is a
  // stamp taken when the work began (by default, now).
  function showMade(id: string, folder: string | null, notice: (opened: boolean) => string | null, still = stamp()) {
    if (!still()) {
      // This call may come from a render that is gone (the work began
      // before the person moved), so the list read is the current place's.
      void loadNotesRef.current(placeRef.current).then(() => setNotice(notice(false)));
      return;
    }
    const shows =
      place.kind === "all" ||
      (place.kind === "folder" && place.id === folder) ||
      (place.kind === "root" && folder === null);
    if (shows) {
      void loadNotes().then((listed) => {
        const opened = listed && still();
        if (opened) setSelected(id);
        setNotice(notice(opened));
      });
    } else {
      void openFromAll(id).then((opened) => setNotice(notice(opened)));
    }
  }

  showMadeRef.current = showMade;

  // Opens a linked note where it is now. The titles a link shows may be
  // older than a trash or a restore made on another device, so the vault
  // is asked again when the link is opened: a note in the trash opens from
  // there, any other from all notes (also when the question fails).
  function openLinked(id: string): Promise<boolean> {
    // The click is the pick: work that ends while the vault is asked does
    // not open over the link.
    moved();
    return api.noteLinkTitles([id]).then(
      ([found]) => openFromAll(id, found?.trashed ?? false),
      () => openFromAll(id),
    );
  }

  // Opens note `id` from all notes (or from the trash, for a `trashed`
  // one); true when it opened. Picking another note or place meanwhile
  // wins (the answer is then false). A note asked for in the trash that
  // the trash no longer lists was restored in between (on another device):
  // it opens from all notes.
  function openFromAll(id: string, trashed = false): Promise<boolean> {
    const all: Place = trashed ? { kind: "trash" } : { kind: "all" };
    const was = selectedRef.current;
    go(all);
    return loadNotes(all).then((listed) => {
      const opened = listed && placeRef.current === all && selectedRef.current === was;
      if (opened && trashed && !listedRef.current.some((n) => n.id === id)) {
        return openFromAll(id);
      }
      if (opened) {
        setSelected(id);
        // The note may already be the selected one, which does not close the library.
        setLibrary(false);
      }
      return opened;
    });
  }

  /** Moves `n` to a folder (or to none), asking for the password when the
   * folder it leaves needs it; `done` runs once it moved, if it is still the
   * last move. */
  const moves = useRef(0);
  const moveTo = (n: NoteSummary, folderId: string | null, done?: () => void) => {
    const mine = ++moves.current;
    // Put away by hand: empty or not, it was meant to stay.
    fresh.current.delete(n.id);
    leaving.current.delete(n.id);
    // An earlier move is no longer the last one, so its way back goes.
    setDropped(null);
    void guardedChange(n.title || t("sensitive:untitled"), async () => {
      const moved = await api.moveNote(n.id, folderId);
      // The open copy and the list's row take the new folder at once,
      // so the guard follows it.
      setOpenNote((open) => (open?.id === moved.id ? moved : open));
      setNotes((list) => replaced(list, moved));
      sourcesMoved();
      // One that ends after a later move began has no say in the notice.
      if (moves.current === mine) done?.();
      await loadNotesRef.current();
    });
  };

  /** A note of the list dropped on a folder: it moves there, with a way back. */
  const dropIn = (noteId: string, f: Folder) => {
    const n = notes.find((x) => x.id === noteId);
    if (!n || n.folder_id === f.id) return;
    moveTo(n, f.id, () =>
      setDropped({ text: t("workspace:moved_to", { folder: f.name }), back: () => moveTo(n, n.folder_id) }),
    );
  };

  /** Marks folder `f` sensitive, or takes the mark off. */
  const setFolderMark = (f: Folder, sensitive: boolean) =>
    guardedChange(f.name, async () => {
      const changed = await api.setFolderSensitive(f.id, sensitive);
      // Shown at once, so the notes below hide their words before
      // the reloads; a reload that fails is shown like the rest.
      setFolders((all) => replaced(all, changed));
      // What is open and quotes the notes below is read again.
      sourcesMoved();
      setFolders(await api.folders());
      await loadNotes();
    });

  return (
    <SensitiveOpenContext.Provider value={gate.open}>
    <SensitiveUnlockContext.Provider value={gate.unlock}>
    <div style={{ height: "100%", display: "grid", gridTemplateColumns: "240px 300px minmax(0, 1fr)", gridTemplateRows: "minmax(0, 1fr)" }}>
      <Sidebar
        folders={folders}
        place={place}
        onPlace={go}
        onNewFolder={(parentId) => setDialog({ kind: "new-folder", parentId })}
        onRenameFolder={(folder) =>
          setDialog({ kind: "rename-folder", folder })
        }
        onDeleteFolder={(folder) =>
          setDialog({ kind: "delete-folder", folder })
        }
        onFolderStyle={setStyling}
        onNoteDrop={dropIn}
        // One click would lock every note in it, and taking the mark off asks
        // for the password: said before, not after.
        onFolderSensitive={(f) => (f.sensitive ? void setFolderMark(f, false) : setDialog({ kind: "mark-folder", folder: f }))}
        onImportReferences={(folder) => setReferences({ mode: "import", folder })}
        onExportReferences={(folder) => setReferences({ mode: "export", folder })}
        onExportSite={setSiteFolder}
        onAddPdf={setAddingPdf}
        onLock={lock}
        onChangePassword={() => setPasswordOpen(true)}
        onSecurity={() => setSecurityOpen(true)}
        // Another device already changed the keys: this one joins them
        // instead of making a third set (which would split the vault).
        onRotateKeys={() => (sync?.account_closed ? setRelinkOpen(true) : setRotateOpen(true))}
        onSemantic={() => setSemanticOpen(true)}
        onAsk={() => setAskOpen(true)}
        onVoice={() => setVoiceOpen(true)}
        onMeeting={() => setMeetingOpen(true)}
        sync={sync}
        inboxCount={shares.length + handovers.length}
        onSync={() => setSyncOpen(true)}
        onInbox={() => setInboxOpen(true)}
        pomodoro={pomodoro.countdown}
      />
      {place.kind === "tasks" || place.kind === "today" || place.kind === "pomodoro" || place.kind === "review" || place.kind === "qr" || place.kind === "graph" ? (
        <div style={{ gridColumn: "2 / span 2", minWidth: 0, height: "100%", background: "var(--md-sys-color-surface-container-low)" }}>
          {place.kind === "tasks" ? (
            <TasksView version={listVersion} onOpenNote={(id) => void openFromAll(id)} />
          ) : place.kind === "today" ? (
            <TodayView version={listVersion} />
          ) : place.kind === "pomodoro" ? (
            <PomodoroView pomodoro={pomodoro} version={listVersion} />
          ) : place.kind === "review" ? (
            <ReviewView
              version={listVersion + readerClosed}
              // A card opens the PDF at its mark, as a note made from it does.
              onOpen={(c) => setReading({ attachment: c.attachment, name: c.file, page: c.page, highlight: c.id, owner: c.owner })}
            />
          ) : place.kind === "graph" ? (
            <GraphView folders={folders} version={sourcesTotal + graphVersion} onOpenNote={(id) => void openFromAll(id)} />
          ) : (
            <QrView />
          )}
        </div>
      ) : (
      <>
      <NoteList
        title={title}
        place={JSON.stringify(place)}
        notes={listed}
        covers={covers}
        snippets={snippets}
        byMeaning={byMeaning}
        pdfPages={pdfPages}
        images={imageHits}
        figures={figureHits}
        selectedId={selected}
        folders={folders}
        inTrash={place.kind === "trash"}
        canCreate={place.kind !== "trash" && place.kind !== "search"}
        onSelect={(id) => {
          setSelected(id);
          setLibrary(false);
        }}
        onCreate={create}
        library={showLibrary}
        onLibrary={libraryFolder !== undefined ? () => setLibrary((on) => !on) : undefined}
        onPin={(n) =>
          api.pinNote(n.id, !n.pinned).then(() => loadNotes(), fail)
        }
        onShare={setSharing}
        onSensitive={(n) =>
          void guardedChange(n.title || t("sensitive:untitled"), async () => {
            const changed = await api.setNoteSensitive(n.id, !n.sensitive);
            // The open copy and the list's row take the new mark at once,
            // even when the note was opened from outside the list.
            setOpenNote((open) => (open?.id === changed.id ? changed : open));
            setNotes((list) => replaced(list, changed));
            // A screening or a matrix on screen may show this note's text:
            // it is read again, by the mark as it stands now.
            sourcesMoved();
            await loadNotes();
          })
        }
        onMove={(n, folderId) => moveTo(n, folderId)}
        onTrash={(n) =>
          api.trashNote(n.id).then(() => {
            sourcesMoved();
            setLeftBehind((m) => withoutNote(m, n.id));
            if (selected === n.id) {
              setSelected(null);
              setOpenNote(null);
            }
            return loadNotes();
          }, movedThenFailed)
        }
        onRestore={(n) =>
          api.restoreNote(n.id).then(() => {
            sourcesMoved();
            return loadNotes();
          }, movedThenFailed)
        }
        onPurge={(note) => setDialog({ kind: "purge", note })}
      />
      {/* With every panel of a note open, this column scrolls; the window itself never does. */}
      <div style={{ minWidth: 0, height: "100%", display: "flex", flexDirection: "column", overflow: "hidden auto", background: "var(--md-sys-color-surface-container-low)" }}>
        {showLibrary ? (
          <LibraryView
            title={title}
            folder={libraryFolder}
            folders={folders}
            version={notesVersion}
            onOpen={(n) => {
              // An article of a folder inside this one is not in the list
              // beside the table, so it is opened from its own summary.
              setSelected(n.id);
              setOpenNote(n);
              setLibrary(false);
            }}
            semantic={semanticOpen}
            onSemantic={() => setSemanticOpen(true)}
            onClose={() => setLibrary(false)}
          />
        ) : openNote && place.kind !== "trash" ? (
          editorFor(openNote)
        ) : (
          <div style={{ margin: "auto", textAlign: "center", color: "var(--md-sys-color-on-surface-variant)", paddingLeft: 32, paddingRight: 32 }}>
            <p className="qn-text" style={{ fontWeight: 650, marginBottom: 4 }}>
              {place.kind === "trash"
                ? t("workspace:trash_no_edit")
                : t("workspace:no_note_open")}
            </p>
            <p className="qn-text" style={{ fontSize: 14 }}>
              {place.kind === "trash"
                ? t("workspace:trash_restore_hint")
                : t("workspace:empty_hint", { keys: keysLabel("CommandOrControl+KeyN") })}
            </p>
            {place.kind !== "trash" && (
              <Button variant="filled" icon="add" style={{ marginTop: 16 }} onClick={() => void newNote()}>
                {t("notes:new_note")}
              </Button>
            )}
          </div>
        )}
      </div>
      </>
      )}

      <NameDialog
        open={dialog?.kind === "new-folder"}
        title={t("workspace:new_folder")}
        confirm={t("workspace:create")}
        onClose={() => setDialog(null)}
        onSubmit={async (name) => {
          if (dialog?.kind !== "new-folder") return;
          try {
            const f = await api.createFolder(name, dialog.parentId);
            setFolders((list) => [...list, f]);
          } catch (e) {
            fail(e);
          }
          setDialog(null);
        }}
      />
      <NameDialog
        open={dialog?.kind === "rename-folder"}
        title={t("workspace:rename_folder")}
        initial={dialog?.kind === "rename-folder" ? dialog.folder.name : ""}
        confirm={t("workspace:save")}
        onClose={() => setDialog(null)}
        onSubmit={async (name) => {
          if (dialog?.kind !== "rename-folder") return;
          try {
            const f = await api.renameFolder(dialog.folder.id, name);
            setFolders((list) => list.map((x) => (x.id === f.id ? f : x)));
          } catch (e) {
            fail(e);
          }
          setDialog(null);
        }}
      />
      <ConfirmDialog
        open={dialog?.kind === "delete-folder"}
        title={t("workspace:delete_folder_title")}
        body={t("workspace:delete_folder_body")}
        confirm={t("workspace:delete_folder")}
        onClose={() => setDialog(null)}
        onConfirm={async () => {
          if (dialog?.kind !== "delete-folder") return;
          try {
            const gone = dialog.folder.id;
            await api.deleteFolder(gone);
            // A note open from this folder but off the list shown (another
            // folder was picked since) keeps a summary that names the folder.
            // Rust moved it to the top level, carrying the folder's guard as
            // its own mark: read that before the folder leaves the list, or
            // the window would take the note as open and leave its text up
            // when the drawer closes.
            const left = openNote?.folder_id === gone ? openNote.id : null;
            if (left) {
              const [now] = await api.noteLinkTitles([left]);
              setOpenNote((open) => (open?.id === left ? (now ?? null) : open));
            }
            setFolders(await api.folders());
            if (place.kind === "folder" && place.id === dialog.folder.id)
              go({ kind: "all" });
            else await loadNotes();
          } catch (e) {
            fail(e);
          }
          setDialog(null);
        }}
      />
      <ConfirmDialog
        open={dialog?.kind === "mark-folder"}
        destructive={false}
        title={dialog?.kind === "mark-folder" ? t("workspace:mark_folder_title", { folder: dialog.folder.name }) : ""}
        body={t("workspace:mark_folder_body")}
        confirm={t("workspace:mark_folder")}
        onClose={() => setDialog(null)}
        onConfirm={() => {
          if (dialog?.kind !== "mark-folder") return;
          setDialog(null);
          void setFolderMark(dialog.folder, true);
        }}
      />
      <ConfirmDialog
        open={dialog?.kind === "purge"}
        title={t("workspace:purge_title")}
        body={t("workspace:purge_body")}
        confirm={t("workspace:purge")}
        onClose={() => setDialog(null)}
        onConfirm={async () => {
          if (dialog?.kind !== "purge") return;
          try {
            await api.purgeNote(dialog.note.id);
            sourcesMoved();
            await loadNotes();
          } catch (e) {
            fail(e);
          }
          setDialog(null);
        }}
      />
      <FolderStyleDialog
        folder={styling}
        onClose={() => setStyling(null)}
        onSaved={(f) => setFolders((list) => list.map((x) => (x.id === f.id ? f : x)))}
      />
      <SiteDialog folder={siteFolder} onClose={() => setSiteFolder(null)} />
      <ReferencesDialog
        mode={references?.mode ?? "import"}
        folder={references?.folder ?? null}
        onClose={() => setReferences(null)}
        onImported={() => void loadNotes()}
        onChanged={(updated) => {
          // Notes Zotero updated: their open editors read the new record,
          // as after a change from another device. With no list (a failed
          // import, which may have updated notes before it stopped), the
          // open note reads itself again: a reread of an unchanged note is
          // harmless, a stale editor is not.
          const open = selectedRef.current;
          const reread = updated ?? (open ? [open] : []);
          if (reread.length > 0) setRemote((r) => bumped(r, reread));
          void loadNotes();
        }}
        left={references ? (leftBehind[references.folder.id] ?? []) : []}
        onLeft={addLeft}
        onOpenNote={(id) => {
          // All notes list it wherever it was moved since; the notice
          // says where the rest of the list still is.
          const folder = references?.folder;
          const others = folder ? (leftBehind[folder.id] ?? []).filter((n) => n.id !== id).length : 0;
          setReferences(null);
          go({ kind: "all" });
          setSelected(id);
          setLibrary(false);
          if (others > 0) setNotice(t("references:left_notes_still", { count: others }));
        }}
      />
      <PdfDialog
        folder={addingPdf}
        onClose={() => setAddingPdf(null)}
        onAdded={(r) => {
          setAttached((m) => bumped(m, [r.note.id]));
          if (r.new_note) void loadNotes();
        }}
        onChanged={() => void loadNotes()}
        onRecordChanged={recordChanged}
        onOpenNote={(id, trashed) => {
          setAddingPdf(null);
          go(trashed ? { kind: "trash" } : { kind: "all" });
          setSelected(id);
          setLibrary(false);
        }}
      />
      <SyncDialog
        open={syncOpen}
        info={sync}
        usage={usage}
        onClose={() => setSyncOpen(false)}
        onChange={takeSync}
        onTrust={() => {
          setSyncOpen(false);
          setTrustOpen(true);
        }}
        onRelink={() => {
          setSyncOpen(false);
          setRelinkOpen(true);
        }}
      />
      <TrustDialog
        open={trustOpen}
        online={sync?.state === "online"}
        devices={devices}
        onClose={() => setTrustOpen(false)}
      />
      <ShareDialog
        note={sharing}
        online={sync?.state === "online"}
        version={membersVersion}
        onClose={() => setSharing(null)}
      />
      <InboxDialog
        open={inboxOpen}
        shares={shares}
        handovers={handovers}
        online={sync?.state === "online"}
        onClose={() => setInboxOpen(false)}
        onAnswered={(accepted) => {
          // Each list shows as soon as its own read ends: one that fails
          // does not hold back the other.
          void Promise.allSettled([readShares(), readHandovers()]).then(([left, moved]) => {
            for (const r of [left, moved]) if (r.status === "rejected") fail(r.reason);
            // Nothing else waiting: back to the note just accepted. A read
            // that failed, or was overtaken by a newer one, decides nothing.
            if (
              left.status === "fulfilled" &&
              moved.status === "fulfilled" &&
              left.value?.length === 0 &&
              moved.value?.length === 0
            )
              setInboxOpen(false);
          });
          if (accepted) {
            go({ kind: "all" });
            setSelected(accepted);
            setLibrary(false);
            void loadNotes();
          }
        }}
      />
      <SemanticDialog open={semanticOpen} onClose={() => setSemanticOpen(false)} />
      <VoiceDialog open={voiceOpen} onClose={() => setVoiceOpen(false)} />
      <MeetingDialog
        open={meetingOpen}
        onClose={() => setMeetingOpen(false)}
        onChanged={meeting.refresh}
        // The minutes open like any new note, and the window steps aside.
        // The stamp is taken when the summary starts: picking another note
        // or place while the model writes keeps the minutes listed (with a
        // notice) instead of opening them over what the person chose.
        onMinutesStart={() => {
          const still = stamp();
          return (made) => {
            setMeetingOpen(false);
            showMade(
              made.id,
              made.folder_id,
              (opened) => (opened ? t("meeting:minutes_made") : t("meeting:minutes_made_listed")),
              still,
            );
          };
        }}
      />
      {meeting.now && (
        <MeetingBanner
          now={meeting.now}
          onOpen={() => setMeetingOpen(true)}
          stopping={meetingStopping}
          // Stopped here, the notice says whether the sound was kept; a
          // refused stop (sound not all kept) shows why. No meeting stopped
          // (another window stopped it first) says nothing.
          onStop={() => {
            if (meetingStopping) return;
            setMeetingStopping(true);
            void api
              .meetingStop()
              .then(
                (m) => {
                  if (m) setNotice(m.kept ? t("meeting:stopped_kept", { time: clock(m.seconds) }) : t("meeting:stopped_discarded"));
                },
                (e) => fail(e),
              )
              .finally(() => {
                setMeetingStopping(false);
                meeting.refresh();
              });
          }}
        />
      )}
      <AskDialog
        open={askOpen}
        onClose={() => {
          setAskOpen(false);
          setAskClosed((c) => c + 1);
        }}
        onOpenNote={(id) => {
          go({ kind: "all" });
          setSelected(id);
          // The note may be the one already selected, which the effect on
          // `selected` would not see.
          setLibrary(false);
        }}
      />
      <PlaygroundDialog noteId={peeking?.id ?? null} kind={peeking?.kind ?? "doc"} onClose={() => setPeeking(null)} />
      <TranslateDialog
        note={translating}
        onClose={() => setTranslating(null)}
        onDone={(id, kept) => {
          const folder = translating?.folder_id ?? null;
          setTranslating(null);
          showMade(id, folder, (opened) => doneNotice(t, kept, opened));
        }}
      />
      <UpdateCard updates={updates} />
      <SecurityDialog updates={updates} open={securityOpen} onClose={() => setSecurityOpen(false)} onDeleted={onDeleted} />
      <ChangePasswordDialog
        open={passwordOpen}
        onClose={() => setPasswordOpen(false)}
        onChanged={() => {
          setPasswordOpen(false);
          setNotice(t("workspace:password_changed"));
        }}
      />
      <RotateKeysDialog
        open={rotateOpen}
        onClose={() => setRotateOpen(false)}
        onDone={() => {
          setRotateOpen(false);
          setNotice(t("keys:changed"));
          api.syncInfo().then(takeSync, () => undefined);
        }}
      />
      <RelinkDialog
        open={relinkOpen}
        onClose={() => setRelinkOpen(false)}
        onDone={(left) => {
          setRelinkOpen(false);
          setNotice(carryNotice(left, t));
          api.syncInfo().then(takeSync, () => undefined);
          void loadNotes();
        }}
      />
      {reading && (
        <Suspense fallback={null}>
          <PdfReader
            key={`${reading.attachment}:${reading.page}:${reading.highlight ?? ""}`}
            target={reading}
            // Until the answer comes, marks can't be made or removed.
            readOnly={reading.owner ? (readOnly[reading.owner] ?? "unknown") : false}
            // A mark made or removed on another device changes the note
            // holding the marks: the reader reads them again.
            revision={reading.owner ? (remote[reading.owner] ?? 0) : 0}
            // The review cards live in the account's task list: a sync that
            // brought a change there reads which marks are cards again.
            cardsVersion={tasksVersion}
            onClose={closeReader}
            onOpenNote={(id) => {
              closeReader();
              void openFromAll(id);
            }}
            // A mark made a note: show it in the list if the list is where it went.
            onNoteMade={() => void loadNotes()}
          />
        </Suspense>
      )}
      <Snackbar
        open={!!notice}
        autoHideDuration={5000}
        onClose={() => setNotice(null)}
      >
        <Alert severity="success" variant="filled" onClose={() => setNotice(null)}>
          {notice}
        </Alert>
      </Snackbar>
      <Snackbar open={!!dropped} autoHideDuration={8000} onClose={() => setDropped(null)}>
        <Alert severity="success" onClose={() => setDropped(null)}>
          <span style={{ display: "flex", alignItems: "center", gap: 8 }}>
            {dropped?.text}
            {/* No taller than the words, so the notice's icon stays beside them. */}
            <Button
              style={{ marginBlock: -8 }}
              onClick={() => {
                dropped?.back();
                setDropped(null);
              }}
            >
              {t("workspace:undo")}
            </Button>
          </span>
        </Alert>
      </Snackbar>
      <Snackbar
        open={!!error}
        autoHideDuration={6000}
        onClose={() => setError(null)}
      >
        <Alert severity="error" variant="filled" onClose={() => setError(null)}>
          {error}
        </Alert>
      </Snackbar>
      <Dialog open={asking !== null} onClose={() => ask(null)} aria-label={t("sensitive:lock_title")}>
        {asking && (
          <SensitiveLock
            title={asking.title}
            intro={t("sensitive:change_intro")}
            unlock={async (password) => {
              const request = asking;
              await gate.unlock(password);
              // Dismissed or replaced while the password was checked: the
              // drawer is open, but the change waits for the person again.
              if (askingNow.current !== request) return;
              ask(null);
              await guardedChange(request.title, request.change);
            }}
          />
        )}
      </Dialog>
    </div>
    </SensitiveUnlockContext.Provider>
    </SensitiveOpenContext.Provider>
  );
}

/** A change Rust refused for a closed drawer, waiting for the password:
 * named by the note or folder it is about. */
interface PendingChange {
  title: string;
  change: () => Promise<void>;
}

/** `list` with the item of the same id as `changed` swapped for it, in place. */
function replaced<T extends { id: string }>(list: T[], changed: T): T[] {
  return list.map((x) => (x.id === changed.id ? changed : x));
}

/** The fields of `n` that decide whether it is guarded. */
function guardOf(n: NoteSummary): Pick<NoteSummary, "folder_id" | "sensitive" | "guarded"> {
  return { folder_id: n.folder_id, sensitive: n.sensitive, guarded: n.guarded };
}

/**
 * The list with an edited note's new summary in place, moved to the top of
 * its pinned or unpinned group. A note the list does not show (one opened
 * from the library, out of a folder inside this one, or left open from
 * another place) stays out of it, as a reload would leave it.
 */
export function withSummary(list: NoteSummary[], n: NoteSummary): NoteSummary[] {
  if (!list.some((x) => x.id === n.id)) return list;
  const rest = list.filter((x) => x.id !== n.id);
  const pinned = rest.filter((x) => x.pinned);
  const others = rest.filter((x) => !x.pinned);
  return n.pinned ? [n, ...pinned, ...others] : [...pinned, n, ...others];
}

/** `counts` with each of `ids` one higher: a note's counter moving tells its
 * open editor (or record panel) to read the note again. */
function bumped(counts: Record<string, number>, ids: readonly string[]): Record<string, number> {
  const n = { ...counts };
  for (const id of ids) n[id] = (n[id] ?? 0) + 1;
  return n;
}

/** The lists of notes left by imports, without the note `id`; the same object when
 * no list had it, and a folder left with none drops out. */
function withoutNote(lists: Record<string, LeftNote[]>, id: string): Record<string, LeftNote[]> {
  let changed = false;
  const out: Record<string, LeftNote[]> = {};
  for (const [folder, notes] of Object.entries(lists)) {
    const kept = notes.filter((n) => n.id !== id);
    if (kept.length !== notes.length) changed = true;
    if (kept.length > 0) out[folder] = kept;
  }
  return changed ? out : lists;
}

/** The server and account a reading of the space used belongs to, or null
 * with sync off: two readings with the same identity are for the same meter. */
function usageIdentity(i: Pick<SyncInfo, "enabled" | "server" | "share_code">): string | null {
  return i.enabled ? `${i.server ?? ""}\n${i.share_code}` : null;
}
