// Bear/Notion-style bubble over a selection: formatting and the inline
// functions, one click each.
import { useState } from "react";
import { Paper, Tooltip } from "@mui/material";
import type { EditorView } from "@codemirror/view";
import { Divider, IconButton, Menu, MenuItem, type IconName } from "../ui";
import type { CatalogEntry } from "../lib/catalog";
import { insertFunction, insertTemplate, TEMPLATES, toggleWrap } from "../editor/commands";

export interface FloatingMenuProps {
  view: EditorView;
  top: number;
  left: number;
  catalog: CatalogEntry[];
}

export function FloatingMenu({ view, top, left, catalog }: FloatingMenuProps) {
  const [more, setMore] = useState<HTMLElement | null>(null);
  const inline = catalog.filter((e) => !e.block && e.category === "text");
  const highlight = catalog.find((e) => e.name === "highlight");
  const keep = (e: { preventDefault: () => void }) => e.preventDefault();
  const btn = (label: string, icon: IconName, run: () => void) => (
    <Tooltip title={label} key={label}>
      <IconButton size="small" onMouseDown={keep} onClick={run} label={label} icon={icon} />
    </Tooltip>
  );

  return (
    <Paper
      elevation={8}
      data-testid="floating-menu"
      onMouseDown={keep}
      sx={{ position: "absolute", top, left, transform: "translate(-50%, -100%)", zIndex: 20, display: "flex", alignItems: "center", px: 0.5, py: 0.25, borderRadius: 2, border: 1, borderColor: "divider" }}
    >
      {btn("Negrito", "format_bold", () => toggleWrap(view, "**"))}
      {btn("Itálico", "format_italic", () => toggleWrap(view, "*"))}
      {btn("Tachado", "format_strikethrough", () => toggleWrap(view, "~~"))}
      {btn("Código", "code", () => toggleWrap(view, "`"))}
      {highlight && btn("Marca-texto", "border_color", () => insertFunction(view, highlight))}
      {btn("Link", "link", () => insertTemplate(view, TEMPLATES.link))}
      {btn("Fórmula", "function", () => insertTemplate(view, "$ ${1:$SEL} $"))}
      <Divider vertical />
      <Tooltip title="Mais estilos">
        <IconButton size="small" onMouseDown={keep} onClick={(e) => setMore(e.currentTarget)} label="Mais estilos" icon="more_horiz" aria-haspopup="menu" />
      </Tooltip>
      <Menu anchor={more} open={!!more} onClose={() => setMore(null)}>
        {inline.map((e) => (
          <MenuItem
            key={e.name}
            supporting={e.summaryPt}
            onMouseDown={keep}
            onClick={() => {
              setMore(null);
              insertFunction(view, e);
            }}
          >
            {e.label}
          </MenuItem>
        ))}
      </Menu>
    </Paper>
  );
}
