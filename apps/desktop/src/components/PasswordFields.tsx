// Password inputs shared by the vault doors and the change-password dialog.
// The strength meter asks Rust (`password_check`), so what the meter calls
// strong is exactly what the vault accepts: one rule, one implementation.
import { useEffect, useState, type FormEvent } from "react";
import { IconButton, Progress, TextField } from "../ui";
import { useApi } from "../lib/context";
import { useAlive } from "../lib/alive";
import type { PasswordCheck } from "../lib/types";
import { messageText, useT, type Locale } from "../i18n";

/** A password box with a show/hide toggle (fewer typos, no paste-and-pray). */
export function PasswordField({
  label,
  value,
  onValue,
  autoComplete,
  autoFocus,
  error,
  helperText,
}: {
  label: string;
  value: string;
  onValue: (v: string) => void;
  autoComplete: "new-password" | "current-password";
  autoFocus?: boolean;
  error?: boolean;
  helperText?: string;
}) {
  const { t } = useT();
  const [shown, setShown] = useState(false);
  return (
    <TextField
      label={label}
      value={value}
      onValue={onValue}
      type={shown ? "text" : "password"}
      autoComplete={autoComplete}
      autoFocus={autoFocus}
      spellCheck={false}
      error={error}
      helperText={helperText}
      trailing={
        <IconButton
          size="small"
          toggle
          selected={shown}
          icon={shown ? "visibility_off" : "visibility"}
          onClick={() => setShown((s) => !s)}
          label={shown ? t("password:hide") : t("password:show")}
        />
      }
    />
  );
}

/**
 * What the meter shows while Rust cannot be asked. Never counts as ok; its
 * sentence is picked at render time (`password:unavailable`).
 */
const UNAVAILABLE: PasswordCheck = {
  score: 0,
  ok: false,
  unavailable: true,
  problem: null,
  hint: null,
};
const RETRY_MS = 2000;

/**
 * Grades `pw` a moment after typing stops. Null while the answer for this
 * exact text is not in yet. If Rust cannot be asked, the answer is
 * "unavailable" (never "ok") and it asks again every couple of seconds.
 */
export function usePasswordCheck(pw: string): PasswordCheck | null {
  const api = useApi();
  const [state, setState] = useState<{ pw: string; check: PasswordCheck } | null>(null);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (!pw) {
      // The form was cleared: drop the copy of the password kept here.
      setState(null);
      return;
    }
    let live = true;
    let retry: ReturnType<typeof setTimeout> | undefined;
    const t = setTimeout(() => {
      api.passwordCheck(pw).then(
        (check) => live && setState({ pw, check }),
        () => {
          if (!live) return;
          setState({ pw, check: UNAVAILABLE });
          retry = setTimeout(() => live && setAttempt((n) => n + 1), RETRY_MS);
        },
      );
    }, 200);
    return () => {
      live = false;
      clearTimeout(t);
      clearTimeout(retry);
    };
  }, [api, pw, attempt]);
  return state && state.pw === pw ? state.check : null;
}

/** Why Rust refused the password: what makes it guessable first, then the rule. */
function checkReason(check: PasswordCheck | null, locale: Locale): string | undefined {
  if (!check?.problem) return undefined;
  const rule = messageText(check.problem, locale);
  return check.hint ? `${messageText(check.hint, locale)} ${rule}` : rule;
}

/** A new password: the box, the meter and the reason it is refused. */
export function NewPasswordField({
  value,
  onChange,
  check,
  label,
  help,
  autoFocus,
}: {
  value: string;
  onChange: (v: string) => void;
  check: PasswordCheck | null;
  label?: string;
  help?: string;
  autoFocus?: boolean;
}) {
  const { t, locale } = useT();
  const shownLabel = label ?? t("password:label");
  const hint = help ?? t("password:help");
  const refused = !!value && !!check && !check.ok && !check.unavailable;
  const reason = check?.unavailable ? t("password:unavailable") : checkReason(check, locale);
  const helperText = !value ? hint : reason ?? (check?.ok ? t("password:good") : hint);
  // Field and meter share one block, so a long reason pushes the meter
  // down instead of running under it.
  return (
    <div className="qn-stack-xs" style={{ gap: 6 }}>
      <PasswordField
        label={shownLabel}
        autoComplete="new-password"
        autoFocus={autoFocus}
        value={value}
        onValue={onChange}
        error={refused}
        helperText={helperText}
      />
      {value && check && !check.unavailable && (
        <Progress
          aria-label={t("password:strength")}
          value={(check.score + 1) / 5}
          tone={check.ok ? "success" : check.score >= 2 ? "warning" : "error"}
        />
      )}
    </div>
  );
}

/**
 * The state and submit of a form that asks for one password and hands it to
 * `send`: the box empties once `send` goes through, and a refusal is kept as
 * the error itself, put into words at render so it follows a change of
 * language. Shared by the vault's door and the drawer of sensitive notes.
 * A success often closes the form, so nothing is set once it is gone.
 */
export function usePasswordSubmit(send: (password: string) => Promise<void>) {
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const alive = useAlive();

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await send(pw);
      if (alive.current) setPw("");
    } catch (err) {
      if (alive.current) setError(err);
    } finally {
      if (alive.current) setBusy(false);
    }
  }

  return { pw, setPw, busy, error, submit };
}
