// A one-line name field (a table's title, a dashboard's name, a block's
// label) that saves when it loses focus or Enter is pressed, puts the saved
// name back on Escape, and shows another device's new name unless the
// person is typing one.
//
// Analogy: a label maker. You type on the strip, and only pressing print
// (Enter or clicking away) sticks it on; tearing the strip off (Escape)
// leaves the old label where it was.
import { useEffect, useRef, useState } from "react";

/** The field for `value`; `onCommit` gets the new name when it changed and
 * no line break or other control character is left in it. A `required`
 * name left blank puts the saved one back instead, since the vault would
 * refuse it and the field would show a name that is not kept. */
export function TitleField({
  value,
  onCommit,
  readOnly = false,
  required = false,
  maxLength,
  placeholder,
  label,
  className,
}: {
  value: string;
  onCommit: (value: string) => void;
  readOnly?: boolean;
  required?: boolean;
  maxLength: number;
  placeholder?: string;
  label: string;
  className?: string;
}) {
  const [draft, setDraft] = useState(value);
  const focused = useRef(false);
  // Set by Escape just before the field loses focus, so that blur keeps
  // nothing of what was typed.
  const cancelled = useRef(false);
  // Another device's new name shows unless the person is typing one.
  useEffect(() => {
    if (!focused.current) setDraft(value);
  }, [value]);
  const commit = () => {
    focused.current = false;
    if (cancelled.current) {
      cancelled.current = false;
      return;
    }
    // A pasted tab or other control character becomes a space, since the
    // vault refuses them and would drop the whole change.
    const clean = draft.replace(/\p{Cc}/gu, " ");
    if (required && !clean.trim()) {
      setDraft(value);
      return;
    }
    if (clean !== draft) setDraft(clean);
    if (clean !== value) onCommit(clean);
  };
  return (
    <input
      className={className}
      value={draft}
      readOnly={readOnly}
      aria-required={required || undefined}
      maxLength={maxLength}
      placeholder={placeholder}
      aria-label={label}
      onFocus={() => (focused.current = true)}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
        if (e.key === "Escape") {
          setDraft(value);
          cancelled.current = true;
          e.currentTarget.blur();
        }
      }}
    />
  );
}
