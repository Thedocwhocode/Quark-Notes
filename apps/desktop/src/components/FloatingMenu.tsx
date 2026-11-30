// Bear/Notion-style bubble over a selection: formatting and the inline
// functions, one click each.
import { useState, type ReactNode } from "react";
import { Divider, IconButton, Menu, MenuItem, Paper, Tooltip, ListItemText } from "@mui/material";
import type { EditorView } from "@codemirror/view";
import FormatBold from "@mui/icons-material/FormatBold";
import FormatItalic from "@mui/icons-material/FormatItalic";
import StrikethroughS from "@mui/icons-material/StrikethroughS";
import CodeIcon from "@mui/icons-material/Code";
import LinkIcon from "@mui/icons-material/Link";
import BorderColorOutlined from "@mui/icons-material/BorderColorOutlined";
import FunctionsIcon from "@mui/icons-material/Functions";
import MoreHoriz from "@mui/icons-material/MoreHoriz";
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
  const btn = (label: string, icon: ReactNode, run: () => void) => (
    <Tooltip title={label} key={label}>
      <IconButton size="small" onMouseDown={keep} onClick={run} aria-label={label} sx={{ color: "inherit" }}>
        {icon}
      </IconButton>
    </Tooltip>
  );

  return (
    <Paper
      elevation={8}
      data-testid="floating-menu"
      onMouseDown={keep}
      sx={{ position: "absolute", top, left, transform: "translate(-50%, -100%)", zIndex: 20, display: "flex", alignItems: "center", px: 0.5, py: 0.25, borderRadius: 2, border: 1, borderColor: "divider" }}
    >
      {btn("Negrito", <FormatBold fontSize="small" />, () => toggleWrap(view, "**"))}
      {btn("Itálico", <FormatItalic fontSize="small" />, () => toggleWrap(view, "*"))}
      {btn("Tachado", <StrikethroughS fontSize="small" />, () => toggleWrap(view, "~~"))}
      {btn("Código", <CodeIcon fontSize="small" />, () => toggleWrap(view, "`"))}
      {highlight && btn("Marca-texto", <BorderColorOutlined fontSize="small" />, () => insertFunction(view, highlight))}
      {btn("Link", <LinkIcon fontSize="small" />, () => insertTemplate(view, TEMPLATES.link))}
      {btn("Fórmula", <FunctionsIcon fontSize="small" />, () => insertTemplate(view, "$ ${1:$SEL} $"))}
      <Divider orientation="vertical" flexItem sx={{ mx: 0.25, my: 0.75 }} />
      <Tooltip title="Mais estilos">
        <IconButton size="small" onMouseDown={keep} onClick={(e) => setMore(e.currentTarget)} aria-label="Mais estilos" sx={{ color: "inherit" }}>
          <MoreHoriz fontSize="small" />
        </IconButton>
      </Tooltip>
      <Menu
        anchorEl={more}
        open={!!more}
        onClose={() => setMore(null)}
        slotProps={{ list: { dense: true } }}
      >
        {inline.map((e) => (
          <MenuItem
            key={e.name}
            onMouseDown={keep}
            onClick={() => {
              setMore(null);
              insertFunction(view, e);
            }}
          >
            <ListItemText primary={e.label} secondary={e.summaryPt} slotProps={{ secondary: { sx: { fontSize: 12 } } }} />
          </MenuItem>
        ))}
      </Menu>
    </Paper>
  );
}
