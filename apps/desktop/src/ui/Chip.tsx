import type { CSSProperties, MouseEvent } from "react";
import "@material/web/chips/assist-chip.js";
import "@material/web/chips/filter-chip.js";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

export interface ChipProps {
  label: string;
  /** With a handler, a Material assist chip; without one, a static label. */
  onClick?: (e: MouseEvent<HTMLElement>) => void;
  /** A filter chip: toggles on click and shows `selected`. */
  selected?: boolean;
  icon?: IconName;
  tone?: "primary" | "success" | "warning" | "error";
  outlined?: boolean;
  disabled?: boolean;
  title?: string;
  style?: CSSProperties;
  "aria-label"?: string;
}

/** A filter chip when `selected` is given, an assist chip with `onClick`, otherwise a
 * static label. */
export function Chip({ label, onClick, selected, icon, tone, outlined, disabled, title, style, ...rest }: ChipProps) {
  const toneClass = tone ? `qn-tone-${tone}` : "";
  if (selected !== undefined) {
    return (
      <md-filter-chip
        {...rest}
        className={toneClass || undefined}
        label={label}
        selected={selected}
        disabled={disabled}
        title={title}
        style={style}
        onClick={(e: MouseEvent<HTMLElement>) => {
          // Controlled: md must not flip `selected` on its own.
          e.preventDefault();
          if (!disabled) onClick?.(e);
        }}
      >
        {icon && <Icon name={icon} slot="icon" />}
      </md-filter-chip>
    );
  }
  if (onClick) {
    return (
      <md-assist-chip
        {...rest}
        className={toneClass || undefined}
        label={label}
        disabled={disabled}
        title={title}
        style={style}
        onClick={(e: MouseEvent<HTMLElement>) => !disabled && onClick(e)}
      >
        {icon && <Icon name={icon} slot="icon" />}
      </md-assist-chip>
    );
  }
  return (
    <span
      {...rest}
      title={title}
      style={style}
      className={["qn-chip", outlined ? "qn-outlined" : "", toneClass].join(" ").trim()}
    >
      {icon && <Icon name={icon} size={16} />}
      {label}
    </span>
  );
}
