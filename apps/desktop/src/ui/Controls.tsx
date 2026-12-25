import type { CSSProperties, FormEvent, ReactNode } from "react";
import "@material/web/switch/switch.js";
import "@material/web/checkbox/checkbox.js";
import "@material/web/slider/slider.js";
import "@material/web/divider/divider.js";
import "@material/web/progress/linear-progress.js";
import "@material/web/progress/circular-progress.js";

export interface SwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  /** The label beside the switch; also its accessible name. */
  label?: ReactNode;
  "aria-label"?: string;
  disabled?: boolean;
}

/** A Material switch controlled by `checked`: a change the parent refuses is put back. */
export function Switch({ checked, onChange, label, disabled, ...rest }: SwitchProps) {
  // The inner input cannot see a label outside its shadow root: name it too.
  const name = rest["aria-label"] ?? (typeof label === "string" ? label : undefined);
  const sw = (
    <md-switch
      {...rest}
      aria-label={name}
      icons
      selected={checked}
      disabled={disabled}
      onchange={(e: Event) => {
        // md flips its own state before the event; put it back on `checked`
        // so a refused change does not leave the switch showing the new one.
        const host = e.currentTarget as unknown as { selected: boolean };
        const next = host.selected;
        host.selected = checked;
        onChange(next);
      }}
    />
  );
  if (!label) return sw;
  return (
    <label className="qn-control-label">
      {sw}
      <span>{label}</span>
    </label>
  );
}

export interface CheckboxProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: ReactNode;
  "aria-label"?: string;
  disabled?: boolean;
  /** The box itself starts at the row's edge, in line with what sits below it:
   * the room Material leaves around it for the finger goes outside. */
  flush?: boolean;
}

/** A Material checkbox, with its label beside it when one is given. */
export function Checkbox({ checked, onChange, label, disabled, flush, ...rest }: CheckboxProps) {
  const name = rest["aria-label"] ?? (typeof label === "string" ? label : undefined);
  const box = (
    <md-checkbox
      {...rest}
      className={flush ? "qn-check-flush" : undefined}
      aria-label={name}
      checked={checked}
      disabled={disabled}
      touch-target="wrapper"
      onchange={(e: Event) => onChange((e.currentTarget as HTMLInputElement).checked)}
    />
  );
  if (!label) return box;
  return (
    <label className="qn-control-label">
      {box}
      <span>{label}</span>
    </label>
  );
}

export interface SliderProps {
  value: number;
  onChange: (value: number) => void;
  min?: number;
  max?: number;
  step?: number;
  "aria-label": string;
  /** Shows the value above the handle while dragging. */
  labeled?: boolean;
  style?: CSSProperties;
}

/** A Material slider that reports each value as it moves. */
export function Slider({ value, onChange, labeled, ...rest }: SliderProps) {
  return (
    <md-slider
      {...rest}
      value={value}
      labeled={labeled}
      onInput={(e: FormEvent<HTMLElement>) => onChange(Number((e.currentTarget as HTMLInputElement).value))}
    />
  );
}

/** A hairline; `vertical` for one between toolbar buttons. */
export function Divider({ inset, vertical, style }: { inset?: boolean; vertical?: boolean; style?: CSSProperties }) {
  return <md-divider inset={inset} className={vertical ? "qn-divider-vertical" : undefined} style={style} />;
}

export interface ProgressProps {
  /** 0 to 1; leave out for a busy indicator with no known end. */
  value?: number;
  kind?: "linear" | "circular";
  /** Side of a circular indicator in pixels. */
  size?: number;
  "aria-label"?: string;
  /** Color of the bar: a strength meter goes from error to success. */
  tone?: "success" | "warning" | "error";
  style?: CSSProperties;
  className?: string;
}

/** A linear or circular progress bar; without `value` it spins with no known end. */
export function Progress({ value, kind = "linear", size, style, tone, className, ...rest }: ProgressProps) {
  const classes = [tone ? `qn-tone-${tone}` : "", className ?? ""].join(" ").trim() || undefined;
  const indeterminate = value === undefined;
  if (kind === "circular") {
    const s = size ? ({ "--md-circular-progress-size": `${size}px`, ...style } as CSSProperties) : style;
    return <md-circular-progress {...rest} className={classes} style={s} value={value ?? 0} indeterminate={indeterminate} />;
  }
  return <md-linear-progress {...rest} className={classes} style={style} value={value ?? 0} indeterminate={indeterminate} />;
}
