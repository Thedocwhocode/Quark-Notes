import type { MouseEvent, ReactNode } from "react";
import { createPortal } from "react-dom";
import "@material/web/menu/menu.js";
import "@material/web/menu/menu-item.js";
import { addGlass } from "./glass";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

export interface MenuProps {
  /** The element the menu opens next to; no element, no menu. */
  anchor: HTMLElement | null | undefined;
  open: boolean;
  onClose: () => void;
  children: ReactNode;
  "aria-label"?: string;
}

/**
 * A Material menu anchored to an element. Picking an item closes it. It is
 * rendered at the end of the page, so a scrolling list or a transformed
 * toolbar around the anchor cannot clip or shift it.
 */
export function Menu({ anchor, open, onClose, children, ...rest }: MenuProps) {
  if (!anchor) return null;
  return createPortal(
    <md-menu {...rest} ref={addGlass} anchorElement={anchor} positioning="fixed" open={open} onclosed={() => onClose()}>
      {children}
    </md-menu>,
    document.body,
  );
}

export interface MenuItemProps {
  onClick?: (e: MouseEvent<HTMLElement>) => void;
  icon?: IconName;
  disabled?: boolean;
  /** `error` for a destructive item. */
  tone?: "error";
  children: ReactNode;
  /** Keep the menu open after this item is picked. */
  keepOpen?: boolean;
  /** A second, smaller line under the label. */
  supporting?: ReactNode;
  onMouseDown?: (e: MouseEvent<HTMLElement>) => void;
}

/** One item of a Material menu, with an optional icon and second line; a disabled one
 * ignores clicks. */
export function MenuItem({ onClick, icon, disabled, tone, children, keepOpen, supporting, onMouseDown }: MenuItemProps) {
  return (
    <md-menu-item
      className={tone ? `qn-tone-${tone}` : undefined}
      disabled={disabled}
      keep-open={keepOpen ? true : undefined}
      onMouseDown={onMouseDown}
      onClick={(e: MouseEvent<HTMLElement>) => {
        if (!disabled) onClick?.(e);
      }}
    >
      {icon && <Icon name={icon} slot="start" />}
      <div slot="headline">{children}</div>
      {supporting && <div slot="supporting-text">{supporting}</div>}
    </md-menu-item>
  );
}
