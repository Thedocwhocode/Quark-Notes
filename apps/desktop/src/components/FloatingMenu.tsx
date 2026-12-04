// Bear/Notion-style bubble over a selection: formatting and the inline
// functions, one click each.
import { useState } from "react";
import type { EditorView } from "@codemirror/view";
import { Divider, IconButton, Menu, MenuItem, Tooltip, type IconName } from "../ui";
import type { CatalogEntry } from "../lib/catalog";
import { insertFunction, insertTemplate, TEMPLATES, toggleWrap } from "../editor/commands";
import { useT } from "../i18n";

export interface FloatingMenuProps {
  view: EditorView;
  top: number;
  left: number;
  catalog: CatalogEntry[];
}

/** The bubble over a selection in the editor, at `top` and `left`: formatting and the
 * inline text functions, one click each, without taking the focus from the text. */
export function FloatingMenu({ view, top, left, catalog }: FloatingMenuProps) {
  const { t } = useT();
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
    <div data-testid="floating-menu" onMouseDown={keep} className="qn-floating-menu" style={{ top, left }}>
      {btn(t("workspace:format_bold"), "format_bold", () => toggleWrap(view, "**"))}
      {btn(t("workspace:format_italic"), "format_italic", () => toggleWrap(view, "*"))}
      {btn(t("workspace:format_strike"), "format_strikethrough", () => toggleWrap(view, "~~"))}
      {btn(t("workspace:format_code"), "code", () => toggleWrap(view, "`"))}
      {highlight && btn(t("workspace:format_highlight"), "border_color", () => insertFunction(view, highlight))}
      {btn(t("workspace:format_link"), "link", () => insertTemplate(view, TEMPLATES.link))}
      {btn(t("workspace:format_formula"), "function", () => insertTemplate(view, "$ ${1:$SEL} $"))}
      <Divider vertical />
      <Tooltip title={t("workspace:more_styles")}>
        <IconButton size="small" onMouseDown={keep} onClick={(e) => setMore(e.currentTarget)} label={t("workspace:more_styles")} icon="more_horiz" aria-haspopup="menu" />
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
    </div>
  );
}
