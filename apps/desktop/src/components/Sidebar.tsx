import { useMemo, useState, type MouseEvent } from "react";
import {
  Badge,
  Box,
  IconButton,
  InputBase,
  List,
  ListItemButton,
  ListItemIcon,
  ListItemText,
  Menu,
  MenuItem,
  Tooltip,
  Typography,
} from "@mui/material";
import NotesOutlined from "@mui/icons-material/NotesOutlined";
import FolderOutlined from "@mui/icons-material/FolderOutlined";
import FolderOpenOutlined from "@mui/icons-material/FolderOpenOutlined";
import DeleteOutlined from "@mui/icons-material/DeleteOutlined";
import Search from "@mui/icons-material/Search";
import KeyOutlined from "@mui/icons-material/KeyOutlined";
import LockOutlined from "@mui/icons-material/LockOutlined";
import CreateNewFolderOutlined from "@mui/icons-material/CreateNewFolderOutlined";
import ChevronRight from "@mui/icons-material/ChevronRight";
import ExpandMore from "@mui/icons-material/ExpandMore";
import CloudOutlined from "@mui/icons-material/CloudOutlined";
import CloudOffOutlined from "@mui/icons-material/CloudOffOutlined";
import CloudSyncOutlined from "@mui/icons-material/CloudSyncOutlined";
import CloudDoneOutlined from "@mui/icons-material/CloudDoneOutlined";
import InboxOutlined from "@mui/icons-material/InboxOutlined";
import RecordVoiceOverOutlined from "@mui/icons-material/RecordVoiceOverOutlined";
import ManageSearchOutlined from "@mui/icons-material/ManageSearchOutlined";
import QuestionAnswerOutlined from "@mui/icons-material/QuestionAnswerOutlined";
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
  const sx = { fontSize: 19 };
  if (!info || info.state === "off") return <CloudOutlined sx={sx} />;
  if (info.state === "online") return <CloudDoneOutlined sx={sx} color="success" />;
  if (info.state === "connecting") return <CloudSyncOutlined sx={sx} />;
  return <CloudOffOutlined sx={sx} color="warning" />;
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
        <ListItemButton
          dense
          selected={selected}
          onClick={() => onPlace({ kind: "folder", id })}
          onContextMenu={(e: MouseEvent<HTMLElement>) => {
            e.preventDefault();
            setMenu({ el: e.currentTarget, folder: node.folder });
          }}
          sx={{ pl: 1 + depth * 1.5, py: 0.25 }}
        >
          <Box
            component="span"
            onClick={(e) => {
              e.stopPropagation();
              toggle(id);
            }}
            sx={{ width: 20, display: "inline-flex", visibility: node.children.length ? "visible" : "hidden", color: "text.secondary" }}
            aria-label={isOpen ? "Recolher" : "Expandir"}
          >
            {isOpen ? <ExpandMore sx={{ fontSize: 18 }} /> : <ChevronRight sx={{ fontSize: 18 }} />}
          </Box>
          <ListItemIcon sx={{ minWidth: 28 }}>
            {selected ? <FolderOpenOutlined sx={{ fontSize: 18 }} color="primary" /> : <FolderOutlined sx={{ fontSize: 18 }} />}
          </ListItemIcon>
          <ListItemText primary={node.folder.name} slotProps={{ primary: { noWrap: true, sx: { fontSize: 14 } } }} />
        </ListItemButton>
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
            <IconButton size="small" onClick={onSemantic} aria-label="Busca por sentido">
              <ManageSearchOutlined fontSize="small" />
            </IconButton>
          </Tooltip>
        )}
        {onAsk && (
          <Tooltip title="Pergunte às notas">
            <IconButton size="small" onClick={onAsk} aria-label="Pergunte às notas">
              <QuestionAnswerOutlined fontSize="small" />
            </IconButton>
          </Tooltip>
        )}
        {onVoice && (
          <Tooltip title="Voz">
            <IconButton size="small" onClick={onVoice} aria-label="Voz">
              <RecordVoiceOverOutlined fontSize="small" />
            </IconButton>
          </Tooltip>
        )}
        {onChangePassword && (
          <Tooltip title="Trocar a senha">
            <IconButton size="small" onClick={onChangePassword} aria-label="Trocar a senha">
              <KeyOutlined fontSize="small" />
            </IconButton>
          </Tooltip>
        )}
        <Tooltip title="Trancar o cofre">
          <IconButton size="small" onClick={onLock} aria-label="Trancar">
            <LockOutlined fontSize="small" />
          </IconButton>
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
        <Search sx={{ fontSize: 18, color: "text.secondary" }} />
        <InputBase
          placeholder="Buscar"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            if (e.target.value.trim()) onPlace({ kind: "search", query: e.target.value.trim() });
            else if (place.kind === "search") onPlace({ kind: "all" });
          }}
          sx={{ fontSize: 14, flex: 1, py: 0.5 }}
          inputProps={{ "aria-label": "Buscar notas" }}
        />
      </Box>
      <List dense sx={{ px: 1 }}>
        <ListItemButton selected={place.kind === "all"} onClick={() => onPlace({ kind: "all" })}>
          <ListItemIcon sx={{ minWidth: 32 }}>
            <NotesOutlined sx={{ fontSize: 19 }} />
          </ListItemIcon>
          <ListItemText primary="Todas as notas" slotProps={{ primary: { sx: { fontSize: 14 } } }} />
        </ListItemButton>
      </List>
      <Box sx={{ display: "flex", alignItems: "center", px: 2, mt: 1 }}>
        <Typography variant="overline" sx={{ flex: 1, color: "text.secondary", fontSize: 11 }}>
          Pastas
        </Typography>
        <Tooltip title="Nova pasta">
          <IconButton size="small" onClick={() => onNewFolder(null)} aria-label="Nova pasta">
            <CreateNewFolderOutlined sx={{ fontSize: 18 }} />
          </IconButton>
        </Tooltip>
      </Box>
      <List dense sx={{ px: 1, flex: 1, overflow: "auto" }}>
        {tree.map((n) => renderNode(n, 0))}
        {tree.length === 0 && (
          <Typography sx={{ px: 2, py: 1, fontSize: 13, color: "text.secondary" }}>Nenhuma pasta ainda.</Typography>
        )}
      </List>
      <List dense sx={{ px: 1, pb: 1 }}>
        {onInbox && inboxCount > 0 && (
          <ListItemButton onClick={onInbox}>
            <ListItemIcon sx={{ minWidth: 32 }}>
              <Badge badgeContent={inboxCount} color="primary">
                <InboxOutlined sx={{ fontSize: 19 }} />
              </Badge>
            </ListItemIcon>
            <ListItemText primary="Compartilhados comigo" slotProps={{ primary: { sx: { fontSize: 14 } } }} />
          </ListItemButton>
        )}
        {onSync && (
          <ListItemButton onClick={onSync}>
            <ListItemIcon sx={{ minWidth: 32 }}>
              <SyncIcon info={sync} />
            </ListItemIcon>
            <ListItemText primary={syncLabel(sync ?? null).text} slotProps={{ primary: { noWrap: true, sx: { fontSize: 14 } } }} />
          </ListItemButton>
        )}
        <ListItemButton selected={place.kind === "trash"} onClick={() => onPlace({ kind: "trash" })}>
          <ListItemIcon sx={{ minWidth: 32 }}>
            <DeleteOutlined sx={{ fontSize: 19 }} />
          </ListItemIcon>
          <ListItemText primary="Lixeira" slotProps={{ primary: { sx: { fontSize: 14 } } }} />
        </ListItemButton>
      </List>
      <Menu anchorEl={menu?.el} open={!!menu} onClose={() => setMenu(null)}>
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
          sx={{ color: "error.main" }}
        >
          Apagar pasta
        </MenuItem>
      </Menu>
    </Box>
  );
}
