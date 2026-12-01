import { useCallback, type CSSProperties, type FormEvent, type KeyboardEvent, type ReactNode, type Ref } from "react";
import "@material/web/textfield/outlined-text-field.js";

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
  ...rest
}: TextFieldProps) {
  // The element keeps its own input in shadow DOM: focus it on mount when
  // asked, and pass `spellcheck` down, which the element does not forward.
  const attach = useCallback(
    (el: HTMLElement | null) => {
      if (typeof ref === "function") ref(el);
      else if (ref) (ref as { current: HTMLElement | null }).current = el;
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
      onInput={(e: FormEvent<HTMLElement>) => onValue((e.currentTarget as HTMLInputElement).value)}
    >
      {trailing && <span slot="trailing-icon">{trailing}</span>}
    </md-outlined-text-field>
  );
}
