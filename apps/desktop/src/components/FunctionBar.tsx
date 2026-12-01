// The top bar: common formatting as icons, then every Quarkdown function
// behind one "Funções" panel with search and category tabs.
import { useState, type ReactNode } from "react";
import { Tooltip } from "@mui/material";
import type { EditorView } from "@codemirror/view";
import { Button, Divider, Icon, IconButton, List, ListItem, Popover, Segmented, type IconName } from "../ui";
import { CATEGORY_LABELS, groupByCategory, type CatalogEntry } from "../lib/catalog";
import { BASIC_BLOCKS, BASIC_SECTION, basicMatches, insertFunction, insertTemplate, TEMPLATES, toggleLinePrefix, toggleWrap } from "../editor/commands";

export type ViewMode = "edit" | "split" | "preview";

interface Quick {
  label: string;
  /** An icon, or a short glyph for the headings. */
  icon: IconName | { glyph: string };
  run: (v: EditorView) => void;
}

const QUICK: (Quick | "sep")[] = [
  { label: "Título", icon: { glyph: "H1" }, run: (v) => toggleLinePrefix(v, "# ") },
  { label: "Subtítulo", icon: { glyph: "H2" }, run: (v) => toggleLinePrefix(v, "## ") },
  "sep",
  { label: "Negrito (Ctrl+B)", icon: "format_bold", run: (v) => toggleWrap(v, "**") },
  { label: "Itálico (Ctrl+I)", icon: "format_italic", run: (v) => toggleWrap(v, "*") },
  { label: "Tachado", icon: "format_strikethrough", run: (v) => toggleWrap(v, "~~") },
  { label: "Código (Ctrl+E)", icon: "code", run: (v) => toggleWrap(v, "`") },
  { label: "Link (Ctrl+K)", icon: "link", run: (v) => insertTemplate(v, TEMPLATES.link) },
  "sep",
  { label: "Lista", icon: "format_list_bulleted", run: (v) => toggleLinePrefix(v, "- ") },
  { label: "Lista numerada", icon: "format_list_numbered", run: (v) => toggleLinePrefix(v, "1. ") },
  { label: "Lista de tarefas", icon: "checklist", run: (v) => toggleLinePrefix(v, "- [ ] ") },
  { label: "Citação", icon: "format_quote", run: (v) => toggleLinePrefix(v, "> ") },
  "sep",
  { label: "Fórmula", icon: "function", run: (v) => insertTemplate(v, TEMPLATES.math) },
  { label: "Tabela", icon: "table_chart", run: (v) => insertTemplate(v, TEMPLATES.table, true) },
  { label: "Imagem", icon: "image", run: (v) => insertTemplate(v, TEMPLATES.image) },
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
    <div className="qn-toolbar" role="toolbar" aria-label="Formatação e funções">
      {/* Only the formatting scrolls when the pane is narrow; the view
          modes and the share button stay in reach at the right. */}
      <div className="qn-toolbar-scroll">
        {QUICK.map((q, i) =>
          q === "sep" ? (
            <Divider key={i} vertical style={{ margin: "8px 4px" }} />
          ) : (
            <Tooltip key={q.label} title={q.label}>
              <span>
                <IconButton
                  size="small"
                  label={q.label}
                  icon={typeof q.icon === "string" ? q.icon : undefined}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => run(q.run)}
                  disabled={locked}
                >
                  {typeof q.icon === "string" ? undefined : <span className="qn-heading-glyph">{q.icon.glyph}</span>}
                </IconButton>
              </span>
            </Tooltip>
          ),
        )}
        <Divider vertical style={{ margin: "8px 4px" }} />
        <Button
          variant="outlined"
          icon="wand_stars"
          aria-haspopup="dialog"
          aria-expanded={!!anchor}
          onMouseDown={(e) => e.preventDefault()}
          onClick={(e) => (anchor ? setAnchor(null) : open(e.currentTarget))}
          disabled={locked}
          style={{ flexShrink: 0, whiteSpace: "nowrap" }}
        >
          Funções
          <Icon name="keyboard_arrow_down" size={16} style={{ marginInlineStart: 2, verticalAlign: "middle" }} />
        </Button>
      </div>
      <Segmented
        dense
        aria-label="Modo de visualização"
        value={mode}
        onChange={onMode}
        style={{ flexShrink: 0 }}
        options={[
          { value: "edit", icon: "edit", label: "Editar", title: "Só o editor" },
          { value: "split", icon: "vertical_split", label: "Dividir", title: "Editor e visualização lado a lado" },
          { value: "preview", icon: "visibility", label: "Visualizar", title: "Só a visualização" },
        ]}
      />
      {trailing}
      <Popover anchor={anchor} open={!!anchor} onClose={() => setAnchor(null)} aria-label="Funções" width={420} maxHeight={520}>
        <div className="qn-popover-head">
          <div className="qn-popover-search">
            <input
              data-autofocus
              className="qn-search-input"
              placeholder="Buscar entre todas as funções…"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              aria-label="Buscar funções"
            />
          </div>
          <div className="qn-tab-chips" role="tablist" aria-label="Categorias">
            {[["all", "Todas"] as const, ["basic", BASIC_SECTION] as const, ...groups.map(([c]) => [c, CATEGORY_LABELS[c] ?? c] as const)].map(([c, label]) => (
              <button
                key={c}
                type="button"
                role="tab"
                className="qn-tab-chip"
                aria-selected={category === c}
                onClick={() => setCategory(c)}
              >
                <md-focus-ring />
                <md-ripple />
                {label}
              </button>
            ))}
          </div>
        </div>
        <div className="qn-popover-body">
          {basics.length > 0 && (
            <>
              <div className="qn-subheader" aria-hidden="true">
                {BASIC_SECTION}
              </div>
              <List dense aria-label={BASIC_SECTION}>
                {basics.map((b) => (
                  <ListItem
                    key={b.id}
                    headline={<span className="qn-fn-name">{b.label}</span>}
                    supporting={b.summaryPt}
                    onClick={() => {
                      setAnchor(null);
                      run(b.run);
                    }}
                  />
                ))}
              </List>
            </>
          )}
          {shownGroups.map(([c, entries]) => (
            <div key={c}>
              <div className="qn-subheader" aria-hidden="true">
                {CATEGORY_LABELS[c] ?? c}
              </div>
              <List dense aria-label={CATEGORY_LABELS[c] ?? c}>
                {entries.map((entry) => (
                  <ListItem
                    key={entry.name}
                    headline={
                      <span className="qn-fn-name">
                        <span>{entry.label}</span>
                        <code>.{entry.name}</code>
                      </span>
                    }
                    supporting={entry.summaryPt}
                    onClick={() => {
                      setAnchor(null);
                      run((v) => insertFunction(v, entry));
                    }}
                  />
                ))}
              </List>
            </div>
          ))}
          {nothing && <p style={{ padding: 16, margin: 0, color: "var(--md-sys-color-on-surface-variant)", fontSize: 14 }}>Nada encontrado.</p>}
        </div>
      </Popover>
    </div>
  );
}
