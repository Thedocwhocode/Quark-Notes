import type { CSSProperties } from "react";
import "@material/web/icon/icon.js";
import { icons, type IconName } from "./icons";

const cache = new Map<IconName, string[]>();

/** The path data of one icon, read once from its SVG file. */
function paths(name: IconName): string[] {
  let d = cache.get(name);
  if (!d) {
    d = [...icons[name].matchAll(/\sd="([^"]+)"/g)].map((m) => m[1]);
    cache.set(name, d);
  }
  return d;
}

export interface IconProps {
  name: IconName;
  /** Side in pixels; 20 by default (the app's dense layout). */
  size?: number;
  slot?: string;
  className?: string;
  style?: CSSProperties;
}

/** A Material Symbol, drawn as an inline SVG inside `md-icon`. */
export function Icon({ name, size, slot, className, style }: IconProps) {
  const s = size ? ({ "--md-icon-size": `${size}px`, ...style } as CSSProperties) : style;
  return (
    <md-icon slot={slot} className={className} style={s} aria-hidden="true">
      <svg viewBox="0 -960 960 960" width="100%" height="100%" fill="currentColor" focusable="false">
        {paths(name).map((d, i) => (
          <path key={i} d={d} />
        ))}
      </svg>
    </md-icon>
  );
}
