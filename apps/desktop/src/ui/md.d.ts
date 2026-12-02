// Material Web elements as JSX tags. React 19 passes props to custom
// elements as properties when the element has one, and `on<event>` props as
// listeners for that event, so these only need to describe what we use.
import type { DetailedHTMLProps, HTMLAttributes } from "react";

type El<P = object> = DetailedHTMLProps<HTMLAttributes<HTMLElement>, HTMLElement> &
  P & { slot?: string; inert?: boolean };

interface ButtonLike {
  disabled?: boolean;
  type?: "button" | "submit" | "reset";
  "has-icon"?: boolean;
  "trailing-icon"?: boolean;
  autofocus?: boolean;
}

declare module "react" {
  namespace JSX {
    interface IntrinsicElements {
      "md-filled-button": El<ButtonLike>;
      "md-filled-tonal-button": El<ButtonLike>;
      "md-outlined-button": El<ButtonLike>;
      "md-text-button": El<ButtonLike>;
      "md-icon-button": El<ButtonLike & { toggle?: boolean; selected?: boolean }>;
      "md-filled-icon-button": El<ButtonLike & { toggle?: boolean; selected?: boolean }>;
      "md-filled-tonal-icon-button": El<ButtonLike & { toggle?: boolean; selected?: boolean }>;
      "md-icon": El;
      "md-outlined-text-field": El<{
        label?: string;
        value?: string;
        type?: string;
        disabled?: boolean;
        required?: boolean;
        error?: boolean;
        "error-text"?: string;
        "supporting-text"?: string;
        placeholder?: string;
        autocomplete?: string;
        name?: string;
        rows?: number;
        readOnly?: boolean;
        maxLength?: number;
        autofocus?: boolean;
        "has-trailing-icon"?: boolean;
        oninput?: (e: Event) => void;
        onkeydown?: (e: KeyboardEvent) => void;
      }>;
      "md-dialog": El<{
        open?: boolean;
        type?: "alert";
        "no-focus-trap"?: boolean;
        onopen?: (e: Event) => void;
        onclose?: (e: Event) => void;
        oncancel?: (e: Event) => void;
        onclosed?: (e: Event) => void;
        onopened?: (e: Event) => void;
      }>;
      "md-menu": El<{
        open?: boolean;
        anchor?: string;
        anchorElement?: HTMLElement | null;
        positioning?: "absolute" | "fixed" | "document" | "popover";
        "anchor-corner"?: string;
        "menu-corner"?: string;
        quick?: boolean;
        onclosed?: (e: Event) => void;
        onopened?: (e: Event) => void;
      }>;
      "md-menu-item": El<{ disabled?: boolean; selected?: boolean; "keep-open"?: boolean; type?: string }>;
      "md-list": El;
      "md-list-item": El<{ type?: "text" | "button" | "link"; disabled?: boolean }>;
      "md-outlined-select": El<{ label?: string; value?: string; disabled?: boolean; onchange?: (e: Event) => void }>;
      "md-select-option": El<{ value?: string; selected?: boolean; disabled?: boolean }>;
      "md-switch": El<{ selected?: boolean; disabled?: boolean; icons?: boolean; onchange?: (e: Event) => void }>;
      "md-checkbox": El<{ "touch-target"?: "wrapper"; checked?: boolean; disabled?: boolean; indeterminate?: boolean; onchange?: (e: Event) => void }>;
      "md-radio": El<{ checked?: boolean; disabled?: boolean; name?: string; value?: string; onchange?: (e: Event) => void }>;
      "md-divider": El<{ inset?: boolean }>;
      "md-circular-progress": El<{ indeterminate?: boolean; value?: number; max?: number }>;
      "md-linear-progress": El<{ indeterminate?: boolean; value?: number; max?: number }>;
      "md-slider": El<{ min?: number; max?: number; step?: number; value?: number; labeled?: boolean; disabled?: boolean; oninput?: (e: Event) => void; onchange?: (e: Event) => void }>;
      "md-chip-set": El;
      "md-assist-chip": El<{ label?: string; disabled?: boolean; elevated?: boolean }>;
      "md-filter-chip": El<{ label?: string; selected?: boolean; disabled?: boolean; elevated?: boolean }>;
      "md-input-chip": El<{ label?: string; disabled?: boolean; selected?: boolean; "remove-only"?: boolean; onremove?: (e: Event) => void }>;
      "md-tabs": El<{ activeTabIndex?: number; onchange?: (e: Event) => void }>;
      "md-primary-tab": El<{ active?: boolean; disabled?: boolean }>;
      "md-secondary-tab": El<{ active?: boolean; disabled?: boolean }>;
      "md-elevation": El;
      "md-focus-ring": El<{ inward?: boolean }>;
      "md-ripple": El<{ disabled?: boolean }>;
    }
  }
}
