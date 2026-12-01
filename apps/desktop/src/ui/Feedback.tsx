import { createContext, useContext, useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type ReactElement, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { IconButton } from "./Button";
import type { IconName } from "./icons";

export type Severity = "error" | "warning" | "info" | "success";

const SEVERITY_ICON: Record<Severity, IconName> = {
  error: "error",
  warning: "warning",
  info: "info",
  success: "check_circle",
};

/**
 * A message in a colored band: an error, a warning, a note or a success. It is
 * announced as an alert (as MUI's was), so a screen reader reads it when it
 * appears. `filled` is the strong version used in snackbars.
 */
export function Alert({
  severity = "info",
  onClose,
  variant = "tonal",
  children,
  className,
  style,
}: {
  severity?: Severity;
  onClose?: () => void;
  variant?: "tonal" | "filled";
  children: ReactNode;
  className?: string;
  style?: CSSProperties;
}) {
  return (
    <div
      role="alert"
      className={["qn-alert", `qn-alert-${severity}`, variant === "filled" ? "qn-alert-filled" : "", className ?? ""].join(" ").trim()}
      style={style}
    >
      <span className="qn-alert-icon" aria-hidden="true">
        <Icon name={SEVERITY_ICON[severity]} size={20} />
      </span>
      <div className="qn-alert-text">{children}</div>
      {onClose && <IconButton size="small" label="Fechar" icon="close" onClick={onClose} className="qn-alert-close" />}
    </div>
  );
}

/**
 * A short message at the bottom of the window that goes away on its own after
 * `autoHideDuration`, waiting while the pointer or focus is on it.
 */
export function Snackbar({
  open,
  onClose,
  autoHideDuration = 6000,
  children,
}: {
  open: boolean;
  onClose: () => void;
  autoHideDuration?: number;
  children: ReactNode;
}) {
  const [held, setHeld] = useState(false);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    if (!open || held) return;
    const t = setTimeout(() => close.current(), autoHideDuration);
    return () => clearTimeout(t);
  }, [open, held, autoHideDuration]);
  if (!open) return null;
  return createPortal(
    <div
      className="qn-snackbar"
      onPointerEnter={() => setHeld(true)}
      onPointerLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
    >
      {children}
    </div>,
    document.body,
  );
}

/** A count over an icon, such as the invitations waiting in the inbox. */
export function Badge({ count, children, label }: { count: number; children: ReactNode; label?: string }) {
  return (
    <span className="qn-badge-host">
      {children}
      {count > 0 && (
        <span className="qn-badge" aria-label={label}>
          {count > 99 ? "99+" : count}
        </span>
      )}
    </span>
  );
}

/** Whether the app is drawn dark; set once by App from the system setting. */
export const DarkContext = createContext(false);
export const useDark = () => useContext(DarkContext);

/**
 * A plain tip shown on hover or keyboard focus after a short delay, above the
 * element (below it when there is no room). It is visual help only: the
 * controls it wraps carry their own accessible names. Escape hides it.
 */
export function Tooltip({ title, children, enterDelay = 400 }: { title: ReactNode; children: ReactElement; enterDelay?: number }) {
  const id = useId();
  const anchor = useRef<HTMLSpanElement>(null);
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<{ x: number; y: number; below: boolean } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const show = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => setOpen(true), enterDelay);
  };
  const hide = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    setOpen(false);
  };
  useEffect(() => () => {
    if (timer.current) clearTimeout(timer.current);
  }, []);

  useLayoutEffect(() => {
    if (!open || !anchor.current) return;
    const r = anchor.current.getBoundingClientRect();
    const below = r.top < 40;
    setPos({ x: r.left + r.width / 2, y: below ? r.bottom + 6 : r.top - 6, below });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const esc = (e: KeyboardEvent) => e.key === "Escape" && hide();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [open]);

  if (!title) return children;
  return (
    <span
      ref={anchor}
      className="qn-tooltip-anchor"
      onPointerEnter={show}
      onPointerLeave={hide}
      onPointerDown={hide}
      onFocus={show}
      onBlur={hide}
    >
      {children}
      {open &&
        pos &&
        createPortal(
          <div
            id={id}
            role="tooltip"
            className={["qn-tooltip", pos.below ? "qn-below" : ""].join(" ").trim()}
            style={{ left: pos.x, top: pos.y }}
          >
            {title}
          </div>,
          document.body,
        )}
    </span>
  );
}
