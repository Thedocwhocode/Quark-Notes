import { createContext, useContext, useRef, type CSSProperties, type MouseEvent, type ReactNode, type Ref } from "react";
import "@material/web/button/filled-button.js";
import "@material/web/button/filled-tonal-button.js";
import "@material/web/button/outlined-button.js";
import "@material/web/button/text-button.js";
import "@material/web/iconbutton/icon-button.js";
import "@material/web/iconbutton/filled-icon-button.js";
import "@material/web/iconbutton/filled-tonal-icon-button.js";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

/** The id of the form a dialog wraps its content in, for submit buttons in its actions. */
export const FormIdContext = createContext<string | undefined>(undefined);

const TAGS = {
  filled: "md-filled-button",
  tonal: "md-filled-tonal-button",
  outlined: "md-outlined-button",
  text: "md-text-button",
} as const;

export interface ButtonProps {
  variant?: keyof typeof TAGS;
  /** `error` paints a destructive action in the error color. */
  tone?: "error";
  icon?: IconName;
  trailingIcon?: boolean;
  /** `submit` sends the enclosing form (or the dialog's form). */
  type?: "button" | "submit";
  form?: string;
  disabled?: boolean;
  autoFocus?: boolean;
  onClick?: (e: MouseEvent<HTMLElement>) => void;
  onMouseDown?: (e: MouseEvent<HTMLElement>) => void;
  children?: ReactNode;
  className?: string;
  style?: CSSProperties;
  title?: string;
  "aria-label"?: string;
  "aria-describedby"?: string;
  "aria-haspopup"?: boolean | "menu" | "dialog";
  "aria-expanded"?: boolean;
  "data-testid"?: string;
  ref?: Ref<HTMLElement>;
}

/**
 * A Material button. Submitting is done here, not by the element's own form
 * association, so a submit button in a dialog's action row (outside the form
 * element) still sends that form, and `disabled` always blocks the click.
 */
export function Button({
  variant = "text",
  tone,
  icon,
  trailingIcon,
  type = "button",
  form,
  disabled,
  autoFocus,
  onClick,
  children,
  className,
  ref,
  ...rest
}: ButtonProps) {
  const own = useRef<HTMLElement | null>(null);
  const dialogForm = useContext(FormIdContext);
  const Tag = TAGS[variant];
  const classes = [tone ? `qn-tone-${tone}` : "", className ?? ""].join(" ").trim() || undefined;
  return (
    <Tag
      {...rest}
      ref={(el: HTMLElement | null) => {
        own.current = el;
        if (typeof ref === "function") ref(el);
        else if (ref) (ref as { current: HTMLElement | null }).current = el;
      }}
      className={classes}
      type="button"
      data-qn-submit={type === "submit" ? (form ?? dialogForm ?? "") : undefined}
      disabled={disabled}
      autofocus={autoFocus ? true : undefined}
      has-icon={icon ? true : undefined}
      trailing-icon={icon && trailingIcon ? true : undefined}
      onClick={(e: MouseEvent<HTMLElement>) => {
        if (disabled) return;
        onClick?.(e);
        if (type !== "submit" || e.defaultPrevented) return;
        const id = form ?? dialogForm;
        const f = (id ? document.getElementById(id) : own.current?.closest("form")) as HTMLFormElement | null;
        f?.requestSubmit();
      }}
    >
      {icon && <Icon name={icon} slot="icon" />}
      {children}
    </Tag>
  );
}

const ICON_TAGS = {
  standard: "md-icon-button",
  filled: "md-filled-icon-button",
  tonal: "md-filled-tonal-icon-button",
} as const;

export interface IconButtonProps {
  /** What the button does, read by screen readers (and shown as its name in tests). */
  label: string;
  icon?: IconName;
  /** Side of the icon in pixels. */
  iconSize?: number;
  children?: ReactNode;
  variant?: keyof typeof ICON_TAGS;
  /** A toggle shows `selected` and announces itself as pressed or not. */
  toggle?: boolean;
  selected?: boolean;
  disabled?: boolean;
  size?: "small" | "medium";
  tone?: "error" | "primary";
  onClick?: (e: MouseEvent<HTMLElement>) => void;
  onMouseDown?: (e: MouseEvent<HTMLElement>) => void;
  className?: string;
  style?: CSSProperties;
  title?: string;
  ref?: Ref<HTMLElement>;
  "aria-haspopup"?: boolean | "menu" | "dialog" | "true";
  "aria-expanded"?: boolean;
  "aria-controls"?: string;
  "data-testid"?: string;
  id?: string;
}

/** A Material icon button named by `label`. A toggle is controlled from React, so the
 * element never flips `selected` on its own. */
export function IconButton({
  label,
  icon,
  iconSize,
  children,
  variant = "standard",
  toggle,
  selected,
  disabled,
  size = "medium",
  tone,
  onClick,
  className,
  ...rest
}: IconButtonProps) {
  const Tag = ICON_TAGS[variant];
  const classes = [size === "small" ? "qn-icon-small" : "", tone ? `qn-tone-${tone}` : "", className ?? ""]
    .join(" ")
    .trim();
  return (
    <Tag
      {...rest}
      aria-label={label}
      className={classes || undefined}
      type="button"
      toggle={toggle}
      selected={toggle ? !!selected : undefined}
      aria-pressed={toggle ? !!selected : undefined}
      disabled={disabled}
      onClick={(e: MouseEvent<HTMLElement>) => {
        // A toggle is controlled from React: stop md flipping `selected` on
        // its own, or it drifts from state when the handler declines.
        if (toggle) e.preventDefault();
        if (!disabled) onClick?.(e);
      }}
    >
      {icon ? <Icon name={icon} size={iconSize ?? (size === "small" ? 18 : undefined)} /> : children}
    </Tag>
  );
}
