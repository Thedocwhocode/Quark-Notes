// A folder's own icon, from one of the icon sets, drawn from plain data as
// SVG elements (no HTML string reaches the page). Until its set has loaded,
// or when the icon is unknown to this version, the usual folder is drawn.
import { createElement, useEffect, useState, type ReactNode } from "react";
import { Icon, useDark } from "../ui";
import { findIcon, folderColor, loadSet, onSetLoaded, parseIcon, type IconCatalog, type IconSet, type IconShape } from "../lib/folderStyle";

/** Icon shapes, given as plain `[tag, attributes, children]` data, as React SVG elements. */
function draw(shapes: IconShape[]): ReactNode[] {
  return shapes.map(([tag, attrs, children], i) => createElement(tag, { key: i, ...attrs }, children ? draw(children) : undefined));
}

/** One icon of a loaded set, at a given size and color. */
export function SetIcon({ catalog, shapes, size = 20, color }: { catalog: Pick<IconCatalog, "viewBox" | "root">; shapes: IconShape[]; size?: number; color?: string | null }) {
  return (
    <svg
      viewBox={catalog.viewBox}
      width={size}
      height={size}
      focusable="false"
      aria-hidden="true"
      {...catalog.root}
      style={{ color: color ?? undefined, flex: "none", display: "block" }}
    >
      {draw(shapes)}
    </svg>
  );
}

/**
 * Loads a set for a component, or gives null while it loads or failed. A
 * load that failed here is picked up when a later try anywhere succeeds.
 */
function useIconSet(set: IconSet | null): IconCatalog | null {
  const [state, setState] = useState<{ set: IconSet; catalog: IconCatalog } | null>(null);
  useEffect(() => {
    if (!set) return;
    let live = true;
    const take = () =>
      loadSet(set).then(
        (catalog) => live && setState({ set, catalog }),
        () => undefined,
      );
    const stop = onSetLoaded(set, () => void take());
    void take();
    return () => {
      live = false;
      stop();
    };
  }, [set]);
  return state && state.set === set ? state.catalog : null;
}

/** The icon a folder shows in the sidebar: its own, or the usual one. */
export function FolderIcon({ icon, color, open = false, size = 18 }: { icon: string | null; color: string | null; open?: boolean; size?: number }) {
  const dark = useDark();
  const parsed = parseIcon(icon);
  const catalog = useIconSet(parsed?.set ?? null);
  const hex = folderColor(color, dark);
  const shapes = parsed && catalog ? findIcon(catalog, parsed.name) : null;
  if (catalog && shapes) {
    return (
      <span className="qn-folder-icon" data-icon={icon ?? undefined} style={{ display: "inline-flex", width: size, height: size, alignItems: "center", justifyContent: "center" }}>
        <SetIcon catalog={catalog} shapes={shapes} size={size} color={hex} />
      </span>
    );
  }
  return <Icon name={open ? "folder_open" : "folder"} size={size} className="qn-folder-icon" style={hex ? { color: hex } : undefined} />;
}
