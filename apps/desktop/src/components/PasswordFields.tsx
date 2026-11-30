// Password inputs shared by the vault doors and the change-password dialog.
// The strength meter asks Rust (`password_check`), so what the meter calls
// strong is exactly what the vault accepts: one rule, one implementation.
import { useEffect, useState } from "react";
import {
  IconButton,
  InputAdornment,
  LinearProgress,
  Stack,
  TextField,
  type TextFieldProps,
} from "@mui/material";
import Visibility from "@mui/icons-material/Visibility";
import VisibilityOff from "@mui/icons-material/VisibilityOff";
import { useApi } from "../lib/context";
import type { PasswordCheck } from "../lib/types";

export const MIN_PASSWORD = 12;

/** A password box with a show/hide toggle (fewer typos, no paste-and-pray). */
export function PasswordField({ autoComplete, ...props }: TextFieldProps & { autoComplete: "new-password" | "current-password" }) {
  const [shown, setShown] = useState(false);
  return (
    <TextField
      {...props}
      type={shown ? "text" : "password"}
      autoComplete={autoComplete}
      slotProps={{
        ...props.slotProps,
        htmlInput: { spellCheck: false, autoCapitalize: "off", ...((props.slotProps?.htmlInput as object) ?? {}) },
        input: {
          endAdornment: (
            <InputAdornment position="end">
              <IconButton
                size="small"
                edge="end"
                onClick={() => setShown((s) => !s)}
                aria-label={shown ? "Esconder a senha" : "Mostrar a senha"}
                aria-pressed={shown}
              >
                {shown ? <VisibilityOff fontSize="small" /> : <Visibility fontSize="small" />}
              </IconButton>
            </InputAdornment>
          ),
        },
      }}
    />
  );
}

/**
 * Grades `pw` a moment after typing stops. Null while the answer for this
 * exact text is not in yet. If Rust cannot be asked, the result lets the
 * person go on: the save itself applies the same rule and says why.
 */
export function usePasswordCheck(pw: string): PasswordCheck | null {
  const api = useApi();
  const [state, setState] = useState<{ pw: string; check: PasswordCheck } | null>(null);
  useEffect(() => {
    if (!pw) return;
    let live = true;
    const t = setTimeout(() => {
      api.passwordCheck(pw).then(
        (check) => live && setState({ pw, check }),
        () => live && setState({ pw, check: { score: 0, ok: true, message: null } }),
      );
    }, 200);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [api, pw]);
  return state && state.pw === pw ? state.check : null;
}

/** A new password: the box, the meter and the reason it is refused. */
export function NewPasswordField({
  value,
  onChange,
  check,
  label = "Senha",
  help = "Pelo menos 12 caracteres. Uma frase longa, com palavras ao acaso, é o melhor.",
  autoFocus,
}: {
  value: string;
  onChange: (v: string) => void;
  check: PasswordCheck | null;
  label?: string;
  help?: string;
  autoFocus?: boolean;
}) {
  const refused = !!value && !!check && !check.ok;
  const helperText = !value ? help : check?.message ?? (check?.ok ? "Boa senha." : help);
  // Field and meter share one block, so a long reason pushes the meter
  // down instead of running under it.
  return (
    <Stack spacing={0.75}>
      <PasswordField
        label={label}
        autoComplete="new-password"
        autoFocus={autoFocus}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        error={refused}
        helperText={helperText}
      />
      {value && check && (
        <LinearProgress
          aria-label="Força da senha"
          variant="determinate"
          value={((check.score + 1) / 5) * 100}
          color={check.ok ? "success" : check.score >= 2 ? "warning" : "error"}
          sx={{ borderRadius: 1 }}
        />
      )}
    </Stack>
  );
}
