import { useCallback, useContext, useEffect, useRef, type CSSProperties, type FormEvent, type KeyboardEvent, type ReactNode, type Ref } from "react";
import "@material/web/textfield/outlined-text-field.js";
import { FormIdContext } from "./Button";

/**
 * Enter in a one-line field sends its form, as a native input does. The input
 * lives in the element's shadow root, so the browser does not do it for us.
 * The form is the dialog's (its submit button sits outside it) or the closest
 * one; nothing is sent while every submit button of that form is disabled.
 */
function submitOnEnter(field: HTMLElement, dialogForm: string | undefined) {
  const form = (dialogForm ? document.getElementById(dialogForm) : field.closest("form")) as HTMLFormElement | null;
  if (!form) return;
  const submits = Array.from(document.querySelectorAll<HTMLElement & { disabled?: boolean }>("[data-qn-submit]")).filter((b) => {
    const id = b.getAttribute("data-qn-submit");
    return id ? id === form.id : b.closest("form") === form;
  });
  if (submits.length > 0 && submits.every((b) => b.disabled)) return;
  form.requestSubmit();
}

export interface TextFieldProps {
  label: string;
  value: string;
  onValue: (value: string) => void;
  type?: "text" | "password" | "email" | "search" | "url" | "number";
  /** A multi-line field; `rows` is its height in lines. */
  multiline?: boolean;
  rows?: number;
  /** Help under the field; replaced by `errorText` while `error` is on. */
  helperText?: ReactNode;
  error?: boolean;
  errorText?: string;
  placeholder?: string;
  disabled?: boolean;
  readOnly?: boolean;
  required?: boolean;
  autoFocus?: boolean;
  autoComplete?: string;
  spellCheck?: boolean;
  name?: string;
  maxLength?: number;
  /** Mono text, for recovery words and keys. */
  mono?: boolean;
  /** An icon button (or other control) at the end of the field. */
  trailing?: ReactNode;
  onKeyDown?: (e: KeyboardEvent<HTMLElement>) => void;
  onBlur?: () => void;
  className?: string;
  style?: CSSProperties;
  ref?: Ref<HTMLElement>;
  "aria-describedby"?: string;
  "data-testid"?: string;
}

/** A Material outlined text field, controlled by `value` and `onValue`. */
export function TextField({
  label,
  value,
  onValue,
  type = "text",
  multiline,
  rows,
  helperText,
  error,
  errorText,
  autoFocus,
  autoComplete,
  spellCheck,
  maxLength,
  mono,
  trailing,
  className,
  readOnly,
  ref,
  onKeyDown,
  ...rest
}: TextFieldProps) {
  const dialogForm = useContext(FormIdContext);
  const own = useRef<HTMLElement | null>(null);
  // Hand the element to the caller's ref, following it if it changes.
  useEffect(() => {
    if (!ref) return;
    if (typeof ref === "function") {
      ref(own.current);
      return () => {
        ref(null);
      };
    }
    (ref as { current: HTMLElement | null }).current = own.current;
    return () => {
      // oxlint-disable-next-line react-hooks/exhaustive-deps -- clears the caller's ref, which is what it should point to on cleanup
      (ref as { current: HTMLElement | null }).current = null;
    };
  }, [ref]);
  // The element keeps its own input in shadow DOM: focus it on mount when
  // asked, and pass `spellcheck` down, which the element does not forward.
  // This runs once, so a new ref never moves the focus again.
  const attach = useCallback(
    (el: HTMLElement | null) => {
      own.current = el;
      if (!el) return;
      void (el as unknown as { updateComplete?: Promise<unknown> }).updateComplete?.then(() => {
        const input = el.shadowRoot?.querySelector<HTMLInputElement | HTMLTextAreaElement>("input, textarea");
        if (input && spellCheck !== undefined) input.spellcheck = spellCheck;
        if (autoFocus && !el.closest("md-dialog")) el.focus();
      });
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );
  const classes = ["qn-field", mono ? "qn-mono-field" : "", className ?? ""].join(" ").trim();
  return (
    <md-outlined-text-field
      {...rest}
      ref={attach}
      className={classes}
      label={label}
      value={value}
      type={multiline ? "textarea" : type}
      rows={multiline ? (rows ?? 3) : undefined}
      supporting-text={typeof helperText === "string" ? helperText : undefined}
      error={error ? true : undefined}
      error-text={error ? (errorText ?? (typeof helperText === "string" ? helperText : undefined)) : undefined}
      autofocus={autoFocus ? true : undefined}
      autocomplete={autoComplete}
      maxLength={maxLength}
      readOnly={readOnly}
      has-trailing-icon={trailing ? true : undefined}
      onKeyDown={(e: KeyboardEvent<HTMLElement>) => {
        onKeyDown?.(e);
        // Only Enter typed in the field itself (its input is in the shadow root, so the
        // event is retargeted to the host); a button in the trailing slot keeps its Enter.
        if (e.target !== e.currentTarget) return;
        if (e.key !== "Enter" || multiline || e.defaultPrevented || e.nativeEvent.isComposing) return;
        if (e.shiftKey || e.altKey || e.ctrlKey || e.metaKey) return;
        e.preventDefault();
        submitOnEnter(e.currentTarget, dialogForm);
      }}
      onInput={(e: FormEvent<HTMLElement>) => onValue((e.currentTarget as HTMLInputElement).value)}
    >
      {trailing && <span slot="trailing-icon">{trailing}</span>}
    </md-outlined-text-field>
  );
}
