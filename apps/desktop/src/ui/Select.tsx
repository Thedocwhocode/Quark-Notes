import type { CSSProperties } from "react";
import "@material/web/select/outlined-select.js";
import "@material/web/select/select-option.js";

export interface SelectProps<T extends string> {
  value: T;
  onChange: (value: T) => void;
  options: { value: T; label: string }[];
  /** Floating label; leave it out in a dense row and name it with aria-label. */
  label?: string;
  "aria-label"?: string;
  disabled?: boolean;
  /** A shorter field for rows and toolbars. */
  dense?: boolean;
  style?: CSSProperties;
}

/** A Material outlined select for one value among a short list. */
export function Select<T extends string>({ value, onChange, options, label, dense, ...rest }: SelectProps<T>) {
  return (
    <md-outlined-select
      {...rest}
      className={dense ? "qn-select-dense" : undefined}
      label={label}
      value={value}
      onchange={(e: Event) => {
        // Same as the switch: the parent's `value` decides what is shown.
        const select = e.currentTarget as HTMLSelectElement;
        const next = select.value as T;
        select.value = value;
        onChange(next);
      }}
    >
      {options.map((o) => (
        <md-select-option key={o.value} value={o.value} selected={o.value === value}>
          <div slot="headline">{o.label}</div>
        </md-select-option>
      ))}
    </md-outlined-select>
  );
}
