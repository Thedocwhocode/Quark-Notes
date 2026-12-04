// "Ícone e cor…", from a folder's menu: picks one icon from the four open
// sets the app carries (Tabler, Phosphor, Lucide and Healthicons), found by
// name or by theme, and a color from the palette or any color at all. Rust
// checks both again before it keeps them, and they reach the vault's other
// devices with the folder.
import { useEffect, useMemo, useRef, useState } from "react";
import { Alert, Button, Chip, Dialog, Icon, Segmented, TextField, useDark } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import type { Folder } from "../lib/types";
import {
  contrast,
  findIcon,
  folderColor,
  ICON_SETS,
  isPaletteName,
  loadSet,
  PALETTE,
  PALETTE_NAMES,
  parseIcon,
  searchIcons,
  SET_NAMES,
  SIDEBAR,
  THEME_NAMES,
  type IconCatalog,
  type IconSet,
  type Theme,
} from "../lib/folderStyle";
import { SetIcon } from "./FolderIcon";

/** How many icons the grid shows at once. */
const ICON_LIMIT = 120;

type SetFilter = "all" | IconSet;

/** "Ícone e cor…": picks a folder's icon from the app's icon sets, by name or theme,
 * and its color. Open while `folder` is set. */
export function FolderStyleDialog({
  folder,
  onClose,
  onSaved,
}: {
  /** The folder; the dialog is open while it is set. */
  folder: Folder | null;
  onClose: () => void;
  onSaved: (folder: Folder) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const dark = useDark();
  const open = !!folder;
  const [icon, setIcon] = useState<string | null>(null);
  const [color, setColor] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [theme, setTheme] = useState<Theme | null>(null);
  const [setFilter, setSetFilter] = useState<SetFilter>("all");
  const [catalogs, setCatalogs] = useState<Partial<Record<IconSet, IconCatalog>>>({});
  const [failed, setFailed] = useState<IconSet[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // A save started in an earlier opening reports nothing in the next one.
  const opening = useRef(0);

  useEffect(() => {
    if (!folder) return;
    opening.current += 1;
    setIcon(parseIcon(folder.icon) ? folder.icon : null);
    setColor(folder.color);
    setQuery("");
    setTheme(null);
    setSetFilter("all");
    setBusy(false);
    setError(null);
    setFailed([]);
    let live = true;
    for (const set of ICON_SETS) {
      loadSet(set).then(
        (c) => live && setCatalogs((all) => (all[set] ? all : { ...all, [set]: c })),
        () => live && setFailed((all) => (all.includes(set) ? all : [...all, set])),
      );
    }
    return () => {
      live = false;
    };
    // oxlint-disable-next-line react-hooks/exhaustive-deps -- the form is filled once per opening, from the folder as it was then
  }, [folder?.id, open]);

  const shown = useMemo(() => {
    const list = (setFilter === "all" ? ICON_SETS : [setFilter]).map((s) => catalogs[s]).filter((c): c is IconCatalog => !!c);
    return searchIcons(list, query, theme, ICON_LIMIT);
  }, [catalogs, setFilter, query, theme]);

  const chosen = parseIcon(icon);
  const chosenCatalog = chosen ? catalogs[chosen.set] : undefined;
  const chosenShapes = chosen && chosenCatalog ? findIcon(chosenCatalog, chosen.name) : null;
  const hex = folderColor(color, dark);
  const free = color && !isPaletteName(color) ? hex : null;
  const faint = free !== null && contrast(free, SIDEBAR[dark ? "dark" : "light"]) < 3;
  // Still loading while any set has neither arrived nor failed.
  const loading = ICON_SETS.some((s) => !catalogs[s] && !failed.includes(s));
  const changed = !!folder && (icon !== (parseIcon(folder.icon) ? folder.icon : null) || color !== folder.color);

  async function save() {
    if (!folder) return;
    const mine = opening.current;
    setBusy(true);
    setError(null);
    try {
      const f = await api.setFolderStyle(folder.id, icon, color);
      if (mine !== opening.current) return;
      onSaved(f);
      onClose();
    } catch (e) {
      if (mine === opening.current) setError(errorText(e));
    } finally {
      if (mine === opening.current) setBusy(false);
    }
  }

  return (
    <Dialog
      open={open}
      onClose={busy ? undefined : onClose}
      title={t("folderstyle:title")}
      size="md"
      actions={
        <>
          <Button
            variant="text"
            onClick={() => {
              setIcon(null);
              setColor(null);
            }}
            disabled={busy || (icon === null && color === null)}
            style={{ marginRight: "auto" }}
          >
            {t("folderstyle:reset")}
          </Button>
          <Button variant="text" onClick={onClose} disabled={busy}>
            {t("folderstyle:cancel")}
          </Button>
          <Button variant="filled" onClick={() => void save()} disabled={busy || !changed}>
            {busy ? t("folderstyle:saving") : t("folderstyle:save")}
          </Button>
        </>
      }
    >
      <div className="qn-folder-preview" aria-live="polite">
        {chosenCatalog && chosenShapes ? (
          <SetIcon catalog={chosenCatalog} shapes={chosenShapes} size={28} color={hex} />
        ) : (
          <Icon name="folder" size={28} style={hex ? { color: hex } : undefined} />
        )}
        <span className="qn-text" style={{ fontWeight: 600 }}>
          {folder?.name ?? ""}
        </span>
        <span className="qn-caption" style={{ color: "var(--md-sys-color-on-surface-variant)" }}>
          {chosen ? t("folderstyle:chosen", { name: chosen.name, set: SET_NAMES[chosen.set] }) : t("folderstyle:no_icon")}
        </span>
      </div>

      {/* While a save is on its way, the choice cannot change: what is saved is what the dialog shows. */}
      <h3 className="qn-dialog-section">{t("folderstyle:color")}</h3>
      <div role="group" aria-label={t("folderstyle:color")} className="qn-color-row">
        <button type="button" className="qn-color-choice qn-color-none" aria-pressed={color === null} aria-label={t("folderstyle:no_color")} title={t("folderstyle:no_color")} disabled={busy} onClick={() => setColor(null)}>
          <Icon name="close" size={16} />
        </button>
        {PALETTE_NAMES.map((name) => (
          <button
            key={name}
            type="button"
            className="qn-color-choice"
            aria-pressed={color === name}
            aria-label={t(`folderstyle:color_${name}`)}
            title={t(`folderstyle:color_${name}`)}
            style={{ background: PALETTE[name][dark ? "dark" : "light"] }}
            disabled={busy}
            onClick={() => setColor(name)}
          />
        ))}
        <label className="qn-color-choice qn-color-free" title={t("folderstyle:free_color")} data-pressed={free !== null}>
          <input type="color" aria-label={t("folderstyle:free_color")} value={free ?? "#808080"} disabled={busy} onChange={(e) => setColor(e.target.value.toLowerCase())} />
        </label>
      </div>
      {faint && <Alert severity="warning">{t("folderstyle:faint")}</Alert>}

      <h3 className="qn-dialog-section">{t("folderstyle:icon")}</h3>
      <TextField label={t("folderstyle:search")} value={query} onValue={setQuery} type="search" helperText={t("folderstyle:search_help")} />
      <div role="group" aria-label={t("folderstyle:themes")} className="qn-chip-row">
        {THEME_NAMES.map((name) => (
          <Chip key={name} label={t(`folderstyle:theme_${name}`)} selected={theme === name} onClick={() => setTheme(theme === name ? null : name)} />
        ))}
      </div>
      <Segmented<SetFilter>
        aria-label={t("folderstyle:sets")}
        dense
        value={setFilter}
        onChange={setSetFilter}
        options={[{ value: "all", text: t("folderstyle:all_sets") }, ...ICON_SETS.map((s) => ({ value: s, text: SET_NAMES[s] }))]}
      />
      {failed.length > 0 && <Alert severity="error">{t("folderstyle:load_failed")}</Alert>}
      <div role="group" aria-label={t("folderstyle:icons")} className="qn-icon-grid" aria-busy={loading}>
        {shown.icons.map((f) => {
          const cat = catalogs[f.set];
          if (!cat) return null;
          const label = t("folderstyle:icon_label", { name: f.name, set: SET_NAMES[f.set] });
          return (
            <button key={f.value} type="button" className="qn-icon-choice" aria-pressed={icon === f.value} aria-label={label} title={label} disabled={busy} onClick={() => setIcon(f.value)}>
              <SetIcon catalog={cat} shapes={f.shapes} size={24} color={icon === f.value ? hex : null} />
            </button>
          );
        })}
      </div>
      <p className="qn-caption" role="status" aria-live="polite" style={{ color: "var(--md-sys-color-on-surface-variant)" }}>
        {loading
          ? t("folderstyle:loading")
          : shown.icons.length === 0
            ? t("folderstyle:nothing_found")
            : shown.more
              ? t("folderstyle:more", { count: shown.icons.length })
              : t("folderstyle:found", { count: shown.icons.length })}
      </p>
      {error && <Alert severity="error">{error}</Alert>}
      <p className="qn-caption" style={{ color: "var(--md-sys-color-on-surface-variant)" }}>
        {t("folderstyle:credits", {
          list: ICON_SETS.map((s) => (catalogs[s] ? `${SET_NAMES[s]} (${catalogs[s].spdx})` : SET_NAMES[s])).join(", "),
        })}
      </p>
    </Dialog>
  );
}
