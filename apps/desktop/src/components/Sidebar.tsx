import { useMemo, useState, type DragEvent, type KeyboardEvent, type MouseEvent } from "react";
import { Badge, Icon, IconButton, List, ListItem, Menu, MenuItem, Tooltip } from "../ui";
import type { Folder, SyncInfo } from "../lib/types";
import { syncLabel } from "./SyncDialog";
import { LanguageMenu } from "./LanguagePicker";
import { getLocale, useT } from "../i18n";
import { FolderIcon } from "./FolderIcon";
import { carriesNote, droppedNote } from "../lib/noteDrag";
import { type Countdown, formatClock, useMsLeft } from "../lib/pomodoro";

/** What the middle and right columns show: a list of notes, or one of the
 * planning tabs (Today, Tasks, Pomodoro). */
export type Place = { kind: "all" } | { kind: "root" } | { kind: "folder"; id: string } | { kind: "trash" } | { kind: "search"; query: string } | { kind: "tasks" } | { kind: "today" } | { kind: "pomodoro" } | { kind: "review" } | { kind: "qr" } | { kind: "graph" };

export interface TreeNode {
  folder: Folder;
  children: TreeNode[];
}

/** Builds the folder tree; orphans (parent missing) go to the top level. */
function buildTree(folders: Folder[], locale: string = getLocale()): TreeNode[] {
  const byId = new Map(folders.map((f) => [f.id, { folder: f, children: [] as TreeNode[] }]));
  const roots: TreeNode[] = [];
  for (const node of byId.values()) {
    const parent = node.folder.parent_id ? byId.get(node.folder.parent_id) : undefined;
    (parent ? parent.children : roots).push(node);
  }
  const sort = (list: TreeNode[]) => {
    list.sort((a, b) => a.folder.sort - b.folder.sort || a.folder.name.localeCompare(b.folder.name, locale));
    list.forEach((n) => sort(n.children));
  };
  sort(roots);
  return roots;
}

export interface SidebarProps {
  folders: Folder[];
  place: Place;
  onPlace: (p: Place) => void;
  onNewFolder: (parentId: string | null) => void;
  onRenameFolder: (f: Folder) => void;
  onDeleteFolder: (f: Folder) => void;
  /** "Ícone e cor…" in a folder's menu. */
  onFolderStyle?: (f: Folder) => void;
  /** A note of the list was dropped on a folder. */
  onNoteDrop?: (noteId: string, f: Folder) => void;
  /** "Marcar como sensível" in a folder's menu (phase 20, 8b). */
  onFolderSensitive?: (f: Folder) => void;
  /** "Importar referências" and "Exportar referências" in a folder's menu. */
  onImportReferences?: (f: Folder) => void;
  /** "Adicionar PDF": an article's PDF on a reference note in the folder. */
  onAddPdf?: (f: Folder) => void;
  onExportReferences?: (f: Folder) => void;
  /** "Exportar como site": chosen text notes as a static site (phase 19). */
  onExportSite?: (f: Folder) => void;
  onLock: () => void;
  onChangePassword?: () => void;
  /** Opens "Segurança": this device's protections, such as the close when unused. */
  onSecurity?: () => void;
  /** Changes the master key, the identity and the 24 words. */
  onRotateKeys?: () => void;
  onSemantic?: () => void;
  onAsk?: () => void;
  /** Opens the "Voz" dialog (Whisper model and language). */
  onVoice?: () => void;
  /** Opens "Reunião" (phase 20, deliverable 5). */
  onMeeting?: () => void;
  sync?: SyncInfo | null;
  inboxCount?: number;
  onSync?: () => void;
  onInbox?: () => void;
  /** The Pomodoro's phase on the clock, shown as time left by its item. */
  pomodoro?: Countdown;
}

/** Time left on the Pomodoro's clock, beside its item, ticking while it runs. */
function ClockLeft({ countdown }: { countdown: Countdown }) {
  const { t } = useT();
  const left = formatClock(useMsLeft(countdown));
  const paused = !!countdown && "pausedLeft" in countdown;
  return (
    <span className="qn-caption qn-muted" style={{ fontVariantNumeric: "tabular-nums" }} aria-label={paused ? t("sidebar:pomodoro_paused", { left }) : t("sidebar:pomodoro_left", { left })}>
      {left}
    </span>
  );
}

/** The cloud icon that says how sync stands: off, online, connecting or offline. */
function SyncIcon({ info }: { info: SyncInfo | null | undefined }) {
  if (!info || info.state === "off") return <Icon name="cloud" />;
  if (info.state === "online") return <Icon name="cloud_done" style={{ color: "var(--qn-math)" }} />;
  if (info.state === "connecting") return <Icon name="cloud_sync" />;
  return <Icon name="cloud_off" style={{ color: "var(--qn-warning, #a86a00)" }} />;
}

/** The left column: search, all notes and the trash, the folder tree with each
 * folder's menu, and the menus for sync, the assistant's tools and the vault's security. */
export function Sidebar({ folders, place, onPlace, onNewFolder, onRenameFolder, onDeleteFolder, onFolderStyle, onNoteDrop, onFolderSensitive, onImportReferences, onExportReferences, onExportSite, onAddPdf, onLock, onChangePassword, onSecurity, onRotateKeys, onSemantic, onAsk, onVoice, onMeeting, sync, inboxCount = 0, onSync, onInbox, pomodoro = null }: SidebarProps) {
  const { t, locale } = useT();
  const tree = useMemo(() => buildTree(folders, locale), [folders, locale]);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const [menu, setMenu] = useState<{ el: HTMLElement; folder: Folder } | null>(null);
  // The folder a carried note is over now.
  const [over, setOver] = useState<string | null>(null);
  const [query, setQuery] = useState(place.kind === "search" ? place.query : "");

  const toggle = (id: string) =>
    setOpen((s) => {
      const n = new Set(s);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });

  // The arrow takes room only when some folder opens; without one, the
  // folders line up with the places above them.
  const nested = tree.some((n) => n.children.length > 0);

  const renderNode = (node: TreeNode, depth: number) => {
    const id = node.folder.id;
    const selected = place.kind === "folder" && place.id === id;
    const isOpen = open.has(id);
    return (
      <div key={id}>
        <ListItem
          dense
          selected={selected}
          indent={depth * 12}
          className={over === id ? "qn-drop-here" : undefined}
          onClick={() => onPlace({ kind: "folder", id })}
          onDragOver={(e: DragEvent<HTMLElement>) => {
            if (!onNoteDrop || !carriesNote(e)) return;
            e.preventDefault();
            e.dataTransfer.dropEffect = "move";
            if (over !== id) setOver(id);
          }}
          onDragLeave={(e: DragEvent<HTMLElement>) => {
            // Passing over the row's own icon is not leaving the row.
            if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setOver((o) => (o === id ? null : o));
          }}
          onDrop={(e: DragEvent<HTMLElement>) => {
            setOver(null);
            const note = droppedNote(e);
            if (!note) return;
            e.preventDefault();
            onNoteDrop?.(note, node.folder);
          }}
          // The row says whether it is open; the arrows open and close it
          // from the keyboard (the chevron is the same thing for the mouse).
          aria-expanded={node.children.length ? isOpen : undefined}
          onKeyDown={(e: KeyboardEvent<HTMLDivElement>) => {
            if (!node.children.length) return;
            if ((e.key === "ArrowRight" && !isOpen) || (e.key === "ArrowLeft" && isOpen)) {
              e.preventDefault();
              toggle(id);
            }
          }}
          onContextMenu={(e: MouseEvent<HTMLElement>) => {
            e.preventDefault();
            setMenu({ el: e.currentTarget, folder: node.folder });
          }}
          style={{ gap: 12 }}
          start={
            <>
              {nested && <span
                aria-hidden
                className="qn-tree-toggle"
                style={{ width: 20, display: "inline-flex", visibility: node.children.length ? "visible" : "hidden" }}
                onClick={(e) => {
                  e.stopPropagation();
                  toggle(id);
                }}
              >
                <Icon name={isOpen ? "keyboard_arrow_down" : "chevron_right"} size={18} />
              </span>}
              <FolderIcon icon={node.folder.icon} color={node.folder.color} open={selected} size={20} />
            </>
          }
          headline={node.folder.name}
          end={
            node.folder.sensitive ? (
              <span role="img" aria-label={t("sidebar:sensitive")} title={t("sidebar:sensitive")} style={{ display: "inline-flex" }}>
                <Icon name="lock" size={14} style={{ color: "var(--md-sys-color-on-surface-variant)" }} />
              </span>
            ) : undefined
          }
        />
        {isOpen && node.children.map((c) => renderNode(c, depth + 1))}
      </div>
    );
  };

  const hasTools = Boolean(onSemantic || onAsk || onVoice || onMeeting || onChangePassword || onSecurity || onRotateKeys);

  return (
    <div style={{ height: "100%", overflow: "hidden auto", display: "flex", flexDirection: "column", background: "var(--qn-sidebar)", borderRight: "1px solid var(--md-sys-color-outline-variant)" }}>
      {/* The name and the lock on one line, the tools on their own line, so
          the name never wraps however many tools the vault turns on. */}
      <div style={{ display: "flex", alignItems: "center", paddingLeft: 20, paddingRight: 13, paddingTop: 16, paddingBottom: hasTools ? 0 : 8 }}>
        {/* i18n-ignore: the product name */}
        <p className="qn-text" style={{ fontWeight: 750, letterSpacing: "-0.02em", flex: 1, whiteSpace: "nowrap" }}>Quark Notes</p>
        <LanguageMenu />
        <Tooltip title={t("sidebar:lock_vault")}>
          <IconButton size="small" onClick={onLock} label={t("sidebar:lock")} icon="lock" />
        </Tooltip>
      </div>
      {hasTools && (
        <div role="group" aria-label={t("sidebar:tools")} className="qn-tool-row" style={{ padding: "0 14px 8px 15px" }}>
          {onSemantic && (
            <Tooltip title={t("sidebar:semantic")}>
              <IconButton size="small" onClick={onSemantic} label={t("sidebar:semantic")} icon="manage_search" />
            </Tooltip>
          )}
          {onAsk && (
            <Tooltip title={t("sidebar:ask")}>
              <IconButton size="small" onClick={onAsk} label={t("sidebar:ask")} icon="forum" />
            </Tooltip>
          )}
          {onVoice && (
            <Tooltip title={t("sidebar:voice")}>
              <IconButton size="small" onClick={onVoice} label={t("sidebar:voice")} icon="record_voice_over" />
            </Tooltip>
          )}
          {onMeeting && (
            <Tooltip title={t("sidebar:meeting")}>
              <IconButton size="small" onClick={onMeeting} label={t("sidebar:meeting")} icon="groups" />
            </Tooltip>
          )}
          {onChangePassword && (
            <Tooltip title={t("sidebar:change_password")}>
              <IconButton size="small" onClick={onChangePassword} label={t("sidebar:change_password")} icon="key" />
            </Tooltip>
          )}
          {onSecurity && (
            <Tooltip title={t("sidebar:security")}>
              <IconButton size="small" onClick={onSecurity} label={t("sidebar:security")} icon="shield_lock" />
            </Tooltip>
          )}
          {onRotateKeys && (
            <Tooltip title={t("sidebar:rotate_keys")}>
              <IconButton size="small" onClick={onRotateKeys} label={t("sidebar:rotate_keys")} icon="lock_reset" />
            </Tooltip>
          )}
        </div>
      )}
      <form style={{ margin: "0 8px 8px", padding: "0 12px", display: "flex", alignItems: "center", gap: 12, borderRadius: 16, background: "color-mix(in srgb, var(--md-sys-color-on-surface) 6%, transparent)" }}

        onSubmit={(e) => {
          e.preventDefault();
          if (query.trim()) onPlace({ kind: "search", query: query.trim() });
        }}>
        <Icon name="search" style={{ color: "var(--md-sys-color-on-surface-variant)" }} />
        <input
          className="qn-search-input"
          placeholder={t("sidebar:search")}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            if (e.target.value.trim()) onPlace({ kind: "search", query: e.target.value.trim() });
            else if (place.kind === "search") onPlace({ kind: "all" });
          }}
          aria-label={t("sidebar:search_notes")}
        />
      </form>
      <List dense style={{ padding: "0 8px" }}>
        <ListItem selected={place.kind === "all"} onClick={() => onPlace({ kind: "all" })} start={<Icon name="notes" />} headline={t("sidebar:all_notes")} />
        <ListItem selected={place.kind === "today"} onClick={() => onPlace({ kind: "today" })} start={<Icon name="today" />} headline={t("sidebar:today")} />
        <ListItem selected={place.kind === "tasks"} onClick={() => onPlace({ kind: "tasks" })} start={<Icon name="checklist" />} headline={t("sidebar:tasks")} />
        <ListItem selected={place.kind === "pomodoro"} onClick={() => onPlace({ kind: "pomodoro" })} start={<Icon name="timer" />} headline={t("sidebar:pomodoro")} end={pomodoro ? <ClockLeft countdown={pomodoro} /> : undefined} />
        <ListItem selected={place.kind === "review"} onClick={() => onPlace({ kind: "review" })} start={<Icon name="cards_stack" />} headline={t("sidebar:review")} />
        <ListItem selected={place.kind === "graph"} onClick={() => onPlace({ kind: "graph" })} start={<Icon name="hub" />} headline={t("sidebar:graph")} />
        <ListItem selected={place.kind === "qr"} onClick={() => onPlace({ kind: "qr" })} start={<Icon name="qr_code" />} headline={t("sidebar:qr")} />
      </List>
      <div style={{ display: "flex", alignItems: "center", paddingLeft: 20, paddingRight: 13, marginTop: 8 }}>
        <p className="qn-caption" style={{ flex: 1, color: "var(--md-sys-color-on-surface-variant)", fontSize: 11 }}>
          {t("sidebar:folders")}
        </p>
        <Tooltip title={t("sidebar:new_folder")}>
          <IconButton size="small" onClick={() => onNewFolder(null)} label={t("sidebar:new_folder")} icon="create_new_folder" />
        </Tooltip>
      </div>
      {/* In a short window the whole column scrolls before the folders are squeezed out.
          The padding leaves room for the focus ring of the first row. */}
      <List dense style={{ padding: "4px 8px", flex: "1 0 112px", overflow: "auto" }}>
        {tree.map((n) => renderNode(n, 0))}
        {tree.length === 0 && (
          <p className="qn-text" style={{ padding: "8px 12px", fontSize: 13, color: "var(--md-sys-color-on-surface-variant)" }}>{t("sidebar:no_folders")}</p>
        )}
      </List>
      <List dense style={{ padding: "0 8px 8px" }}>
        {onInbox && inboxCount > 0 && (
          <ListItem
            onClick={onInbox}
            start={
              <Badge count={inboxCount} label={t("sidebar:pending_invites", { count: inboxCount })}>
                <Icon name="inbox" />
              </Badge>
            }
            headline={t("sidebar:shared_with_me")}
          />
        )}
        {onSync && <ListItem onClick={onSync} start={<SyncIcon info={sync} />} headline={syncLabel(sync ?? null, t).text} />}
        <ListItem selected={place.kind === "trash"} onClick={() => onPlace({ kind: "trash" })} start={<Icon name="delete" />} headline={t("sidebar:trash")} />
      </List>
      <Menu anchor={menu?.el} open={!!menu} onClose={() => setMenu(null)}>
        <MenuItem
          onClick={() => {
            if (menu) {
              setOpen((s) => new Set(s).add(menu.folder.id));
              onNewFolder(menu.folder.id);
            }
            setMenu(null);
          }}
        >
          {t("sidebar:new_subfolder")}
        </MenuItem>
        <MenuItem
          onClick={() => {
            if (menu) onRenameFolder(menu.folder);
            setMenu(null);
          }}
        >
          {t("sidebar:rename")}
        </MenuItem>
        {onFolderStyle && (
          <MenuItem
            onClick={() => {
              if (menu) onFolderStyle(menu.folder);
              setMenu(null);
            }}
          >
            {t("sidebar:folder_style")}
          </MenuItem>
        )}
        {onFolderSensitive && (
          <MenuItem
            onClick={() => {
              if (menu) onFolderSensitive(menu.folder);
              setMenu(null);
            }}
          >
            {menu?.folder.sensitive ? t("sidebar:unmark_sensitive") : t("sidebar:mark_sensitive")}
          </MenuItem>
        )}
        {onImportReferences && (
          <MenuItem
            onClick={() => {
              if (menu) onImportReferences(menu.folder);
              setMenu(null);
            }}
          >
            {t("sidebar:import_references")}
          </MenuItem>
        )}
        {onAddPdf && (
          <MenuItem
            onClick={() => {
              if (menu) onAddPdf(menu.folder);
              setMenu(null);
            }}
          >
            {t("sidebar:add_pdf")}
          </MenuItem>
        )}
        {onExportReferences && (
          <MenuItem
            onClick={() => {
              if (menu) onExportReferences(menu.folder);
              setMenu(null);
            }}
          >
            {t("sidebar:export_references")}
          </MenuItem>
        )}
        {onExportSite && (
          <MenuItem
            onClick={() => {
              if (menu) onExportSite(menu.folder);
              setMenu(null);
            }}
          >
            {t("sidebar:export_site")}
          </MenuItem>
        )}
        <MenuItem
          onClick={() => {
            if (menu) onDeleteFolder(menu.folder);
            setMenu(null);
          }}
          tone="error"
        >
          {t("sidebar:delete_folder")}
        </MenuItem>
      </Menu>
    </div>
  );
}
