import type { CSSProperties, ReactNode } from "react";
import "@material/web/ripple/ripple.js";
import "@material/web/focus/md-focus-ring.js";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

interface SegmentOption<T extends string> {
  value: T;
  /** Visible text; with only an icon, `label` names the segment for screen readers. */
  text?: ReactNode;
  label?: string;
  icon?: IconName;
  disabled?: boolean;
  title?: string;
}

export interface SegmentedProps<T extends string> {
  value: T | null;
  onChange: (value: T) => void;
  options: SegmentOption<T>[];
  "aria-label": string;
  /** A narrower row for toolbars. */
  dense?: boolean;
  /** Stacks the segments in a column (a tool rail). */
  vertical?: boolean;
  style?: CSSProperties;
  className?: string;
}

/**
 * A Material 3 segmented button for one choice among a few. Each segment is a
 * native button announcing whether it is pressed; picking the pressed one
 * again changes nothing, so a choice is always made.
 */
export function Segmented<T extends string>({ value, onChange, options, dense, vertical, style, className, ...rest }: SegmentedProps<T>) {
  const classes = ["qn-segmented", dense ? "qn-dense" : "", vertical ? "qn-vertical" : "", className ?? ""].join(" ").trim();
  return (
    <div {...rest} role="group" className={classes} style={style}>
      {options.map((o) => {
        const on = o.value === value;
        return (
          <button
            key={o.value}
            type="button"
            className={on ? "qn-segment qn-selected" : "qn-segment"}
            aria-pressed={on}
            aria-label={o.text ? undefined : o.label}
            title={o.title}
            disabled={o.disabled}
            onClick={() => {
              if (!on) onChange(o.value);
            }}
          >
            <md-focus-ring inward />
            <md-ripple />
            {on && !o.icon && <Icon name="check" size={18} className="qn-segment-tick" />}
            {o.icon && <Icon name={o.icon} size={dense ? 18 : 20} />}
            {o.text && <span>{o.text}</span>}
          </button>
        );
      })}
    </div>
  );
}
