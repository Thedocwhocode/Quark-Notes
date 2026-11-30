// The top bar: common formatting as icons, then every Quarkdown function
// behind one "Funções" panel with search and category tabs.
import { useState, type ReactElement, type ReactNode } from "react";
import {
  Box,
  Button,
  Chip,
  Divider,
  IconButton,
  InputBase,
  List,
  ListItemButton,
  ListItemText,
  ListSubheader,
  Popover,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from "@mui/material";
import type { EditorView } from "@codemirror/view";
import FormatBold from "@mui/icons-material/FormatBold";
import FormatItalic from "@mui/icons-material/FormatItalic";
import StrikethroughS from "@mui/icons-material/StrikethroughS";
import CodeIcon from "@mui/icons-material/Code";
import LinkIcon from "@mui/icons-material/Link";
import FormatQuote from "@mui/icons-material/FormatQuote";
import FormatListBulleted from "@mui/icons-material/FormatListBulleted";
import FormatListNumbered from "@mui/icons-material/FormatListNumbered";
import ChecklistIcon from "@mui/icons-material/Checklist";
import FunctionsIcon from "@mui/icons-material/Functions";
import TableChartOutlined from "@mui/icons-material/TableChartOutlined";
import ImageOutlined from "@mui/icons-material/ImageOutlined";
import ExpandMore from "@mui/icons-material/ExpandMore";
import AutoAwesomeOutlined from "@mui/icons-material/AutoAwesomeOutlined";
import EditOutlined from "@mui/icons-material/EditOutlined";
import VerticalSplitOutlined from "@mui/icons-material/VerticalSplitOutlined";
import VisibilityOutlined from "@mui/icons-material/VisibilityOutlined";
import { CATEGORY_LABELS, groupByCategory, type CatalogEntry } from "../lib/catalog";
import { BASIC_BLOCKS, BASIC_SECTION, basicMatches, insertFunction, insertTemplate, TEMPLATES, toggleLinePrefix, toggleWrap } from "../editor/commands";

export type ViewMode = "edit" | "split" | "preview";

interface Quick {
  label: string;
  icon: ReactElement;
  run: (v: EditorView) => void;
}

const QUICK: (Quick | "sep")[] = [
  { label: "Título", icon: <Typography sx={{ fontWeight: 800, fontSize: 15, width: 20 }}>H1</Typography>, run: (v) => toggleLinePrefix(v, "# ") },
  { label: "Subtítulo", icon: <Typography sx={{ fontWeight: 800, fontSize: 15, width: 20 }}>H2</Typography>, run: (v) => toggleLinePrefix(v, "## ") },
  "sep",
  { label: "Negrito (Ctrl+B)", icon: <FormatBold fontSize="small" />, run: (v) => toggleWrap(v, "**") },
  { label: "Itálico (Ctrl+I)", icon: <FormatItalic fontSize="small" />, run: (v) => toggleWrap(v, "*") },
  { label: "Tachado", icon: <StrikethroughS fontSize="small" />, run: (v) => toggleWrap(v, "~~") },
  { label: "Código (Ctrl+E)", icon: <CodeIcon fontSize="small" />, run: (v) => toggleWrap(v, "`") },
  { label: "Link (Ctrl+K)", icon: <LinkIcon fontSize="small" />, run: (v) => insertTemplate(v, TEMPLATES.link) },
  "sep",
  { label: "Lista", icon: <FormatListBulleted fontSize="small" />, run: (v) => toggleLinePrefix(v, "- ") },
  { label: "Lista numerada", icon: <FormatListNumbered fontSize="small" />, run: (v) => toggleLinePrefix(v, "1. ") },
  { label: "Lista de tarefas", icon: <ChecklistIcon fontSize="small" />, run: (v) => toggleLinePrefix(v, "- [ ] ") },
  { label: "Citação", icon: <FormatQuote fontSize="small" />, run: (v) => toggleLinePrefix(v, "> ") },
  "sep",
  { label: "Fórmula", icon: <FunctionsIcon fontSize="small" />, run: (v) => insertTemplate(v, TEMPLATES.math) },
  { label: "Tabela", icon: <TableChartOutlined fontSize="small" />, run: (v) => insertTemplate(v, TEMPLATES.table, true) },
  { label: "Imagem", icon: <ImageOutlined fontSize="small" />, run: (v) => insertTemplate(v, TEMPLATES.image) },
];

export interface FunctionBarProps {
  catalog: CatalogEntry[];
  getView: () => EditorView | null;
  mode: ViewMode;
  onMode: (m: ViewMode) => void;
  /** Shown at the right end, after the view modes (the share button). */
  trailing?: ReactNode;
  /** A note you may only read: nothing to format or insert. */
  readOnly?: boolean;
}

function normalize(s: string) {
  return s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

export function FunctionBar({ catalog, getView, mode, onMode, trailing, readOnly = false }: FunctionBarProps) {
  const locked = mode === "preview" || readOnly;
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [filter, setFilter] = useState("");
  const [category, setCategory] = useState<string>("all");
  const groups = groupByCategory(catalog);
  const run = (f: (v: EditorView) => void) => {
    const v = getView();
    if (v) f(v);
  };
  const q = normalize(filter);
  const matches = (e: CatalogEntry) =>
    !q || normalize(e.label).includes(q) || e.name.toLowerCase().includes(q) || normalize(e.summaryPt).includes(q);
  const shownGroups = groups
    .filter(([c]) => category === "all" || c === category)
    .map(([c, entries]) => [c, entries.filter(matches)] as const)
    .filter(([, entries]) => entries.length > 0);
  const basics = category === "all" || category === "basic" ? BASIC_BLOCKS.filter((b) => basicMatches(b, filter) > 0) : [];
  const nothing = basics.length === 0 && shownGroups.length === 0;
  const open = (el: HTMLElement) => {
    setFilter("");
    setAnchor(el);
  };

  return (
    <Box
      sx={{ display: "flex", alignItems: "center", gap: 0.5, px: 1, py: 0.5, borderBottom: 1, borderColor: "divider", minHeight: 44 }}
      role="toolbar"
      aria-label="Formatação e funções"
    >
      {/* Only the formatting scrolls when the pane is narrow; the view
          modes and the share button stay in reach at the right. */}
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.25, flex: 1, minWidth: 0, overflowX: "auto", overflowY: "hidden", scrollbarWidth: "none", "&::-webkit-scrollbar": { display: "none" } }}>
      {QUICK.map((q, i) =>
        q === "sep" ? (
          <Divider key={i} orientation="vertical" flexItem sx={{ mx: 0.5, my: 1 }} />
        ) : (
          <Tooltip key={q.label} title={q.label}>
            <span>
              <IconButton size="small" onMouseDown={(e) => e.preventDefault()} onClick={() => run(q.run)} aria-label={q.label} disabled={locked}>
                {q.icon}
              </IconButton>
            </span>
          </Tooltip>
        ),
      )}
      <Divider orientation="vertical" flexItem sx={{ mx: 0.5, my: 1 }} />
      <Button
        size="small"
        variant="outlined"
        color="inherit"
        startIcon={<AutoAwesomeOutlined sx={{ fontSize: "16px !important" }} />}
        endIcon={<ExpandMore sx={{ fontSize: "16px !important" }} />}
        onMouseDown={(e) => e.preventDefault()}
        onClick={(e) => open(e.currentTarget)}
        disabled={locked}
        sx={{ fontSize: 13, px: 1.25, minWidth: 0, flexShrink: 0, borderColor: "divider", whiteSpace: "nowrap" }}
      >
        Funções
      </Button>
      </Box>
      <ToggleButtonGroup size="small" exclusive value={mode} onChange={(_, m) => m && onMode(m)} aria-label="Modo de visualização" sx={{ flexShrink: 0 }}>
        <ToggleButton value="edit" aria-label="Editar">
          <Tooltip title="Só o editor">
            <EditOutlined sx={{ fontSize: 18 }} />
          </Tooltip>
        </ToggleButton>
        <ToggleButton value="split" aria-label="Dividir">
          <Tooltip title="Editor e visualização lado a lado">
            <VerticalSplitOutlined sx={{ fontSize: 18 }} />
          </Tooltip>
        </ToggleButton>
        <ToggleButton value="preview" aria-label="Visualizar">
          <Tooltip title="Só a visualização">
            <VisibilityOutlined sx={{ fontSize: 18 }} />
          </Tooltip>
        </ToggleButton>
      </ToggleButtonGroup>
      {trailing}
      <Popover
        anchorEl={anchor}
        open={!!anchor}
        onClose={() => setAnchor(null)}
        anchorOrigin={{ vertical: "bottom", horizontal: "left" }}
        slotProps={{ paper: { sx: { width: 420, maxHeight: 520, display: "flex", flexDirection: "column" } } }}
      >
        <Box sx={{ p: 1.25, pb: 0.75, borderBottom: 1, borderColor: "divider" }}>
          <InputBase
            autoFocus
            placeholder="Buscar entre todas as funções…"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            inputProps={{ "aria-label": "Buscar funções" }}
            sx={{ fontSize: 14, width: "100%", px: 1.25, py: 0.5, borderRadius: 1.5, bgcolor: "action.hover" }}
          />
          <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, mt: 1 }} role="tablist" aria-label="Categorias">
            {[["all", "Todas"] as const, ["basic", BASIC_SECTION] as const, ...groups.map(([c]) => [c, CATEGORY_LABELS[c] ?? c] as const)].map(([c, label]) => (
              <Chip
                key={c}
                role="tab"
                aria-selected={category === c}
                label={label}
                size="small"
                color={category === c ? "primary" : "default"}
                variant={category === c ? "filled" : "outlined"}
                onClick={() => setCategory(c)}
              />
            ))}
          </Box>
        </Box>
        <List dense sx={{ overflowY: "auto", py: 0 }}>
          {basics.length > 0 && (
            <li>
              <ul style={{ padding: 0 }}>
                <ListSubheader sx={{ lineHeight: "30px", fontSize: 12, fontWeight: 700, letterSpacing: 0.4, textTransform: "uppercase" }}>
                  {BASIC_SECTION}
                </ListSubheader>
                {basics.map((b) => (
                  <ListItemButton
                    key={b.id}
                    onClick={() => {
                      setAnchor(null);
                      run(b.run);
                    }}
                  >
                    <ListItemText
                      primary={b.label}
                      secondary={b.summaryPt}
                      slotProps={{ primary: { sx: { fontSize: 14, fontWeight: 600 } }, secondary: { sx: { fontSize: 12.5 } } }}
                    />
                  </ListItemButton>
                ))}
              </ul>
            </li>
          )}
          {shownGroups.map(([c, entries]) => (
            <li key={c}>
              <ul style={{ padding: 0 }}>
                <ListSubheader sx={{ lineHeight: "30px", fontSize: 12, fontWeight: 700, letterSpacing: 0.4, textTransform: "uppercase" }}>
                  {CATEGORY_LABELS[c] ?? c}
                </ListSubheader>
                {entries.map((entry) => (
                  <ListItemButton
                    key={entry.name}
                    onClick={() => {
                      setAnchor(null);
                      run((v) => insertFunction(v, entry));
                    }}
                    sx={{ alignItems: "flex-start" }}
                  >
                    <ListItemText
                      primary={
                        <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
                          <span>{entry.label}</span>
                          <Box component="code" sx={{ fontFamily: "var(--qn-mono)", fontSize: 11, color: "text.secondary" }}>
                            .{entry.name}
                          </Box>
                        </Box>
                      }
                      secondary={entry.summaryPt}
                      slotProps={{ primary: { sx: { fontSize: 14, fontWeight: 600 } }, secondary: { sx: { fontSize: 12.5 } } }}
                    />
                  </ListItemButton>
                ))}
              </ul>
            </li>
          ))}
          {nothing && (
            <Typography sx={{ p: 2, color: "text.secondary", fontSize: 14 }}>Nada encontrado.</Typography>
          )}
        </List>
      </Popover>
    </Box>
  );
}
