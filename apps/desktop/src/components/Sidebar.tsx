import { useMemo, useState, type KeyboardEvent, type MouseEvent } from "react";
import { Badge, Box, Tooltip, Typography } from "@mui/material";
import { Icon, IconButton, List, ListItem, Menu, MenuItem } from "../ui";
import type { Folder, SyncInfo } from "../lib/types";
import { syncLabel } from "./SyncDialog";

export type Place = { kind: "all" } | { kind: "root" } | { kind: "folder"; id: string } | { kind: "trash" } | { kind: "search"; query: string };

export interface TreeNode {
  folder: Folder;
  children: TreeNode[];
}

/** Builds the folder tree; orphans (parent missing) go to the top level. */
export function buildTree(folders: Folder[]): TreeNode[] {
  const byId = new Map(folders.map((f) => [f.id, { folder: f, children: [] as TreeNode[] }]));
  const roots: TreeNode[] = [];
  for (const node of byId.values()) {
    const parent = node.folder.parent_id ? byId.get(node.folder.parent_id) : undefined;
    (parent ? parent.children : roots).push(node);
  }
  const sort = (list: TreeNode[]) => {
    list.sort((a, b) => a.folder.sort - b.folder.sort || a.folder.name.localeCompare(b.folder.name, "pt-BR"));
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
  onLock: () => void;
  onChangePassword?: () => void;
  onSemantic?: () => void;
  onAsk?: () => void;
  /** Opens the "Voz" dialog (Whisper model and language). */
  onVoice?: () => void;
  sync?: SyncInfo | null;
  inboxCount?: number;
  onSync?: () => void;
  onInbox?: () => void;
}

function SyncIcon({ info }: { info: SyncInfo | null | undefined }) {
  if (!info || info.state === "off") return <Icon name="cloud" />;
  if (info.state === "online") return <Icon name="cloud_done" style={{ color: "var(--qn-math)" }} />;
  if (info.state === "connecting") return <Icon name="cloud_sync" />;
  return <Icon name="cloud_off" style={{ color: "var(--qn-warning, #a86a00)" }} />;
}

export function Sidebar({ folders, place, onPlace, onNewFolder, onRenameFolder, onDeleteFolder, onLock, onChangePassword, onSemantic, onAsk, onVoice, sync, inboxCount = 0, onSync, onInbox }: SidebarProps) {
  const tree = useMemo(() => buildTree(folders), [folders]);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const [menu, setMenu] = useState<{ el: HTMLElement; folder: Folder } | null>(null);
  const [query, setQuery] = useState(place.kind === "search" ? place.query : "");

  const toggle = (id: string) =>
    setOpen((s) => {
      const n = new Set(s);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });

  const renderNode = (node: TreeNode, depth: number) => {
    const id = node.folder.id;
    const selected = place.kind === "folder" && place.id === id;
    const isOpen = open.has(id);
    return (
      <Box key={id}>
        <ListItem
          dense
          selected={selected}
          indent={depth * 12}
          onClick={() => onPlace({ kind: "folder", id })}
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
          start={
            <>
              <Box
                component="span"
                aria-hidden
                className="qn-tree-toggle"
                onClick={(e) => {
                  e.stopPropagation();
                  toggle(id);
                }}
                sx={{ width: 20, display: "inline-flex", visibility: node.children.length ? "visible" : "hidden" }}
              >
                <Icon name={isOpen ? "keyboard_arrow_down" : "chevron_right"} size={18} />
              </Box>
              <Icon name={selected ? "folder_open" : "folder"} size={18} />
            </>
          }
          headline={node.folder.name}
        />
        {isOpen && node.children.map((c) => renderNode(c, depth + 1))}
      </Box>
    );
  };

  return (
    <Box sx={{ height: "100%", display: "flex", flexDirection: "column", bgcolor: "var(--qn-sidebar)", borderRight: 1, borderColor: "divider" }}>
      <Box sx={{ display: "flex", alignItems: "center", px: 2, pt: 2, pb: 1 }}>
        <Typography sx={{ fontWeight: 750, letterSpacing: "-0.02em", flex: 1 }}>Quark Notes</Typography>
        {onSemantic && (
          <Tooltip title="Busca por sentido">
            <IconButton size="small" onClick={onSemantic} label="Busca por sentido" icon="manage_search" />
          </Tooltip>
        )}
        {onAsk && (
          <Tooltip title="Pergunte às notas">
            <IconButton size="small" onClick={onAsk} label="Pergunte às notas" icon="forum" />
          </Tooltip>
        )}
        {onVoice && (
          <Tooltip title="Voz">
            <IconButton size="small" onClick={onVoice} label="Voz" icon="record_voice_over" />
          </Tooltip>
        )}
        {onChangePassword && (
          <Tooltip title="Trocar a senha">
            <IconButton size="small" onClick={onChangePassword} label="Trocar a senha" icon="key" />
          </Tooltip>
        )}
        <Tooltip title="Trancar o cofre">
          <IconButton size="small" onClick={onLock} label="Trancar" icon="lock" />
        </Tooltip>
      </Box>
      <Box
        component="form"
        onSubmit={(e) => {
          e.preventDefault();
          if (query.trim()) onPlace({ kind: "search", query: query.trim() });
        }}
        sx={{ mx: 1.5, mb: 1, px: 1, display: "flex", alignItems: "center", gap: 0.5, borderRadius: 2, bgcolor: "action.hover" }}
      >
        <Icon name="search" size={18} style={{ color: "var(--md-sys-color-on-surface-variant)" }} />
        <input
          className="qn-search-input"
          placeholder="Buscar"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            if (e.target.value.trim()) onPlace({ kind: "search", query: e.target.value.trim() });
            else if (place.kind === "search") onPlace({ kind: "all" });
          }}
          aria-label="Buscar notas"
        />
      </Box>
      <List dense style={{ padding: "0 8px" }}>
        <ListItem selected={place.kind === "all"} onClick={() => onPlace({ kind: "all" })} start={<Icon name="notes" />} headline="Todas as notas" />
      </List>
      <Box sx={{ display: "flex", alignItems: "center", px: 2, mt: 1 }}>
        <Typography variant="overline" sx={{ flex: 1, color: "text.secondary", fontSize: 11 }}>
          Pastas
        </Typography>
        <Tooltip title="Nova pasta">
          <IconButton size="small" onClick={() => onNewFolder(null)} label="Nova pasta" icon="create_new_folder" />
        </Tooltip>
      </Box>
      <List dense style={{ padding: "0 8px", flex: 1, overflow: "auto" }}>
        {tree.map((n) => renderNode(n, 0))}
        {tree.length === 0 && (
          <Typography sx={{ px: 2, py: 1, fontSize: 13, color: "text.secondary" }}>Nenhuma pasta ainda.</Typography>
        )}
      </List>
      <List dense style={{ padding: "0 8px 8px" }}>
        {onInbox && inboxCount > 0 && (
          <ListItem
            onClick={onInbox}
            start={
              <Badge badgeContent={inboxCount} color="primary">
                <Icon name="inbox" />
              </Badge>
            }
            headline="Compartilhados comigo"
          />
        )}
        {onSync && <ListItem onClick={onSync} start={<SyncIcon info={sync} />} headline={syncLabel(sync ?? null).text} />}
        <ListItem selected={place.kind === "trash"} onClick={() => onPlace({ kind: "trash" })} start={<Icon name="delete" />} headline="Lixeira" />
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
          Nova subpasta
        </MenuItem>
        <MenuItem
          onClick={() => {
            if (menu) onRenameFolder(menu.folder);
            setMenu(null);
          }}
        >
          Renomear
        </MenuItem>
        <MenuItem
          onClick={() => {
            if (menu) onDeleteFolder(menu.folder);
            setMenu(null);
          }}
          tone="error"
        >
          Apagar pasta
        </MenuItem>
      </Menu>
    </Box>
  );
}
