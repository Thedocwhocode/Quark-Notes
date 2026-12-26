// The top bar: common formatting as icons, then every Quarkdown function
// behind one "Funções" panel with search and category tabs. In a narrow pane
// the formatting that does not fit goes to a "Mais formatação" menu.
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { EditorView } from "@codemirror/view";
import { Button, Divider, Icon, IconButton, List, ListItem, Menu, MenuItem, Popover, Segmented, Tooltip, type IconName } from "../ui";
import { categoryLabel, groupByCategory, type CatalogEntry } from "../lib/catalog";
import { BASIC_BLOCKS, basicMatches, basicSectionLabel, insertFunction, insertTemplate, TEMPLATES, toggleLinePrefix, toggleWrap } from "../editor/commands";
import { useT, type I18n } from "../i18n";

export type ViewMode = "edit" | "split" | "preview";

interface Quick {
  label: string;
  /** An icon, or a short glyph for the headings. */
  icon: IconName | { glyph: string };
  run: (v: EditorView) => void;
}

/** The bar's quick formatting buttons, in the given language, with "sep" between groups. */
const quick = (t: I18n["t"]): (Quick | "sep")[] => [
  { label: t("functionbar:heading"), icon: { glyph: "H1" }, run: (v) => toggleLinePrefix(v, "# ") },
  { label: t("functionbar:subheading"), icon: { glyph: "H2" }, run: (v) => toggleLinePrefix(v, "## ") },
  "sep",
  { label: t("functionbar:bold"), icon: "format_bold", run: (v) => toggleWrap(v, "**") },
  { label: t("functionbar:italic"), icon: "format_italic", run: (v) => toggleWrap(v, "*") },
  { label: t("functionbar:strike"), icon: "format_strikethrough", run: (v) => toggleWrap(v, "~~") },
  { label: t("functionbar:code"), icon: "code", run: (v) => toggleWrap(v, "`") },
  { label: t("functionbar:link"), icon: "link", run: (v) => insertTemplate(v, TEMPLATES.link) },
  "sep",
  { label: t("functionbar:bullet_list"), icon: "format_list_bulleted", run: (v) => toggleLinePrefix(v, "- ") },
  { label: t("functionbar:numbered_list"), icon: "format_list_numbered", run: (v) => toggleLinePrefix(v, "1. ") },
  { label: t("functionbar:task_list"), icon: "checklist", run: (v) => toggleLinePrefix(v, "- [ ] ") },
  { label: t("functionbar:quote"), icon: "format_quote", run: (v) => toggleLinePrefix(v, "> ") },
  "sep",
  { label: t("functionbar:formula"), icon: "function", run: (v) => insertTemplate(v, TEMPLATES.math) },
  { label: t("functionbar:table"), icon: "table_chart", run: (v) => insertTemplate(v, TEMPLATES.table, true) },
  { label: t("functionbar:image"), icon: "image", run: (v) => insertTemplate(v, TEMPLATES.image) },
];

/** What a small icon button and a divider take in the bar, gap included (ui.css). */
const BUTTON_WIDTH = 34;
const DIVIDER_WIDTH = 11;

/** How many of `items` fit in `room` pixels; when not all do, room for the
 * "more" button is kept, and no divider is left hanging before it. */
export function fitting(items: readonly (unknown | "sep")[], room: number): number {
  const width = (item: unknown) => (item === "sep" ? DIVIDER_WIDTH : BUTTON_WIDTH);
  if (items.reduce<number>((sum, item) => sum + width(item), 0) <= room) return items.length;
  let left = room - BUTTON_WIDTH;
  let n = 0;
  while (n < items.length && width(items[n]) <= left) left -= width(items[n++]);
  while (n > 0 && items[n - 1] === "sep") n--;
  return n;
}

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

/** Lower case with the accents taken off, for the function search. */
function normalize(s: string) {
  return s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

/** The editor's top bar: quick formatting, the "Funções" panel with every engine
 * function by category and search, and the view mode. Locked in preview or read-only. */
export function FunctionBar({ catalog, getView, mode, onMode, trailing, readOnly = false }: FunctionBarProps) {
  const { t } = useT();
  const basicSection = basicSectionLabel(t);
  const locked = mode === "preview" || readOnly;
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [filter, setFilter] = useState("");
  const [category, setCategory] = useState<string>("all");
  const groups = groupByCategory(catalog);
  const run = (f: (v: EditorView) => void) => {
    const v = getView();
    if (v) f(v);
  };
  const items = quick(t);
  const formats = useRef<HTMLDivElement>(null);
  const functions = useRef<HTMLSpanElement>(null);
  const [room, setRoom] = useState(Infinity);
  const [more, setMore] = useState<HTMLElement | null>(null);
  useLayoutEffect(() => {
    const bar = formats.current;
    if (!bar || typeof ResizeObserver === "undefined") return;
    const measure = () => setRoom(bar.clientWidth - (functions.current?.offsetWidth ?? 0) - DIVIDER_WIDTH);
    const seen = new ResizeObserver(measure);
    seen.observe(bar);
    // Its words change with the language and once the font is in.
    if (functions.current) seen.observe(functions.current);
    measure();
    return () => seen.disconnect();
  }, []);
  const shown = fitting(items, room);
  // Everything fits again: the open menu goes with the button it hung from.
  const allFit = shown >= items.length;
  useEffect(() => {
    if (allFit) setMore(null);
  }, [allFit]);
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
    <div className="qn-toolbar" role="toolbar" aria-label={t("functionbar:toolbar_aria")}>
      {/* The view modes and the note's buttons go to a line of their own when
          the pane is narrow, and the formatting keeps its room. */}
      <div className="qn-toolbar-scroll" ref={formats}>
        {items.slice(0, shown).map((q, i) =>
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
        {!allFit && (
          <Tooltip title={t("functionbar:more")}>
            <span>
              <IconButton
                size="small"
                icon="more_horiz"
                label={t("functionbar:more")}
                aria-haspopup="menu"
                aria-expanded={!!more}
                onMouseDown={(e) => e.preventDefault()}
                onClick={(e) => setMore(e.currentTarget)}
                disabled={locked}
              />
            </span>
          </Tooltip>
        )}
        <Menu anchor={more} open={!!more} onClose={() => setMore(null)} aria-label={t("functionbar:more")}>
          {items.slice(shown).map((q, i) =>
            q === "sep" ? (
              i > 0 && <Divider key={i} />
            ) : (
              <MenuItem
                key={q.label}
                icon={typeof q.icon === "string" ? q.icon : undefined}
                onClick={() => {
                  setMore(null);
                  run(q.run);
                }}
              >
                {q.label}
              </MenuItem>
            ),
          )}
        </Menu>
        <Divider vertical style={{ margin: "8px 4px" }} />
        <span ref={functions} style={{ display: "inline-flex", flexShrink: 0 }}>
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
            {t("functionbar:functions")}
            <Icon name="keyboard_arrow_down" size={16} style={{ marginInlineStart: 2, verticalAlign: "middle" }} />
          </Button>
        </span>
      </div>
      <div className="qn-toolbar-end">
        <Segmented
          dense
          aria-label={t("functionbar:view_mode")}
          value={mode}
          onChange={onMode}
          style={{ flexShrink: 0 }}
          options={[
            { value: "edit", icon: "edit", label: t("functionbar:mode_edit"), title: t("functionbar:mode_edit_hint") },
            { value: "split", icon: "vertical_split", label: t("functionbar:mode_split"), title: t("functionbar:mode_split_hint") },
            { value: "preview", icon: "visibility", label: t("functionbar:mode_preview"), title: t("functionbar:mode_preview_hint") },
          ]}
        />
        {trailing}
      </div>
      <Popover anchor={anchor} open={!!anchor} onClose={() => setAnchor(null)} aria-label={t("functionbar:functions")} width={420} maxHeight={520}>
        <div className="qn-popover-head">
          <div className="qn-popover-search">
            <input
              data-autofocus
              className="qn-search-input"
              placeholder={t("functionbar:search_placeholder")}
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              aria-label={t("functionbar:search_aria")}
            />
          </div>
          <div className="qn-tab-chips" role="tablist" aria-label={t("functionbar:categories")}>
            {[["all", t("functionbar:all")] as const, ["basic", basicSection] as const, ...groups.map(([c]) => [c, categoryLabel(c, t)] as const)].map(([c, label]) => (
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
                {basicSection}
              </div>
              <List dense aria-label={basicSection}>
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
                {categoryLabel(c, t)}
              </div>
              <List dense aria-label={categoryLabel(c, t)}>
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
          {nothing && <p style={{ padding: 16, margin: 0, color: "var(--md-sys-color-on-surface-variant)", fontSize: 14 }}>{t("functionbar:nothing")}</p>}
        </div>
      </Popover>
    </div>
  );
}
