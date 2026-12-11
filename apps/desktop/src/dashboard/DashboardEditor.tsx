// The dashboard note's editor (phase 11, deliverable 1c): blocks laid in
// reading order on a 12-column grid, each as wide and tall as it says,
// saved block by block in the vault (crates/qn-core/src/dashboard.rs).
//
// A block shows another note, the newest notes of a folder, the open tasks
// of the week ahead or one number. What it shows is read fresh from the
// notes and the task list each time the board opens or sync brings news;
// only the layout and what each block points to are stored.
//
// The keyboard does what the mouse does: on a focused block, Alt with the
// left or right arrow moves it, Alt+Shift with an arrow changes its width
// or height, Delete removes it. The gear opens the block's options.
//
// Analogy: a cork board of index cards in a row. Each card says how big it
// is and where to look; the board pins them in order, row after row, and
// never stacks one card on another.
import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Alert, Button, Icon, IconButton, Menu, MenuItem, Select, Tooltip, type IconName } from "../ui";
import { NoteLoading } from "../components/NoteLoading";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useAlive } from "../lib/alive";
import { newId } from "../lib/newId";
import { useOrderedView } from "../lib/useOrderedView";
import { useDayLabel, useTaskList } from "../lib/taskList";
import { useT } from "../i18n";
import { PlaygroundButton, ShareButton } from "../components/ShareButton";
import { TitleField } from "../components/TitleField";
import type {
  BlockKind,
  BlockSource,
  CountKind,
  DashBlock,
  DashboardOp,
  DashboardView,
  Folder,
  NoteSummary,
  Task,
} from "../lib/types";
import {
  COUNTS,
  KINDS,
  LIST_MAX,
  LIST_MIN,
  MAX_BLOCKS,
  MAX_BLOCK_TITLE,
  MAX_TITLE,
  applyOp,
  countOf,
  newestNotes,
  resizeOp,
  shiftOp,
  weekTasks,
} from "./model";

/** The icon each kind of block wears. */
const KIND_ICON: Record<BlockKind, IconName> = {
  note: "description",
  list: "notes",
  tasks: "task_alt",
  counter: "function",
};

/** The list sizes the options offer (the vault takes any from 3 to 20). */
const LIMITS = [3, 5, 10, 15, LIST_MAX];

/** The notes and folders the blocks read, and the last error reading them. */
function useVaultLists(version: number) {
  const api = useApi();
  const alive = useAlive();
  const [notes, setNotes] = useState<NoteSummary[]>([]);
  const [folders, setFolders] = useState<Folder[]>([]);
  const [error, setError] = useState<string | null>(null);
  // Reads can come back out of order: only the newest may show.
  const reads = useRef(0);
  useEffect(() => {
    const read = ++reads.current;
    Promise.all([api.notes(null), api.folders()]).then(
      ([n, f]) => {
        if (!alive.current || read !== reads.current) return;
        setNotes(n);
        setFolders(f);
        setError(null);
      },
      (e: unknown) => alive.current && read === reads.current && setError(errorText(e)),
    );
  }, [api, alive, version]);
  return { notes, folders, error };
}

/** The dashboard of note `noteId`. Another device's change to it comes in
 * when `remoteVersion` goes up; `dataVersion` goes up when sync brought
 * news of other notes or tasks, which the blocks then read again.
 * `readOnly` shows it without letting anything change. `onOpenNote` opens
 * a note a block points to. */
export function DashboardEditor({
  noteId,
  onSummary,
  remoteVersion = 0,
  dataVersion = 0,
  readOnly = false,
  onShare,
  onPlayground,
  onOpenNote,
}: {
  noteId: string;
  onSummary: (n: NoteSummary) => void;
  remoteVersion?: number;
  dataVersion?: number;
  readOnly?: boolean;
  onShare?: () => void;
  onPlayground?: () => void;
  onOpenNote?: (id: string) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const read = useCallback((id: string) => api.dashboardRead(id), [api]);
  const apply = useCallback((id: string, ops: DashboardOp[]) => api.dashboardApply(id, ops), [api]);
  const { view, error, setError, write, refused, discard } = useOrderedView<DashboardView, DashboardOp>({
    noteId,
    read,
    apply,
    applyOp,
    onSummary,
    remoteVersion,
  });
  const lists = useVaultLists(dataVersion);
  const tasks = useTaskList(dataVersion);
  const [open, setOpen] = useState<string | null>(null);
  const [adding, setAdding] = useState<HTMLElement | null>(null);
  const blocks = useRef(new Map<string, HTMLDivElement>());
  // The block focus should go to once it is drawn: a new block, or one the
  // keyboard moved (React may rebuild its element when the order changes).
  const follow = useRef<string | null>(null);

  useEffect(() => {
    if (follow.current === null) return;
    const el = blocks.current.get(follow.current);
    if (!el) return;
    follow.current = null;
    el.focus();
  }, [view]);

  useEffect(() => {
    // A dashboard that turns read-only closes the options, which the vault
    // would refuse anyway.
    if (readOnly) setOpen(null);
  }, [readOnly]);

  if (!view) {
    return <NoteLoading error={error} label={t("dashboard:loading")} />;
  }

  /** Adds a block of `kind` at the end and opens its options. */
  const add = (kind: BlockKind) => {
    if (view.blocks.length >= MAX_BLOCKS) return setError(t("dashboard:full", { max: MAX_BLOCKS }));
    const id = newId();
    write([{ op: "addBlock", id, kind, after: view.blocks.at(-1)?.id }]);
    follow.current = id;
    setOpen(kind === "tasks" ? null : id);
  };
  /** Runs `op` when there is one, keeping focus on block `id`. */
  const run = (id: string, op: DashboardOp | null) => {
    if (!op) return;
    follow.current = id;
    write([op]);
  };
  const remove = (id: string) => {
    const at = view.blocks.findIndex((b) => b.id === id);
    const next = view.blocks[at + 1] ?? view.blocks[at - 1];
    write([{ op: "removeBlock", id }]);
    follow.current = next?.id ?? null;
    if (open === id) setOpen(null);
  };

  /** The block shortcuts, pressed on block `id` itself (not on a field in it). */
  const onKey = (e: KeyboardEvent<HTMLDivElement>, id: string) => {
    if (readOnly || e.target !== e.currentTarget) return;
    const horizontal = e.key === "ArrowLeft" || e.key === "ArrowRight";
    const vertical = e.key === "ArrowUp" || e.key === "ArrowDown";
    const by = e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 1;
    if (e.altKey && e.shiftKey && (horizontal || vertical)) {
      e.preventDefault();
      run(id, resizeOp(view, id, horizontal ? by : 0, vertical ? by : 0));
    } else if (e.altKey && horizontal) {
      e.preventDefault();
      run(id, shiftOp(view, id, by));
    } else if (e.key === "Delete") {
      e.preventDefault();
      remove(id);
    }
  };

  return (
    <div className="qn-dash-editor">
      <div className="qn-dash-bar">
        <TitleField
          className="qn-dash-title"
          value={view.title}
          readOnly={readOnly}
          maxLength={MAX_TITLE}
          placeholder={t("dashboard:title_placeholder")}
          label={t("dashboard:title_label")}
          onCommit={(title) => write([{ op: "setTitle", title }])}
        />
        {!readOnly && (
          <Tooltip title={t("dashboard:add_hint")}>
            <Button variant="tonal" icon="add" onClick={(e) => setAdding(e.currentTarget)}>
              {t("dashboard:add")}
            </Button>
          </Tooltip>
        )}
        {onPlayground && <PlaygroundButton onClick={onPlayground} />}
        {onShare && <ShareButton onClick={onShare} />}
      </div>
      <Menu anchor={adding} open={!!adding} onClose={() => setAdding(null)} aria-label={t("dashboard:add")}>
        {KINDS.map((k) => (
          <MenuItem key={k} icon={KIND_ICON[k]} supporting={t(`dashboard:kind_${k}_hint`)} onClick={() => add(k)}>
            {t(`dashboard:kind_${k}`)}
          </MenuItem>
        ))}
      </Menu>
      {!readOnly && view.blocks.length > 0 && <p className="qn-dash-hint">{t("dashboard:hint")}</p>}
      {(error ?? lists.error ?? tasks.error) && (
        <Alert
          severity="error"
          onClose={() => {
            setError(null);
            tasks.setError(null);
          }}
        >
          {error ?? lists.error ?? tasks.error}
        </Alert>
      )}
      {/* Stays until closed, whatever other message comes and goes, since
          closing it is how the person discards the refused change. */}
      {refused && (
        <Alert severity="warning" onClose={() => void discard()}>
          {t("dashboard:refused")}
        </Alert>
      )}
      <div className="qn-dash-scroll">
        {view.blocks.length === 0 ? (
          <p className="qn-dash-empty">{t("dashboard:empty")}</p>
        ) : (
          <div className="qn-dash-grid" role="list" aria-label={view.title || t("dashboard:title_placeholder")}>
            {view.blocks.map((b, i) => {
              const name = b.title || t(`dashboard:kind_${b.kind}`);
              return (
                <div
                  key={b.id}
                  ref={(el) => {
                    if (el) blocks.current.set(b.id, el);
                    else blocks.current.delete(b.id);
                  }}
                  role="listitem"
                  tabIndex={0}
                  aria-label={name}
                  className="qn-dash-block"
                  style={{ gridColumn: `span ${b.w}`, gridRow: `span ${b.h}` }}
                  onKeyDown={(e) => onKey(e, b.id)}
                >
                  <div className="qn-dash-head">
                    <Icon name={KIND_ICON[b.kind]} size={18} />
                    <span className="qn-dash-name">{name}</span>
                    {!readOnly && (
                      <IconButton
                        // A new button for each state, so its name is read
                        // anew wherever the label is copied inside it.
                        key={open === b.id ? "close" : "open"}
                        size="small"
                        icon={open === b.id ? "close" : "settings"}
                        label={open === b.id ? t("dashboard:settings_close") : t("dashboard:settings")}
                        onClick={() => setOpen(open === b.id ? null : b.id)}
                      />
                    )}
                  </div>
                  {open === b.id ? (
                    <BlockOptions
                      block={b}
                      first={i === 0}
                      last={i === view.blocks.length - 1}
                      self={noteId}
                      notes={lists.notes}
                      folders={lists.folders}
                      onTitle={(title) => write([{ op: "setBlockTitle", id: b.id, title }])}
                      onSource={(source) => write([{ op: "setSource", id: b.id, source }])}
                      onShift={(by) => run(b.id, shiftOp(view, b.id, by))}
                      onResize={(dw, dh) => run(b.id, resizeOp(view, b.id, dw, dh))}
                      onRemove={() => remove(b.id)}
                    />
                  ) : (
                    <BlockBody
                      block={b}
                      self={noteId}
                      notes={lists.notes}
                      tasks={tasks.list?.tasks ?? []}
                      today={tasks.today}
                      onOpenNote={onOpenNote}
                    />
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
      <p className="qn-dash-count">{t("dashboard:count", { count: view.blocks.length })}</p>
    </div>
  );
}

/** A button that opens note `n`, with its title and, when asked, its excerpt. */
function NoteLink({ n, excerpt, onOpenNote }: { n: NoteSummary; excerpt?: boolean; onOpenNote?: (id: string) => void }) {
  const { t } = useT();
  const title = n.title || t("dashboard:note_untitled");
  return (
    <button
      type="button"
      className="qn-dash-link"
      disabled={!onOpenNote}
      aria-label={t("dashboard:open_note", { title })}
      onClick={() => onOpenNote?.(n.id)}
    >
      <span className="qn-dash-link-title">{title}</span>
      {excerpt && n.excerpt && <span className="qn-dash-link-excerpt">{n.excerpt}</span>}
    </button>
  );
}

/** What block `b` shows, read from the notes and tasks as they stand. */
function BlockBody({
  block: b,
  self,
  notes,
  tasks,
  today,
  onOpenNote,
}: {
  block: DashBlock;
  self: string;
  notes: NoteSummary[];
  tasks: Task[];
  today: string;
  onOpenNote?: (id: string) => void;
}) {
  const { t } = useT();
  const dayLabel = useDayLabel();
  if ("note" in b.source) {
    const id = b.source.note;
    if (id === null) return <p className="qn-dash-quiet">{t("dashboard:pick_note")}</p>;
    const n = notes.find((x) => x.id === id);
    if (!n) return <p className="qn-dash-quiet">{t("dashboard:note_gone")}</p>;
    return <NoteLink n={n} excerpt onOpenNote={onOpenNote} />;
  }
  if ("folder" in b.source) {
    const shown = newestNotes(notes, b.source.folder, b.source.limit, self);
    if (shown.length === 0) return <p className="qn-dash-quiet">{t("dashboard:list_empty")}</p>;
    return (
      <ul className="qn-dash-items">
        {shown.map((n) => (
          <li key={n.id}>
            <NoteLink n={n} onOpenNote={onOpenNote} />
          </li>
        ))}
      </ul>
    );
  }
  if ("count" in b.source) {
    const kind = b.source.count;
    return (
      <div className="qn-dash-number">
        <strong>{countOf(kind, notes, tasks, today).toLocaleString()}</strong>
        <span>{t(`dashboard:count_${kind}`)}</span>
      </div>
    );
  }
  const week = weekTasks(tasks, today);
  if (week.length === 0) return <p className="qn-dash-quiet">{t("dashboard:tasks_empty")}</p>;
  return (
    <ul className="qn-dash-items">
      {week.map((task) => {
        const late = !!task.due && task.due < today;
        return (
          <li key={task.id} className="qn-dash-task">
            <span className="qn-dash-task-title">{task.title}</span>
            <span className={late ? "qn-dash-task-day qn-dash-late" : "qn-dash-task-day"}>
              {late ? t("dashboard:late") : dayLabel(task.due!, today)}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

/** Block `b`'s options: its name, what it reads, its place and size, and removal. */
function BlockOptions({
  block: b,
  first,
  last,
  self,
  notes,
  folders,
  onTitle,
  onSource,
  onShift,
  onResize,
  onRemove,
}: {
  block: DashBlock;
  first: boolean;
  last: boolean;
  self: string;
  notes: NoteSummary[];
  folders: Folder[];
  onTitle: (title: string) => void;
  onSource: (source: BlockSource) => void;
  onShift: (by: -1 | 1) => void;
  onResize: (dw: number, dh: number) => void;
  onRemove: () => void;
}) {
  const { t } = useT();
  const s = b.source;
  return (
    <div className="qn-dash-options">
      <TitleField
        className="qn-dash-field"
        value={b.title}
        maxLength={MAX_BLOCK_TITLE}
        placeholder={t("dashboard:block_title_placeholder")}
        label={t("dashboard:block_title")}
        onCommit={onTitle}
      />
      {"note" in s && (
        <Select
          dense
          label={t("dashboard:source_note")}
          value={s.note ?? ""}
          options={[
            { value: "", label: t("dashboard:source_none") },
            ...notes
              .filter((n) => n.id !== self)
              .map((n) => ({ value: n.id, label: n.title || t("dashboard:note_untitled") }))
              .sort((a, z) => a.label.localeCompare(z.label)),
          ]}
          onChange={(v) => onSource({ note: v || null })}
        />
      )}
      {"folder" in s && (
        <>
          <Select
            dense
            label={t("dashboard:source_folder")}
            value={s.folder ?? ""}
            options={[
              { value: "", label: t("dashboard:source_all") },
              ...folders.map((f) => ({ value: f.id, label: f.name })).sort((a, z) => a.label.localeCompare(z.label)),
            ]}
            onChange={(v) => onSource({ folder: v || null, limit: s.limit })}
          />
          <Select
            dense
            label={t("dashboard:source_limit")}
            value={String(s.limit)}
            options={[...new Set([...LIMITS, s.limit])]
              .filter((n) => n >= LIST_MIN && n <= LIST_MAX)
              .sort((a, z) => a - z)
              .map((n) => ({ value: String(n), label: String(n) }))}
            onChange={(v) => onSource({ folder: s.folder, limit: Number(v) })}
          />
        </>
      )}
      {"count" in s && (
        <Select<CountKind>
          dense
          label={t("dashboard:source_count")}
          value={s.count}
          options={COUNTS.map((c) => ({ value: c, label: t(`dashboard:count_${c}`) }))}
          onChange={(count) => onSource({ count })}
        />
      )}
      <div className="qn-dash-tools">
        <IconButton size="small" icon="chevron_left" label={t("dashboard:earlier")} disabled={first} onClick={() => onShift(-1)} />
        <IconButton size="small" icon="chevron_right" label={t("dashboard:later")} disabled={last} onClick={() => onShift(1)} />
        <IconButton size="small" icon="remove" label={t("dashboard:narrower")} disabled={b.w <= 1} onClick={() => onResize(-1, 0)} />
        <IconButton size="small" icon="add" label={t("dashboard:wider")} disabled={b.w >= 12} onClick={() => onResize(1, 0)} />
        <IconButton size="small" icon="keyboard_arrow_up" label={t("dashboard:shorter")} disabled={b.h <= 1} onClick={() => onResize(0, -1)} />
        <IconButton size="small" icon="keyboard_arrow_down" label={t("dashboard:taller")} disabled={b.h >= 6} onClick={() => onResize(0, 1)} />
        <span className="qn-dash-size">{t("dashboard:size", { w: b.w, h: b.h })}</span>
        <IconButton size="small" icon="delete" label={t("dashboard:remove")} onClick={onRemove} />
      </div>
    </div>
  );
}
