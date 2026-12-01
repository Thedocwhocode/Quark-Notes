import { useState, type MouseEvent } from "react";
import { Box, Tooltip, Typography } from "@mui/material";
import { Divider, Icon, IconButton, List, ListItem, Menu, MenuItem } from "../ui";
import type { Folder, NoteKind, NoteSummary } from "../lib/types";

const fmt = new Intl.DateTimeFormat("pt-BR", { day: "2-digit", month: "short" });
const fmtTime = new Intl.DateTimeFormat("pt-BR", { hour: "2-digit", minute: "2-digit" });

export function formatWhen(ms: number, now = Date.now()): string {
  const d = new Date(ms);
  return new Date(now).toDateString() === d.toDateString() ? fmtTime.format(d) : fmt.format(d);
}

/** Renders a search snippet, where the store marks hits with [ and ]. */
function Snippet({ text }: { text: string }) {
  const parts = text.split(/(\[[^\]]*\])/g);
  return (
    <>
      {parts.map((p, i) =>
        p.startsWith("[") && p.endsWith("]") ? (
          <Box key={i} component="mark" sx={{ bgcolor: "var(--qn-mark)", color: "inherit", borderRadius: 0.5 }}>
            {p.slice(1, -1)}
          </Box>
        ) : (
          <span key={i}>{p}</span>
        ),
      )}
    </>
  );
}

export interface NoteListProps {
  title: string;
  notes: NoteSummary[];
  snippets?: Record<string, string>;
  /** Notes the search found by meaning only. */
  byMeaning?: Record<string, boolean>;
  selectedId: string | null;
  folders: Folder[];
  inTrash: boolean;
  canCreate: boolean;
  onSelect: (id: string) => void;
  onCreate: (kind: NoteKind) => void;
  onPin: (n: NoteSummary) => void;
  onShare?: (n: NoteSummary) => void;
  onMove: (n: NoteSummary, folderId: string | null) => void;
  onTrash: (n: NoteSummary) => void;
  onRestore: (n: NoteSummary) => void;
  onPurge: (n: NoteSummary) => void;
}

export function NoteList(props: NoteListProps) {
  const { title, notes, snippets, byMeaning, selectedId, folders, inTrash, canCreate, onSelect, onCreate } = props;
  const [menu, setMenu] = useState<{ el: HTMLElement; note: NoteSummary } | null>(null);
  const [moveMenu, setMoveMenu] = useState<{ el: HTMLElement; note: NoteSummary } | null>(null);

  return (
    <Box sx={{ height: "100%", display: "flex", flexDirection: "column", bgcolor: "var(--qn-list)", borderRight: 1, borderColor: "divider" }}>
      <Box sx={{ display: "flex", alignItems: "center", px: 2, pt: 2, pb: 1, gap: 0.5 }}>
        <Typography sx={{ fontWeight: 700, flex: 1 }} noWrap>
          {title}
        </Typography>
        {canCreate && (
          <>
            <Tooltip title="Nova nota">
              <IconButton size="small" onClick={() => onCreate("doc")} label="Nova nota" icon="edit_note" />
            </Tooltip>
            <Tooltip title="Novo quadro (canvas)">
              <IconButton size="small" onClick={() => onCreate("canvas")} label="Novo quadro" icon="gesture" />
            </Tooltip>
          </>
        )}
      </Box>
      <List style={{ flex: 1, overflow: "auto", padding: "0 8px" }}>
        {notes.map((n) => (
          <ListItem
            key={n.id}
            selected={n.id === selectedId}
            onClick={() => onSelect(n.id)}
            onContextMenu={(e: MouseEvent<HTMLElement>) => {
              e.preventDefault();
              setMenu({ el: e.currentTarget, note: n });
            }}
            className="qn-note-item"
            data-testid="note-item"
          >
            <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, minWidth: 0 }}>
              {n.kind === "canvas" && <Icon name="gesture" size={15} style={{ color: "var(--md-sys-color-on-surface-variant)" }} />}
              <Typography sx={{ fontWeight: 650, fontSize: 14, flex: 1 }} noWrap>
                {n.title || "Sem título"}
              </Typography>
              {n.pinned && <Icon name="keep_fill" size={14} style={{ color: "var(--md-sys-color-primary)" }} />}
            </Box>
            <Typography sx={{ fontSize: 13, color: "text.secondary", display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden", mt: 0.25 }}>
              <Box component="span" sx={{ color: "text.primary", opacity: 0.6, mr: 0.75 }}>
                {formatWhen(n.updated_at)}
              </Box>
              {byMeaning?.[n.id] && (
                <Box component="span" sx={{ color: "primary.main", fontWeight: 600, mr: 0.75 }}>
                  por sentido
                </Box>
              )}
              {snippets?.[n.id] ? <Snippet text={snippets[n.id]} /> : n.excerpt}
            </Typography>
          </ListItem>
        ))}
        {notes.length === 0 && (
          <Typography sx={{ p: 3, textAlign: "center", fontSize: 14, color: "text.secondary" }}>
            {inTrash ? "A lixeira está vazia." : "Nenhuma nota aqui."}
          </Typography>
        )}
      </List>
      <Menu anchor={menu?.el} open={!!menu} onClose={() => setMenu(null)}>
        {menu && !inTrash && [
          <MenuItem key="pin" onClick={() => { props.onPin(menu.note); setMenu(null); }}>
            {menu.note.pinned ? "Desafixar" : "Fixar no topo"}
          </MenuItem>,
          <MenuItem key="move" onClick={() => { setMoveMenu({ el: menu.el, note: menu.note }); setMenu(null); }}>
            Mover para…
          </MenuItem>,
          ...(props.onShare
            ? [
                <MenuItem key="share" onClick={() => { props.onShare?.(menu.note); setMenu(null); }}>
                  Compartilhar…
                </MenuItem>,
              ]
            : []),
          <Divider key="d" />,
          <MenuItem key="trash" onClick={() => { props.onTrash(menu.note); setMenu(null); }} tone="error">
            Mover para a lixeira
          </MenuItem>,
        ]}
        {menu && inTrash && [
          <MenuItem key="restore" onClick={() => { props.onRestore(menu.note); setMenu(null); }}>
            Restaurar
          </MenuItem>,
          <MenuItem key="purge" onClick={() => { props.onPurge(menu.note); setMenu(null); }} tone="error">
            Apagar para sempre
          </MenuItem>,
        ]}
      </Menu>
      <Menu anchor={moveMenu?.el} open={!!moveMenu} onClose={() => setMoveMenu(null)}>
        <MenuItem onClick={() => { if (moveMenu) props.onMove(moveMenu.note, null); setMoveMenu(null); }}>Sem pasta</MenuItem>
        {folders.map((f) => (
          <MenuItem key={f.id} onClick={() => { if (moveMenu) props.onMove(moveMenu.note, f.id); setMoveMenu(null); }}>
            {f.name}
          </MenuItem>
        ))}
      </Menu>
    </Box>
  );
}
