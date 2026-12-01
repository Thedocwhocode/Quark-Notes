import { useState, type MouseEvent } from "react";
import { Divider, Icon, IconButton, List, ListItem, Menu, MenuItem, Tooltip } from "../ui";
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
          <mark style={{ background: "var(--qn-mark)", color: "inherit", borderRadius: 4 }} key={i}>
            {p.slice(1, -1)}
          </mark>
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
    <div style={{ height: "100%", display: "flex", flexDirection: "column", background: "var(--qn-list)", borderRight: "1px solid var(--md-sys-color-outline-variant)" }}>
      <div style={{ display: "flex", alignItems: "center", paddingLeft: 16, paddingRight: 16, paddingTop: 16, paddingBottom: 8, gap: 4 }}>
        <p className="qn-text" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontWeight: 700, flex: 1 }}>
          {title}
        </p>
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
      </div>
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
            <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
              {n.kind === "canvas" && <Icon name="gesture" size={15} style={{ color: "var(--md-sys-color-on-surface-variant)" }} />}
              <p className="qn-text" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontWeight: 650, fontSize: 14, flex: 1 }}>
                {n.title || "Sem título"}
              </p>
              {n.pinned && <Icon name="keep_fill" size={14} style={{ color: "var(--md-sys-color-primary)" }} />}
            </div>
            <p className="qn-text" style={{ fontSize: 13, color: "var(--md-sys-color-on-surface-variant)", display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden", marginTop: 2 }}>
              <span style={{ color: "var(--md-sys-color-on-surface)", opacity: 0.6, marginRight: 6 }}>
                {formatWhen(n.updated_at)}
              </span>
              {byMeaning?.[n.id] && (
                <span style={{ color: "var(--md-sys-color-primary)", fontWeight: 600, marginRight: 6 }}>
                  por sentido
                </span>
              )}
              {snippets?.[n.id] ? <Snippet text={snippets[n.id]} /> : n.excerpt}
            </p>
          </ListItem>
        ))}
        {notes.length === 0 && (
          <p className="qn-text" style={{ padding: 24, textAlign: "center", fontSize: 14, color: "var(--md-sys-color-on-surface-variant)" }}>
            {inTrash ? "A lixeira está vazia." : "Nenhuma nota aqui."}
          </p>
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
    </div>
  );
}
