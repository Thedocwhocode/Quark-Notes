import { createContext, useContext, useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type ReactElement, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { IconButton } from "./Button";
import type { IconName } from "./icons";
import { useT } from "../i18n";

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
  const { t } = useT();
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
      {onClose && <IconButton size="small" label={t("ui:close")} icon="close" onClick={onClose} className="qn-alert-close" />}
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
  if (!open) return null;
  // The surface owns the hover and focus state, so closing the snackbar drops it
  // and a later opening starts its timer fresh.
  return (
    <SnackbarSurface onClose={onClose} autoHideDuration={autoHideDuration}>
      {children}
    </SnackbarSurface>
  );
}

/** The snackbar itself: closes after `autoHideDuration`, but not while the pointer is
 * over it or the focus is inside. */
function SnackbarSurface({ onClose, autoHideDuration, children }: { onClose: () => void; autoHideDuration: number; children: ReactNode }) {
  // Hover and focus are tracked apart: the pointer leaving must not restart the
  // timer while a keyboard user is still inside, and the other way round.
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const held = hovered || focused;
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    if (held) return;
    const t = setTimeout(() => close.current(), autoHideDuration);
    return () => clearTimeout(t);
  }, [held, autoHideDuration]);
  return createPortal(
    <div
      className="qn-snackbar"
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      onFocus={() => setFocused(true)}
      onBlur={(e) => {
        // Moving between controls inside the snackbar keeps it held.
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setFocused(false);
      }}
    >
      {/* Words alone would float over the page with nothing behind them. */}
      {typeof children === "string" ? <Alert severity="info">{children}</Alert> : children}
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
/** Whether the app is drawn dark. */
export const useDark = () => useContext(DarkContext);

const FOCUSABLE = "button, input, select, textarea, a[href], [tabindex]";

/** The element that actually takes focus: the control itself, or the one inside a Material element's shadow root. */
export function focusTarget(anchor: HTMLElement): HTMLElement | null {
  for (const el of anchor.querySelectorAll<HTMLElement>("*")) {
    if (el.matches(FOCUSABLE)) return el;
    // An icon has no control inside; a Material control does once rendered.
    const inner = el.localName.startsWith("md-") ? el.shadowRoot?.querySelector<HTMLElement>(FOCUSABLE) : null;
    if (inner) return inner;
  }
  return null;
}

/** The first Material element inside `host` other than an icon, if any. */
function mdElement(host: HTMLElement) {
  return [...host.querySelectorAll("*")].find((e) => e.localName.startsWith("md-") && e.localName !== "md-icon") as
    | (Element & { updateComplete?: Promise<unknown> })
    | undefined;
}

type Described = HTMLElement & { ariaDescribedByElements?: Element[] | null };

/** Room in pixels between a tip and the window's edge. */
const EDGE = 4;

/**
 * A plain tip shown on hover or keyboard focus after a short delay, above the
 * element (below it when there is no room). Escape hides it. Its text is also
 * the accessible description of the control it wraps, so a screen reader hears
 * it on focus, unless it only repeats the control's own name.
 */
export function Tooltip({ title, children, enterDelay = 400 }: { title: ReactNode; children: ReactElement; enterDelay?: number }) {
  const id = useId();
  const anchor = useRef<HTMLSpanElement>(null);
  const desc = useRef<HTMLSpanElement>(null);
  const tip = useRef<HTMLDivElement>(null);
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

  // Decide whether the tip adds anything for a screen reader: it doesn't when the
  // control's own name or text already says it (most icon buttons).
  const [describe, setDescribe] = useState(false);
  useEffect(() => {
    const host = anchor.current;
    if (!host || !title) return;
    let cancelled = false;
    const decide = () => {
      if (cancelled) return;
      const target = focusTarget(host);
      if (!target) return setDescribe(false);
      if (typeof title !== "string") return setDescribe(true);
      const md = target.getRootNode() instanceof ShadowRoot ? ((target.getRootNode() as ShadowRoot).host as HTMLElement) : null;
      const said = [target, md]
        .filter((e): e is HTMLElement => !!e)
        .flatMap((e) => [e.getAttribute("aria-label") ?? "", e.textContent ?? ""]);
      const tip = title.trim();
      setDescribe(!said.some((t) => t.includes(tip)));
    };
    // A Material element renders its inner control after its first update.
    const md = mdElement(host);
    if (md?.updateComplete) void md.updateComplete.then(decide);
    else decide();
    return () => {
      cancelled = true;
    };
  }, [title]);

  // Point the focused control at the hidden copy of the text. A control inside a
  // Material element's shadow root can't use an id across that boundary, so it
  // gets the element reference instead; existing descriptions are kept.
  useEffect(() => {
    const host = anchor.current;
    const text = desc.current;
    if (!describe || !host || !text) return;
    const target = focusTarget(host) as Described | null;
    if (!target) return;
    if (target.getRootNode() === host.getRootNode()) {
      const ids = (target.getAttribute("aria-describedby") ?? "").split(/\s+/).filter(Boolean);
      if (!ids.includes(id)) target.setAttribute("aria-describedby", [...ids, id].join(" "));
      return () => {
        const left = (target.getAttribute("aria-describedby") ?? "").split(/\s+/).filter((t) => t && t !== id);
        if (left.length) target.setAttribute("aria-describedby", left.join(" "));
        else target.removeAttribute("aria-describedby");
      };
    }
    const before = target.ariaDescribedByElements ?? [];
    target.ariaDescribedByElements = [...before.filter((e) => e !== text), text];
    return () => {
      target.ariaDescribedByElements = (target.ariaDescribedByElements ?? []).filter((e) => e !== text);
    };
  }, [describe, id]);

  useLayoutEffect(() => {
    if (!open || !anchor.current) return;
    const r = anchor.current.getBoundingClientRect();
    // The tip is drawn (this runs before the screen shows it) and then placed:
    // a long one is several lines tall and needs that much room above.
    const { height = 0, width = 0 } = tip.current?.getBoundingClientRect() ?? {};
    const below = r.top < height + 6 + EDGE;
    const half = width / 2 + EDGE;
    const middle = r.left + r.width / 2;
    // Near a side of the window the tip stops at the edge instead of leaving it.
    const x = Math.max(half, Math.min(middle, window.innerWidth - half));
    setPos({ x, y: below ? r.bottom + 6 : r.top - 6, below });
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
      {describe && (
        <span ref={desc} id={id} hidden>
          {title}
        </span>
      )}
      {open &&
        createPortal(
          <div
            ref={tip}
            role="tooltip"
            aria-hidden="true"
            className={["qn-tooltip", pos?.below ? "qn-below" : ""].join(" ").trim()}
            style={{ left: pos?.x ?? 0, top: pos?.y ?? 0 }}
          >
            {title}
          </div>,
          document.body,
        )}
    </span>
  );
}
