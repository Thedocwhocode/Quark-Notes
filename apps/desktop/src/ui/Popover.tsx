import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import "@material/web/elevation/elevation.js";

export interface PopoverProps {
  /** The element the panel opens under; null keeps it closed. */
  anchor: HTMLElement | null;
  open: boolean;
  onClose: () => void;
  children: ReactNode;
  "aria-label": string;
  width?: number;
  maxHeight?: number;
  style?: CSSProperties;
}

/**
 * A panel that opens under a button and holds free content, such as a search
 * box and a list (md-menu only takes menu items and steals typing for its
 * typeahead). It lives in the body, so a scrolling or transformed toolbar
 * cannot clip it. Escape, a click outside or Tab out of it closes it, and
 * focus goes back to the button that opened it.
 */
export function Popover({ anchor, open, onClose, children, width = 360, maxHeight = 480, style, ...rest }: PopoverProps) {
  const panel = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null);
  const shown = open && !!anchor;

  useLayoutEffect(() => {
    if (!shown || !anchor) return;
    const place = () => {
      const r = anchor.getBoundingClientRect();
      const left = Math.max(8, Math.min(r.left, window.innerWidth - width - 8));
      setPos({ top: r.bottom + 4, left });
    };
    place();
    window.addEventListener("resize", place);
    window.addEventListener("scroll", place, true);
    return () => {
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", place, true);
    };
  }, [shown, anchor, width]);

  useEffect(() => {
    if (!shown) return;
    const outside = (e: PointerEvent | MouseEvent) => {
      const t = e.target as Node;
      if (panel.current?.contains(t) || anchor?.contains(t)) return;
      onClose();
    };
    document.addEventListener("mousedown", outside);
    return () => document.removeEventListener("mousedown", outside);
  }, [shown, anchor, onClose]);

  // Back to the opener when the panel goes away, wherever focus was.
  useEffect(() => {
    if (!shown) return;
    return () => {
      if (anchor?.isConnected) anchor.focus();
    };
  }, [shown, anchor]);

  if (!shown) return null;
  return createPortal(
    <div
      {...rest}
      ref={panel}
      role="dialog"
      className="qn-popover"
      style={{ top: pos?.top ?? 0, left: pos?.left ?? 0, width, maxHeight, visibility: pos ? "visible" : "hidden", ...style }}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          onClose();
        }
      }}
      onBlur={(e) => {
        const next = e.relatedTarget as Node | null;
        if (next && !panel.current?.contains(next)) onClose();
      }}
    >
      <md-elevation />
      {children}
    </div>,
    document.body,
  );
}
