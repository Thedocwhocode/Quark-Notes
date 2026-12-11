import { useEffect, useId, useState, type CSSProperties, type FormEvent, type ReactNode } from "react";
import "@material/web/dialog/dialog.js";
import { FormIdContext } from "./Button";
import { addGlass } from "./glass";

export interface DialogProps {
  open: boolean;
  /** Called on Escape or a click outside; leave it out to keep the dialog up (a running job). */
  onClose?: () => void;
  title?: ReactNode;
  children?: ReactNode;
  /** Buttons along the bottom. */
  actions?: ReactNode;
  /** Wraps the content in a form; a `type="submit"` button in `actions` sends it. */
  onSubmit?: () => void;
  size?: "xs" | "sm" | "md";
  className?: string;
  contentStyle?: CSSProperties;
  "aria-label"?: string;
}

/**
 * A Material dialog. React owns `open`: Escape and the scrim ask `onClose`
 * instead of closing it themselves, and the content stays mounted until the
 * closing animation ends.
 */
export function Dialog({ open, onClose, title, children, actions, onSubmit, size = "sm", className, contentStyle, ...rest }: DialogProps) {
  const [shown, setShown] = useState(open);
  const formId = useId();
  useEffect(() => {
    if (open) setShown(true);
  }, [open]);
  if (!shown && !open) return null;
  const content = onSubmit ? (
    <form
      slot="content"
      id={formId}
      style={contentStyle}
      className="qn-dialog-content"
      onSubmit={(e: FormEvent) => {
        e.preventDefault();
        onSubmit();
      }}
    >
      {children}
    </form>
  ) : (
    <div slot="content" style={contentStyle} className="qn-dialog-content">
      {children}
    </div>
  );
  return (
    <FormIdContext value={onSubmit ? formId : undefined}>
      <md-dialog
        {...rest}
        ref={addGlass}
        className={[`qn-dialog-${size}`, className ?? ""].join(" ").trim()}
        open={open}
        oncancel={(e: Event) => {
          e.preventDefault();
          onClose?.();
        }}
        onclosed={() => {
          if (!open) setShown(false);
        }}
      >
        {title && <div slot="headline">{title}</div>}
        {content}
        {actions && <div slot="actions">{actions}</div>}
      </md-dialog>
    </FormIdContext>
  );
}
